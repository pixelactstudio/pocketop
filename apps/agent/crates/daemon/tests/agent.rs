//! The whole agent, with real readings and a real client.

use std::time::Duration;
use std::{env, fs};

use pocketop_core::protocol::{
    Message, ReceiverSettings, Reply, Request, RuleSettings, RuleSource, Status,
};
use pocketop_core::{EventKind, HistoryQuery, Metric, Needs, Severity, Snapshot, TimeRange};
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
        let watch = Request::Watch {
            needs,
            services: Vec::new(),
        };
        assert_eq!(client.call(watch).await.unwrap(), Reply::Done);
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

        // Only the largest programs, without the list of all processes.
        let needs = Needs {
            cpu: true,
            busiest: true,
            ..Needs::default()
        };
        let watch = Request::Watch {
            needs,
            services: Vec::new(),
        };
        assert_eq!(client.call(watch).await.unwrap(), Reply::Done);
        let busiest = loop {
            if let Message::Update { update } = client.next().await.unwrap()
                && let Some(busiest) = update.busiest
            {
                assert_eq!(update.processes, None);
                break busiest;
            }
        };
        assert!(busiest.processes as usize >= busiest.programs.len());
        assert!((1..=24).contains(&busiest.programs.len()));
        let stop = Request::Watch {
            needs: Needs::default(),
            services: Vec::new(),
        };
        assert_eq!(client.call(stop).await.unwrap(), Reply::Done);

        // What is recorded can be seen by everyone here, but not changed.
        let Reply::Recording(recording) = client.call(Request::Recording).await.unwrap() else {
            panic!("no recording");
        };
        assert_eq!(
            recording.in_file,
            ["traffic", "everySystem", "everyProcesses"]
        );
        assert_eq!(recording.values.keep_raw, "2d");

        // A rule that somebody makes fires without a restart.
        let receiver = Request::SetReceiver {
            name: "hook".into(),
            replace: false,
            receiver: ReceiverSettings::Webhook {
                // Nobody listens there.
                url: "http://127.0.0.1:9/".into(),
                body: None,
            },
        };
        assert_eq!(client.call(receiver).await.unwrap(), Reply::Done);
        let mut rule = always();
        rule.when = "cpu.usd > 1".into();
        let mistake = Request::SetRule { before: None, rule };
        let Reply::Failed(why) = client.call(mistake).await.unwrap() else {
            panic!("this is no condition");
        };
        assert!(why.starts_with("unknown `cpu.usd`"), "{why}");
        let rule = Request::SetRule {
            before: None,
            rule: always(),
        };
        assert_eq!(client.call(rule).await.unwrap(), Reply::Done);
        while !fires(client).await {
            sleep(Duration::from_millis(200)).await;
        }

        // A mistake in the file is a problem, but changes nothing. A good file is used.
        assert_eq!(file_problem(client).await, None);
        fs::write(&config, format!("{FAST}[remote]\nport = \"hunter2")).unwrap();
        while file_problem(client).await.is_none() {
            sleep(Duration::from_millis(200)).await;
        }
        let problem = file_problem(client).await.unwrap();
        assert!(!problem.contains("hunter2"), "{problem}");
        assert!(points(client).await >= 2);
        fs::write(&config, format!("{FAST}[history]\nenabled = false")).unwrap();
        while file_problem(client).await.is_some() {
            sleep(Duration::from_millis(200)).await;
        }
        let events = Request::Events {
            range: ALL,
            kinds: Vec::new(),
            limit: 10,
        };
        // The problem of the file is cleared just before the history closes.
        let why = loop {
            match client.call(events.clone()).await.unwrap() {
                Reply::Failed(why) => break why,
                _ => sleep(Duration::from_millis(200)).await,
            }
        };
        assert!(why.contains("turned off"), "{why}");
        assert!(fires(client).await, "another file does not touch it");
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

        let Reply::AlertRules(rules) = client.call(Request::AlertRules).await.unwrap() else {
            panic!("no rules");
        };
        let mut rules = rules.iter();
        let rule = rules.find(|rule| rule.settings == always()).unwrap();
        assert_eq!((rule.source, rule.on), (RuleSource::Own, true));
        assert_eq!(rule.goes_to, ["hook"]);
        let events = Request::Events {
            range: ALL,
            kinds: vec![EventKind::Action],
            limit: 10,
        };
        let Reply::Events(events) = client.call(events).await.unwrap() else {
            panic!("no events");
        };
        assert_eq!(events.len(), 2, "without the mistake: {events:?}");
        let last = &events[0].message;
        assert!(
            last.contains("asked to set the alert rule always"),
            "{last}"
        );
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

fn always() -> RuleSettings {
    RuleSettings {
        name: "always".into(),
        when: "memory.used_percent > 0".into(),
        severity: Severity::Info,
        lasting: None,
        cooldown: None,
        except: Vec::new(),
        notify: None,
        message: None,
    }
}

async fn fires(client: &mut Client) -> bool {
    match client.call(Request::Alerts).await.unwrap() {
        Reply::Alerts(alerts) => alerts.iter().any(|alert| alert.rule == "always"),
        other => panic!("{other:?}"),
    }
}

/// Without those of the receiver, which does not work.
async fn file_problem(client: &mut Client) -> Option<String> {
    let problems = status(client).await.problems;
    let mut problems = problems.into_iter();
    problems.find(|problem| problem.contains("config file"))
}

async fn status(client: &mut Client) -> Status {
    match client.call(Request::Status).await.unwrap() {
        Reply::Status(status) => *status,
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
