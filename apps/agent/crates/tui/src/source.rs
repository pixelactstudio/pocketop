//! Where the numbers come from: the agent if there is one, otherwise this process. Switches over
//! by itself when the agent appears or disappears.

use std::io;
use std::pin::pin;
use std::sync::mpsc::Sender;
use std::time::Duration;

use pocketop_core::protocol::{Message, Reply, Request, Update};
use pocketop_core::{Collector, Container, Needs, Snapshot};
use pocketop_ipc::Client;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, sleep, timeout, timeout_at};

use crate::Event;
use crate::app::Source;
use crate::lookup::Ask;

const INTERVAL: Duration = Duration::from_secs(1);
/// Rates and CPU usage need two readings, so the second one follows quickly.
const SECOND_READING: Duration = Duration::from_millis(250);
/// How long to wait for the agent at the start, before collecting here.
const HEAD_START: Duration = Duration::from_millis(300);
/// Time between two attempts to reach the agent.
const RETRY: Duration = Duration::from_secs(2);
/// After this long without a message, ask the agent whether it is still there. After this long
/// without an answer, say so, and once more, go on without it.
const SILENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });

/// Without containers of its own, look for some again after this long. It means a look at all
/// processes.
const NO_CONTAINERS: Duration = Duration::from_secs(10);

/// Nobody listens any more, so the program is about to end.
struct Closed;

/// Runs until the interface is gone. Everything happens on this one thread, because Windows ties
/// sensor access to the thread that opened it.
pub async fn run(needs: Needs, asked: UnboundedReceiver<Ask>, events: Sender<Event>) {
    let mut feed = Feed {
        needs,
        asked,
        events,
        collector: None,
    };
    let _ = feed.run().await;
}

struct Feed {
    /// What the current screen shows.
    needs: Needs,
    asked: UnboundedReceiver<Ask>,
    events: Sender<Event>,
    /// Opened when there is no agent.
    collector: Option<Collector>,
}

impl Feed {
    fn send(&self, event: Event) -> Result<(), Closed> {
        self.events.send(event).map_err(|_| Closed)
    }

    async fn run(&mut self) -> Result<(), Closed> {
        let mut pause = Duration::ZERO;
        loop {
            let client = self.collect_until_agent(pause).await?;
            let connected = Instant::now();
            // Calls to the agent before have failed for whoever asked, so this one must not do them.
            while let Ok(ask) = self.asked.try_recv() {
                if let Ask::Watch(needs) = ask {
                    self.needs = needs;
                }
            }
            self.send(Event::Source(Source::Agent { silent: false }))?;
            self.follow(client).await?;
            // An agent that hangs up right away does so again. Without a pause, that would keep the
            // CPU busy on both sides.
            pause = RETRY.saturating_sub(connected.elapsed());
            // It can be back so soon that nothing else says that the open questions are lost.
            self.send(Event::Source(Source::Starting))?;
            // Free what it holds on to. It starts again from nothing next time.
            self.collector = None;
        }
    }

    async fn collect_until_agent(&mut self, pause: Duration) -> Result<Client, Closed> {
        let events = self.events.clone();
        let mut agent = pin!(async {
            sleep(pause).await;
            find_agent(events).await
        });
        if let Ok(client) = timeout(HEAD_START, &mut agent).await {
            return Ok(client);
        }
        let mut wait = SECOND_READING;
        loop {
            self.collect()?;
            tokio::select! {
                client = &mut agent => return Ok(client),
                ask = self.asked.recv() => match ask {
                    Some(Ask::Watch(needs)) => {
                        self.needs = needs;
                        wait = SECOND_READING;
                    }
                    // For an agent that has just gone.
                    Some(Ask::Call(..)) => {}
                    None => return Err(Closed),
                },
                () = sleep(wait) => wait = INTERVAL,
            }
        }
    }

    fn collect(&mut self) -> Result<(), Closed> {
        let collector = match &mut self.collector {
            Some(collector) => collector,
            None => match Collector::new() {
                Ok(mut collector) => {
                    // Somebody is looking, so what the history does not have is read too.
                    (collector.clock, collector.gpu_programs) = (true, true);
                    self.collector.insert(collector)
                }
                Err(error) => return self.send(Event::Failed(io::Error::other(error))),
            },
        };
        let snapshot = Box::new(collector.collect(self.needs));
        self.send(Event::Snapshot(self.needs, snapshot))
    }

    /// Passes on what the agent says until it is gone.
    async fn follow(&mut self, mut client: Client) -> Result<(), Closed> {
        let mut watch = Watch::default();
        let mut containers = OwnContainers::default();
        // The numbers of our calls, and those that the interface knows them by.
        let mut calls: Vec<(u32, u32)> = Vec::new();
        if watch.start(&mut client, self.needs).await.is_err() {
            return Ok(());
        }
        let alerts = Request::Alerts;
        if patiently(client.send(alerts)).await.is_err() {
            return Ok(());
        }
        // Times in a row that nothing came for a while.
        let mut quiet = 0;
        // Not since the last question: whoever keeps asking has to notice the silence too.
        let mut heard = Instant::now();
        loop {
            let message = tokio::select! {
                message = timeout_at(heard + SILENCE, client.next()) => message,
                ask = self.asked.recv() => {
                    let sent = match ask {
                        Some(Ask::Watch(needs)) => {
                            self.needs = needs;
                            watch.start(&mut client, needs).await
                        }
                        Some(Ask::Call(id, request)) => {
                            let sent = patiently(client.send(request)).await;
                            sent.map(|own| calls.push((own, id)))
                        }
                        None => return Err(Closed),
                    };
                    if sent.is_err() {
                        return Ok(());
                    }
                    continue;
                }
            };
            heard = Instant::now();
            let message = match message {
                Ok(Ok(message)) => message,
                Ok(Err(_)) => return Ok(()),
                Err(_) => {
                    quiet += 1;
                    match quiet {
                        // Updates can be rare, if the config says so. This has to be answered.
                        1 => {
                            if patiently(client.send(Request::Status)).await.is_err() {
                                return Ok(());
                            }
                        }
                        2 => self.send(Event::Source(Source::Agent { silent: true }))?,
                        _ => return Ok(()),
                    }
                    continue;
                }
            };
            if quiet > 1 {
                self.send(Event::Source(Source::Agent { silent: false }))?;
            }
            quiet = 0;
            match message {
                Message::Update { update } => {
                    if let Some(mut event) = watch.on_update(*update) {
                        containers.fill(&mut event);
                        self.send(event)?;
                    }
                }
                Message::Alerts { alerts } => self.send(Event::Alerts(alerts))?,
                // Only `pocketop api` says this.
                Message::Source { .. } => {}
                Message::Reply { id, .. } if watch.on_reply(id) => {}
                Message::Reply { id, reply } => {
                    let known = calls.iter().position(|(own, _)| *own == id);
                    if let Some(place) = known {
                        self.send(Event::Reply(calls.swap_remove(place).1, reply))?;
                    } else if let Reply::Alerts(alerts) = reply {
                        self.send(Event::Alerts(alerts))?;
                    }
                }
            }
        }
    }
}

/// The agent mostly has no access to Docker, because that amounts to full control of the machine.
/// The user often has it, so then the containers come from here.
#[derive(Default)]
struct OwnContainers {
    collector: Option<Collector>,
    /// When to look again. Nothing for with every update.
    next: Option<Instant>,
    last: Vec<Container>,
    /// The agent has some, so it has access.
    has_agent: bool,
}

impl OwnContainers {
    fn fill(&mut self, event: &mut Event) {
        let of_agent = match event {
            Event::Snapshot(needs, snapshot) if needs.containers => Some(&snapshot.containers),
            Event::Update(needs, update) if needs.containers => update.containers.as_ref(),
            _ => return,
        };
        if let Some(containers) = of_agent {
            self.has_agent = !containers.is_empty();
        }
        if self.has_agent {
            return;
        }
        let is_new = self.look();
        match event {
            Event::Snapshot(_, snapshot) => snapshot.containers.clone_from(&self.last),
            Event::Update(_, update) if is_new || update.containers.is_some() => {
                update.containers = Some(self.last.clone());
            }
            _ => {}
        }
    }

    /// Returns whether something changed.
    fn look(&mut self) -> bool {
        if self.next.is_some_and(|next| Instant::now() < next) {
            return false;
        }
        if self.collector.is_none() {
            self.collector = Collector::new().ok();
        }
        let needs = Needs {
            containers: true,
            ..Needs::default()
        };
        let collector = self.collector.as_mut();
        let found = collector.map_or(Vec::new(), |collector| collector.collect(needs).containers);
        self.next = found.is_empty().then(|| Instant::now() + NO_CONTAINERS);
        let is_new = found != self.last;
        self.last = found;
        is_new
    }
}

/// The stream of updates. The first one after each request has everything the screen needs, the
/// others only what changed since.
#[derive(Default)]
struct Watch {
    call: u32,
    needs: Needs,
    state: State,
}

#[derive(Default, PartialEq)]
enum State {
    /// Updates still belong to the request before.
    #[default]
    Asked,
    /// The next update is the first one.
    Confirmed,
    Running,
}

impl Watch {
    async fn start(&mut self, client: &mut Client, needs: Needs) -> io::Result<()> {
        self.call = patiently(client.send(Request::Watch {
            needs,
            services: Vec::new(),
        }))
        .await?;
        self.needs = needs;
        self.state = State::Asked;
        Ok(())
    }

    fn on_reply(&mut self, id: u32) -> bool {
        if id == self.call && self.state == State::Asked {
            self.state = State::Confirmed;
        }
        id == self.call
    }

    fn on_update(&mut self, update: Update) -> Option<Event> {
        match self.state {
            // It would be mixed with data for another screen.
            State::Asked => None,
            State::Confirmed => {
                self.state = State::Running;
                let mut snapshot = Box::new(Snapshot::default());
                update.apply(&mut snapshot);
                Some(Event::Snapshot(self.needs, snapshot))
            }
            State::Running => Some(Event::Update(self.needs, Box::new(update))),
        }
    }
}

/// An agent that takes no requests for this long is as good as gone.
async fn patiently<T>(work: impl Future<Output = io::Result<T>>) -> io::Result<T> {
    timeout(SILENCE, work)
        .await
        .unwrap_or_else(|elapsed| Err(elapsed.into()))
}

/// Tries until an agent answers. Being connected is not enough: it may hang.
async fn find_agent(events: Sender<Event>) -> Client {
    let mut before = None;
    loop {
        let attempt = async {
            let mut client = Client::connect().await?;
            client.call(Request::Status).await?;
            Ok(client)
        };
        let problem = match patiently(attempt).await {
            Ok(client) => return client,
            Err(error) => match error.kind() {
                // The usual case: it is not installed, or stopped.
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => None,
                io::ErrorKind::PermissionDenied => {
                    Some("The agent runs, but you may not talk to it".to_owned())
                }
                _ => Some(format!("The agent does not answer: {error}")),
            },
        };
        if before.as_ref() != Some(&problem) {
            // If nobody listens, the program ends anyway.
            let _ = events.send(Event::Source(Source::Here(problem.clone())));
            before = Some(problem);
        }
        sleep(RETRY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use pocketop_core::{Cpu, Process, now};
    use pocketop_ipc::Session;
    use std::sync::mpsc::{Receiver, channel};
    use std::{env, process, thread};
    use tokio::sync::mpsc;

    fn update(pids: &[u32]) -> Update {
        let after = Snapshot {
            processes: pids
                .iter()
                .map(|&pid| Process {
                    pid,
                    ..Process::default()
                })
                .collect(),
            ..Snapshot::default()
        };
        let needs = Needs {
            processes: true,
            ..Needs::default()
        };
        Update::between(&Snapshot::default(), &after, needs)
    }

    #[test]
    fn updates_for_the_last_screen_are_not_mixed_with_the_next() {
        let mut watch = Watch {
            call: 5,
            ..Watch::default()
        };
        assert!(watch.on_update(update(&[1])).is_none(), "still the old one");
        assert!(!watch.on_reply(4));
        assert!(watch.on_update(update(&[1])).is_none());
        assert!(watch.on_reply(5));
        let first = watch.on_update(update(&[2, 3]));
        assert!(matches!(first, Some(Event::Snapshot(_, all)) if all.processes.len() == 2));
        let second = watch.on_update(update(&[4]));
        assert!(matches!(second, Some(Event::Update(..))));
    }

    #[test]
    fn containers_that_only_the_user_sees_are_added() {
        let container = |name: &str| Container {
            name: name.into(),
            ..Container::default()
        };
        let needs = Needs {
            containers: true,
            ..Needs::default()
        };
        let mut own = OwnContainers {
            next: Some(Instant::now() + Duration::from_secs(600)),
            last: vec![container("mine")],
            ..OwnContainers::default()
        };
        let mut shown = |needs, containers| {
            let update = Update {
                containers,
                ..Update::default()
            };
            let mut event = Event::Update(needs, Box::new(update));
            own.fill(&mut event);
            let Event::Update(_, update) = event else {
                unreachable!()
            };
            update.containers
        };
        assert_eq!(shown(Needs::default(), None), None, "nobody asked");
        let mine = Some(vec![container("mine")]);
        assert_eq!(shown(needs, Some(Vec::new())), mine);
        assert_eq!(shown(needs, None), None, "nothing changed");
        let agent = Some(vec![container("of the agent")]);
        assert_eq!(shown(needs, agent.clone()), agent);
        assert_eq!(shown(needs, None), None);
    }

    /// Answers until it is told to be silent, and leaves when it is told to leave.
    async fn agent(mut orders: mpsc::Receiver<bool>) {
        let (sessions, mut inbox) = mpsc::channel::<Session>(1);
        let talk = async {
            let mut open: Vec<Session> = Vec::new();
            let mut silent = false;
            loop {
                let last = open.last_mut();
                let call = async {
                    match last {
                        Some(session) if !silent => session.calls.recv().await,
                        _ => std::future::pending().await,
                    }
                };
                tokio::select! {
                    order = orders.recv() => match order {
                        Some(quiet) => silent = quiet,
                        None => return,
                    },
                    Some(session) = inbox.recv() => open.push(session),
                    call = call => {
                        let Some(call) = call else {
                            open.pop();
                            continue;
                        };
                        let messages = &open.last().unwrap().messages;
                        let reply = demo::answer(&call.request, now());
                        let _ = messages.send(Message::Reply { id: call.id, reply }).await;
                        if let Request::Watch { needs, .. } = call.request {
                            let after = demo::snapshot(now());
                            let update = Update::between(&Snapshot::default(), &after, needs);
                            let update = Box::new(update);
                            let _ = messages.send(Message::Update { update }).await;
                        }
                    }
                }
            }
        };
        tokio::select! {
            served = pocketop_ipc::serve(sessions) => served.unwrap(),
            () = talk => {}
        }
    }

    fn start_agent() -> mpsc::Sender<bool> {
        let (orders, inbox) = mpsc::channel(1);
        thread::spawn(|| block_on(agent(inbox)));
        orders
    }

    fn block_on(work: impl Future<Output = ()>) {
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        runtime.enable_all().build().unwrap().block_on(work);
    }

    /// Skips events until one fits. The machine can be busy, so this is patient.
    #[track_caller]
    fn wait_for<T>(events: &Receiver<Event>, what: &str, find: impl Fn(Event) -> Option<T>) -> T {
        loop {
            let event = events.recv_timeout(Duration::from_secs(60));
            let Ok(event) = event else {
                panic!("waited for {what}");
            };
            if let Some(found) = find(event) {
                return found;
            }
        }
    }

    #[test]
    fn switches_to_the_agent_and_back() {
        const ADDRESS: &str = "POCKETOP_SOCKET";
        const INSIDE: &str = "POCKETOP_TEST_INSIDE";
        // The address comes from the environment, so this runs again in a process of its own.
        if env::var_os(INSIDE).is_none() {
            let name = format!("pocketop-tui-{}", process::id());
            let address = if cfg!(windows) {
                format!(r"\\.\pipe\{name}").into()
            } else {
                env::temp_dir().join(name).with_extension("sock")
            };
            let output = process::Command::new(env::current_exe().unwrap())
                .args(["source::tests::switches_to_the_agent_and_back", "--exact"])
                .env(ADDRESS, address)
                .env(INSIDE, "1")
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            let errors = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{text}\n{errors}");
            return;
        }

        let needs = Needs {
            cpu: true,
            ..Needs::default()
        };
        let (events, inbox) = channel();
        let (ask, asked) = mpsc::unbounded_channel();
        thread::spawn(move || block_on(run(needs, asked, events)));
        let is_invented = |cpu: &Option<Cpu>| {
            let demo = demo::snapshot(now()).cpu;
            cpu.as_ref().map(|cpu| &cpu.model) == demo.as_ref().map(|cpu| &cpu.model)
        };
        let here = |event| match event {
            Event::Source(Source::Here(problem)) => Some(problem),
            _ => None,
        };
        let real = |event| match event {
            Event::Snapshot(_, snapshot) if !is_invented(&snapshot.cpu) => Some(()),
            _ => None,
        };
        assert_eq!(wait_for(&inbox, "no agent", here), None);
        wait_for(&inbox, "own numbers", real);

        let orders = start_agent();
        wait_for(&inbox, "the agent", |event| {
            matches!(event, Event::Source(Source::Agent { silent: false })).then_some(())
        });
        wait_for(&inbox, "numbers of the agent", |event| match event {
            Event::Snapshot(_, snapshot) => is_invented(&snapshot.cpu).then_some(()),
            _ => None,
        });
        wait_for(&inbox, "alerts", |event| match event {
            Event::Alerts(alerts) => (alerts.len() == 2).then_some(()),
            _ => None,
        });
        ask.send(Ask::Call(77, Request::AlertRules)).unwrap();
        wait_for(&inbox, "the answer under its own number", |event| {
            matches!(event, Event::Reply(77, Reply::AlertRules(_))).then_some(())
        });

        // It still has the connection, but says nothing more.
        orders.blocking_send(true).unwrap();
        wait_for(&inbox, "silence", |event| {
            matches!(event, Event::Source(Source::Agent { silent: true })).then_some(())
        });
        wait_for(&inbox, "own numbers after the silence", real);

        orders.blocking_send(false).unwrap();
        wait_for(&inbox, "the agent again", |event| {
            matches!(event, Event::Source(Source::Agent { silent: false })).then_some(())
        });
        drop(orders);
        wait_for(&inbox, "own numbers after the end", real);
        drop(ask);
        while inbox.recv_timeout(Duration::from_secs(60)).is_ok() {}
    }
}
