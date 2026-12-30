//! Turns differences between two scans into events.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;

use pocketop_core::{
    Container, Event, EventKind, Port, PortProtocol, ProgramCrash, Service, ServiceState, Severity,
};

use crate::history::length;

const HOUR: f64 = 3_600_000.0;

/// What the previous scan showed. Nothing before the first one, which reports no changes.
#[derive(Default)]
pub struct Changes {
    services: Option<HashMap<String, SeenService>>,
    containers: Option<BTreeMap<String, bool>>,
    ports: Option<Ports>,
    /// Those that no event tells about yet, by the reason, and the program with where it ran.
    crashes: HashMap<(Option<&'static str>, String), Crashes>,
    limits: Limits,
}

struct Crashes {
    count: u64,
    first: i64,
    last: ProgramCrash,
}

/// Different programs whose crashes are counted at the same time.
const MOST_CRASHES: usize = 200;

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
        for service in services.iter().filter(|one| !one.passes_on_a_crash()) {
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
            if !port.is_lasting() {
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

    /// The first ones of a program get an event each. When it goes on, there is one now and then, with a
    /// count. Call it also when nothing has crashed, because an event may be due.
    pub fn crashes(&mut self, now: i64, crashes: Vec<ProgramCrash>) -> Vec<Event> {
        for crash in crashes {
            let place = crash.container.as_ref().or(crash.service.as_ref());
            let subject = format!("{} {}", crash.name, place.map_or("", |place| place));
            let (count, first) = (crash.count, crash.time);
            self.crashes
                .entry((crash.reason, subject))
                .and_modify(|known| {
                    known.count += count;
                    if crash.time >= known.last.time {
                        known.last = crash.clone();
                    }
                })
                .or_insert(Crashes {
                    count,
                    first,
                    last: crash,
                });
        }
        self.limits.forget(now);
        // Whoever waits for the longest time comes first, so that nobody waits forever.
        let mut waiting: Vec<_> = self.crashes.drain().collect();
        waiting.sort_by_key(|(_, crashes)| crashes.first);
        let events = waiting
            .extract_if(.., |((_, subject), crashes)| {
                let kind = crashes.kind();
                let took = self.limits.take(now, kind, Severity::Warning, subject);
                took.is_some()
            })
            .map(|(_, crashes)| crashes.event())
            .collect();
        // Names can be random. Whoever waits for the longest time is one of many alike.
        let too_many = waiting.len().saturating_sub(MOST_CRASHES);
        self.crashes.extend(waiting.into_iter().skip(too_many));
        events
    }

    /// What was counted, but not told yet. For the end of the agent.
    pub fn rest_of_crashes(&mut self) -> Vec<Event> {
        let rest = self.crashes.drain();
        rest.map(|(_, crashes)| crashes.event()).collect()
    }
}

impl Crashes {
    fn kind(&self) -> EventKind {
        match self.last.reason {
            Some(_) => EventKind::Crash,
            None => EventKind::OutOfMemory,
        }
    }

    fn event(self) -> Event {
        let kind = self.kind();
        let Self { count, first, last } = self;
        let mut message = last.name.to_string();
        match (&last.container, &last.service) {
            (Some(container), _) => message += &format!(" in the container {container}"),
            (None, Some(service)) if *service != last.name => message += &format!(" of {service}"),
            _ => {}
        }
        let reason = match last.reason {
            Some(reason) => {
                message += " crashed";
                format!(": {reason}")
            }
            None => {
                message += " was killed";
                " because memory ran out".into()
            }
        };
        if count > 1 {
            message += &format!(" {count} times");
            if last.time - first >= 60_000 {
                message += &format!(" in {}", length(last.time - first));
            }
        }
        message += &reason;
        let which = if count > 1 {
            "The last one was process"
        } else {
            "It was process"
        };
        message += &format!(". {which} {}", last.pid);
        let about = last.container.or(last.service);
        Event {
            about: about.map(Into::into),
            ..event(
                last.time,
                kind,
                Severity::Warning,
                last.name.into(),
                message,
            )
        }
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
        about: None,
    }
}

/// Lets through what happens now and then, and little of what happens all the time.
#[derive(Default)]
pub struct Limits {
    subjects: HashMap<(EventKind, String), Bucket>,
    /// Names can be random, so there is a limit for many subjects together as well.
    groups: HashMap<(EventKind, String), Bucket>,
}

struct Bucket {
    left: f64,
    at: i64,
    rate: Rate,
}

/// How many in a row, and then how many per hour.
#[derive(Clone, Copy)]
struct Rate(f64, f64);

impl Bucket {
    fn left(&self, now: i64) -> f64 {
        let Rate(most, per_hour) = self.rate;
        let hours = (now - self.at).max(0) as f64 / HOUR;
        (self.left + hours * per_hour).min(most)
    }

    /// Takes one, if there is one. Says whether it was the last.
    fn take(&mut self, now: i64) -> Option<bool> {
        self.left = self.left(now);
        self.at = now;
        (self.left >= 1.0).then(|| {
            self.left -= 1.0;
            self.left < 1.0
        })
    }
}

impl Limits {
    const SUBJECT: Rate = Rate(5.0, 1.0);
    /// What went well or was wanted, all services or ports together.
    const INFO: Rate = Rate(200.0, 10.0);
    /// What went wrong, for subjects that only differ in a number. Not for all together: a job
    /// that fails all the time must not hide that something else fails.
    const ALIKE: Rate = Rate(20.0, 2.0);

    pub fn pass(&mut self, mut event: Event) -> Option<Event> {
        self.forget(event.time);
        if self.take(event.time, event.kind, event.severity, &event.subject)? {
            event
                .message
                .push_str(". This happens often, so not all of it is recorded");
        }
        Some(event)
    }

    /// Call it before [`Limits::take`].
    fn forget(&mut self, now: i64) {
        for buckets in [&mut self.subjects, &mut self.groups] {
            for bucket in buckets.values_mut() {
                // The clock was set back. Nothing would be passed until it is there again.
                bucket.at = bucket.at.min(now);
            }
            // Full again, so there is nothing to remember.
            buckets.retain(|_, bucket| bucket.left(now) < bucket.rate.0);
        }
    }

    /// Whether there may be an event now, and whether it is the last one for a while.
    fn take(
        &mut self,
        now: i64,
        kind: EventKind,
        severity: Severity,
        subject: &str,
    ) -> Option<bool> {
        let (group, rate) = if severity == Severity::Info {
            (String::new(), Self::INFO)
        } else {
            (without_numbers(subject), Self::ALIKE)
        };
        let key = (kind, group);
        let alike = self.groups.get(&key);
        // Without this, waiting for the others would cost the subject its own.
        if alike.is_some_and(|bucket| bucket.left(now) < 1.0) {
            return None;
        }
        let take = |key, buckets: &mut HashMap<_, Bucket>, rate: Rate| {
            let new = Bucket {
                left: rate.0,
                at: now,
                rate,
            };
            buckets.entry(key).or_insert(new).take(now)
        };
        let is_last = take(
            (kind, subject.to_owned()),
            &mut self.subjects,
            Self::SUBJECT,
        )?;
        Some(take(key, &mut self.groups, rate)? || is_last)
    }
}

/// `run-r4f2a.service` and `run-r90c1.service` are both `run-#.service`.
fn without_numbers(name: &str) -> String {
    name.split_inclusive(|c: char| !c.is_alphanumeric())
        .map(|part| {
            let word = part.trim_end_matches(|c: char| !c.is_alphanumeric());
            if word.contains(|c: char| c.is_ascii_digit()) {
                format!("#{}", &part[word.len()..])
            } else {
                part.to_owned()
            }
        })
        .collect()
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

    fn crash(name: &str, time: i64, count: u64) -> ProgramCrash {
        ProgramCrash {
            name: name.into(),
            service: None,
            container: None,
            pid: 7,
            time,
            count,
            reason: Some("it gave up after an error (SIGABRT)"),
        }
    }

    #[test]
    fn a_crash_says_what_where_and_why() {
        let mut changes = Changes::default();
        let mut one = crash("Xorg", 5, 1);
        one.service = Some("sddm.service".into());
        let mut killed = crash("java", 6, 3);
        (killed.container, killed.reason) = (Some("web".into()), None);
        killed.service = Some("docker.service".into());
        let mut same = crash("firefox", 7, 1);
        same.service = Some("firefox".into());
        let mut events = changes.crashes(9, vec![one, killed, same]);
        events.sort_by_key(|event| event.time);
        let facts: Vec<_> = events
            .iter()
            .map(|event| {
                (
                    event.time,
                    event.kind,
                    &*event.subject,
                    event.about.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            facts,
            [
                (5, EventKind::Crash, "Xorg", Some("sddm.service")),
                (6, EventKind::OutOfMemory, "java", Some("web")),
                (7, EventKind::Crash, "firefox", Some("firefox")),
            ]
        );
        assert!(
            events
                .iter()
                .all(|event| event.severity == Severity::Warning)
        );
        assert_eq!(
            events
                .into_iter()
                .map(|event| event.message)
                .collect::<Vec<_>>(),
            [
                "Xorg of sddm.service crashed: it gave up after an error (SIGABRT). It was process 7",
                "java in the container web was killed 3 times because memory ran out. The last one \
                 was process 7",
                "firefox crashed: it gave up after an error (SIGABRT). It was process 7",
            ]
        );
        assert!(changes.rest_of_crashes().is_empty());
    }

    #[test]
    fn a_program_that_crashes_all_the_time_is_counted_and_hides_no_other() {
        let mut changes = Changes::default();
        let mut events = Vec::new();
        let scans = 4 * 120;
        for scan in 1..=scans {
            let now = scan * SCAN;
            let mut crashes = vec![crash("host", now - 5, 1 + scan as u64 % 2)];
            if scan == 300 {
                crashes.push(crash("Xorg", now - 9, 1));
            }
            events.extend(changes.crashes(now, crashes));
        }
        events.extend(changes.rest_of_crashes());
        let (xorg, host): (Vec<_>, Vec<_>) = events
            .into_iter()
            .partition(|event| event.subject == "Xorg");
        assert_eq!(xorg.len(), 1);
        assert_eq!(xorg[0].time, 300 * SCAN - 9);
        assert!((8..=11).contains(&host.len()), "{host:#?}");
        assert!(host[6].message.contains(" times in 59 min: "), "{host:#?}");
        // None is lost.
        let count = |event: &Event| {
            let before = event.message.split_once(" times")?.0;
            before.rsplit(' ').next()?.parse::<i64>().ok()
        };
        assert_eq!(
            host.iter()
                .map(|event| count(event).unwrap_or(1))
                .sum::<i64>(),
            scans * 3 / 2
        );
    }

    #[test]
    fn several_that_crash_all_the_time_hide_no_other_with_a_similar_name() {
        // It must not matter when that happens.
        for start in (200..320).step_by(3) {
            let mut changes = Changes::default();
            let told = (1..).find(|scan| {
                let now = scan * SCAN;
                let mut crashes: Vec<_> = ["node18", "php8", "python3", "ruby3"]
                    .map(|name| crash(name, now - 5, 1))
                    .into();
                if *scan == start {
                    crashes.push(crash("ffmpeg4", now - 9, 1));
                }
                let events = changes.crashes(now, crashes);
                events.iter().any(|event| event.subject == "ffmpeg4") || *scan > start + 1000
            });
            let waited = told.unwrap() - start;
            assert!(waited <= 3 * 120, "{waited} after {start}");
        }
    }

    #[test]
    fn each_reason_counts_alone() {
        let mut changes = Changes::default();
        for _ in 0..5 {
            changes.crashes(1, vec![crash("host", 1, 1)]);
        }
        let mut other = crash("host", 3, 1);
        other.reason = Some("it used memory that is not its own (SIGSEGV)");
        changes.crashes(3, vec![crash("host", 2, 30), other]);
        let mut events = changes.rest_of_crashes();
        events.sort_by_key(|event| event.time);
        let [abort, segv] = &events[..] else {
            panic!("{events:?}")
        };
        assert!(abort.message.contains("30 times: it gave up"), "{abort:?}");
        assert!(segv.message.contains("crashed: it used"), "{segv:?}");
    }

    #[test]
    fn random_names_that_crash_do_not_fill_the_memory() {
        let mut changes = Changes::default();
        let mut count = 0;
        for scan in 0..2_880 {
            let name = format!("test-{scan}");
            count += changes
                .crashes(scan * SCAN, vec![crash(&name, scan, 1)])
                .len();
        }
        assert!((20..100).contains(&count), "{count} a day");
        assert!(changes.crashes.len() <= MOST_CRASHES);
        let events = changes.crashes(2_880 * SCAN, vec![crash("Xorg", 0, 1)]);
        assert!(events.iter().any(|event| event.subject == "Xorg"));
    }

    #[test]
    fn a_clock_that_was_wrong_does_not_hide_events() {
        let mut limits = Limits::default();
        let mut count = |from: i64| {
            let restart = |minute: i64| {
                let time = from + minute * 60_000;
                let (kind, name) = (EventKind::Service, "a".to_owned());
                event(time, kind, Severity::Info, name.clone(), name)
            };
            (0..600)
                .filter_map(|minute| limits.pass(restart(minute)))
                .count()
        };
        let year = 365 * 24 * 3_600_000;
        assert!((13..=15).contains(&count(year)));
        assert!((8..=11).contains(&count(0)), "the clock was set back");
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

    #[test]
    fn a_failure_is_recorded_whatever_else_happens_all_the_time() {
        let mut changes = Changes::default();
        let mut failures = 0;
        for scan in 0..2_880 {
            // Each of them starts and ends, and every second one fails.
            let job = |number: i64, state| service(&format!("run-r{number:x}a1"), state, 1);
            let ended = [ServiceState::Stopped, ServiceState::Failed][scan as usize % 2];
            let services = [
                service("nginx", ServiceState::Running, 2),
                job(scan, ServiceState::Running),
                job(scan - 1, ended),
            ];
            let events = changes.services(scan * SCAN, &services);
            failures += events
                .iter()
                .filter(|event| event.severity == Severity::Warning)
                .count();
        }
        assert!((20..100).contains(&failures), "{failures} a day");
        let services = [service("nginx", ServiceState::Failed, 0)];
        let events = messages(changes.services(2_880 * SCAN, &services));
        assert_eq!(events, ["nginx failed"]);
    }

    #[test]
    fn what_passes_on_a_crash_makes_no_events() {
        let mut changes = Changes::default();
        changes.services(0, &[]);
        let crash = "drkonqi-coredump-processor@410-37161-385616_363610-0.service";
        let services = [
            service(crash, ServiceState::Failed, 0),
            service("systemd-coredumpd.service", ServiceState::Failed, 0),
        ];
        let events = messages(changes.services(SCAN, &services));
        assert_eq!(events, ["systemd-coredumpd.service failed"]);
    }

    #[test]
    fn numbers_do_not_make_a_new_name() {
        assert_eq!(without_numbers("run-r4f2a.service"), "run-#.service");
        assert_eq!(without_numbers("run-u12.service"), "run-#.service");
        assert_eq!(without_numbers("nginx.service"), "nginx.service");
        assert_eq!(without_numbers("dump@3-55é_0"), "dump@#-#_#");
        assert_eq!(without_numbers(""), "");
    }
}
