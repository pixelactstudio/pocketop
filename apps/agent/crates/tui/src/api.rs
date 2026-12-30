//! `pocketop api`: everything the interface knows and can do, for faces in any language. One
//! JSON text per line, calls on stdin and messages on stdout. It runs as long as stdin is open.
//!
//! The numbers come from the same place as those of the interface. What the agent does not do for
//! local programs happens here, with the rights of the user: logs, a close look at a process, names
//! of addresses, and ending or restarting something.

use std::io::{self, BufRead, Write, stdin, stdout};
use std::net::IpAddr;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use std::{mem, thread};

use pocketop_core::protocol::{Call, HostName, LEVEL, Message, Reply, Request, Update};
use pocketop_core::{Needs, Snapshot, actions};

use crate::app::Source;
use crate::lookup::Ask;
use crate::{Event, source};

/// What `pocketop api --help` says after the usage. A test keeps the requests complete.
pub const HELP: &str = r#"One JSON text per line. Every request gets one reply with the same `id`:
  echo '{"id":1,"request":{"type":"status"}}' | pocketop api
  echo '{"id":2,"request":{"type":"events","range":{"from":0,"to":9999999999999},"kinds":[],"limit":20}}' | pocketop api
  echo '{"id":3,"request":{"type":"logs","query":{"after":0,"before":9999999999999,"severity":"critical","limit":20}}}' | pocketop api
  echo '{"id":4,"request":{"type":"history","query":{"range":{"from":1798570800000,"to":1798574400000},"points":60,"metrics":["cpu.used_percent"]}}}' | pocketop api

Requests:
  watch status history processesAt usage usageOver runs events why whyAt alerts
  processDetails logs logActivity names kill forceKill restartService
  alertRules setRule switchRule removeRule
  receivers setReceiver removeReceiver testReceiver
  recording setRecording telemetry setTelemetry telemetryReport used crashed
  pairingOptions pair devices setPermissions revoke

Their fields and replies: https://pocketop.damnlabs.com/docs/api"#;

/// As many names at once as the agent looks up, and it takes as long.
const MOST_NAMES: usize = 50;
const NAMES_PATIENCE: Duration = Duration::from_secs(2);

enum Input {
    Line(String),
    /// The face has nothing more to ask.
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
    pocketop_lean::keep_heap_small();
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
        Request::ProcessDetails { pid, started } => {
            return pocketop_core::process_details(pid, started).map_or_else(
                || Reply::Failed("There is no such process.".into()),
                |details| Reply::ProcessDetails(Box::new(details)),
            );
        }
        Request::Logs { query } => {
            return pocketop_core::logs(&query).map_or_else(Reply::Failed, Reply::Logs);
        }
        Request::LogActivity { range, service } => {
            return pocketop_core::log_activity(range, service)
                .map_or_else(Reply::Failed, Reply::LogActivity);
        }
        Request::Names { addresses } => {
            return names(addresses, pocketop_core::host_name_of)
                .map_or_else(Reply::Failed, Reply::Names);
        }
        _ => Err("This is nothing to do here.".into()),
    };
    result.map_or_else(Reply::Failed, |()| Reply::Done)
}

/// The agent only knows names of addresses that came from it, and those of a close look do not. In
/// the order of `addresses`. What is no address or is not known in time has no name.
fn names(
    addresses: Vec<String>,
    name_of: fn(IpAddr) -> Option<String>,
) -> Result<Vec<HostName>, String> {
    if addresses.len() > MOST_NAMES {
        return Err(format!("At most {MOST_NAMES} addresses at once"));
    }
    let (found, answers) = channel();
    for (index, address) in addresses.iter().enumerate() {
        if let Ok(address) = address.parse() {
            let found = found.clone();
            // One that nobody waits for any more ends with the resolver, or with the program.
            thread::spawn(move || found.send((index, name_of(address))));
        }
    }
    drop(found);
    let nameless = |address| HostName {
        address,
        name: None,
    };
    let mut names: Vec<_> = addresses.into_iter().map(nameless).collect();
    let deadline = Instant::now() + NAMES_PATIENCE;
    while let Ok((index, name)) =
        answers.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        names[index].name = name;
    }
    Ok(names)
}

/// Decides what to say. Does nothing itself.
#[derive(Default)]
struct Bridge {
    source: Source,
    needs: Needs,
    /// Nothing has arrived yet for the last `watch`.
    is_fresh: bool,
    /// What the face knows.
    sent: Snapshot,
    latest: Snapshot,
    is_changed: bool,
    /// How often numbers have arrived since the last `watch`.
    readings: usize,
    /// Calls from before it was clear whether there is an agent.
    waiting: Vec<Call>,
    /// Calls that the agent has not answered yet, and whether an older agent does not know them.
    open: Vec<(u32, bool)>,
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
    /// Whether the face has gone and has all its answers. That includes the first numbers, so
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
            Request::Watch { needs, .. } => {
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
            | Request::Logs { .. }
            | Request::LogActivity { .. }
            | Request::Names { .. } => {
                self.working += 1;
                self.jobs.push((id, request));
            }
            request => match &self.source {
                Source::Starting => self.waiting.push(Call { id, request }),
                Source::Agent { .. } => {
                    self.open
                        .push((id, matches!(request, Request::WhyAt { .. })));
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
            // Others are for what the face watched before.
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
                if let Some(place) = self.open.iter().position(|(open, _)| *open == id) {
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
            for (id, is_new) in mem::take(&mut self.open) {
                // An agent hangs up when it gets a request that it does not know.
                let problem = if is_new {
                    "The agent has gone, or it is older than this program and does not know this \
                     request. `pocketop install` updates and restarts it."
                } else {
                    "The agent has gone."
                };
                self.reply(id, Reply::Failed(problem.into()));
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
                level: Some(LEVEL),
            });
            for call in mem::take(&mut self.waiting) {
                self.on_call(call);
            }
        }
    }

    /// Says what changed since the last time. A face that is slow to read gets fewer of these,
    /// not a growing pile of old ones.
    fn update(&mut self) {
        if !self.is_changed || self.writing > 0 {
            return;
        }
        // Rates need two readings, and the agent has made one before. A face shows the first one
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
        fans: false,
        busiest: false,
    };

    #[test]
    fn the_help_has_every_request_and_examples_that_work() {
        // serde names all of them when it does not know one.
        let unknown = serde_json::from_str::<Request>(r#"{"type":"?"}"#).unwrap_err();
        let unknown = unknown.to_string();
        let mut requests: Vec<_> = unknown.split('`').skip(3).step_by(2).collect();
        let list = HELP.split("Requests:\n").nth(1).unwrap();
        let mut listed: Vec<_> = list
            .split("\n\n")
            .next()
            .unwrap()
            .split_whitespace()
            .collect();
        requests.sort_unstable();
        listed.sort_unstable();
        assert!(requests.contains(&"status"), "{unknown}");
        assert_eq!(listed, requests);

        let examples: Vec<_> = HELP
            .lines()
            .filter_map(|line| line.split('\'').nth(1))
            .collect();
        assert_eq!(examples.len(), 4);
        for example in examples {
            serde_json::from_str::<Call>(example).expect(example);
        }
    }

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

        // Another source starts from nothing, but the face does not.
        bridge.on_event(snapshot(&[2, 3]));
        assert_eq!(changes(&mut bridge), Some((vec![3], vec![1])));

        // While the face does not read, changes add up.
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
    fn only_what_every_user_may_know_comes_from_the_agent() {
        let mut bridge = Bridge::default();
        bridge.on_event(Event::Source(Source::Agent { silent: false }));
        let range = r#""range":{"from":0,"to":1}"#;
        let here = [
            r#"{"type":"logs","query":{"limit":5}}"#,
            r#"{"type":"logs","query":{"limit":5,"severity":"warning","search":"a"}}"#,
            &format!(r#"{{"type":"logActivity",{range}}}"#),
            r#"{"type":"processDetails","pid":1}"#,
            r#"{"type":"processDetails","pid":1,"started":5}"#,
            r#"{"type":"names","addresses":["::1"]}"#,
            r#"{"type":"kill","pid":1,"started":5}"#,
            r#"{"type":"forceKill","pid":1,"started":5}"#,
            r#"{"type":"restartService","name":"a"}"#,
        ];
        let agent = [
            &format!(
                r#"{{"type":"usageOver","query":{{{range},"by":"app","names":["a"],"points":5}}}}"#
            ),
            &format!(r#"{{"type":"runs",{range},"app":"a","limit":5}}"#),
            r#"{"type":"recording"}"#,
        ];
        for request in here.iter().chain(&agent) {
            bridge.on_line(&format!(r#"{{"id":1,"request":{request}}}"#));
        }
        assert_eq!(failures(&mut bridge), []);
        assert_eq!(bridge.jobs.len(), here.len());
        assert_eq!(bridge.asks.len(), agent.len());
    }

    #[test]
    fn names_do_not_wait_for_a_slow_resolver() {
        let name_of = |address: IpAddr| {
            if !address.is_loopback() {
                thread::sleep(NAMES_PATIENCE * 10);
            }
            Some("here".into())
        };
        let start = Instant::now();
        let addresses = ["other", "10.0.0.1", "::1"].map(String::from);
        let found = names(addresses.into(), name_of).unwrap();
        assert!(start.elapsed() < NAMES_PATIENCE * 5);
        let found: Vec<_> = found.iter().map(|one| one.name.as_deref()).collect();
        assert_eq!(found, [None, None, Some("here")]);
        assert!(names(vec![String::new(); MOST_NAMES + 1], name_of).is_err());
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
