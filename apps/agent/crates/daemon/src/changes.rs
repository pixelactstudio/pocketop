//! Turns differences between two scans into events.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;

use pocketop_core::{
    Container, Event, EventKind, Port, PortProtocol, Service, ServiceState, Severity,
};

/// UDP ports from here on are mostly the near ends of outgoing traffic, which come and go.
const FIRST_EPHEMERAL: u16 = 32_768;

const HOUR: f64 = 3_600_000.0;

/// What the previous scan showed. Nothing before the first one, which reports no changes.
#[derive(Default)]
pub struct Changes {
    services: Option<HashMap<String, SeenService>>,
    containers: Option<BTreeMap<String, bool>>,
    ports: Option<Ports>,
    limits: Limits,
}

#[derive(Clone, Copy)]
struct SeenService {
    state: ServiceState,
    pid: Option<u32>,
    restarts: Option<u32>,
}

/// Open to the network, or only to this machine.
type PortKey = (u16, bool, bool);

#[derive(Default)]
struct Ports {
    /// Reported as open, with the name of the program.
    known: BTreeMap<PortKey, String>,
    last: HashSet<PortKey>,
}

impl Changes {
    /// Starts over, because something was not read for a while.
    pub fn forget(&mut self) {
        self.services = None;
        self.containers = None;
        self.ports = None;
    }

    pub fn services(&mut self, now: i64, services: &[Service]) -> Vec<Event> {
        let before = self.services.take();
        let mut events = Vec::new();
        let mut seen = HashMap::with_capacity(services.len());
        // systemd forgets units that are stopped, so what is missing counts as stopped.
        let absent = SeenService {
            state: ServiceState::Stopped,
            pid: None,
            restarts: None,
        };
        for service in services {
            let old = before
                .as_ref()
                .map(|before| before.get(&service.name).copied().unwrap_or(absent));
            let mut new = SeenService {
                state: service.state,
                pid: service.pid,
                restarts: service.restarts,
            };
            if new.state == ServiceState::Changing {
                // Wait for what comes out of it.
                new = old.unwrap_or(new);
            }
            seen.insert(service.name.clone(), new);
            let Some(old) = old else { continue };
            let running = old.state == ServiceState::Running;
            let (severity, what) = match new.state {
                ServiceState::Running if !running => (Severity::Info, "started"),
                ServiceState::Running if differs(old.pid, new.pid) => {
                    // The system counts only the restarts that nobody asked for.
                    if differs(old.restarts, new.restarts) {
                        (Severity::Warning, "ended and was restarted")
                    } else {
                        (Severity::Info, "was restarted")
                    }
                }
                ServiceState::Failed if old.state != ServiceState::Failed => {
                    (Severity::Warning, "failed")
                }
                ServiceState::Stopped if running => (Severity::Info, "stopped"),
                _ => continue,
            };
            events.push((service.name.clone(), severity, what));
        }
        for (name, old) in before.iter().flatten() {
            if old.state == ServiceState::Running && !seen.contains_key(name) {
                events.push((name.clone(), Severity::Info, "stopped"));
            }
        }
        self.services = Some(seen);
        events
            .into_iter()
            .filter_map(|(name, severity, what)| {
                let message = format!("{name} {what}");
                self.limits
                    .pass(event(now, EventKind::Service, severity, name, message))
            })
            .collect()
    }

    pub fn containers(&mut self, now: i64, containers: &[Container]) -> Vec<Event> {
        let seen: BTreeMap<String, bool> = containers
            .iter()
            .map(|container| (container.name.clone(), container.running))
            .collect();
        let Some(before) = self.containers.replace(seen.clone()) else {
            return Vec::new();
        };
        let runs = |all: &BTreeMap<String, bool>, name| all.get(name) == Some(&true);
        let names: HashSet<&String> = before.keys().chain(seen.keys()).collect();
        let mut events = Vec::new();
        for name in names {
            let what = match (runs(&before, name), runs(&seen, name)) {
                (false, true) => "started",
                // Also when the engine itself was stopped and tells nothing.
                (true, false) => "stopped",
                _ => continue,
            };
            events.extend(self.limits.pass(event(
                now,
                EventKind::Container,
                Severity::Info,
                name.clone(),
                format!("{name} {what}"),
            )));
        }
        events
    }

    /// A port counts as open or closed once two scans in a row say so. This leaves out ports
    /// that exist for a moment, and services that restart.
    pub fn ports(&mut self, now: i64, ports: &[Port]) -> Vec<Event> {
        let mut seen: BTreeMap<PortKey, String> = BTreeMap::new();
        for port in ports {
            let udp = port.protocol == PortProtocol::Udp;
            if udp && port.port >= FIRST_EPHEMERAL {
                continue;
            }
            let local = port
                .address
                .parse::<IpAddr>()
                .is_ok_and(|address| address.to_canonical().is_loopback());
            let name = port.process.clone().unwrap_or_default();
            let known = seen.entry((port.port, udp, local)).or_default();
            if known.is_empty() {
                *known = name;
            }
        }
        let last: HashSet<PortKey> = seen.keys().copied().collect();
        let Some(before) = &mut self.ports else {
            self.ports = Some(Ports { known: seen, last });
            return Vec::new();
        };

        let mut events = Vec::new();
        for (key, name) in &seen {
            if before.last.contains(key) && !before.known.contains_key(key) {
                let name = if name.is_empty() { "A program" } else { name };
                let to = if key.2 { "this machine" } else { "the network" };
                let message = format!("{name} opened {} to {to}", port_name(*key));
                events.push(port_event(now, *key, message));
                before.known.insert(*key, name.to_owned());
            }
        }
        before.known.retain(|key, name| {
            let open = last.contains(key) || before.last.contains(key);
            if !open {
                let message = match name.as_str() {
                    "" => format!("{} was closed", port_name(*key)),
                    name => format!("{name} closed {}", port_name(*key)),
                };
                events.push(port_event(now, *key, message));
            }
            open
        });
        before.last = last;
        events
            .into_iter()
            .filter_map(|event| self.limits.pass(event))
            .collect()
    }
}

/// Both are known and not the same.
fn differs(old: Option<u32>, new: Option<u32>) -> bool {
    old.is_some() && new.is_some() && old != new
}

fn port_name((port, udp, _): PortKey) -> String {
    format!("{} port {port}", if udp { "UDP" } else { "TCP" })
}

fn port_event(now: i64, key: PortKey, message: String) -> Event {
    let subject = port_name(key);
    event(now, EventKind::Port, Severity::Info, subject, message)
}

pub fn event(
    time: i64,
    kind: EventKind,
    severity: Severity,
    subject: String,
    message: String,
) -> Event {
    Event {
        time,
        kind,
        severity,
        subject,
        message,
    }
}

/// Lets through what happens now and then, and little of what happens all the time.
#[derive(Default)]
pub struct Limits {
    kinds: HashMap<EventKind, Bucket>,
    subjects: HashMap<(EventKind, String), Bucket>,
}

struct Bucket {
    left: f64,
    at: i64,
}

impl Bucket {
    /// Takes one, if there is one. Says whether it was the last.
    fn take(&mut self, now: i64, most: f64, per_hour: f64) -> Option<bool> {
        let hours = (now - self.at).max(0) as f64 / HOUR;
        self.left = (self.left + hours * per_hour).min(most);
        self.at = now;
        (self.left >= 1.0).then(|| {
            self.left -= 1.0;
            self.left < 1.0
        })
    }
}

impl Limits {
    /// One service or port: a few in a row, then one per hour.
    const PER_SUBJECT: (f64, f64) = (5.0, 1.0);
    /// All services or ports together, because names can be random.
    const PER_KIND: (f64, f64) = (200.0, 10.0);

    pub fn pass(&mut self, mut event: Event) -> Option<Event> {
        let now = event.time;
        let new = |(most, _)| Bucket {
            left: most,
            at: now,
        };
        // Full again, so there is nothing to remember.
        self.subjects.retain(|_, bucket| {
            let (most, per_hour) = Self::PER_SUBJECT;
            bucket.left + (now - bucket.at) as f64 / HOUR * per_hour < most
        });
        let (most, per_hour) = Self::PER_SUBJECT;
        let last_of_subject = self
            .subjects
            .entry((event.kind, event.subject.clone()))
            .or_insert_with(|| new(Self::PER_SUBJECT))
            .take(now, most, per_hour)?;
        let (most, per_hour) = Self::PER_KIND;
        let last_of_kind = self
            .kinds
            .entry(event.kind)
            .or_insert_with(|| new(Self::PER_KIND))
            .take(now, most, per_hour)?;
        if last_of_subject || last_of_kind {
            event
                .message
                .push_str(". This happens often, so not all of it is recorded");
        }
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCAN: i64 = 30_000;

    fn service(name: &str, state: ServiceState, pid: u32) -> Service {
        Service {
            name: name.into(),
            state,
            pid: (pid > 0).then_some(pid),
            ..Service::default()
        }
    }

    fn port(protocol: PortProtocol, address: &str, port: u16) -> Port {
        Port {
            protocol,
            address: address.into(),
            port,
            pid: Some(1),
            process: Some("app".into()),
        }
    }

    fn messages(events: Vec<Event>) -> Vec<String> {
        let mut messages: Vec<_> = events.into_iter().map(|event| event.message).collect();
        messages.sort();
        messages
    }

    #[test]
    fn services_report_what_happened() {
        use ServiceState::{Changing, Failed, Running, Stopped};
        let mut changes = Changes::default();
        let mut scan = |services: &[Service]| messages(changes.services(0, services));

        let none: [&str; 0] = [];
        assert_eq!(scan(&[service("a", Running, 1)]), none, "the first scan");
        assert_eq!(scan(&[service("a", Running, 1)]), none);
        assert_eq!(scan(&[service("a", Running, 2)]), ["a was restarted"]);
        assert_eq!(scan(&[service("a", Changing, 0)]), none);
        assert_eq!(scan(&[service("a", Running, 2)]), none);
        assert_eq!(scan(&[service("a", Changing, 0)]), none);
        assert_eq!(scan(&[service("a", Failed, 0)]), ["a failed"]);
        assert_eq!(scan(&[service("a", Stopped, 0)]), none);
        let both = [service("a", Stopped, 0), service("b", Running, 3)];
        assert_eq!(scan(&both), ["b started"]);
        assert_eq!(scan(&[]), ["b stopped"], "systemd forgot the unit");
    }

    #[test]
    fn a_restart_that_nobody_asked_for_is_a_warning() {
        let mut changes = Changes::default();
        let crashing = |pid, restarts| Service {
            restarts: Some(restarts),
            ..service("a", ServiceState::Running, pid)
        };
        changes.services(0, &[crashing(1, 0)]);
        let events = changes.services(0, &[crashing(2, 1)]);
        assert_eq!(events[0].severity, Severity::Warning);
        assert_eq!(events[0].message, "a ended and was restarted");
    }

    #[test]
    fn containers_report_start_and_end() {
        let container = |name: &str, running| Container {
            name: name.into(),
            running,
            ..Container::default()
        };
        let mut changes = Changes::default();
        let mut scan = |containers: &[Container]| messages(changes.containers(0, containers));
        let none: [&str; 0] = [];
        assert_eq!(scan(&[container("web", true)]), none);
        assert_eq!(
            scan(&[container("web", false), container("db", true)]),
            ["db started", "web stopped"]
        );
        assert_eq!(scan(&[]), ["db stopped"]);
    }

    #[test]
    fn ports_have_to_stay_to_count() {
        use PortProtocol::{Tcp, Udp};
        let mut changes = Changes::default();
        let mut scan = |ports: &[Port]| messages(changes.ports(0, ports));
        let none: [&str; 0] = [];
        let ssh = port(Tcp, "0.0.0.0", 22);
        assert_eq!(scan(std::slice::from_ref(&ssh)), none);

        let open = [
            ssh.clone(),
            port(Tcp, "::", 80),
            port(Tcp, "0.0.0.0", 80),
            port(Tcp, "127.0.0.1", 5432),
            port(Udp, "0.0.0.0", 40_000),
        ];
        assert_eq!(scan(&open), none, "only one scan so far");
        assert_eq!(
            scan(&open),
            [
                "app opened TCP port 5432 to this machine",
                "app opened TCP port 80 to the network"
            ]
        );
        assert_eq!(scan(std::slice::from_ref(&ssh)), none, "maybe a restart");
        assert_eq!(scan(&open), none, "it was one");
        scan(std::slice::from_ref(&ssh));
        assert_eq!(
            scan(&[ssh]),
            ["app closed TCP port 5432", "app closed TCP port 80"]
        );
    }

    #[test]
    fn a_service_that_restarts_all_the_time_does_not_fill_the_history() {
        let mut changes = Changes::default();
        let mut events = Vec::new();
        for scan in 0..2_880 {
            let services = [service("a", ServiceState::Running, scan as u32 + 1)];
            events.extend(changes.services(scan * SCAN, &services));
        }
        assert!((20..40).contains(&events.len()), "{} a day", events.len());
        assert!(events[4].message.contains("often"));

        // Another service still gets through.
        let services = [service("b", ServiceState::Running, 1)];
        let events = messages(changes.services(2_880 * SCAN, &services));
        assert!(events.contains(&"b started".into()), "{events:?}");
    }

    #[test]
    fn random_names_do_not_fill_the_history_either() {
        let mut changes = Changes::default();
        let mut count = 0;
        for scan in 0..2_880 {
            let name = format!("run-{scan}");
            let services = [service(&name, ServiceState::Running, 1)];
            count += changes.services(scan * SCAN, &services).len();
        }
        assert!((200..500).contains(&count), "{count} a day");
        assert!(changes.limits.subjects.len() < 1_000);
    }
}
