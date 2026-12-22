//! Sends notifications from its own thread, and keeps those that do not arrive.

use std::collections::BTreeMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use pocketop_config::{Config, Heartbeat, ReceiverKind};
use pocketop_core::protocol::Alert;
use pocketop_core::{Severity, log};
use serde::{Deserialize, Serialize};

use crate::Notification;
use crate::keep::Keep;
use crate::receivers::{self, Failure, Retry};
use crate::time;

/// After that, an alert is old news.
const LONGEST_AGE: Duration = Duration::from_secs(24 * 3600);
/// How many messages can wait for one receiver. The oldest go first.
const LONGEST_LINE: usize = 100;
const FIRST_WAIT: Duration = Duration::from_secs(5);
const LONGEST_WAIT: Duration = Duration::from_secs(15 * 60);
const TEST_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the collector can be silent before the heartbeat stops, at least.
const SHORTEST_SILENCE: Duration = Duration::from_secs(5 * 60);
/// How often to look whether the collector is back.
const LOOK_AGAIN: Duration = Duration::from_secs(10);

/// Sends notifications from its own thread. What cannot be sent is kept on disk and tried again,
/// also after a restart.
///
/// Dropping it writes what is waiting, but does not wait until it is sent.
pub struct Notifier {
    shared: Arc<Mutex<Shared>>,
    tasks: Sender<Task>,
    thread: Option<JoinHandle<()>>,
}

struct Shared {
    host: String,
    receivers: BTreeMap<String, ReceiverKind>,
    heartbeat: Option<Heartbeat>,
    /// Goes up with every config.
    version: u64,
    /// What went wrong last, by receiver.
    problems: BTreeMap<String, String>,
    last_alive: Instant,
    /// How long after that the collector counts as hung.
    longest_silence: Duration,
}

enum Task {
    Send(Notification),
    ConfigChanged,
    Sent(Attempt, Result<(), Failure>),
    Beaten(Result<(), String>),
    Stop,
}

/// One try to send a message.
struct Attempt {
    receiver: String,
    id: u64,
    version: u64,
}

impl Notifier {
    pub fn start(config: &Config, host_name: &str, state_dir: &Path) -> Self {
        let (mut notifier, worker, inbox) = Self::prepare(config, host_name, state_dir);
        notifier.thread = thread::Builder::new()
            .name("notifier".into())
            .spawn(move || worker.run(&inbox))
            .inspect_err(|error| log(&format!("Cannot send alerts: {error}")))
            .ok();
        notifier
    }

    fn prepare(config: &Config, host: &str, state_dir: &Path) -> (Self, Worker, Receiver<Task>) {
        let shared = Arc::new(Mutex::new(Shared {
            host: host.to_owned(),
            receivers: BTreeMap::new(),
            heartbeat: None,
            version: 0,
            problems: BTreeMap::new(),
            last_alive: Instant::now(),
            longest_silence: SHORTEST_SILENCE,
        }));
        let (tasks, inbox) = mpsc::channel();
        let (file, waiting) = Keep::open(state_dir.join("notifications.json"));
        let worker = Worker {
            shared: shared.clone(),
            tasks: tasks.clone(),
            queue: Queue::new(waiting, pocketop_core::now(), Instant::now()),
            file,
            next_beat: None,
            is_beating: false,
            beat_failed: false,
            is_silent: false,
        };
        let notifier = Self {
            shared,
            tasks,
            thread: None,
        };
        // Before the thread starts, so it knows the receivers of what it finds on disk.
        notifier.set_config(config);
        (notifier, worker, inbox)
    }

    /// Also applies to messages that are waiting.
    pub fn set_config(&self, config: &Config) {
        let mut shared = lock(&self.shared);
        let receivers = config.receivers.iter();
        shared.receivers = receivers
            .map(|(name, receiver)| (name.clone(), receiver.kind.clone()))
            .collect();
        shared.heartbeat.clone_from(&config.alerting.heartbeat);
        shared.longest_silence = (config.sampling.system.0 * 3).max(SHORTEST_SILENCE);
        shared.version += 1;
        shared.problems.clear();
        drop(shared);
        let _ = self.tasks.send(Task::ConfigChanged);
    }

    /// Says that the machine was just read. The heartbeat is only sent while this keeps coming, so
    /// an agent that runs but no longer watches looks dead from outside.
    pub fn alive(&self) {
        lock(&self.shared).last_alive = Instant::now();
    }

    pub fn send(&self, notification: Notification) {
        let _ = self.tasks.send(Task::Send(notification));
    }

    /// Sends a test message right away, without the queue. Takes up to 30 seconds.
    pub fn test(&self, receiver: &str) -> Result<(), String> {
        let shared = lock(&self.shared);
        let Some(kind) = shared.receivers.get(receiver).cloned() else {
            let names: Vec<_> = shared.receivers.keys().map(String::as_str).collect();
            return Err(if names.is_empty() {
                "there are no receivers in the config file".into()
            } else {
                let names = names.join("`, `");
                format!("there is no receiver `{receiver}`. Possible: `{names}`")
            });
        };
        let host = shared.host.clone();
        drop(shared);
        let time = pocketop_core::now();
        let notification = Notification {
            to: vec![receiver.to_owned()],
            alert: Alert {
                rule: "test".into(),
                subject: String::new(),
                severity: Severity::Info,
                message: "Alerts from this machine will arrive here".into(),
                since: time,
            },
            resolved: false,
            time,
        };
        // On a thread, because not every step of sending has its own time limit.
        let (done, result) = mpsc::channel();
        thread::Builder::new()
            .name("test".into())
            .spawn(move || done.send(receivers::deliver(&kind, &host, &notification)))
            .map_err(|error| error.to_string())?;
        match result.recv_timeout(TEST_TIMEOUT) {
            Ok(result) => result.map_err(|failure| failure.text),
            Err(_) => Err("no answer within 30 seconds".into()),
        }
    }

    /// Receivers that do not work right now, and why.
    pub fn problems(&self) -> Vec<String> {
        let shared = lock(&self.shared);
        let problems = shared.problems.iter();
        problems
            .map(|(name, problem)| format!("receiver `{name}`: {problem}"))
            .collect()
    }
}

impl Drop for Notifier {
    fn drop(&mut self) {
        let _ = self.tasks.send(Task::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Worker {
    shared: Arc<Mutex<Shared>>,
    tasks: Sender<Task>,
    queue: Queue,
    file: Keep,
    next_beat: Option<Instant>,
    is_beating: bool,
    beat_failed: bool,
    /// The heartbeat waits for the collector.
    is_silent: bool,
}

impl Worker {
    fn run(mut self, inbox: &Receiver<Task>) {
        loop {
            let now = Instant::now();
            self.start_beat(now);
            self.start_sending(now);
            self.file.save(&self.queue.waiting);

            let beat = self.next_beat.filter(|_| !self.is_beating);
            let next = [self.queue.next(), beat].into_iter().flatten().min();
            let task = match next {
                Some(next) => inbox.recv_timeout(next.saturating_duration_since(Instant::now())),
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let now = Instant::now();
            match task {
                Ok(Task::Send(notification)) => {
                    self.queue.add(&notification, pocketop_core::now(), now);
                }
                Ok(Task::ConfigChanged) => {
                    let shared = lock(&self.shared);
                    self.queue.config_changed(&shared.receivers, now);
                    self.next_beat = shared.heartbeat.is_some().then_some(now);
                }
                Ok(Task::Sent(attempt, result)) => self.sent(&attempt, result, now),
                Ok(Task::Beaten(result)) => {
                    self.is_beating = false;
                    if let Err(problem) = &result
                        && !self.beat_failed
                    {
                        log(&format!("Heartbeat: {problem}"));
                    }
                    self.beat_failed = result.is_err();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Task::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    self.file.save(&self.queue.waiting);
                    return;
                }
            }
        }
    }

    /// Every message goes out on a thread of its own, and every receiver gets one at a time. So a
    /// slow one holds up nobody else.
    fn start_sending(&mut self, now: Instant) {
        for (id, receiver, notification) in self.queue.due(now) {
            let shared = lock(&self.shared);
            let Some(kind) = shared.receivers.get(&receiver).cloned() else {
                // The config changed after the engine picked it.
                self.queue.done(&receiver, id, Some(Retry::Never), now);
                continue;
            };
            let host = shared.host.clone();
            let attempt = |receiver| Attempt {
                receiver,
                id,
                version: shared.version,
            };
            let own = attempt(receiver.clone());
            let failed = attempt(receiver);
            drop(shared);
            let tasks = self.tasks.clone();
            let spawned = thread::Builder::new().name("send".into()).spawn(move || {
                let result = receivers::deliver(&kind, &host, &notification);
                let _ = tasks.send(Task::Sent(own, result));
            });
            if let Err(error) = spawned {
                let failure = Failure {
                    text: error.to_string(),
                    retry: Retry::Later,
                };
                self.sent(&failed, Err(failure), now);
            }
        }
    }

    fn sent(&mut self, attempt: &Attempt, result: Result<(), Failure>, now: Instant) {
        let mut shared = lock(&self.shared);
        let name = &attempt.receiver;
        if attempt.version != shared.version && result.is_err() {
            // The config it failed with is gone.
            self.queue.try_again(name, now);
            return;
        }
        match &result {
            Ok(()) => {
                shared.problems.remove(name);
            }
            Err(failure) => {
                let is_final = failure.retry == Retry::Never;
                let is_news = shared.problems.get(name) != Some(&failure.text);
                if is_news || is_final {
                    let end = if is_final {
                        "The message is lost"
                    } else {
                        "It will be tried again"
                    };
                    log(&format!("Receiver `{name}`: {}. {end}", failure.text));
                }
                shared.problems.insert(name.clone(), failure.text.clone());
            }
        }
        let retry = result.err().map(|failure| failure.retry);
        self.queue.done(name, attempt.id, retry, now);
    }

    fn start_beat(&mut self, now: Instant) {
        if self.is_beating || self.next_beat.is_none_or(|next| next > now) {
            return;
        }
        let shared = lock(&self.shared);
        let Some(heartbeat) = shared.heartbeat.clone() else {
            return;
        };
        let silence = now.saturating_duration_since(shared.last_alive);
        let was_silent = self.is_silent;
        self.is_silent = silence > shared.longest_silence;
        drop(shared);
        if self.is_silent {
            if !was_silent {
                let silence = time::duration(silence.as_millis() as i64);
                log(&format!(
                    "The machine was not read for {silence}. The heartbeat waits until it is"
                ));
            }
            self.next_beat = Some(now + LOOK_AGAIN);
            return;
        }
        self.next_beat = Some(now + heartbeat.every.0);
        let tasks = self.tasks.clone();
        let spawned = thread::Builder::new()
            .name("heartbeat".into())
            .spawn(move || {
                let _ = tasks.send(Task::Beaten(receivers::beat(&heartbeat.url)));
            });
        self.is_beating = spawned.is_ok();
    }
}

/// A message on its way to one receiver. Written to disk, so it names the receiver and holds
/// none of its secrets.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Waiting {
    receiver: String,
    /// Unix milliseconds.
    queued: i64,
    notification: Notification,
    #[serde(skip)]
    id: u64,
    /// Not in Unix time, because that can jump.
    #[serde(skip, default = "Instant::now")]
    expires: Instant,
}

/// Where a receiver stands.
struct Line {
    is_busy: bool,
    failures: u32,
    next: Instant,
}

/// What is waiting, in the order it came. Does not send anything itself.
struct Queue {
    waiting: Vec<Waiting>,
    lines: BTreeMap<String, Line>,
    next_id: u64,
}

impl Queue {
    fn new(mut waiting: Vec<Waiting>, time: i64, now: Instant) -> Self {
        let mut next_id = 0;
        for message in &mut waiting {
            let age = u64::try_from(time.saturating_sub(message.queued)).unwrap_or(0);
            message.expires = now + LONGEST_AGE.saturating_sub(Duration::from_millis(age));
            message.id = next_id;
            next_id += 1;
        }
        Self {
            waiting,
            lines: BTreeMap::new(),
            next_id,
        }
    }

    fn add(&mut self, notification: &Notification, time: i64, now: Instant) {
        for receiver in &notification.to {
            let line = self
                .waiting
                .iter()
                .filter(|other| other.receiver == *receiver);
            if line.count() >= LONGEST_LINE
                && let Some(oldest) = self.waiting.iter().position(|w| w.receiver == *receiver)
            {
                self.waiting.remove(oldest);
                log(&format!(
                    "Receiver `{receiver}`: too many messages, dropped the oldest"
                ));
            }
            self.waiting.push(Waiting {
                receiver: receiver.clone(),
                queued: time,
                notification: Notification {
                    to: Vec::new(),
                    ..notification.clone()
                },
                id: self.next_id,
                expires: now + LONGEST_AGE,
            });
            self.next_id += 1;
        }
    }

    /// The next message for every receiver that is ready for one. They count as being sent now.
    fn due(&mut self, now: Instant) -> Vec<(u64, String, Notification)> {
        self.waiting.retain(|message| {
            let is_fresh = message.expires > now;
            if !is_fresh {
                let name = &message.receiver;
                log(&format!(
                    "Receiver `{name}`: gave up on a message after a day"
                ));
            }
            is_fresh
        });
        let mut due = Vec::new();
        for message in &self.waiting {
            let line = self.lines.entry(message.receiver.clone()).or_insert(Line {
                is_busy: false,
                failures: 0,
                next: now,
            });
            if !line.is_busy && line.next <= now {
                line.is_busy = true;
                due.push((
                    message.id,
                    message.receiver.clone(),
                    message.notification.clone(),
                ));
            }
        }
        due
    }

    /// When there is something to do again.
    fn next(&self) -> Option<Instant> {
        let ready = self.waiting.iter().filter_map(|message| {
            let line = self.lines.get(&message.receiver);
            match line {
                Some(line) if line.is_busy => None,
                Some(line) => Some(line.next.min(message.expires)),
                None => Some(message.expires),
            }
        });
        ready.min()
    }

    fn done(&mut self, receiver: &str, id: u64, failed: Option<Retry>, now: Instant) {
        if matches!(failed, None | Some(Retry::Never)) {
            self.waiting.retain(|message| message.id != id);
        }
        let Some(line) = self.lines.get_mut(receiver) else {
            return;
        };
        line.is_busy = false;
        line.failures = failed.map_or(0, |_| line.failures.saturating_add(1));
        line.next = now
            + match failed {
                None => Duration::ZERO,
                Some(Retry::After(wait)) => wait.min(LONGEST_AGE),
                // Also after a message that is lost: the next one will hardly do better.
                Some(Retry::Later | Retry::Never) => wait(line.failures, random()),
            };
    }

    fn try_again(&mut self, receiver: &str, now: Instant) {
        if let Some(line) = self.lines.get_mut(receiver) {
            line.is_busy = false;
            line.failures = 0;
            line.next = now;
        }
    }

    /// Tries everything again with the new settings, except for receivers that are gone.
    fn config_changed(&mut self, receivers: &BTreeMap<String, ReceiverKind>, now: Instant) {
        self.waiting.retain(|message| {
            let is_known = receivers.contains_key(&message.receiver);
            if !is_known {
                let name = &message.receiver;
                log(&format!(
                    "Receiver `{name}` is gone, dropped a message for it"
                ));
            }
            is_known
        });
        for line in self.lines.values_mut() {
            line.failures = 0;
            line.next = now;
        }
    }
}

/// Twice as long after every failure, and never at the same moment as everyone else.
fn wait(failures: u32, random: f64) -> Duration {
    let doubled = FIRST_WAIT.saturating_mul(2_u32.saturating_pow(failures.saturating_sub(1)));
    doubled.min(LONGEST_WAIT).mul_f64(0.75 + random / 2.0)
}

/// From 0 to 1. The standard library seeds its hash maps from the system's random numbers.
fn random() -> f64 {
    RandomState::new().build_hasher().finish() as f64 / u64::MAX as f64
}

#[cfg(test)]
mod tests;
