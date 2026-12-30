use pocketop_core::{Container, Metric, Process, Reading, Service, ServiceState};

use super::*;
use crate::{Containers, Edits};

const SECOND: i64 = 1000;
const HOUR: i64 = 60 * MINUTE;
/// Midnight.
const START: i64 = 20_000 * 24 * HOUR;

/// Two receivers, no presets.
const BASE: &str = r#"
    [alerting]
    presets = false
    [receivers.phone]
    type = "ntfy"
    url = "https://ntfy.sh/a"
    [receivers.team]
    type = "slack"
    url = "https://example.com/b"
"#;

fn config(text: &str) -> Config {
    let config = Config::parse(text).unwrap();
    assert_eq!(crate::check(&config), Vec::<String>::new());
    config
}

fn rule(text: &str) -> Config {
    config(&format!("{BASE}\n[[alerts]]\nname = \"rule\"\n{text}"))
}

/// An engine with its own clock.
struct Simulation {
    engine: Engine,
    now: i64,
    /// Everything that was sent: when, what, and whether it was over.
    sent: Vec<(i64, String, bool)>,
    events: Vec<Event>,
}

impl Simulation {
    fn new(config: &Config) -> Self {
        Self::with(Engine::new(config), START + 12 * HOUR)
    }

    fn with(mut engine: Engine, now: i64) -> Self {
        // The time zone of the machine must not matter.
        engine.minute = |time| (time / MINUTE).rem_euclid(24 * 60) as u16;
        Self {
            engine,
            now,
            sent: Vec::new(),
            events: Vec::new(),
        }
    }

    fn observe(&mut self, observation: Observation) {
        let changes = self.engine.evaluate(self.now, observation);
        for sent in changes.notifications {
            assert!(!sent.to.is_empty());
            self.sent
                .push((self.now, sent.alert.message, sent.resolved));
        }
        self.events.extend(changes.events);
    }

    /// Looks every ten seconds for as long as given.
    fn run(&mut self, time: i64, observation: Observation) {
        for _ in 0..time / (10 * SECOND) {
            self.now += 10 * SECOND;
            self.observe(observation);
        }
    }

    fn disks(&mut self, time: i64, disks: &[(&str, f64)]) {
        let readings: Vec<_> = disks
            .iter()
            .map(|(label, value)| reading(Metric::DiskUsed, label, *value))
            .collect();
        self.run(
            time,
            Observation {
                readings: Some(&readings),
                ..Observation::default()
            },
        );
    }

    fn processes(&mut self, time: i64, names: &[&str]) {
        let processes: Vec<_> = names
            .iter()
            .map(|name| Process {
                name: (*name).into(),
                ..Process::default()
            })
            .collect();
        self.run(
            time,
            Observation {
                processes: Some(&processes),
                ..Observation::default()
            },
        );
    }

    fn services(&mut self, time: i64, services: &[(&str, ServiceState)]) {
        let services: Vec<_> = services
            .iter()
            .map(|(name, state)| Service {
                name: (*name).into(),
                state: *state,
                ..Service::default()
            })
            .collect();
        self.run(
            time,
            Observation {
                services: Some(&services),
                ..Observation::default()
            },
        );
    }

    fn containers(&mut self, time: i64, containers: &[(&str, bool)], are_all: bool) {
        let containers: Vec<_> = containers
            .iter()
            .map(|(name, running)| Container {
                name: (*name).into(),
                running: *running,
                ..Container::default()
            })
            .collect();
        let found = &containers[..];
        self.run(
            time,
            Observation {
                containers: Some(Containers { found, are_all }),
                ..Observation::default()
            },
        );
    }

    /// What was sent since the last call.
    fn sent(&mut self) -> Vec<(String, bool)> {
        let sent = mem::take(&mut self.sent);
        sent.into_iter()
            .map(|(_, text, over)| (text, over))
            .collect()
    }

    fn firing(&self) -> Vec<String> {
        self.engine
            .firing()
            .into_iter()
            .map(|alert| alert.subject)
            .collect()
    }
}

fn reading(metric: Metric, label: &str, value: f64) -> Reading {
    Reading {
        metric,
        label: label.into(),
        value,
    }
}

fn fired(text: &str) -> (String, bool) {
    (text.into(), false)
}

fn over(text: &str) -> (String, bool) {
    (text.into(), true)
}

#[test]
fn fires_after_the_duration_and_says_when_it_is_over() {
    let mut run = Simulation::new(&rule("when = 'disk.used_percent > 90'\nfor = '5m'"));
    let start = run.now + 10 * SECOND;
    run.disks(5 * MINUTE, &[("/", 95.0)]);
    assert!(run.sent().is_empty() && run.firing().is_empty());
    run.disks(10 * SECOND, &[("/", 95.0)]);
    assert_eq!(run.sent(), [fired("Disk /: 95% used")]);
    let alerts = run.engine.firing();
    assert_eq!(
        (alerts[0].since, alerts[0].severity),
        (start, Severity::Warning)
    );

    run.disks(3 * HOUR, &[("/", 99.0)]);
    assert!(
        run.sent().is_empty(),
        "an alert that goes on is not repeated"
    );
    run.disks(4 * MINUTE, &[("/", 50.0)]);
    assert!(run.sent().is_empty());
    run.disks(2 * MINUTE, &[("/", 50.0)]);
    assert_eq!(run.sent(), [over("Disk /: 50% used")]);
    assert!(run.firing().is_empty());
    let kinds: Vec<_> = run.events.iter().map(|event| event.kind).collect();
    assert_eq!(kinds, [EventKind::AlertFiring, EventKind::AlertResolved]);
    assert!(
        run.events
            .iter()
            .all(|event| event.subject == "rule" && event.time > START)
    );
    let about = run.events.iter().map(|event| event.about.as_deref());
    assert!(about.eq([Some("/"); 2]));
}

#[test]
fn a_short_dip_does_not_start_the_wait_over_but_a_long_one_does() {
    let mut run = Simulation::new(&rule("when = 'disk.used_percent > 90'\nfor = '10m'"));
    run.disks(9 * MINUTE, &[("/", 95.0)]);
    run.disks(30 * SECOND, &[("/", 85.0)]);
    run.disks(2 * MINUTE, &[("/", 95.0)]);
    assert_eq!(run.sent().len(), 1);

    let mut run = Simulation::new(&rule("when = 'disk.used_percent > 90'\nfor = '10m'"));
    run.disks(9 * MINUTE, &[("/", 95.0)]);
    run.disks(2 * MINUTE, &[("/", 85.0)]);
    run.disks(9 * MINUTE, &[("/", 95.0)]);
    assert!(run.sent().is_empty());
}

#[test]
fn every_label_is_an_alert_of_its_own() {
    let mut run = Simulation::new(&rule(
        "when = 'disk.used_percent > 90'\nexcept = ['/boot/']",
    ));
    run.disks(
        MINUTE,
        &[("/", 95.0), ("/home", 91.0), ("/srv", 5.0), ("/boot", 99.0)],
    );
    assert_eq!(
        run.sent(),
        [fired("Disk /: 95% used"), fired("Disk /home: 91% used")]
    );
    run.disks(5 * MINUTE, &[("/", 95.0), ("/home", 10.0)]);
    assert_eq!(run.sent(), [over("Disk /home: 10% used")]);
    assert_eq!(run.firing(), ["/"]);

    let mut run = Simulation::new(&rule("when = 'disk.used_percent[\"/home\"] > 90'"));
    run.disks(MINUTE, &[("/", 95.0), ("/home", 91.0)]);
    assert_eq!(run.sent(), [fired("Disk /home: 91% used")]);
}

#[test]
fn hovering_around_the_limit_is_one_message() {
    for cooldown in ["", "cooldown = '1h'"] {
        let text = format!("when = 'disk.used_percent > 90'\n{cooldown}");
        let mut run = Simulation::new(&rule(&text));
        for _ in 0..200 {
            run.disks(20 * SECOND, &[("/", 90.1)]);
            run.disks(20 * SECOND, &[("/", 89.9)]);
        }
        assert_eq!(run.sent().len(), 1);
        // Slower than the wait for the recovery: the cooldown limits that to one pair an hour.
        for _ in 0..30 {
            run.disks(4 * MINUTE, &[("/", 90.1)]);
            run.disks(4 * MINUTE, &[("/", 89.9)]);
        }
        assert!(run.sent().len() <= 9);
    }
}

#[test]
fn the_cooldown_delays_a_message_but_does_not_lose_it() {
    let mut run = Simulation::new(&rule("when = 'disk.used_percent > 90'\ncooldown = '1h'"));
    run.disks(MINUTE, &[("/", 95.0)]);
    run.disks(5 * MINUTE, &[("/", 10.0)]);
    assert_eq!(run.sent().len(), 2);
    run.disks(50 * MINUTE, &[("/", 96.0)]);
    assert_eq!(run.sent().len(), 0);
    assert_eq!(run.firing(), ["/"], "shown, but not sent");
    run.disks(10 * MINUTE, &[("/", 97.0)]);
    assert_eq!(run.sent(), [fired("Disk /: 97% used")]);
}

#[test]
fn texts_can_be_replaced_and_the_recovery_left_out() {
    let mut run = Simulation::new(&rule(
        "when = 'disk.used_percent > 90'\nmessage = 'Clean up {subject}! {value} {x'\n\
         recovery = '{subject} is fine: {value}'",
    ));
    run.disks(MINUTE, &[("/{value}", 95.0)]);
    run.disks(MINUTE, &[("/{value}", 5.0)]);
    let expected = [
        fired("Clean up /{value}! 95% used {x"),
        over("/{value} is fine: 5% used"),
    ];
    assert_eq!(run.sent(), expected);

    let mut run = Simulation::new(&rule("when = 'disk.used_percent > 90'\nrecovery = false"));
    run.disks(MINUTE, &[("/", 95.0)]);
    run.disks(HOUR, &[("/", 5.0)]);
    assert_eq!(run.sent().len(), 1);
    assert_eq!(run.events.len(), 2, "still in the history");
}

#[test]
fn quiet_hours_hold_back_and_send_what_is_left_at_the_end() {
    let quiet = |severity: &str| {
        config(&format!(
            "{}\n[[alerts]]\nname = 'rule'\nwhen = 'disk.used_percent > 90'\nseverity = '{severity}'",
            BASE.replace(
                "presets = false",
                "presets = false\nquiet_hours = '22:00-07:00'"
            )
        ))
    };
    let mut run = Simulation::with(Engine::new(&quiet("warning")), START + 23 * HOUR);
    run.disks(HOUR, &[("/", 95.0), ("/home", 95.0)]);
    run.disks(7 * HOUR - MINUTE, &[("/", 96.0), ("/home", 5.0)]);
    assert!(run.sent().is_empty());
    assert_eq!(
        (run.firing().len(), run.events.len()),
        (1, 3),
        "in the history at once"
    );
    run.disks(2 * MINUTE, &[("/", 97.0), ("/home", 5.0)]);
    assert_eq!(
        run.sent(),
        [fired("Disk /: 97% used")],
        "with the value of now"
    );

    // The recovery of something that was announced waits too, unless it comes back.
    run.disks(15 * HOUR, &[("/", 97.0)]);
    run.disks(HOUR, &[("/", 5.0)]);
    run.disks(HOUR, &[("/", 95.0)]);
    run.disks(9 * HOUR, &[("/", 95.0)]);
    assert!(
        run.sent().is_empty(),
        "the receivers are right to think it is still firing"
    );
    run.now = START + 5 * 24 * HOUR + 23 * HOUR;
    run.disks(HOUR, &[("/", 5.0)]);
    assert!(run.sent().is_empty());
    run.disks(8 * HOUR, &[("/", 6.0)]);
    assert_eq!(run.sent(), [over("Disk /: 5% used")]);

    let mut run = Simulation::with(Engine::new(&quiet("critical")), START + 23 * HOUR);
    run.disks(MINUTE, &[("/", 95.0)]);
    assert_eq!(run.sent().len(), 1, "critical alerts go out at any time");

    let own = rule("when = 'disk.used_percent > 90'\nquiet_hours = '11:00-13:00'");
    let mut run = Simulation::new(&own);
    run.disks(MINUTE, &[("/", 95.0)]);
    assert!(run.sent().is_empty());
}

#[test]
fn routes_and_notify_decide_who_is_told() {
    let to = |routes: &str, rule: &str| {
        let text =
            format!("{BASE}\n{routes}\n[[alerts]]\nname = 'rule'\nwhen = 'cpu.load > 1'\n{rule}");
        Edits::default().rules(&config(&text)).remove(0).goes_to
    };
    let routes = "[alerting.routes]\nwarning = ['team', 'team']\ninfo = []";
    assert_eq!(to("", ""), ["phone", "team"]);
    assert_eq!(to(routes, ""), ["team"]);
    assert_eq!(
        to(routes, "severity = 'critical'"),
        ["phone", "team"],
        "no route, so to all"
    );
    assert!(to(routes, "severity = 'info'").is_empty(), "on purpose");
    assert_eq!(
        to(routes, "severity = 'info'\nnotify = ['phone']"),
        ["phone"]
    );
}

#[test]
fn a_missing_reading_does_not_end_an_alert_but_a_disk_that_is_gone_does() {
    let mut run = Simulation::new(&rule("when = 'disk.used_percent > 90'"));
    run.disks(MINUTE, &[("/", 5.0), ("/usb", 95.0)]);
    run.sent();
    run.disks(9 * MINUTE, &[("/", 5.0)]);
    run.run(HOUR, Observation::default());
    run.disks(MINUTE, &[("/", 5.0), ("/usb", 95.0)]);
    run.disks(9 * MINUTE, &[("/", 5.0)]);
    assert!(run.sent().is_empty());
    assert_eq!(run.firing(), ["/usb"]);
    run.disks(2 * MINUTE, &[("/", 5.0)]);
    assert_eq!(run.sent(), [over("Disk /usb: gone")]);
    assert!(run.firing().is_empty());
}

#[test]
fn stopped_needs_to_have_run_or_to_be_missing_for_long() {
    let postgres = rule("when = 'process[\"postgres\"] stopped'");
    let mut run = Simulation::new(&postgres);
    run.processes(MINUTE, &["init", "postgres"]);
    run.processes(MINUTE, &["init"]);
    assert!(run.sent().is_empty(), "a restart takes a moment");
    run.processes(10 * SECOND, &["init"]);
    assert_eq!(run.sent(), [fired("Process postgres: not running")]);
    run.processes(2 * MINUTE, &["init", "postgres"]);
    assert_eq!(run.sent(), [over("Process postgres: running")]);

    let mut run = Simulation::new(&postgres);
    run.processes(5 * MINUTE, &["init"]);
    assert!(run.sent().is_empty(), "it may still be starting");
    run.processes(MINUTE, &["init"]);
    assert_eq!(run.sent().len(), 1);

    let mut run = Simulation::new(&postgres);
    run.processes(MINUTE, &["init", "postgres"]);
    run.processes(HOUR, &[]);
    assert!(
        run.sent().is_empty(),
        "no processes at all means they could not be read"
    );
}

#[test]
fn a_container_that_stopped_or_is_gone_is_an_alert_but_one_that_cannot_be_read_is_not() {
    let shop = rule("when = 'container[\"shop\"] stopped'");
    let mut run = Simulation::new(&shop);
    run.containers(MINUTE, &[("shop", true), ("shop-db", false)], true);
    run.containers(MINUTE, &[("shop", false)], true);
    assert!(run.sent().is_empty(), "a restart takes a moment");
    run.containers(10 * SECOND, &[("shop", false)], true);
    assert_eq!(run.sent(), [fired("Container shop: stopped")]);
    assert_eq!(run.events[0].about.as_deref(), Some("shop"));
    run.containers(2 * MINUTE, &[("shop", true)], true);
    assert_eq!(run.sent(), [over("Container shop: running")]);

    // It never existed, or was removed.
    let mut run = Simulation::new(&shop);
    run.containers(5 * MINUTE, &[], true);
    assert!(run.sent().is_empty(), "it may still be starting");
    run.containers(MINUTE, &[], true);
    assert_eq!(run.sent(), [fired("Container shop: not found")]);

    // One of two engines does not answer. What the other one says still counts.
    let mut run = Simulation::new(&shop);
    run.containers(MINUTE, &[("shop", true)], false);
    run.containers(HOUR, &[("other", true)], false);
    run.run(HOUR, Observation::default());
    assert!(run.sent().is_empty());
    run.containers(2 * MINUTE, &[("shop", false)], false);
    assert_eq!(run.sent().len(), 1);
}

#[test]
fn services_match_with_and_without_their_ending() {
    use ServiceState::*;
    for (name, unit) in [
        ("nginx", "nginx.service"),
        ("nginx.service", "nginx"),
        ("a", "a"),
    ] {
        let mut run = Simulation::new(&rule(&format!("when = 'service[\"{name}\"] stopped'")));
        run.services(MINUTE, &[(unit, Running), ("nginx-other.service", Stopped)]);
        run.services(2 * MINUTE, &[(unit, Failed)]);
        let shown = name.trim_end_matches(".service");
        assert_eq!(run.sent(), [fired(&format!("Service {shown}: failed"))]);
    }
    let mut run = Simulation::new(&rule("when = 'service failed'"));
    run.services(
        MINUTE,
        &[
            ("a.service", Failed),
            ("b.service", Stopped),
            ("c.service", Failed),
        ],
    );
    assert_eq!(
        run.sent(),
        [fired("Service a: failed"), fired("Service c: failed")]
    );
    // Trying to start is no recovery, running is.
    run.services(
        5 * MINUTE,
        &[("a.service", Changing), ("b.service", Stopped)],
    );
    assert_eq!(run.sent(), [over("Service c: not found")]);
    run.services(2 * MINUTE, &[("a.service", Running)]);
    assert_eq!(run.sent(), [over("Service a: running")]);
}

#[test]
fn what_passes_on_a_crash_fires_only_when_a_rule_names_it() {
    let crash = "systemd-coredump@7-24639-0.service";
    let mut run = Simulation::new(&rule("when = 'service failed'"));
    run.services(MINUTE, &[(crash, ServiceState::Failed)]);
    assert_eq!(run.sent(), []);
    let named = format!("when = 'service[\"{crash}\"] failed'");
    let mut run = Simulation::new(&rule(&named));
    run.services(MINUTE, &[(crash, ServiceState::Failed)]);
    assert_eq!(run.sent().len(), 1);
}

#[test]
fn processes_are_found_by_name_and_program_and_judged_one_by_one() {
    let process = |name: &str, command: &str, cpu, memory| Process {
        name: name.into(),
        command: command.into(),
        cpu,
        memory,
        ..Process::default()
    };
    let processes = [
        process("cc1plus", "cc1plus a.cc", 100.0, 1),
        process("cc1plus", "cc1plus b.cc", 100.0, 1),
        process("MainThread", "node server.js", 5.0, 3 << 30),
        process("node", "node other.js", 5.0, 1 << 30),
        process(
            "prometheus-node",
            "prometheus-node-exporter --web",
            350.0,
            5,
        ),
    ];
    let memory = [
        reading(Metric::MemoryBytes, "", 4.0 * 1024_f64.powi(3)),
        reading(Metric::MemoryUsed, "", 80.0),
    ];
    let sent = |when: &str| {
        let mut run = Simulation::new(&rule(&format!("when = '{when}'")));
        // Read at different times, as the agent does.
        run.run(
            MINUTE,
            Observation {
                readings: Some(&memory),
                ..Observation::default()
            },
        );
        run.run(
            MINUTE,
            Observation {
                processes: Some(&processes),
                ..Observation::default()
            },
        );
        run.sent()
    };
    assert_eq!(
        sent("process.cpu_percent > 150"),
        [fired("Process prometheus-node: 350% CPU")],
        "many small ones are not one big one"
    );
    assert_eq!(
        sent("process[\"node\"].memory_bytes > 2GB"),
        [fired("Process node: 3.0 GB of memory")]
    );
    assert_eq!(
        sent("process[\"prometheus-node-exporter\"].cpu_percent > 300").len(),
        1
    );
    // 4 GB are 80 percent, so there are 5 GB.
    assert_eq!(
        sent("process.memory_percent > 50 and memory.used_percent > 70"),
        [fired(
            "Process MainThread: 60% of the memory, memory 80% used"
        )]
    );
    assert!(sent("process.memory_percent > 50 and memory.used_percent > 90").is_empty());
}

#[test]
fn both_sides_of_and_are_about_the_same_disk() {
    let mut run = Simulation::new(&rule(
        "when = 'disk.used_percent > 90 and disk.free_bytes < 10GB'",
    ));
    let gigabytes = |count: f64| count * 1024_f64.powi(3);
    let readings = [
        reading(Metric::DiskUsed, "/huge", 95.0),
        reading(Metric::DiskFree, "/huge", gigabytes(100.0)),
        reading(Metric::DiskUsed, "/tiny", 20.0),
        reading(Metric::DiskFree, "/tiny", gigabytes(1.0)),
        reading(Metric::DiskUsed, "/", 95.0),
        reading(Metric::DiskFree, "/", gigabytes(4.2)),
    ];
    run.run(
        MINUTE,
        Observation {
            readings: Some(&readings),
            ..Observation::default()
        },
    );
    assert_eq!(run.sent(), [fired("Disk /: 95% used, 4.2 GB free")]);
}

#[test]
fn a_battery_that_is_being_charged_is_no_problem() {
    let mut run = Simulation::new(&rule(
        "when = 'battery.percent < 10 and battery.discharging > 0'",
    ));
    let charge = |run: &mut Simulation, percent, discharging| {
        let readings = [
            reading(Metric::BatteryCharge, "0", percent),
            reading(Metric::BatteryDischarging, "0", discharging),
        ];
        run.run(
            2 * MINUTE,
            Observation {
                readings: Some(&readings),
                ..Observation::default()
            },
        );
    };
    charge(&mut run, 5.0, 0.0);
    charge(&mut run, 50.0, 1.0);
    assert!(run.sent().is_empty());
    charge(&mut run, 9.0, 1.0);
    assert_eq!(run.sent(), [fired("Battery: 9% left, discharging")]);
    charge(&mut run, 9.0, 0.0);
    assert_eq!(run.sent(), [over("Battery: 9% left, not discharging")]);
}

#[test]
fn things_with_the_same_name_do_not_hide_or_mix_with_each_other() {
    let sent = |rule_text: &str, values: &[f64]| {
        let readings: Vec<_> = values
            .iter()
            .zip(["temp1", "temp1 #2"])
            .map(|(value, label)| reading(Metric::Temperature, label, *value))
            .collect();
        let mut run = Simulation::new(&rule(rule_text));
        run.run(
            MINUTE,
            Observation {
                readings: Some(&readings),
                ..Observation::default()
            },
        );
        run.sent()
    };
    let any = "when = 'temperature.celsius > 97 and temperature.celsius < 120'";
    assert_eq!(sent(any, &[50.0, 99.0]), [fired("Sensor temp1 #2: 99 °C")]);
    assert!(
        sent(any, &[127.0, 50.0]).is_empty(),
        "one is above and the other below, but neither is between"
    );
    let named = "when = 'temperature.celsius[\"temp1\"] > 97'";
    assert_eq!(sent(named, &[50.0, 99.0]), [fired("Sensor temp1: 99 °C")]);
    let except = "when = 'temperature.celsius > 97'\nexcept = ['temp1']";
    assert!(sent(except, &[99.0, 99.0]).is_empty());
    let second = "when = 'temperature.celsius[\"temp1 #2\"] > 97'";
    assert!(sent(second, &[99.0, 50.0]).is_empty());
    assert_eq!(
        sent(second, &[50.0, 99.0]),
        [fired("Sensor temp1 #2: 99 °C")]
    );

    let process = |cpu, memory| Process {
        name: "app".into(),
        cpu,
        memory,
        ..Process::default()
    };
    let when = "when = 'process[\"app\"].cpu_percent > 100 and process.memory_bytes > 1GB'";
    let sent = |processes: &[Process]| {
        let mut run = Simulation::new(&rule(when));
        run.run(
            MINUTE,
            Observation {
                processes: Some(processes),
                ..Observation::default()
            },
        );
        run.sent()
    };
    assert!(sent(&[process(200.0, 1), process(1.0, 2 << 30)]).is_empty());
    assert_eq!(
        sent(&[process(900.0, 1), process(200.0, 2 << 30)]),
        [fired("Process app: 200% CPU, 2.0 GB of memory")]
    );
}

#[test]
fn a_restart_does_not_repeat_alerts_and_does_not_lose_recoveries() {
    let dir = std::env::temp_dir().join(format!("pocketop-engine-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = rule("when = 'disk.used_percent > 90'\nfor = '1m'");
    let restart =
        |run: &Simulation| Simulation::with(Engine::open(&config, &dir), run.now + 2 * MINUTE);
    let mut run = Simulation::with(Engine::open(&config, &dir), START + 12 * HOUR);
    run.disks(2 * MINUTE, &[("/", 95.0), ("/home", 95.0)]);
    assert_eq!(run.sent().len(), 2);
    let since = run.engine.firing()[0].since;

    let mut run = restart(&run);
    assert_eq!(run.firing().len(), 2, "known before the first reading");
    run.disks(10 * MINUTE, &[("/", 95.0), ("/home", 5.0)]);
    assert_eq!(run.sent(), [over("Disk /home: 5% used")]);
    assert_eq!(run.engine.firing()[0].since, since);
    assert_eq!(run.events.len(), 1);

    // The cooldown survives too.
    let mut run = restart(&run);
    run.disks(10 * MINUTE, &[("/", 95.0), ("/home", 95.0)]);
    assert!(run.sent().is_empty());

    // A rule that is gone leaves a note in the history, and a damaged file does no harm.
    let mut other = Simulation::with(Engine::open(&rule("when = 'cpu.load > 1'"), &dir), run.now);
    other.run(10 * SECOND, Observation::default());
    assert_eq!(other.events.len(), 2);
    assert!(
        other
            .events
            .iter()
            .all(|event| event.kind == EventKind::AlertResolved)
    );
    std::fs::write(dir.join("alerts.json"), "[{").unwrap();
    assert!(Engine::open(&config, &dir).firing().is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn jumps_of_the_clock_and_standby_are_not_waiting_time() {
    let config = rule("when = 'disk.used_percent > 90'\nfor = '1h'\ncooldown = '6h'");
    let mut run = Simulation::new(&config);
    run.disks(MINUTE, &[("/", 95.0)]);
    run.now += 24 * HOUR;
    run.disks(MINUTE, &[("/", 95.0)]);
    run.now -= 48 * HOUR;
    run.disks(MINUTE, &[("/", 95.0)]);
    assert!(run.sent().is_empty(), "it has not held for an hour");
    run.disks(HOUR, &[("/", 95.0)]);
    assert_eq!(run.sent().len(), 1);

    // Back by a year: the start does not lie in the future, and the cooldown is not a year long.
    run.now -= 365 * 24 * HOUR;
    run.disks(MINUTE, &[("/", 95.0)]);
    assert!(run.engine.firing()[0].since <= run.now);
    run.disks(HOUR, &[("/", 5.0)]);
    run.disks(4 * HOUR, &[("/", 95.0)]);
    assert_eq!(run.sent(), [over("Disk /: 5% used")]);
    run.disks(2 * HOUR, &[("/", 95.0)]);
    assert_eq!(run.sent().len(), 1);
}

#[test]
fn a_changed_config_keeps_what_did_not_change() {
    let disks = "when = 'disk.used_percent > 90'";
    let mut run = Simulation::new(&rule(disks));
    run.disks(MINUTE, &[("/", 95.0)]);
    assert_eq!(run.sent().len(), 1);
    run.engine
        .set_config(&rule(&format!("{disks}\ncooldown = '2h'")));
    run.disks(MINUTE, &[("/", 95.0)]);
    assert!(run.sent().is_empty() && run.firing() == ["/"]);

    run.engine
        .set_config(&rule("when = 'disk.used_percent > 99'"));
    run.disks(MINUTE, &[("/", 95.0)]);
    assert!(run.firing().is_empty() && run.sent().is_empty());
    assert!(
        run.events
            .last()
            .unwrap()
            .message
            .contains("changed or removed")
    );
}

#[test]
fn without_receivers_alerts_are_shown_and_sent_once_there_is_one() {
    let without = "[alerting]\npresets = false\n[[alerts]]\nname = 'rule'\n\
                   when = 'disk.used_percent > 90'";
    let mut run = Simulation::new(&config(without));
    run.disks(HOUR, &[("/", 95.0)]);
    assert!(run.sent().is_empty() && run.firing() == ["/"]);
    run.engine
        .set_config(&rule("when = 'disk.used_percent > 90'"));
    run.disks(MINUTE, &[("/", 95.0)]);
    assert_eq!(run.sent().len(), 1);
}

/// A machine in one state for a day, seen by the presets.
fn presets_after_a_day(machine: &pocketop_core::Snapshot) -> Vec<String> {
    let mut run = Simulation::new(&Config::default());
    let readings = machine.readings();
    run.run(
        24 * HOUR,
        Observation {
            readings: Some(&readings),
            processes: Some(&machine.processes),
            services: Some(&machine.services),
            containers: None,
        },
    );
    let mut rules: Vec<_> = run
        .engine
        .firing()
        .into_iter()
        .map(|alert| alert.rule)
        .collect();
    rules.sort();
    rules
}

fn healthy_machine() -> pocketop_core::Snapshot {
    use pocketop_core::*;
    const GB: u64 = 1 << 30;
    let disk = |mount: &str, total, used| Disk {
        mount: mount.into(),
        total,
        used,
        // Old and worn, but it works. The others do not say.
        health: (mount == "/srv").then(|| DiskHealth {
            wear_percent: Some(104),
            hours: Some(80_000),
            media_errors: Some(3),
            bad_sectors: Some(8),
            ..DiskHealth::default()
        }),
        ..Disk::default()
    };
    let sensor = |label: &str, celsius| Temperature {
        label: label.into(),
        celsius,
        critical: None,
    };
    let process = |name: &str, cpu, memory| Process {
        name: name.into(),
        cpu,
        memory,
        ..Process::default()
    };
    let service = |name: &str, state| Service {
        name: name.into(),
        state,
        ..Service::default()
    };
    Snapshot {
        cpu: Some(Cpu {
            usage: 90.0,
            cores: vec![100.0; 8],
            load: Some([40.0; 3]),
            ..Cpu::default()
        }),
        memory: Some(Memory {
            total: 32 * GB,
            used: 28 * GB,
            swap_total: 8 * GB,
            swap_used: 8 * GB,
            ..Memory::default()
        }),
        disks: vec![
            disk("/", 100 * GB, 85 * GB),
            disk("/boot", GB, GB - GB / 50),
            disk("/boot/efi", GB / 10, GB / 10),
            disk("/srv", 8000 * GB, 7850 * GB),
        ],
        temperatures: vec![sensor("Tctl", 95.0), sensor("AUXTIN1", 127.0)],
        batteries: vec![Battery {
            percent: 5.0,
            state: BatteryState::Charging,
            ..Battery::default()
        }],
        processes: vec![
            process("rustc", 290.0, GB),
            process("cc1plus", 100.0, GB),
            process("mysqld", 50.0, 20 * GB),
        ],
        services: vec![
            service("a.service", ServiceState::Running),
            service("b.service", ServiceState::Stopped),
        ],
        ..Snapshot::default()
    }
}

#[test]
fn presets_are_silent_on_a_busy_but_healthy_machine() {
    assert_eq!(
        presets_after_a_day(&healthy_machine()),
        Vec::<String>::new()
    );
}

#[test]
fn presets_find_what_is_wrong() {
    use pocketop_core::*;
    let mut machine = healthy_machine();
    machine.cpu.as_mut().unwrap().usage = 99.0;
    let memory = machine.memory.as_mut().unwrap();
    memory.used = memory.total - memory.total / 50;
    machine.disks[0].used = machine.disks[0].total - (1 << 30);
    machine.disks[3].health.as_mut().unwrap().failing = true;
    machine.temperatures[0].celsius = 99.0;
    machine.gpus.push(Gpu {
        name: "GPU".into(),
        celsius: Some(99.0),
        ..Gpu::default()
    });
    machine.batteries[0].state = BatteryState::Discharging;
    machine.services[1].state = ServiceState::Failed;
    machine.processes[0].cpu = 700.0;
    let mut all: Vec<_> = crate::presets().into_iter().map(|rule| rule.name).collect();
    all.sort();
    assert_eq!(presets_after_a_day(&machine), all);
}

#[test]
fn presets_can_be_replaced_skipped_and_follow_the_collectors() {
    let names = |text: &str| {
        let engine = Engine::new(&config(text));
        let rules = crate::rules(&config(text)).into_iter();
        let names: Vec<_> = rules.map(|(rule, _, preset)| (rule.name, preset)).collect();
        (names, engine.needs())
    };
    let count = crate::presets().len();
    let (all, needs) = names("");
    assert_eq!(all.len(), count);
    assert!(all.iter().all(|(_, preset)| *preset) && needs.services && needs.batteries);
    assert!(!needs.networks && !needs.ports && !needs.containers);

    let (some, _) = names("[alerting]\nskip = ['service failed']");
    assert_eq!(some.len(), count - 1);
    let (replaced, _) = names("[[alerts]]\nname = 'disk full'\nwhen = 'disk.used_percent > 80'");
    assert_eq!(replaced.len(), count);
    assert_eq!(replaced[0], ("disk full".into(), false));

    let off =
        "[collectors]\nservices = false\nprocesses = false\ngpus = false\ntemperatures = false";
    let (few, needs) = names(off);
    assert_eq!(few.len(), count - 5);
    assert!(!needs.services && !needs.processes && !needs.gpus && !needs.temperatures);
    let own = format!("{off}\n[[alerts]]\nname = 'own'\nwhen = 'service failed'");
    assert!(names(&own).1.services, "a rule from the user is worth it");
}

const DOCS: &str = include_str!("../../../../../../docs/alerts.md");

#[test]
fn the_documentation_lists_every_preset() {
    for rule in crate::presets() {
        let start = format!("| {} |", rule.name);
        let row = DOCS.lines().find(|line| line.starts_with(&start));
        let row = row.unwrap_or_else(|| panic!("`{}` is missing", rule.name));
        assert!(row.contains(&format!("`{}`", rule.when)), "{row}");
    }
}

#[test]
fn the_examples_in_the_documentation_work() {
    let blocks = |language: &str| {
        let parts = DOCS.split("```").skip(1).step_by(2);
        let blocks = parts.filter_map(|part| part.strip_prefix(language));
        blocks.map(str::to_owned).collect::<Vec<_>>()
    };
    let examples = blocks("toml");
    assert!(examples.len() > 5);
    for mut example in examples {
        for name in ["phone", "team"] {
            if !example.contains(&format!("[receivers.{name}]")) {
                example += &format!("\n[receivers.{name}]\ntype = 'slack'\nurl = 'https://a.b/c'");
            }
        }
        config(&example);
    }
    for line in blocks("text").iter().flat_map(|block| block.lines()) {
        let condition = line.split("    ").next().unwrap();
        if !condition.is_empty() {
            condition.parse::<Condition>().unwrap();
        }
    }
    for metric in pocketop_core::Metric::ALL {
        assert!(DOCS.contains(&format!("`{metric}`")), "{metric}");
    }
}
