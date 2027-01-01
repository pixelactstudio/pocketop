//! Clients against an agent without a collecting thread.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use pocketop_core::protocol::{
    Access, Call, Message, Permissions, Recording, RecordingValues, Reply, Request, Update,
};
use pocketop_core::{
    Event, EventKind, GroupBy, HistoryQuery, LogQuery, Memory, Metric, Needs, Process, Service,
    Snapshot, TimeRange, UsageQuery,
};
use pocketop_ipc::Session;

use pocketop_config::{Commands, Config};
use tokio::sync::Semaphore;

use super::*;
use crate::collecting::Live;
use crate::last_run::Since;

struct Fixture {
    agent: Arc<Agent>,
    live: watch::Sender<Option<Live>>,
    commands: Receiver<Command>,
    shown_commands: watch::Sender<Commands>,
    recording: watch::Sender<Recording>,
    directory: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn fixture(name: &str) -> Fixture {
    let name = format!("pocketop-daemon-{}-{name}", std::process::id());
    let directory = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&directory);
    private_directory(&directory).unwrap();
    let config = Config::default();
    let problems = Problems::default();
    let (live, live_updates) = watch::channel(None);
    let (commands, inbox) = channel();
    let shown_commands = watch::channel(Commands::Redacted);
    let recording = watch::channel(recording::Changes::open(&directory).recording(&config));
    let agent = Agent {
        history: History::start(
            directory.join("history.db"),
            &config,
            0,
            Since::Unknown,
            problems.clone(),
        ),
        notifier: Arc::new(Notifier::start(&config, "test", &directory)),
        problems,
        own: Arc::new(Mutex::new(Own::new())),
        telemetry: Arc::new(Telemetry::open(
            &directory,
            &config,
            false,
            "test",
            Since::Unknown,
        )),
        live: live_updates,
        alerts: watch::channel(Vec::new()).1,
        rules: watch::channel(Vec::new()).1,
        receivers: watch::channel(Vec::new()).1,
        recording: recording.1,
        shown_commands: shown_commands.1,
        commands: commands.clone(),
        watched: Watched::new(commands),
        remote: Mutex::default(),
        update: Mutex::default(),
        visitors: Mutex::default(),
        denied: Mutex::default(),
        turns: Mutex::default(),
        names: names::Names::default(),
        host_name: "test".into(),
        system: "test".into(),
        kernel: None,
        started: 1,
    };
    Fixture {
        agent: Arc::new(agent),
        live,
        commands: inbox,
        shown_commands: shown_commands.0,
        recording: recording.0,
        directory,
    }
}

/// The client side of a session.
struct Client {
    calls: mpsc::Sender<Call>,
    messages: mpsc::Receiver<Message>,
}

impl Client {
    fn connect(fixture: &Fixture, access: Access) -> Self {
        let (calls, inbox) = mpsc::channel(4);
        let (outbox, messages) = mpsc::channel(16);
        let session = Session {
            access,
            calls: inbox,
            messages: outbox,
        };
        tokio::spawn(clients::serve(fixture.agent.clone(), session));
        Self { calls, messages }
    }

    async fn call(&mut self, request: Request) -> Reply {
        self.calls.send(Call { id: 7, request }).await.unwrap();
        match self.messages.recv().await.unwrap() {
            Message::Reply { id: 7, reply } => reply,
            other => panic!("{other:?}"),
        }
    }

    async fn update(&mut self) -> Update {
        match self.messages.recv().await.unwrap() {
            Message::Update { update } => *update,
            other => panic!("{other:?}"),
        }
    }
}

const LOCAL: Access = Access::Local { admin: false };

/// What `clients::serve` does with a request.
async fn ask(agent: &Agent, access: &Access, request: Request) -> Reply {
    if !agent.permits(access, &request) {
        return Reply::Denied;
    }
    let turn = Arc::new(Semaphore::new(1)).acquire_owned().await.unwrap();
    agent.answer(access, request, turn).await
}

/// Lets the other tasks work until something is the case.
async fn until(what: impl Fn() -> bool) {
    let wait = async {
        while !what() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), wait)
        .await
        .expect("it never happens");
}

fn device(permissions: Permissions) -> Access {
    Access::Device {
        id: "1".into(),
        name: "Pixel".into(),
        permissions,
    }
}

async fn actions(agent: &Agent) -> Vec<Event> {
    let request = Request::Events {
        range: TimeRange {
            from: 0,
            to: i64::MAX,
        },
        kinds: vec![EventKind::Action],
        limit: u32::MAX,
    };
    match ask(agent, &LOCAL, request).await {
        Reply::Events(events) => events,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn what_is_not_permitted_is_refused_and_recorded() {
    let fixture = fixture("denied");
    let agent = &fixture.agent;
    let restart = Request::RestartService {
        name: "nginx\n\u{1b}[2J".into(),
    };
    let kill = Request::Kill { pid: 5, started: 5 };
    let viewer = device(Permissions::default());
    assert_eq!(ask(agent, &viewer, restart).await, Reply::Denied);
    assert_eq!(ask(agent, &viewer, Request::Devices).await, Reply::Denied);
    let query = LogQuery::default();
    assert_eq!(
        ask(agent, &viewer, Request::Logs { query }).await,
        Reply::Denied
    );
    assert_eq!(ask(agent, &LOCAL, kill.clone()).await, Reply::Denied);

    let events = actions(agent).await;
    let messages: Vec<_> = events.iter().map(|event| &*event.message).collect();
    assert!(messages.contains(&"Pixel asked to restart nginx[2J, which is not permitted"));
    assert!(messages.contains(&"Pixel asked to list the devices, which is not permitted"));
    assert!(messages.contains(&"Pixel asked to read the log, which is not permitted"));
    assert!(
        messages
            .iter()
            .any(|text| text.starts_with("A local program asked to end"))
    );

    for _ in 0..100 {
        assert_eq!(ask(agent, &viewer, kill.clone()).await, Reply::Denied);
    }
    assert!(actions(agent).await.len() < 10, "it can fill the history");
}

#[tokio::test]
async fn to_turn_off_what_is_off_is_not_recorded_again() {
    let fixture = fixture("off-again");
    let agent = &fixture.agent;
    let off = Request::SetTelemetry {
        usage: Some(false),
        crashes: Some(false),
    };
    let viewer = device(Permissions::default());
    for _ in 0..100 {
        assert_eq!(ask(agent, &viewer, off.clone()).await, Reply::Done);
    }
    let events = actions(agent).await;
    let messages: Vec<_> = events.iter().map(|event| &*event.message).collect();
    assert_eq!(
        messages,
        ["Pixel asked to turn usage data off and crash reports off"]
    );
}

#[tokio::test]
async fn a_refusal_ends_nothing_and_changes_nothing() {
    let fixture = fixture("refused");
    let mut client = Client::connect(&fixture, LOCAL);
    let everything = Permissions::ALL;
    for request in [
        Request::Kill { pid: 5, started: 5 },
        Request::RestartService { name: "a".into() },
        Request::SetPermissions {
            device: "1".into(),
            permissions: everything,
        },
        Request::Logs {
            query: LogQuery::default(),
        },
    ] {
        assert_eq!(client.call(request).await, Reply::Denied);
    }
    let needs = Needs {
        services: true,
        ..Needs::default()
    };
    let services = vec!["a.service".into(); 51];
    let too_many = client.call(Request::Watch { needs, services }).await;
    assert!(matches!(too_many, Reply::Failed(_)), "{too_many:?}");
    assert!(matches!(
        client.call(Request::Status).await,
        Reply::Status(_)
    ));
    assert!(fixture.commands.try_recv().is_err(), "it got through");
}

#[tokio::test]
async fn a_right_that_was_taken_away_meanwhile_does_not_reach_the_helper() {
    let fixture = fixture("late");
    // It asked with all rights. Now there is no remote access any more.
    let phone = device(Permissions::ALL);
    let kill = Request::Kill { pid: 5, started: 5 };
    assert!(fixture.agent.permits(&phone, &kill));
    assert_eq!(fixture.agent.act(&phone, &kill).await, Reply::Denied);
    let events = actions(&fixture.agent).await;
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(events[0].message.ends_with("which is not permitted"));
}

#[tokio::test]
async fn replies_that_nobody_reads_do_not_pile_up() {
    let fixture = fixture("unread");
    let client = Client::connect(&fixture, LOCAL);
    for id in 0..4 {
        let request = Request::Status;
        client.calls.send(Call { id, request }).await.unwrap();
    }
    until(|| client.messages.len() == 1).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(client.messages.len(), 1, "made before the last was taken");
    // A client that says nothing more still gets the rest.
    let Client {
        calls,
        mut messages,
    } = client;
    drop(calls);
    let mut ids = Vec::new();
    while let Some(Message::Reply { id, .. }) = messages.recv().await {
        ids.push(id);
    }
    assert_eq!(ids, [0, 1, 2, 3]);
}

#[tokio::test]
async fn nobody_leaves_work_behind() {
    let fixture = fixture("leave");
    let one = Arc::strong_count(&fixture.agent);
    for _ in 0..20 {
        let client = Client::connect(&fixture, LOCAL);
        for id in 0..4 {
            let request = Request::Status;
            client.calls.send(Call { id, request }).await.unwrap();
        }
        until(|| client.calls.capacity() == client.calls.max_capacity()).await;
    }
    until(|| Arc::strong_count(&fixture.agent) == one).await;
}

#[test]
fn a_device_has_one_turn_for_all_its_connections() {
    let fixture = fixture("turns");
    let agent = &fixture.agent;
    let phone = device(Permissions::default());
    let history = |access| agent.turns(access).history.try_acquire_owned();
    let turn = history(&phone).unwrap();
    assert!(history(&phone).is_err());
    assert!(history(&LOCAL).is_ok());
    let log = agent.turns(&phone).log.try_acquire_owned().unwrap();
    assert!(agent.turns(&phone).log.try_acquire_owned().is_err());
    let details = agent.turns(&phone).details.try_acquire_owned().unwrap();
    assert!(agent.turns(&phone).details.try_acquire_owned().is_err());
    drop((turn, log, details));
    assert!(history(&phone).is_ok());
}

#[tokio::test]
async fn a_device_that_is_not_paired_any_more_gets_nothing() {
    let fixture = fixture("revoked");
    let everything = Permissions::ALL;
    let mut client = Client::connect(&fixture, device(everything));
    let request = Request::Status;
    client.calls.send(Call { id: 1, request }).await.unwrap();
    assert_eq!(client.messages.recv().await, None);
}

#[tokio::test]
async fn screens_get_everything_once_and_then_only_changes() {
    let fixture = fixture("live");
    let mut client = Client::connect(&fixture, LOCAL);
    let memory = Needs {
        memory: true,
        ..Needs::default()
    };
    let all = Needs {
        processes: true,
        ..memory
    };
    let publish = |needs, used, pids: &[u32]| {
        let snapshot = Snapshot {
            memory: Some(Memory {
                used,
                ..Memory::default()
            }),
            processes: pids
                .iter()
                .map(|pid| Process {
                    pid: *pid,
                    ..Process::default()
                })
                .collect(),
            ..Snapshot::default()
        };
        let live = Live::new(needs, Arc::new(snapshot), Commands::Full);
        fixture.live.send_replace(Some(live));
    };
    let wanted = || match fixture.commands.try_recv() {
        Ok(Command::Watch(needs)) => Some(needs),
        _ => None,
    };

    let watch = |needs| Request::Watch {
        needs,
        services: Vec::new(),
    };
    assert_eq!(client.call(watch(memory)).await, Reply::Done);
    publish(memory, 1, &[]);
    let first = client.update().await;
    assert_eq!(first.memory.unwrap().used, 1);
    assert_eq!(wanted(), Some(memory));

    // A second client with a bigger screen. The first one gets nothing of it.
    let mut other = Client::connect(&fixture, LOCAL);
    assert_eq!(other.call(watch(all)).await, Reply::Done);
    publish(all, 1, &[1, 2]);
    assert_eq!(other.update().await.processes.unwrap().changed.len(), 2);
    let second = client.update().await;
    assert_eq!((second.memory, second.processes), (None, None));
    assert_eq!(wanted(), Some(all));

    publish(all, 2, &[1]);
    let changes = other.update().await.processes.unwrap();
    assert_eq!((changes.changed.len(), changes.gone), (0, vec![2]));

    // The same screen again starts over, from the reading that is already there.
    assert_eq!(other.call(watch(all)).await, Reply::Done);
    assert_eq!(other.update().await.processes.unwrap().changed.len(), 1);

    // Only what the others need is left when one leaves, and nothing at the end.
    drop(other);
    drop(client);
    while fixture.agent.watched.count() > 0 {
        tokio::task::yield_now().await;
    }
    let left: Vec<_> = std::iter::from_fn(wanted).collect();
    assert_eq!(left.last(), Some(&Needs::default()));
}

#[tokio::test]
async fn a_screen_gets_only_the_services_that_it_names() {
    let fixture = fixture("named");
    let mut client = Client::connect(&fixture, LOCAL);
    let needs = Needs {
        services: true,
        ..Needs::default()
    };
    let watch = |names: &[&str]| Request::Watch {
        needs,
        services: names.iter().map(|name| name.to_string()).collect(),
    };
    let publish = |time, services: &[(&str, u64)]| {
        let services = services.iter().map(|(name, memory)| Service {
            name: name.to_string(),
            memory: Some(*memory),
            ..Service::default()
        });
        let snapshot = Snapshot {
            time,
            services: services.collect(),
            ..Snapshot::default()
        };
        let live = Live::new(needs, Arc::new(snapshot), Commands::Full);
        fixture.live.send_replace(Some(live));
    };
    let got = async |client: &mut Client| {
        let services = client.update().await.services?;
        let named = services.into_iter().map(|one| (one.name, one.memory));
        Some(named.collect::<Vec<_>>())
    };
    let has = |services: &[(&str, u64)]| {
        let named = services
            .iter()
            .map(|(name, memory)| (name.to_string(), Some(*memory)));
        Some(named.collect::<Vec<_>>())
    };
    let (nginx, cron, ssh) = ("nginx.service", "cron.service", "ssh.service");

    assert_eq!(client.call(watch(&[nginx, cron])).await, Reply::Done);
    publish(1, &[(cron, 1), (nginx, 1), (ssh, 1)]);
    assert_eq!(got(&mut client).await, has(&[(cron, 1), (nginx, 1)]));
    publish(2, &[(cron, 1), (nginx, 1), (ssh, 2)]);
    assert_eq!(got(&mut client).await, None, "only another one changed");
    publish(3, &[(cron, 1), (nginx, 2), (ssh, 2)]);
    assert_eq!(got(&mut client).await, has(&[(cron, 1), (nginx, 2)]));
    publish(4, &[(nginx, 2), (ssh, 2)]);
    assert_eq!(got(&mut client).await, has(&[(nginx, 2)]), "cron is gone");
    publish(5, &[]);
    assert_eq!(got(&mut client).await, None, "they cannot be read");
    publish(6, &[(ssh, 3)]);
    assert_eq!(got(&mut client).await, has(&[]));

    // Without names, all of them again.
    assert_eq!(client.call(watch(&[])).await, Reply::Done);
    assert_eq!(got(&mut client).await, has(&[(ssh, 3)]));

    // None of the named ones from the start is an answer too.
    assert_eq!(client.call(watch(&[cron])).await, Reply::Done);
    assert_eq!(got(&mut client).await, has(&[]));

    let many = vec![nginx; 51];
    let reply = client.call(watch(&many)).await;
    assert!(matches!(reply, Reply::Failed(_)), "{reply:?}");
}

#[tokio::test]
async fn a_slow_client_gets_fewer_updates_and_misses_nothing() {
    let fixture = fixture("slow");
    let mut client = Client::connect(&fixture, LOCAL);
    let needs = Needs {
        processes: true,
        ..Needs::default()
    };
    let watch = Request::Watch {
        needs,
        services: Vec::new(),
    };
    assert_eq!(client.call(watch).await, Reply::Done);
    for pid in 0..100 {
        let snapshot = Snapshot {
            time: pid.into(),
            processes: vec![Process {
                pid,
                ..Process::default()
            }],
            ..Snapshot::default()
        };
        let live = Live::new(needs, Arc::new(snapshot), Commands::Full);
        fixture.live.send_replace(Some(live));
        tokio::task::yield_now().await;
    }
    assert!(client.messages.len() < 5, "{}", client.messages.len());
    let mut screen = Snapshot::default();
    while let Ok(Message::Update { update }) = client.messages.try_recv() {
        update.apply(&mut screen);
    }
    // The next reading brings everything up to date.
    fixture.live.send_modify(|live| {
        let live = live.as_mut().unwrap();
        Arc::make_mut(&mut live.snapshot).time = 100;
    });
    client.update().await.apply(&mut screen);
    let pids: Vec<_> = screen.processes.iter().map(|process| process.pid).collect();
    assert_eq!((screen.time, pids), (100, vec![99]));
}

#[tokio::test]
async fn strange_questions_get_an_answer() {
    let fixture = fixture("strange");
    let agent = &fixture.agent;
    let extremes = [i64::MIN, -1, 0, 1, i64::MAX];
    for from in extremes {
        let time = Request::ProcessesAt { time: from };
        ask(agent, &LOCAL, time).await;
        for to in extremes {
            let range = TimeRange { from, to };
            let query = HistoryQuery {
                range,
                points: if from == 0 { 0 } else { u32::MAX },
                metrics: [Metric::CpuUsed, Metric::DiskUsed].repeat(1_000),
            };
            let by = GroupBy::App;
            for request in [
                Request::History { query },
                Request::Usage {
                    range,
                    by,
                    app: None,
                },
                Request::UsageOver {
                    query: UsageQuery {
                        range,
                        by,
                        names: vec!["a".into(); 10],
                        points: u32::MAX,
                    },
                },
                Request::Runs {
                    range,
                    app: "a\nb".into(),
                    limit: u32::MAX,
                },
            ] {
                let reply = ask(agent, &LOCAL, request).await;
                let failed = matches!(reply, Reply::Failed(_));
                assert_eq!(failed, from >= to, "{range:?}: {reply:?}");
            }
        }
    }
    let query = UsageQuery {
        range: TimeRange { from: 0, to: 1 },
        by: GroupBy::App,
        names: vec!["a".into(); 11],
        points: 1,
    };
    let many = ask(agent, &LOCAL, Request::UsageOver { query }).await;
    assert!(matches!(many, Reply::Failed(_)));
    let Reply::Status(status) = ask(agent, &LOCAL, Request::Status).await else {
        panic!("no status");
    };
    assert!(status.memory > 0 && status.database_bytes > 0);
    let pairing = Request::Pair {
        route: None,
        networks: None,
        permissions: Permissions::default(),
    };
    let Reply::Failed(why) = ask(agent, &LOCAL, pairing).await else {
        panic!("remote access is off");
    };
    assert!(why.contains("enabled = true"));
}

#[tokio::test]
async fn a_close_look_hides_what_the_history_hides() {
    let fixture = fixture("details");
    let agent = &fixture.agent;
    let mut child = std::process::Command::new(if cfg!(windows) { "ping" } else { "sleep" })
        .args(if cfg!(windows) {
            ["-n", "60", "127.0.0.1"].as_slice()
        } else {
            ["60", "0"].as_slice()
        })
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let look = async |started| {
        let turn = Semaphore::new(1);
        let turn = Arc::new(turn).acquire_owned().await.unwrap();
        agent.details(pid, Some(started), Arc::new(turn)).await
    };
    let now = pocketop_core::now() as u64 / 1000;
    let mut found = None;
    for started in now - 2..=now + 2 {
        if let Reply::ProcessDetails(details) = look(started).await {
            found = Some((started, details));
        }
    }
    let (started, details) = found.expect("it was just started");
    assert!(details.command.contains("60"), "{details:?}");
    fixture.shown_commands.send_replace(Commands::Name);
    let Reply::ProcessDetails(details) = look(started).await else {
        panic!("it still runs");
    };
    assert!(!details.command.contains("60"), "{details:?}");
    let other = look(started - 100).await;
    assert!(matches!(other, Reply::Failed(_)), "{other:?}");
    let turn = agent.turns(&LOCAL).details.acquire_owned().await.unwrap();
    let any = agent.details(pid, None, Arc::new(turn)).await;
    assert!(matches!(any, Reply::Failed(_)), "{any:?}");
    child.kill().unwrap();
    child.wait().unwrap();
    let gone = look(started).await;
    assert!(matches!(gone, Reply::Failed(_)), "{gone:?}");
}

#[tokio::test]
async fn names_are_only_for_what_a_client_has_seen() {
    let fixture = fixture("names");
    let agent = &fixture.agent;
    let look_up = |address| {
        let turns = agent.turns(&device(Permissions::default())).names;
        async move {
            let addresses = vec!["other".into(), address];
            match agent.names(addresses, &turns).await {
                Reply::Names(names) => names,
                other => panic!("{other:?}"),
            }
        }
    };
    // Somebody else asks for the names, so this only shows what is allowed.
    let is_known = |address: &str| agent.names.knows(address.parse().unwrap());
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let _client = std::net::TcpStream::connect(server.local_addr().unwrap()).unwrap();
    assert!(!is_known("127.0.0.1"));
    let names = look_up("127.0.0.1".into()).await;
    assert_eq!((names.len(), &names[1].name), (2, &None));

    let me = std::process::id();
    let now = pocketop_core::now() as u64 / 1000;
    if cfg!(any(target_os = "linux", windows)) {
        let mut found = false;
        for started in (now - 600..=now + 2).rev() {
            let turn = agent.turns(&LOCAL).details.acquire_owned().await.unwrap();
            let reply = agent.details(me, Some(started), Arc::new(turn)).await;
            found = matches!(reply, Reply::ProcessDetails(_));
            if found {
                break;
            }
        }
        assert!(found && is_known("127.0.0.1"));
        assert_eq!(look_up("127.0.0.1".into()).await[0].name, None);
    }

    let traffic = pocketop_core::Sample {
        start: now as i64 * 1000 - 1_000,
        end: now as i64 * 1000,
        readings: Vec::new(),
        scan: Some(pocketop_core::Scan {
            start: now as i64 * 1000 - 1_000,
            end: now as i64 * 1000,
            processes: Vec::new(),
            remotes: vec![pocketop_core::RemoteUsage {
                name: "app".into(),
                address: "192.0.2.7".parse().unwrap(),
                down_bytes: 1 << 20,
                up_bytes: 0,
            }],
            ended: Vec::new(),
        }),
    };
    agent.history.record(traffic);
    let usage = Request::Usage {
        range: TimeRange {
            from: 0,
            to: i64::MAX,
        },
        by: GroupBy::Remote,
        app: None,
    };
    assert!(!is_known("192.0.2.7"));
    let Reply::Usage(totals) = ask(agent, &LOCAL, usage).await else {
        panic!("no usage");
    };
    assert_eq!(totals.len(), 1);
    assert!(is_known("192.0.2.7") && !is_known("192.0.2.8"));
}

#[tokio::test]
async fn a_client_that_leaves_ends_the_close_look() {
    let fixture = fixture("left");
    let agent = &fixture.agent;
    let phone = device(Permissions::default());
    let turns = || agent.turns(&phone).details;
    // Enough to be busy with for a moment.
    let _sockets: Vec<_> = (0..200)
        .map(|_| std::net::UdpSocket::bind("127.0.0.1:0"))
        .collect();
    for _ in 0..20 {
        let turn = Arc::new(turns().acquire_owned().await.unwrap());
        let agent = agent.clone();
        let look =
            tokio::spawn(async move { agent.details(std::process::id(), Some(0), turn).await });
        tokio::task::yield_now().await;
        // It leaves and comes back at once. The thread has the turn until it is over.
        look.abort();
        let _ = look.await;
    }
    assert!(turns().acquire_owned().await.is_ok());
}

/// The part of the agent that has the settings, without its thread.
fn worker(fixture: &Fixture) -> Worker {
    let state = &fixture.directory;
    let config = Box::new(Config::default());
    let changes = recording::Changes::open(state);
    let settings = Settings {
        file: settings::File::open(state.join("config.toml"), state).0,
        in_file: config.clone(),
        used: Box::new(changes.apply(&config, false)),
        changes,
        edits: Edits::open(state).0,
    };
    let engine = pocketop_alerts::Engine::open(&config, state);
    let agent = &fixture.agent;
    let outputs = Outputs {
        history: agent.history.clone(),
        notifier: agent.notifier.clone(),
        problems: agent.problems.clone(),
        own: agent.own.clone(),
        telemetry: agent.telemetry.clone(),
        live: fixture.live.clone(),
        alerts: watch::channel(Vec::new()).0,
        rules: watch::channel(Vec::new()).0,
        receivers: watch::channel(Vec::new()).0,
        remote: watch::channel((config.remote.clone(), config.people.clone())).0,
        updates: watch::channel(config.updates.check).0,
        recording: fixture.recording.clone(),
        commands: fixture.shown_commands.clone(),
    };
    Worker::new(settings, engine, outputs)
}

/// Sends a request, and lets the worker do it.
async fn edit(fixture: &Fixture, worker: &mut Worker, request: Request) -> Reply {
    let agent = fixture.agent.clone();
    let phone = device(Permissions {
        alerts: true,
        settings: true,
        ..Permissions::default()
    });
    let reply = tokio::spawn(async move { ask(&agent, &phone, request).await });
    let mut command = None;
    while command.is_none() {
        tokio::time::sleep(Duration::from_millis(5)).await;
        command = fixture.commands.try_recv().ok();
    }
    let Some(Command::Edit(request, record, done)) = command else {
        panic!("this is no edit");
    };
    worker.edit(*request, record, done);
    reply.await.unwrap()
}

#[tokio::test]
async fn two_clients_that_change_the_recording_undo_nothing() {
    let fixture = fixture("two");
    let mut worker = worker(&fixture);
    let recording = async || match ask(&fixture.agent, &LOCAL, Request::Recording).await {
        Reply::Recording(recording) => recording.values,
        other => panic!("{other:?}"),
    };
    let both_have = recording().await;
    let set = |from: &RecordingValues, change: fn(&mut RecordingValues)| {
        let mut values = from.clone();
        change(&mut values);
        Request::SetRecording {
            from: Box::new(from.clone()),
            values: Box::new(values),
        }
    };
    let longer = set(&both_have, |values| values.keep_quarter_hour = "5y".into());
    assert_eq!(edit(&fixture, &mut worker, longer).await, Reply::Done);
    let other = |from| set(from, |values| values.gpus = false);
    let Reply::Failed(why) = edit(&fixture, &mut worker, other(&both_have)).await else {
        panic!("it would undo the first one");
    };
    assert!(why.contains("changed meanwhile"), "{why}");
    // It loads them again.
    let now = recording().await;
    assert_eq!((&*now.keep_quarter_hour, now.gpus), ("5y", true));
    assert_eq!(edit(&fixture, &mut worker, other(&now)).await, Reply::Done);
    let now = recording().await;
    assert_eq!((&*now.keep_quarter_hour, now.gpus), ("5y", false));
    let events = actions(&fixture.agent).await;
    assert_eq!(events.len(), 2, "{events:?}");
}

#[tokio::test]
async fn who_turns_the_history_off_is_in_it() {
    let fixture = fixture("off");
    let mut worker = worker(&fixture);
    let from = fixture.agent.recording.borrow().values.clone();
    let values = RecordingValues {
        history: false,
        keep_events: "0s".into(),
        ..from.clone()
    };
    let off = Request::SetRecording {
        from: Box::new(from),
        values: Box::new(values),
    };
    assert_eq!(edit(&fixture, &mut worker, off).await, Reply::Done);
    let all = Request::Events {
        range: TimeRange {
            from: 0,
            to: i64::MAX,
        },
        kinds: Vec::new(),
        limit: 9,
    };
    let off = ask(&fixture.agent, &LOCAL, all).await;
    assert!(matches!(off, Reply::Failed(_)), "{off:?}");
    assert!(fixture.agent.history.close(PATIENCE));

    // Also not after the next writing with these settings.
    let limits = pocketop_config::History {
        events: pocketop_config::Period::days(0),
        ..pocketop_config::History::default()
    };
    let path = fixture.directory.join("history.db");
    let mut store = pocketop_store::Store::open(&path, &limits).unwrap();
    let now = pocketop_core::now();
    store.record_event(changes::event(
        now + 60_000,
        EventKind::Agent,
        pocketop_core::Severity::Info,
        String::new(),
        "later".into(),
    ));
    store.flush().unwrap();
    let all = TimeRange {
        from: 0,
        to: i64::MAX,
    };
    let events = store.events(all, &[EventKind::Action], 9).unwrap();
    assert_eq!(events.len(), 1, "{events:?}");
    let message = &events[0].message;
    assert!(
        message.starts_with("Pixel asked to change what is recorded: history.enabled from true")
    );
}

#[tokio::test]
async fn work_on_the_side_knows_when_nobody_waits() {
    let (seen, is_over) = channel();
    let work = outside::aside("test", move |is_wanted| {
        let _ = seen.send(is_wanted());
        while is_wanted() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let _ = seen.send(false);
    });
    let wait = tokio::spawn(work);
    until(|| is_over.try_recv() == Ok(true)).await;
    wait.abort();
    until(|| is_over.try_recv() == Ok(false)).await;
}

/// Answers like our server, and keeps what it gets.
fn server(asks: bool) -> (String, Receiver<(String, String)>) {
    use std::io::{BufRead, BufReader, Read, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (got, requests) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let line = line.trim().to_lowercase();
                if let Some(value) = line.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line.is_empty() {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let answer = format!("{{\"country\":null,\"asks\":{asks}}}");
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{answer}",
                answer.len()
            );
            let path = first.split(' ').nth(1).unwrap().to_owned();
            let _ = got.send((path, String::from_utf8(body).unwrap()));
        }
    });
    (address, requests)
}

/// Everything that is sent is in the list that people can read.
fn assert_listed(body: &str) {
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    let list = pocketop_telemetry::list();
    let ours = list
        .collected
        .iter()
        .filter(|one| one.from.contains(&"service".into()));
    let ours: Vec<_> = ours.flat_map(|one| &one.properties).collect();
    for name in body["events"][0]["properties"].as_object().unwrap().keys() {
        // The crash itself, which the list describes in words.
        let is_crash = name.starts_with("$exception") || name == "$debug_images";
        assert!(is_crash || ours.contains(&name), "{name}");
    }
}

#[tokio::test]
async fn nothing_is_sent_where_the_law_wants_a_question_first() {
    let fixture = fixture("asks");
    let (address, requests) = server(true);
    let telemetry = &fixture.agent.telemetry;
    assert_eq!(telemetry.state().asks, None);
    telemetry::step(&fixture.agent, &address).await;
    assert_eq!(
        requests.try_recv().unwrap(),
        ("/region".into(), String::new())
    );
    let state = telemetry.state();
    assert_eq!(
        (state.asks, state.usage, state.crashes),
        (Some(true), false, false)
    );
    telemetry::step(&fixture.agent, &address).await;
    assert!(requests.try_recv().is_err());

    // A no is final: not even the country is asked for.
    let set = |usage, crashes| Request::SetTelemetry {
        usage: Some(usage),
        crashes: Some(crashes),
    };
    assert_eq!(
        ask(&fixture.agent, &LOCAL, set(false, false)).await,
        Reply::Done
    );
    telemetry.crashed(&Default::default());
    telemetry::step(&fixture.agent, &address).await;
    assert!(requests.try_recv().is_err());

    // And a yes only counts for what it is about.
    assert_eq!(
        ask(&fixture.agent, &LOCAL, set(false, true)).await,
        Reply::Done
    );
    telemetry.crashed(&Default::default());
    telemetry::step(&fixture.agent, &address).await;
    let (path, body) = requests.try_recv().unwrap();
    assert!(path == "/service" && body.contains("$exception") && !body.contains("service day"));
    assert_listed(&body);
    telemetry::step(&fixture.agent, &address).await;
    assert!(requests.try_recv().is_err(), "it was sent once");
}

#[tokio::test]
async fn elsewhere_it_is_on_but_waits_so_that_it_can_be_turned_off() {
    let fixture = fixture("tells");
    let (address, requests) = server(false);
    let agent = &fixture.agent;
    let wait = telemetry::step(agent, &address).await;
    assert_eq!(requests.try_recv().unwrap().0, "/region");
    assert!(requests.try_recv().is_err(), "nothing in the first hour");
    assert!(wait > Duration::from_secs(3500), "{wait:?}");
    let state = agent.telemetry.state();
    assert!(state.usage && state.crashes && !state.chosen);

    // Whoever agrees does not have to wait.
    agent
        .telemetry
        .count_used(&["page history".into(), "page secret".into()]);
    agent.telemetry.set(Some(true), Some(true)).unwrap();
    telemetry::step(agent, &address).await;
    let (path, body) = requests.try_recv().unwrap();
    assert_eq!(path, "/service");
    assert!(body.contains(r#""interface":{"page history":1}"#), "{body}");
    telemetry::step(agent, &address).await;
    assert!(requests.try_recv().is_err(), "once a day");

    assert_listed(&body);
}

#[test]
fn only_a_killed_service_is_reported() {
    let directory = fixture("telemetry-ends").directory.clone();
    private_directory(&directory).unwrap();
    let open = |since| Telemetry::open(&directory, &Config::default(), false, "test", since);
    open(Since::Unknown).set(None, Some(true)).unwrap();
    for (since, expected) in [
        (Since::Unknown, false),
        (Since::Stopped, false),
        (Since::ShutDown, false),
        (Since::Restarted, false),
        (Since::Down, false),
        (Since::Killed, true),
    ] {
        open(since);
        let saved = fs::read_to_string(directory.join("telemetry.json")).unwrap();
        assert_eq!(saved.contains("ServiceKilled"), expected, "{since:?}");
    }
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn a_phone_can_always_turn_it_off_but_never_against_the_config_file() {
    let directory = fixture("telemetry-file").directory.clone();
    private_directory(&directory).unwrap();
    let config = Config::parse("[telemetry]\nusage = false").unwrap();
    let telemetry = Telemetry::open(&directory, &config, false, "test", Since::Unknown);
    assert!(
        telemetry
            .set(Some(true), None)
            .unwrap_err()
            .contains("telemetry.usage")
    );
    telemetry.set(None, Some(true)).unwrap();
    let state = telemetry.state();
    assert!(!state.usage && state.crashes && state.chosen);
    assert_eq!(state.in_file, ["usage"]);

    // What was decided is still there after a restart, and lost with a damaged file it is a no.
    drop(telemetry);
    let telemetry = Telemetry::open(
        &directory,
        &Config::default(),
        false,
        "test",
        Since::Unknown,
    );
    assert!(telemetry.state().crashes && !telemetry.state().usage);
    fs::write(directory.join("telemetry.json"), "{").unwrap();
    let telemetry = Telemetry::open(
        &directory,
        &Config::default(),
        false,
        "test",
        Since::Unknown,
    );
    let state = telemetry.state();
    assert!(state.chosen && !state.crashes && !state.usage);

    // The mistake can be in the line that forbids it. What was decided comes back without it.
    telemetry.set(Some(true), Some(true)).unwrap();
    telemetry.set_config(&Config::default(), true);
    let state = telemetry.state();
    assert!(!state.crashes && !state.usage);
    assert_eq!(state.in_file, ["usage", "crashes"]);
    telemetry.set_config(&Config::default(), false);
    assert!(telemetry.state().usage);

    // Whoever turns it off has to know that it will not last. It is off all the same.
    let missing = directory.join("missing");
    let telemetry = Telemetry::open(&missing, &Config::default(), false, "test", Since::Unknown);
    let problem = telemetry.set(Some(false), Some(false)).unwrap_err();
    assert!(
        problem.contains("a restart of the agent can undo that"),
        "{problem}"
    );
    assert!(!telemetry.state().usage);
    let _ = fs::remove_dir_all(&directory);
}
