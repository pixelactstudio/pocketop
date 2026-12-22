//! Clients against an agent without a collecting thread.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use pocketop_core::protocol::{Access, Call, Message, Permissions, Reply, Request, Update};
use pocketop_core::{
    Event, EventKind, GroupBy, HistoryQuery, Memory, Metric, Needs, Process, Snapshot, TimeRange,
};
use pocketop_ipc::Session;

use super::*;
use crate::collecting::Live;

struct Fixture {
    agent: Arc<Agent>,
    live: watch::Sender<Option<Live>>,
    commands: Receiver<Command>,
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
    let agent = Agent {
        history: History::start(directory.join("history.db"), &config, 0, problems.clone()),
        notifier: Arc::new(Notifier::start(&config, "test", &directory)),
        problems,
        own: Arc::new(Mutex::new(Own::new())),
        live: live_updates,
        alerts: watch::channel(Vec::new()).1,
        rules: watch::channel(Vec::new()).1,
        watched: Watched::new(commands),
        remote: Mutex::default(),
        visitors: Mutex::default(),
        denied: Mutex::default(),
        host_name: "test".into(),
        system: "test".into(),
        started: 1,
    };
    Fixture {
        agent: Arc::new(agent),
        live,
        commands: inbox,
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
    match agent.answer(&Access::Local { admin: false }, request).await {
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
    assert_eq!(agent.answer(&viewer, restart).await, Reply::Denied);
    assert_eq!(agent.answer(&viewer, Request::Devices).await, Reply::Denied);
    assert_eq!(
        agent
            .answer(&Access::Local { admin: false }, kill.clone())
            .await,
        Reply::Denied
    );

    let events = actions(agent).await;
    let messages: Vec<_> = events.iter().map(|event| &*event.message).collect();
    assert!(messages.contains(&"Pixel asked to restart nginx[2J, which is not permitted"));
    assert!(messages.contains(&"Pixel asked to list the devices, which is not permitted"));
    assert!(
        messages
            .iter()
            .any(|text| text.starts_with("A local program asked to end"))
    );

    for _ in 0..100 {
        assert_eq!(agent.answer(&viewer, kill.clone()).await, Reply::Denied);
    }
    assert!(actions(agent).await.len() < 10, "it can fill the history");
}

#[tokio::test]
async fn a_device_that_is_not_paired_any_more_gets_nothing() {
    let fixture = fixture("revoked");
    let everything = Permissions {
        kill: true,
        services: true,
    };
    let mut client = Client::connect(&fixture, device(everything));
    let request = Request::Status;
    client.calls.send(Call { id: 1, request }).await.unwrap();
    assert_eq!(client.messages.recv().await, None);
}

#[tokio::test]
async fn screens_get_everything_once_and_then_only_changes() {
    let fixture = fixture("live");
    let mut client = Client::connect(&fixture, Access::Local { admin: false });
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
        fixture.live.send_replace(Some(Live {
            needs,
            snapshot: Arc::new(snapshot),
        }));
    };
    let wanted = || match fixture.commands.try_recv() {
        Ok(Command::Watch(needs)) => Some(needs),
        _ => None,
    };

    let watch = |needs| Request::Watch { needs };
    assert_eq!(client.call(watch(memory)).await, Reply::Done);
    publish(memory, 1, &[]);
    let first = client.update().await;
    assert_eq!(first.memory.unwrap().used, 1);
    assert_eq!(wanted(), Some(memory));

    // A second client with a bigger screen. The first one gets nothing of it.
    let mut other = Client::connect(&fixture, Access::Local { admin: false });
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
async fn a_slow_client_gets_fewer_updates_and_misses_nothing() {
    let fixture = fixture("slow");
    let mut client = Client::connect(&fixture, Access::Local { admin: false });
    let needs = Needs {
        processes: true,
        ..Needs::default()
    };
    assert_eq!(client.call(Request::Watch { needs }).await, Reply::Done);
    for pid in 0..100 {
        let snapshot = Snapshot {
            time: pid.into(),
            processes: vec![Process {
                pid,
                ..Process::default()
            }],
            ..Snapshot::default()
        };
        fixture.live.send_replace(Some(Live {
            needs,
            snapshot: Arc::new(snapshot),
        }));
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
        agent.answer(&Access::Local { admin: false }, time).await;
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
            ] {
                let reply = agent.answer(&Access::Local { admin: false }, request).await;
                let failed = matches!(reply, Reply::Failed(_));
                assert_eq!(failed, from >= to, "{range:?}: {reply:?}");
            }
        }
    }
    let Reply::Status(status) = agent
        .answer(&Access::Local { admin: false }, Request::Status)
        .await
    else {
        panic!("no status");
    };
    assert!(status.memory > 0 && status.database_bytes > 0);
    let pairing = Request::Pair {
        route: None,
        permissions: Permissions::default(),
    };
    let Reply::Failed(why) = agent.answer(&Access::Local { admin: false }, pairing).await else {
        panic!("remote access is off");
    };
    assert!(why.contains("enabled = true"));
}
