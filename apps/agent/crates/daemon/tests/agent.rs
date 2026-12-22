//! The whole agent, with real readings and a real client.

use std::time::Duration;
use std::{env, fs};

use pocketop_core::protocol::{Message, Reply, Request, Status};
use pocketop_core::{EventKind, HistoryQuery, Metric, Needs, Snapshot, TimeRange};
use pocketop_ipc::Client;
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

/// Long, because test machines can be slow.
const PATIENCE: Duration = Duration::from_secs(60);

const FAST: &str = "[sampling]\nsystem = \"1s\"\nprocesses = \"1s\"\nlive = \"250ms\"\n\
                    [collectors]\ntraffic = false\n";

/// One test, because the paths are in the environment of the process.
#[test]
fn records_serves_and_continues_after_a_restart() {
    let directory = env::temp_dir().join(format!("pocketop-agent-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let config = directory.join("config.toml");
    fs::write(&config, FAST).unwrap();
    let socket = if cfg!(windows) {
        format!(r"\\.\pipe\pocketop-agent-{}", std::process::id()).into()
    } else {
        directory.join("agent.sock")
    };
    // SAFETY: there are no other threads yet.
    unsafe {
        env::set_var("POCKETOP_CONFIG", &config);
        env::set_var("POCKETOP_STATE", directory.join("state"));
        env::set_var("POCKETOP_SOCKET", socket);
    }

    with_agent(async |client| {
        let recorded = async {
            while points(client).await < 2 {
                sleep(Duration::from_millis(200)).await;
            }
        };
        recorded.await;

        // Live readings on top of the recording.
        let needs = Needs {
            cpu: true,
            processes: true,
            ..Needs::default()
        };
        let mut screen = Snapshot::default();
        assert_eq!(
            client.call(Request::Watch { needs }).await.unwrap(),
            Reply::Done
        );
        for _ in 0..3 {
            if let Message::Update { update } = client.next().await.unwrap() {
                update.apply(&mut screen);
            }
        }
        let own = |snapshot: &Snapshot| {
            let mut pids = snapshot.processes.iter().map(|process| process.pid);
            pids.any(|pid| pid == std::process::id())
        };
        assert!(screen.cpu.is_some() && own(&screen));
        assert!(screen.memory.is_none(), "nobody asked for it");

        // A mistake in the file is a problem, but changes nothing. A good file is used.
        assert_eq!(status(client).await.problems, [""; 0]);
        fs::write(&config, format!("{FAST}[remote]\nport = \"hunter2")).unwrap();
        while status(client).await.problems.is_empty() {
            sleep(Duration::from_millis(200)).await;
        }
        let problems = status(client).await.problems;
        assert!(problems[0].contains("config file"), "{problems:?}");
        assert!(!problems[0].contains("hunter2"), "{problems:?}");
        assert!(points(client).await >= 2);
        fs::write(&config, format!("{FAST}[history]\nenabled = false")).unwrap();
        while !status(client).await.problems.is_empty() {
            sleep(Duration::from_millis(200)).await;
        }
        let events = Request::Events {
            range: ALL,
            kinds: Vec::new(),
            limit: 10,
        };
        let Reply::Failed(why) = client.call(events).await.unwrap() else {
            panic!("the history is off");
        };
        assert!(why.contains("turned off"), "{why}");
        fs::write(&config, FAST).unwrap();
    });

    // Everything from before is there, although the agent ran for less than a minute.
    with_agent(async |client| {
        assert!(points(client).await >= 2);
        let events = Request::Events {
            range: ALL,
            kinds: vec![EventKind::Agent],
            limit: 10,
        };
        let Reply::Events(events) = client.call(events).await.unwrap() else {
            panic!("no events");
        };
        let started = events
            .iter()
            .filter(|event| event.message.contains("started"));
        assert_eq!(started.count(), 2, "{events:?}");
    });
    let _ = fs::remove_dir_all(&directory);
}

const ALL: TimeRange = TimeRange {
    from: 0,
    to: i64::MAX,
};

fn with_agent(test: impl AsyncFnOnce(&mut Client)) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (stop, stopped) = oneshot::channel::<()>();
        let agent = tokio::spawn(pocketop_daemon::run(async {
            let _ = stopped.await;
        }));
        let test = async {
            let mut client = loop {
                match Client::connect().await {
                    Ok(client) => break client,
                    Err(_) => sleep(Duration::from_millis(50)).await,
                }
            };
            test(&mut client).await;
        };
        timeout(PATIENCE, test).await.expect("it takes too long");
        stop.send(()).unwrap();
        agent.await.unwrap().unwrap();
    });
}

async fn status(client: &mut Client) -> Status {
    match client.call(Request::Status).await.unwrap() {
        Reply::Status(status) => status,
        other => panic!("{other:?}"),
    }
}

/// Recorded values of the CPU usage.
async fn points(client: &mut Client) -> usize {
    let now = pocketop_core::now();
    let query = HistoryQuery {
        // Short, so that neighbors do not become one point.
        range: TimeRange {
            from: now - 300_000,
            to: now,
        },
        points: 2_000,
        metrics: vec![Metric::CpuUsed],
    };
    match client.call(Request::History { query }).await.unwrap() {
        Reply::History(series) => series.iter().map(|series| series.points.len()).sum(),
        other => panic!("{other:?}"),
    }
}
