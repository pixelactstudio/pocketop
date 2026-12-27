//! Questions to drivers, which can take forever: when a graphics card fails, a call to its driver
//! may never return, and not even the system can end the thread that waits. So another thread asks,
//! and the collector goes on without the answer.

#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

/// How long one answer may take.
const PATIENCE: Duration = Duration::from_secs(2);
/// A late answer still counts for this long.
const LATE: Duration = Duration::from_secs(15);

pub(crate) type Answers<Q, A> = Box<dyn FnMut(Q) -> A>;

pub(crate) struct Aside<Q, A> {
    name: &'static str,
    /// Runs on the other thread, so what it opens stays there.
    start: fn() -> Answers<Q, A>,
    thread: Option<(Sender<Q>, Receiver<A>)>,
    /// When the question was asked that has no answer yet. There is only ever one, so threads do
    /// not pile up.
    waits_since: Option<Instant>,
}

impl<Q: Send + 'static, A: Send + 'static> Aside<Q, A> {
    pub(crate) fn new(name: &'static str, start: fn() -> Answers<Q, A>) -> Self {
        Self {
            name,
            start,
            thread: None,
            waits_since: None,
        }
    }

    /// Nothing when there is no answer in time. When the driver is slow, this is the answer to the
    /// question before.
    pub(crate) fn ask(&mut self, question: Q) -> Option<A> {
        let mut late = None;
        if let (Some(asked), Some((_, answers))) = (self.waits_since, &self.thread) {
            match answers.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(answer) => late = (asked.elapsed() < LATE).then_some(answer),
                Err(TryRecvError::Disconnected) => self.thread = None,
            }
        }
        if self.thread.is_none() {
            self.thread = self.spawn();
        }
        let (questions, answers) = self.thread.as_ref()?;
        self.waits_since = Some(Instant::now());
        if questions.send(question).is_err() {
            self.thread = None;
            return None;
        }
        // Slow, but it works. The next answer can take as long, so use this one.
        if late.is_some() {
            return late;
        }
        match answers.recv_timeout(PATIENCE) {
            Ok(answer) => {
                self.waits_since = None;
                Some(answer)
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => {
                self.thread = None;
                None
            }
        }
    }

    fn spawn(&self) -> Option<(Sender<Q>, Receiver<A>)> {
        let (questions, asked) = channel();
        let (send, answers) = channel();
        let start = self.start;
        let work = move || {
            let mut answer = start();
            for question in asked {
                if send.send(answer(question)).is_err() {
                    break;
                }
            }
        };
        let thread = std::thread::Builder::new().name(self.name.into());
        thread.spawn(work).ok()?;
        Some((questions, answers))
    }
}

/// Reads files that ask a driver, such as the ones in sysfs. Each folder has a thread of its own,
/// so that one driver that hangs does not hide what the others say.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub(crate) struct Files {
    folders: HashMap<PathBuf, Aside<(PathBuf, Vec<String>), Texts>>,
}

/// The content of each file that could be read and has any.
#[cfg(target_os = "linux")]
pub(crate) type Texts = HashMap<String, String>;

#[cfg(target_os = "linux")]
impl Files {
    pub(crate) fn read(&mut self, folder: &Path, names: Vec<String>) -> Texts {
        if names.is_empty() {
            return Texts::new();
        }
        if !self.folders.contains_key(folder) {
            self.folders.retain(|folder, _| folder.exists());
        }
        let start = || -> Answers<(PathBuf, Vec<String>), Texts> {
            Box::new(|(folder, names)| {
                let texts = names.into_iter().filter_map(|name| {
                    let text = std::fs::read_to_string(folder.join(&name)).ok()?;
                    let text = text.trim();
                    (!text.is_empty()).then(|| (name, text.to_owned()))
                });
                texts.collect()
            })
        };
        let driver = self
            .folders
            .entry(folder.to_owned())
            .or_insert_with(|| Aside::new("driver", start));
        driver.ask((folder.to_owned(), names)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn a_driver_that_hangs_does_not_stop_the_collector() {
        static HANGS: std::sync::Mutex<()> = std::sync::Mutex::new(());
        static STARTED: AtomicUsize = AtomicUsize::new(0);

        let mut driver = Aside::new("driver", || {
            STARTED.fetch_add(1, Ordering::SeqCst);
            Box::new(|number: u32| {
                drop(HANGS.lock().unwrap());
                number * 2
            })
        });
        assert_eq!(driver.ask(1), Some(2));

        // The first question after it hangs waits for a while, and the others do not.
        let hangs = HANGS.lock().unwrap();
        assert_eq!(driver.ask(2), None);
        let asked = Instant::now();
        for _ in 0..1_000 {
            assert_eq!(driver.ask(3), None);
        }
        assert!(asked.elapsed() < PATIENCE, "it only waits once");

        drop(hangs);
        let mut ask = |question| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(answer) = driver.ask(question) {
                    return answer;
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        assert_eq!(ask(4), 4, "the late answer to the first question");
        assert_eq!(ask(5), 8);
        assert_eq!(STARTED.load(Ordering::SeqCst), 1);
    }
}
