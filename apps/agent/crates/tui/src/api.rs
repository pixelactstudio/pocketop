//! `pocketop api`: everything the interface knows and can do, for frontends in any language. One
//! JSON text per line, calls on stdin and messages on stdout. It runs as long as stdin is open.
//!
//! The numbers come from the same place as those of the interface. What the agent does not do for
//! local programs happens here, with the rights of the user: logs, a close look at a process, and
//! ending or restarting something.

use std::io::{self, BufRead, Write, stdin, stdout};
use std::sync::mpsc::channel;
use std::{mem, thread};

use pocketop_core::protocol::{Call, Message, Reply, Request, Update};
use pocketop_core::{Needs, Snapshot, actions};

use crate::app::Source;
use crate::lookup::Ask;
use crate::{Event, source};

enum Input {
    Line(String),
    /// The frontend has nothing more to ask.
    End,
    Feed(Event),
    /// From a thread that did something slow.
    Answer(u32, Reply),
    /// One message has left.
    Written,
    /// Nobody reads any more.
    Closed,
}

pub fn run() -> io::Result<()> {
    let (input, inbox) = channel();
    let (ask, asked) = tokio::sync::mpsc::unbounded_channel();
    let (events, feed) = channel();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    thread::spawn(move || runtime.block_on(source::run(Needs::default(), asked, events)));
    let to = input.clone();
    thread::spawn(move || {
        for event in feed {
            let _ = to.send(Input::Feed(event));
        }
    });
    let to = input.clone();
    thread::spawn(move || {
        for line in stdin().lock().split(b'\n').map_while(Result::ok) {
            let _ = to.send(Input::Line(String::from_utf8_lossy(&line).into_owned()));
        }
        let _ = to.send(Input::End);
    });
    let (output, messages) = channel::<Message>();
    let to = input.clone();
    thread::spawn(move || {
        for message in messages {
            let written = write(&message).map_or(Input::Closed, |()| Input::Written);
            let _ = to.send(written);
        }
    });

    let mut bridge = Bridge::default();
    while !bridge.is_done() {
        let Ok(next) = inbox.recv() else { break };
        match next {
            Input::Line(line) => bridge.on_line(&line),
            Input::End => bridge.ended = true,
            Input::Feed(Event::Failed(error)) => return Err(error),
            Input::Feed(event) => bridge.on_event(event),
            Input::Answer(id, reply) => {
                bridge.working -= 1;
                bridge.reply(id, reply);
            }
            Input::Written => bridge.writing -= 1,
            Input::Closed => break,
        }
        bridge.update();
        for question in bridge.asks.drain(..) {
            let _ = ask.send(question);
        }
        for (id, request) in bridge.jobs.drain(..) {
            let input = input.clone();
            thread::spawn(move || {
                let _ = input.send(Input::Answer(id, work(request)));
            });
        }
        for message in bridge.outbox.drain(..) {
            bridge.writing += 1;
            let _ = output.send(message);
        }
    }
    Ok(())
}

fn write(message: &Message) -> io::Result<()> {
    let mut stdout = stdout().lock();
    stdout.write_all(line(message)?.as_bytes())?;
    stdout.flush()
}

fn line(message: &Message) -> io::Result<String> {
    let mut line = serde_json::to_string(message)?;
    // JSON allows them, but `readline` of Node.js and others end a line there. Any process can have
    // them in its name.
    for (separator, escaped) in [('\u{2028}', "\\u2028"), ('\u{2029}', "\\u2029")] {
        if line.contains(separator) {
            line = line.replace(separator, escaped);
        }
    }
    line.push('\n');
    Ok(line)
}

fn work(request: Request) -> Reply {
    let result = match request {
        Request::Kill { pid, started } => actions::end_process(pid, started, false),
        Request::ForceKill { pid, started } => actions::end_process(pid, started, true),
        Request::RestartService { name } => actions::restart_service(&name),
        Request::ProcessDetails { pid } => {
            return pocketop_core::process_details(pid).map_or_else(
                || Reply::Failed("There is no such process.".into()),
                Reply::ProcessDetails,
            );
        }
        Request::Logs { query } => {
            return pocketop_core::logs(&query).map_or_else(Reply::Failed, Reply::Logs);
        }
        _ => Err("This is nothing to do here.".into()),
    };
    result.map_or_else(Reply::Failed, |()| Reply::Done)
}

/// Decides what to say. Does nothing itself.
#[derive(Default)]
struct Bridge {
    source: Source,
    needs: Needs,
    /// Nothing has arrived yet for the last `watch`.
    is_fresh: bool,
    /// What the frontend knows.
    sent: Snapshot,
    latest: Snapshot,
    is_changed: bool,
    /// How often numbers have arrived since the last `watch`.
    readings: usize,
    /// Calls from before it was clear whether there is an agent.
    waiting: Vec<Call>,
    /// Calls that the agent has not answered yet.
    open: Vec<u32>,
    /// Jobs that are not done.
    working: usize,
    /// Messages that have not left.
    writing: usize,
    ended: bool,

    outbox: Vec<Message>,
    asks: Vec<Ask>,
    jobs: Vec<(u32, Request)>,
}

impl Bridge {
    /// Whether the frontend has gone and has all its answers. That includes the first numbers, so
    /// one line in a shell is enough to get them.
    fn is_done(&self) -> bool {
        self.ended
            && !self.is_fresh
            && !self.is_changed
            && self.waiting.is_empty()
            && self.open.is_empty()
            && self.working == 0
            && self.writing == 0
    }

    fn reply(&mut self, id: u32, reply: Reply) {
        self.outbox.push(Message::Reply { id, reply });
    }

    fn on_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match serde_json::from_str(line) {
            Ok(call) => self.on_call(call),
            Err(error) => {
                let id = serde_json::from_str(line)
                    .ok()
                    .and_then(|value: serde_json::Value| value["id"].as_u64()?.try_into().ok());
                self.reply(id.unwrap_or(0), Reply::Failed(error.to_string()));
            }
        }
    }

    fn on_call(&mut self, Call { id, request }: Call) {
        match request {
            Request::Watch { needs } => {
                self.needs = needs;
                self.is_fresh = needs != Needs::default();
                self.is_changed = false;
                self.readings = 0;
                self.sent = Snapshot::default();
                self.asks.push(Ask::Watch(needs));
                self.reply(id, Reply::Done);
            }
            Request::Kill { .. }
            | Request::ForceKill { .. }
            | Request::RestartService { .. }
            | Request::ProcessDetails { .. }
            | Request::Logs { .. } => {
                self.working += 1;
                self.jobs.push((id, request));
            }
            request => match &self.source {
                Source::Starting => self.waiting.push(Call { id, request }),
                Source::Agent { .. } => {
                    self.open.push(id);
                    self.asks.push(Ask::Call(id, request));
                }
                Source::Here(problem) => {
                    let problem = problem.clone().unwrap_or_else(|| {
                        "This needs the agent, which is not running. Install it with \
                         `pocketop install`, or start it with `pocketop start`."
                            .into()
                    });
                    self.reply(id, Reply::Failed(problem));
                }
            },
        }
    }

    fn on_event(&mut self, event: Event) {
        match event {
            // Others are for what the frontend watched before.
            Event::Snapshot(needs, snapshot)
                if needs == self.needs && needs != Needs::default() =>
            {
                self.latest = *snapshot;
                self.is_fresh = false;
                self.is_changed = true;
                self.readings += 1;
            }
            Event::Update(needs, update) if needs == self.needs && !self.is_fresh => {
                update.apply(&mut self.latest);
                self.is_changed = true;
            }
            Event::Source(source) => self.on_source(source),
            Event::Reply(id, reply) => {
                if let Some(place) = self.open.iter().position(|open| *open == id) {
                    self.open.swap_remove(place);
                    self.reply(id, reply);
                }
            }
            Event::Alerts(alerts) => self.outbox.push(Message::Alerts { alerts }),
            _ => {}
        }
    }

    fn on_source(&mut self, source: Source) {
        let is_agent = matches!(source, Source::Agent { .. });
        if !is_agent {
            for id in mem::take(&mut self.open) {
                self.reply(id, Reply::Failed("The agent has gone.".into()));
            }
        }
        let problem = match &source {
            Source::Starting => None,
            Source::Here(problem) => problem.clone(),
            Source::Agent { silent } => silent.then(|| "The agent does not answer".into()),
        };
        let is_known = source != Source::Starting;
        self.source = source;
        if is_known {
            self.outbox.push(Message::Source {
                agent: is_agent,
                problem,
            });
            for call in mem::take(&mut self.waiting) {
                self.on_call(call);
            }
        }
    }

    /// Says what changed since the last time. A frontend that is slow to read gets fewer of these,
    /// not a growing pile of old ones.
    fn update(&mut self) {
        if !self.is_changed || self.writing > 0 {
            return;
        }
        // Rates need two readings, and the agent has made one before. A frontend shows the first one
        // at once and gets the next, but whoever wants only one wants a real one.
        if self.ended && self.readings < 2 && !matches!(self.source, Source::Agent { .. }) {
            return;
        }
        self.is_changed = false;
        let update = Box::new(Update::between(&self.sent, &self.latest, self.needs));
        self.sent.clone_from(&self.latest);
        self.outbox.push(Message::Update { update });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketop_core::Process;

    const NEEDS: Needs = Needs {
        cpu: false,
        memory: false,
        disks: false,
        networks: false,
        temperatures: false,
        batteries: false,
        gpus: false,
        processes: true,
        services: false,
        containers: false,
        ports: false,
    };

    fn snapshot(pids: &[u32]) -> Event {
        let processes = pids.iter().map(|&pid| Process {
            pid,
            ..Process::default()
        });
        let snapshot = Snapshot {
            processes: processes.collect(),
            ..Snapshot::default()
        };
        Event::Snapshot(NEEDS, Box::new(snapshot))
    }

    /// The PIDs that changed, and those that are gone.
    fn changes(bridge: &mut Bridge) -> Option<(Vec<u32>, Vec<u32>)> {
        bridge.update();
        let Some(Message::Update { update }) = bridge.outbox.pop() else {
            return None;
        };
        let changes = update.processes.unwrap_or_default();
        let changed = changes.changed.iter().map(|process| process.pid);
        Some((changed.collect(), changes.gone))
    }

    fn failures(bridge: &mut Bridge) -> Vec<(u32, String)> {
        let replies = bridge.outbox.drain(..).filter_map(|message| match message {
            Message::Reply {
                id,
                reply: Reply::Failed(problem),
            } => Some((id, problem)),
            _ => None,
        });
        replies.collect()
    }

    #[test]
    fn updates_continue_wherever_the_numbers_come_from() {
        let watch = r#"{"id":1,"request":{"type":"watch","needs":{"processes":true}}}"#;
        let mut bridge = Bridge::default();
        bridge.on_line(watch);
        assert_eq!(bridge.asks, [Ask::Watch(NEEDS)]);
        let done = Message::Reply {
            id: 1,
            reply: Reply::Done,
        };
        assert_eq!(bridge.outbox.pop(), Some(done));
        bridge.on_event(Event::Update(NEEDS, Box::default()));
        assert_eq!(changes(&mut bridge), None, "this is not everything");
        bridge.on_event(snapshot(&[1, 2]));
        assert_eq!(changes(&mut bridge), Some((vec![1, 2], vec![])));

        // Another source starts from nothing, but the frontend does not.
        bridge.on_event(snapshot(&[2, 3]));
        assert_eq!(changes(&mut bridge), Some((vec![3], vec![1])));

        // While the frontend does not read, changes add up.
        bridge.writing = 1;
        bridge.on_event(snapshot(&[2, 4]));
        assert_eq!(changes(&mut bridge), None);
        bridge.on_event(snapshot(&[4, 5]));
        bridge.writing = 0;
        assert_eq!(changes(&mut bridge), Some((vec![4, 5], vec![2, 3])));

        bridge.on_line(watch);
        bridge.outbox.clear();
        bridge.on_event(snapshot(&[4]));
        assert_eq!(changes(&mut bridge), Some((vec![4], vec![])), "all again");
    }

    #[test]
    fn every_call_gets_one_answer() {
        let mut bridge = Bridge::default();
        let status = |id| format!(r#"{{"id":{id},"request":{{"type":"status"}}}}"#);
        bridge.on_line(&status(1));
        assert!(bridge.asks.is_empty() && bridge.outbox.is_empty(), "waits");
        bridge.ended = true;
        assert!(!bridge.is_done());

        bridge.on_event(Event::Source(Source::Agent { silent: false }));
        assert_eq!(bridge.asks, [Ask::Call(1, Request::Status)]);
        bridge.on_line(&status(2));
        bridge.on_event(Event::Reply(1, Reply::Done));
        bridge.outbox.clear();
        bridge.on_event(Event::Source(Source::Starting));
        assert_eq!(failures(&mut bridge), [(2, "The agent has gone.".into())]);
        bridge.on_event(Event::Reply(2, Reply::Done));
        assert!(bridge.outbox.is_empty(), "has its answer already");

        bridge.on_line(&status(3));
        bridge.on_event(Event::Source(Source::Here(None)));
        bridge.on_line(&status(4));
        let failures = failures(&mut bridge);
        assert_eq!(
            failures.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            [3, 4]
        );
        assert!(failures[0].1.contains("pocketop install"));
        assert!(bridge.is_done());
    }

    #[test]
    fn who_wants_only_one_reading_gets_a_real_one() {
        let mut bridge = Bridge::default();
        bridge.on_line(r#"{"id":1,"request":{"type":"watch","needs":{"processes":true}}}"#);
        bridge.ended = true;
        bridge.outbox.clear();
        bridge.on_event(snapshot(&[1]));
        assert_eq!(changes(&mut bridge), None);
        assert!(!bridge.is_done());
        bridge.on_event(snapshot(&[1, 2]));
        assert_eq!(changes(&mut bridge), Some((vec![1, 2], vec![])));
        assert!(bridge.is_done());
    }

    #[test]
    fn one_message_is_one_line_for_everyone() {
        let reply = Reply::Failed("a\u{2028}b\u{2029}c\nd".into());
        let message = Message::Reply { id: 1, reply };
        let line = line(&message).unwrap();
        assert!(!line.trim_end().contains(['\n', '\u{2028}', '\u{2029}']));
        assert_eq!(serde_json::from_str::<Message>(&line).unwrap(), message);
    }

    #[test]
    fn mistakes_are_explained() {
        let mut bridge = Bridge::default();
        bridge.on_line("");
        bridge.on_line("hello");
        bridge.on_line(r#"{"id":7,"request":{"type":"wach"}}"#);
        let failures = failures(&mut bridge);
        assert_eq!((failures[0].0, failures[1].0), (0, 7));
        assert!(
            failures[1]
                .1
                .contains("unknown variant `wach`, expected one of `watch`")
        );
        assert_eq!(failures.len(), 2);
    }
}
