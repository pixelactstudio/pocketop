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
/// The same for a driver that needed longer the last time. Then that answer has to do.
const SHORT: Duration = Duration::from_millis(100);
/// An answer that took longer than this says nothing about now.
const LATE: Duration = Duration::from_secs(15);

pub(crate) type Answers<Q, A> = Box<dyn FnMut(Q) -> A>;

/// For one question that is asked again and again, because an answer can come after the next one was
/// asked.
pub(crate) struct Aside<Q, A> {
    name: &'static str,
    /// Runs on the other thread, so what it opens stays there.
    start: fn() -> Answers<Q, A>,
    thread: Option<Thread<Q, A>>,
    /// The last question has no answer yet. There is only ever one, so threads do not pile up.
    waits: bool,
}

/// Each answer comes with the time that it took.
type Thread<Q, A> = (Sender<Q>, Receiver<(A, Duration)>);

impl<Q: Send + 'static, A: Send + 'static> Aside<Q, A> {
    pub(crate) fn new(name: &'static str, start: fn() -> Answers<Q, A>) -> Self {
        Self {
            name,
            start,
            thread: None,
            waits: false,
        }
    }

    /// Nothing when there is no answer in time. When the driver is slow, the answer to the question
    /// before.
    pub(crate) fn ask(&mut self, question: Q) -> Option<A> {
        let mut late = None;
        let mut patience = PATIENCE;
        if let (true, Some((_, answers))) = (self.waits, &self.thread) {
            match answers.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok((answer, took)) => {
                    late = (took < LATE).then_some(answer);
                    if took >= PATIENCE {
                        patience = SHORT;
                    }
                }
                Err(TryRecvError::Disconnected) => self.thread = None,
            }
        }
        self.waits = false;
        if self.thread.is_none() {
            self.thread = self.spawn();
        }
        let (questions, answers) = self.thread.as_ref()?;
        if questions.send(question).is_err() {
            self.thread = None;
            return late;
        }
        match answers.recv_timeout(patience) {
            Ok((answer, _)) => return Some(answer),
            Err(RecvTimeoutError::Timeout) => self.waits = true,
            Err(RecvTimeoutError::Disconnected) => self.thread = None,
        }
        late
    }

    fn spawn(&self) -> Option<Thread<Q, A>> {
        let (questions, asked) = channel();
        let (send, answers) = channel();
        let start = self.start;
        let work = move || {
            let mut answer = start();
            for question in asked {
                let asked = Instant::now();
                let answer = answer(question);
                if send.send((answer, asked.elapsed())).is_err() {
                    break;
                }
            }
        };
        let thread = std::thread::Builder::new().name(self.name.into());
        thread.spawn(work).ok()?;
        Some((questions, answers))
    }
}

/// Reads files that ask a driver, such as the ones in sysfs. Each kind of question about a folder has
/// a thread of its own, so that one driver that hangs does not hide what the others say.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub(crate) struct Files {
    drivers: HashMap<(PathBuf, &'static str), Driver>,
}

#[cfg(target_os = "linux")]
struct Driver {
    files: Aside<(PathBuf, Vec<String>), Texts>,
    /// What the driver calls its sensors, from the last answer.
    labels: Texts,
}

/// The content of each file that could be read and has any.
#[cfg(target_os = "linux")]
pub(crate) type Texts = HashMap<String, String>;

#[cfg(target_os = "linux")]
impl Files {
    /// When the driver does not answer, only the labels are left.
    pub(crate) fn read(&mut self, folder: &Path, kind: &'static str, names: Vec<String>) -> Texts {
        let key = (folder.to_owned(), kind);
        if !self.drivers.contains_key(&key) {
            self.drivers.retain(|(folder, _), _| folder.exists());
        }
        let start = || -> Answers<(PathBuf, Vec<String>), Texts> {
            Box::new(|(folder, names)| {
                let texts = names.into_iter().filter_map(|name| {
                    let text = std::fs::read_to_string(folder.join(&name)).ok()?;
                    let text = text.trim_end();
                    (!text.is_empty()).then(|| (name, text.to_owned()))
                });
                texts.collect()
            })
        };
        let driver = self.drivers.entry(key).or_insert_with(|| Driver {
            files: Aside::new("driver", start),
            labels: Texts::new(),
        });
        let Some(texts) = driver.files.ask((folder.to_owned(), names)) else {
            return driver.labels.clone();
        };
        driver.labels.clone_from(&texts);
        driver.labels.retain(|name, _| name.ends_with("_label"));
        texts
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
        let deadline = Instant::now() + Duration::from_secs(10);
        let answer = loop {
            if let Some(answer) = driver.ask(4) {
                break answer;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        };
        // 4 only when even this machine is slow.
        assert!([8, 4].contains(&answer), "{answer}");
        assert_eq!(STARTED.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_slow_driver_still_delivers_and_one_hiccup_is_soon_forgotten() {
        /// Takes this long for its first answers.
        const SLOW: Duration = Duration::from_millis(2_300);

        let mut driver = Aside::new("driver", || {
            Box::new(|number: u32| {
                if number < 3 {
                    std::thread::sleep(SLOW);
                }
                number
            })
        });
        assert_eq!(driver.ask(1), None);
        std::thread::sleep(SLOW);
        assert_eq!(driver.ask(2), Some(1), "late, but better than nothing");
        std::thread::sleep(SLOW * 2);
        // It is fast again. Only when this machine is slow, the answer to 2 comes first.
        assert!([Some(3), Some(2)].contains(&driver.ask(3)));
        assert_eq!(driver.ask(4), Some(4));
    }
}
