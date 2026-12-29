//! The database has a thread of its own, so neither a slow disk nor a long query stops the
//! readings. What was read meanwhile waits, and goes before the next query.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use pocketop_config::Config;
use pocketop_core::{Event, EventKind, Sample, Severity, TimeRange, log, now};
use pocketop_store::Store;
use tokio::sync::{OwnedSemaphorePermit, oneshot};

use crate::changes::event;
use crate::last_run::Since;
use crate::problems::Problems;

pub const THREAD: &str = "history";
/// Recordings are never exactly on time.
const EARLY: Duration = Duration::from_millis(500);
/// Shorter breaks, such as an update of the agent, are not worth a mention.
const GAP: i64 = 120_000;

type Query = Box<dyn FnOnce(Result<&Store, &str>) + Send>;

/// The right to ask. The query keeps it until it ends, because it cannot be stopped when the
/// client leaves.
pub type Turn = OwnedSemaphorePermit;

enum Job {
    Sample(Sample),
    Event(Event),
    Settings(Settings),
    Ask(Query),
    Flush,
    Close(Sender<()>),
}

struct Settings {
    limits: pocketop_config::History,
    write: Duration,
}

impl From<&Config> for Settings {
    fn from(config: &Config) -> Self {
        Self {
            limits: config.history.clone(),
            write: config.sampling.write.0,
        }
    }
}

#[derive(Clone)]
pub struct History(Sender<Job>);

impl History {
    /// `uptime` is that of the machine, in seconds.
    pub fn start(
        path: PathBuf,
        config: &Config,
        uptime: u64,
        since: Since,
        problems: Problems,
    ) -> Self {
        let (jobs, queue) = channel();
        let mut keeper = Keeper {
            path,
            settings: config.into(),
            store: None,
            opened_at: None,
            why: String::new(),
            flushed_at: Instant::now(),
            started: Some((now(), uptime, since)),
            problems,
        };
        let work = move || keeper.run(&queue);
        // Without it, the queue ends and every query says that there is no history.
        if let Err(error) = thread::Builder::new().name(THREAD.into()).spawn(work) {
            log(&format!("Cannot keep a history: {error}"));
        }
        Self(jobs)
    }

    pub fn record(&self, sample: Sample) {
        let _ = self.0.send(Job::Sample(sample));
    }

    pub fn event(&self, event: Event) {
        let _ = self.0.send(Job::Event(event));
    }

    /// Writes what was recorded so far, before a question that reads only what is written.
    pub fn flush(&self) {
        let _ = self.0.send(Job::Flush);
    }

    pub fn set_config(&self, config: &Config) {
        let _ = self.0.send(Job::Settings(config.into()));
    }

    pub async fn ask<T: Send + 'static>(
        &self,
        turn: Turn,
        query: impl FnOnce(&Store) -> Result<T, pocketop_store::Error> + Send + 'static,
    ) -> Result<T, String> {
        let (answer, wait) = oneshot::channel();
        let ask = move |store: Result<&Store, &str>| {
            let _turn = turn;
            // The client may have left while others were served.
            if !answer.is_closed() {
                let result = match store {
                    Ok(store) => {
                        query(store).map_err(|error| format!("Cannot read the history: {error}"))
                    }
                    Err(why) => Err(why.to_owned()),
                };
                let _ = answer.send(result);
            }
        };
        let _ = self.0.send(Job::Ask(Box::new(ask)));
        wait.await
            .unwrap_or_else(|_| Err("The history is not available".into()))
    }

    /// Writes everything that was recorded so far, and ends. Gives up after a while.
    pub fn close(&self, patience: Duration) -> bool {
        let (done, wait) = channel();
        self.0.send(Job::Close(done)).is_ok() && wait.recv_timeout(patience).is_ok()
    }
}

struct Keeper {
    path: PathBuf,
    settings: Settings,
    store: Option<Store>,
    /// The last attempt.
    opened_at: Option<Instant>,
    /// Why there is no store.
    why: String,
    flushed_at: Instant,
    /// When the agent started, how long the machine was up then, and what happened before. Taken
    /// when it is recorded.
    started: Option<(i64, u64, Since)>,
    problems: Problems,
}

impl Keeper {
    fn run(&mut self, queue: &Receiver<Job>) {
        self.open();
        let mut queries = VecDeque::new();
        loop {
            // Everything that is recorded goes first.
            let job = if queries.is_empty() {
                queue.recv().ok()
            } else {
                queue.try_recv().ok()
            };
            let Some(job) = job else {
                let Some(query): Option<Query> = queries.pop_front() else {
                    return;
                };
                query(self.store.as_ref().ok_or(&self.why));
                continue;
            };
            match job {
                Job::Sample(sample) => {
                    self.open();
                    if let Some(store) = &mut self.store {
                        store.record(sample);
                    }
                    self.flush_when_due();
                }
                Job::Event(event) => {
                    if let Some(store) = &mut self.store {
                        store.record_event(event);
                    }
                }
                Job::Settings(settings) => {
                    // What was recorded before, such as who changes the settings now, must not
                    // depend on them.
                    self.flush();
                    self.settings = settings;
                    self.opened_at = None;
                    if !self.settings.limits.enabled {
                        self.store = None;
                    } else if let Some(store) = &mut self.store {
                        store.set_limits(&self.settings.limits);
                    }
                    self.open();
                }
                Job::Ask(query) => queries.push_back(query),
                Job::Flush => self.flush(),
                Job::Close(done) => {
                    self.flush();
                    // Another agent may be waiting for the file.
                    self.store = None;
                    let _ = done.send(());
                    return;
                }
            }
        }
    }

    /// Tries again now and then when it did not work.
    fn open(&mut self) {
        if !self.settings.limits.enabled {
            self.why = "The history is turned off in the config file".into();
            self.problems.clear("history");
            return;
        }
        let waits = |at: Instant| at.elapsed() + EARLY < self.settings.write;
        if self.store.is_some() || self.opened_at.is_some_and(waits) {
            return;
        }
        self.opened_at = Some(Instant::now());
        match Store::open(&self.path, &self.settings.limits) {
            Ok(mut store) => {
                self.problems.clear("history");
                if let Some((time, uptime, since)) = self.started.take() {
                    for event in started(&store, time, uptime, since) {
                        store.record_event(event);
                    }
                }
                self.store = Some(store);
                // At once, so that another power cut does not take the news of the one before.
                self.flush();
            }
            Err(error) => {
                self.why = format!("Nothing is recorded, because the database fails: {error}");
                self.problems.set("history", self.why.clone());
            }
        }
    }

    fn flush_when_due(&mut self) {
        if self.flushed_at.elapsed() + EARLY >= self.settings.write {
            self.flush();
        }
    }

    fn flush(&mut self) {
        self.flushed_at = Instant::now();
        let Some(store) = &mut self.store else { return };
        match store.flush() {
            Ok(()) => self.problems.clear("history"),
            Err(error) => {
                let text = format!("Cannot write to the database: {error}");
                self.problems.set("history", text);
            }
        }
    }
}

/// The start of the agent, the time before it without records, and whether the machine or the
/// agent ended in between.
fn started(store: &Store, time: i64, uptime: u64, since: Since) -> Vec<Event> {
    let all = TimeRange { from: 0, to: time };
    let measured = store.newest().ok().flatten();
    let last_event = store.events(all, &[], 1).unwrap_or_default();
    let last = measured
        .into_iter()
        .chain(last_event.first().map(|event| event.time))
        .max();
    let agent = |severity, message| event(time, EventKind::Agent, severity, String::new(), message);
    let mut events = Vec::new();
    if let Some(last) = last.filter(|last| time - last > GAP) {
        let restarted = match since {
            Since::Unknown => time - uptime as i64 * 1_000 > last,
            Since::Stopped | Since::Killed => false,
            Since::Down | Since::ShutDown | Since::Restarted => true,
        };
        let why = if restarted {
            "the machine was off or restarted"
        } else {
            "the agent was not running"
        };
        events.push(agent(Severity::Info, gap(time - last, why)));
    }
    let news = match since {
        Since::Unknown | Since::Stopped => None,
        Since::Killed => Some((
            Severity::Warning,
            "The agent ended without being stopped, while the machine kept running",
        )),
        Since::Down => Some((
            Severity::Warning,
            "The machine went down without a clean shutdown",
        )),
        Since::ShutDown => Some((
            Severity::Info,
            "The machine restarted after a clean shutdown",
        )),
        Since::Restarted => Some((
            Severity::Info,
            "The machine restarted. It is not known whether it shut down cleanly",
        )),
    };
    if let Some((severity, what)) = news {
        // With a clock that was set back, some records are from after this start, and how long
        // before it the last one was made is not known.
        let ever = TimeRange {
            from: 0,
            to: i64::MAX,
        };
        let newest = store.events(ever, &[], 1).unwrap_or_default();
        let is_ahead = newest.first().is_some_and(|event| event.time > time);
        let message = match last.filter(|last| !is_ahead && *last <= time) {
            Some(last) => {
                let ago = length(time - last);
                format!("{what}. The last record was made {ago} before the agent started")
            }
            None => what.into(),
        };
        events.push(agent(severity, message));
    }
    events.push(agent(Severity::Info, "The agent started".into()));
    events
}

pub fn gap(millis: i64, why: &str) -> String {
    format!("Nothing was recorded for {}: {why}", length(millis))
}

/// Such as `40 s` or `2 h 5 min`.
pub fn length(millis: i64) -> String {
    if millis < 60_000 {
        return format!("{} s", millis / 1_000);
    }
    let minutes = millis / 60_000;
    match (minutes / 1_440, minutes / 60 % 24, minutes % 60) {
        (0, 0, minutes) => format!("{minutes} min"),
        (0, hours, minutes) => format!("{hours} h {minutes} min"),
        (days, hours, _) => format!("{days} d {hours} h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;

    #[test]
    fn the_time_without_an_agent_is_explained() {
        let path = std::env::temp_dir().join(format!("pocketop-gap-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = Store::open(&path, &pocketop_config::History::default()).unwrap();
        let now = now();
        let messages = |store: &Store, uptime| {
            let events = started(store, now, uptime, Since::Unknown).into_iter();
            events.map(|event| event.message).collect::<Vec<_>>()
        };
        let start = "The agent started";
        assert_eq!(messages(&store, 60), [start], "the very first start");

        let agent = |time| {
            event(
                time,
                EventKind::Agent,
                Severity::Info,
                String::new(),
                "".into(),
            )
        };
        store.record_event(agent(now - 2 * HOUR));
        let rebooted = messages(&store, 60);
        assert_eq!(
            rebooted[0],
            "Nothing was recorded for 2 h 0 min: the machine was off or restarted"
        );
        let stopped = messages(&store, 24 * 3_600);
        assert!(stopped[0].ends_with("the agent was not running"));
        assert_eq!(stopped[1], start);

        store.record_event(agent(now - 5_000));
        assert_eq!(messages(&store, 60), [start], "only an update");

        let after = |since| {
            let events = started(&store, now, 60, since).into_iter();
            let events = events.map(|event| (event.severity, event.message));
            events.collect::<Vec<_>>()
        };
        let quiet = [(Severity::Info, start.to_owned())];
        assert_eq!(after(Since::Stopped), quiet);
        let last = "The last record was made 5 s before the agent started";
        for (since, severity, what) in [
            (
                Since::Down,
                Severity::Warning,
                "The machine went down without a clean shutdown",
            ),
            (
                Since::Killed,
                Severity::Warning,
                "The agent ended without being stopped, while the machine kept running",
            ),
            (
                Since::ShutDown,
                Severity::Info,
                "The machine restarted after a clean shutdown",
            ),
            (
                Since::Restarted,
                Severity::Info,
                "The machine restarted. It is not known whether it shut down cleanly",
            ),
        ] {
            let news = (severity, format!("{what}. {last}"));
            assert_eq!(after(since), [news, quiet[0].clone()]);
        }
        // Measurements count too, also without a list of processes.
        store.record(Sample {
            start: now - 12_000,
            end: now - 2_000,
            ..Sample::default()
        });
        let events = started(&store, now, 60, Since::Down);
        assert!(events[0].message.contains("was made 2 s before"));

        // The clock was set back.
        store.record_event(agent(now + HOUR));
        let events = started(&store, now, 60, Since::Down);
        assert!(events[0].message.ends_with("without a clean shutdown"));
        drop(store);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn without_a_database_there_is_a_reason() {
        let problems = Problems::default();
        let path = std::env::temp_dir().join("pocketop-no-such-directory/history.db");
        let history = History::start(
            path,
            &Config::default(),
            0,
            Since::Unknown,
            problems.clone(),
        );
        history.record(Sample::default());
        history.event(event(
            0,
            EventKind::Agent,
            Severity::Info,
            "".into(),
            "".into(),
        ));
        assert!(history.close(Duration::from_secs(30)));
        assert_eq!(problems.list().len(), 1);
    }

    #[tokio::test]
    async fn queries_wait_for_what_is_recorded() {
        let path = std::env::temp_dir().join(format!("pocketop-first-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let problems = Problems::default();
        let history = History::start(
            path.clone(),
            &Config::default(),
            0,
            Since::Unknown,
            problems,
        );
        let places = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
        let turn = || async { places.clone().acquire_owned().await.unwrap() };

        // The first query keeps the thread busy, until everything else is in the queue.
        let (go, wait) = channel::<()>();
        let slow = {
            let (history, turn) = (history.clone(), turn().await);
            tokio::spawn(async move {
                let busy = move |_: &Store| {
                    let _ = wait.recv();
                    Ok(())
                };
                history.ask(turn, busy).await
            })
        };
        tokio::task::yield_now().await;
        assert_eq!(places.available_permits(), 0);
        slow.abort();
        assert!(slow.await.is_err());
        assert_eq!(places.available_permits(), 0, "the query still runs");

        let all = TimeRange {
            from: 0,
            to: i64::MAX,
        };
        let other = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
        let second = other.acquire_owned().await.unwrap();
        let events = {
            let history = history.clone();
            tokio::spawn(async move { history.ask(second, move |s| s.events(all, &[], 9)).await })
        };
        tokio::task::yield_now().await;
        let late = event(
            now(),
            EventKind::Agent,
            Severity::Info,
            String::new(),
            "late".into(),
        );
        history.event(late);
        go.send(()).unwrap();
        let events = events.await.unwrap().unwrap();
        assert!(events.iter().any(|event| event.message == "late"));
        drop(turn().await);

        assert!(history.close(Duration::from_secs(30)));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn gaps_are_easy_to_read() {
        assert!(gap(5 * 60_000, "x").contains("for 5 min: x"));
        assert!(gap(125 * 60_000, "x").contains("for 2 h 5 min"));
        assert!(gap(50 * 3_600_000, "x").contains("for 2 d 2 h"));
    }
}
