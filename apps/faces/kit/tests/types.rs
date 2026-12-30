//! The types here are a copy of those of the service. This finds out when they no longer fit.

use kit::{Alert, Event, LogLine, ProcessDetails, Rule, Series, Snapshot, Status, Update, Usage};
use pocketop_core as core;
use pocketop_core::protocol as wire;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// Everything that the service sends must arrive, apart from what is left out on purpose.
fn assert_fits<T: Serialize + DeserializeOwned>(sent: impl Serialize, left_out: &[&str]) {
    let sent = serde_json::to_value(sent).unwrap();
    let read: T = serde_json::from_value(sent.clone()).unwrap();
    compare("", &sent, &serde_json::to_value(read).unwrap(), left_out);
}

fn compare(path: &str, sent: &Value, read: &Value, left_out: &[&str]) {
    match (sent, read) {
        (Value::Object(sent), Value::Object(read)) => {
            for (name, value) in sent {
                let path = format!("{path}.{name}");
                match read.get(name) {
                    Some(read) => compare(&path, value, read, left_out),
                    None => assert!(
                        left_out.contains(&name.as_str()),
                        "{path} is new in the service"
                    ),
                }
            }
            for (name, value) in read {
                assert!(
                    sent.contains_key(name) || value.is_null(),
                    "{path}.{name} is gone from the service"
                );
            }
        }
        (Value::Array(sent), Value::Array(read)) => {
            assert_eq!(sent.len(), read.len(), "{path}");
            for (sent, read) in sent.iter().zip(read) {
                compare(path, sent, read, left_out);
            }
        }
        _ => assert_eq!(sent, read, "{path}"),
    }
}

fn snapshot() -> core::Snapshot {
    core::Snapshot {
        time: 5,
        uptime_secs: 6,
        cpu: Some(core::Cpu {
            usage: 1.5,
            cores: vec![1.0, 2.0],
            load: Some([1.0, 2.0, 3.0]),
            ..Default::default()
        }),
        memory: Some(core::Memory {
            total: 9,
            used: 8,
            ..Default::default()
        }),
        disks: vec![core::Disk {
            mount: "/".into(),
            read_rate: 2.5,
            ..Default::default()
        }],
        networks: vec![core::Network {
            name: "eth0".into(),
            physical: true,
            ..Default::default()
        }],
        temperatures: vec![core::Temperature {
            label: "a".into(),
            critical: Some(9.0),
            ..Default::default()
        }],
        batteries: vec![core::Battery::default()],
        gpus: vec![core::Gpu {
            name: "a".into(),
            usage: Some(4.0),
            ..Default::default()
        }],
        processes: vec![core::Process {
            pid: 4,
            service: Some("a".into()),
            down_rate: Some(1.0),
            ..Default::default()
        }],
        services: vec![core::Service {
            name: "a".into(),
            state: core::ServiceState::Failed,
            ..Default::default()
        }],
        containers: vec![core::Container {
            id: "a".into(),
            cpu: Some(4.0),
            ..Default::default()
        }],
        ports: vec![core::Port {
            protocol: core::PortProtocol::Udp,
            address: "::".into(),
            port: 5,
            pid: Some(4),
            process: None,
        }],
        ..Default::default()
    }
}

#[test]
fn live_numbers_fit() {
    let all = serde_json::to_value(core::Needs::default()).unwrap();
    let all = all
        .as_object()
        .unwrap()
        .keys()
        .map(|name| (name.clone(), json!(true)));
    let needs: core::Needs = serde_json::from_value(Value::Object(all.collect())).unwrap();
    let left_out = [
        "programs",
        "fans",
        "busiest",
        "clockMhz",
        "ioWait",
        "steal",
        "inodesUsedPercent",
        "health",
        "addresses",
    ];
    assert_fits::<Snapshot>(snapshot(), &left_out);
    assert_fits::<Update>(
        wire::Update::between(&core::Snapshot::default(), &snapshot(), needs),
        &left_out,
    );
}

#[test]
fn answers_fit() {
    let point = core::Point {
        time: 1,
        average: 2.0,
        peak: 3.0,
    };
    let series = core::Series {
        metric: core::Metric::CpuUsed,
        label: "a".into(),
        points: vec![point],
    };
    assert_fits::<Series>(series, &[]);
    assert_fits::<Usage>(
        core::UsageTotal {
            name: "a".into(),
            up_bytes: 4,
            ..Default::default()
        },
        &[],
    );
    let event = core::Event {
        time: 1,
        kind: core::EventKind::AlertFiring,
        severity: core::Severity::Critical,
        subject: "a".into(),
        message: "b".into(),
        about: None,
    };
    assert_fits::<Event>(event, &["about"]);
    let line = core::LogLine {
        time: 1,
        severity: core::Severity::Info,
        source: "a".into(),
        message: "b".into(),
    };
    assert_fits::<LogLine>(line, &[]);
    let alert = wire::Alert {
        rule: "a".into(),
        subject: "b".into(),
        severity: core::Severity::Warning,
        message: "c".into(),
        since: 4,
    };
    assert_fits::<Alert>(alert, &[]);
    let settings = wire::RuleSettings {
        name: "a".into(),
        when: "b".into(),
        severity: core::Severity::Warning,
        lasting: Some("5m".into()),
        cooldown: None,
        except: Vec::new(),
        notify: None,
        message: None,
    };
    let rule = wire::AlertRule {
        settings,
        source: wire::RuleSource::Own,
        on: true,
        goes_to: vec!["a".into()],
    };
    assert_fits::<Rule>(rule, &["cooldown", "except", "notify", "message", "source"]);
    let status = wire::Status {
        version: "1".into(),
        host_name: "a".into(),
        system: "b".into(),
        started: 1,
        cpu: 0.5,
        memory: 1,
        database_bytes: 1,
        oldest: Some(4),
        clients: 1,
        address: None,
        problems: vec!["c".into()],
        kernel: None,
        addresses: Vec::new(),
        utc_offset: None,
        update: Some("2".into()),
        fingerprint: Some("3".into()),
    };
    assert_fits::<Status>(
        status,
        &[
            "started",
            "cpu",
            "memory",
            "databaseBytes",
            "clients",
            "address",
            "kernel",
            "addresses",
            "utcOffset",
            "update",
            "fingerprint",
        ],
    );
    let details = core::ProcessDetails {
        program: Some("a".into()),
        parents: vec![(1, "init".into())],
        ports: snapshot().ports,
        connections: vec![core::Connection {
            protocol: core::PortProtocol::Tcp,
            local: "a".into(),
            remote: "b".into(),
            state: "c".into(),
        }],
        ..Default::default()
    };
    assert_fits::<ProcessDetails>(details, &["fileCount", "connectionCount", "group"]);
    let then = core::ProcessUsage {
        pid: 4,
        cpu_ms: 5,
        up_bytes: 6,
        ..Default::default()
    };
    assert_fits::<kit::Then>(then, &[]);
}
