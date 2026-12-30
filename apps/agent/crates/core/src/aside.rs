//! Questions to drivers, which can take forever: when a graphics card fails, a call to its driver
//! may never return, and not even the system can end the thread that waits. So another thread asks,
//! and the collector goes on without the answer.

#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
#[cfg(target_os = "linux")]
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use crate::kept::Kept;

/// How long one answer may take.
pub(crate) const PATIENCE: Duration = Duration::from_secs(2);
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

/// The same for many things that can each hang, such as the mounts of disks. One thread asks about all
/// of them, because waking one costs more than most answers. When one hangs, that thread is left to
/// it, and another one goes on with the rest.
#[cfg(target_os = "linux")]
pub(crate) struct Many<K, Q, A> {
    name: &'static str,
    start: fn() -> Answers<Q, A>,
    thread: Option<ManyThread<Q, A>>,
    /// Those that have not answered yet, with their place in the round. Each one keeps a thread, and is
    /// not asked about again until it has.
    stuck: HashMap<K, (Arc<Round<A>>, usize)>,
}

#[cfg(target_os = "linux")]
type ManyThread<Q, A> = Sender<(Vec<Q>, Arc<Round<A>>)>;

/// The answers to all questions of one time. Whoever waits is only woken after the last one.
#[cfg(target_os = "linux")]
struct Round<A> {
    /// Each with the time that it took. Taken out by whoever asked.
    answers: Mutex<Vec<Option<(A, Duration)>>>,
    is_done: Condvar,
    /// One of them took too long, so nobody asks for those after it.
    is_over: AtomicBool,
}

#[cfg(target_os = "linux")]
impl<A> Round<A> {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            answers: Mutex::new(Vec::new()),
            is_done: Condvar::new(),
            is_over: AtomicBool::new(false),
        })
    }

    fn take(&self, place: usize) -> Option<(A, Duration)> {
        self.answers.lock().unwrap().get_mut(place)?.take()
    }

    fn has_answered(&self, place: usize) -> bool {
        self.answers.lock().unwrap().len() > place
    }

    /// Waits until there are this many answers, or none came for a while. Returns how many there are.
    fn wait(&self, count: usize) -> usize {
        let mut answers = self.answers.lock().unwrap();
        while answers.len() < count {
            let before = answers.len();
            let wait = self
                .is_done
                .wait_timeout_while(answers, PATIENCE, |answers| answers.len() < count);
            answers = wait.unwrap().0;
            if answers.len() == before {
                break;
            }
        }
        answers.len()
    }
}

#[cfg(target_os = "linux")]
impl<K, Q, A> Many<K, Q, A>
where
    K: Clone + Eq + std::hash::Hash,
    Q: Clone + Send + 'static,
    A: Send + 'static,
{
    pub(crate) fn new(name: &'static str, start: fn() -> Answers<Q, A>) -> Self {
        Self {
            name,
            start,
            thread: None,
            stuck: HashMap::new(),
        }
    }

    /// An answer for each question, in the same order, and how long it took. Nothing for those that do
    /// not answer in time. For those that are slow, the answer to the question before.
    pub(crate) fn ask(&mut self, questions: &[(K, Q)]) -> Vec<Option<(A, Duration)>> {
        /// More than this many that hang are only possible when something goes very wrong.
        const MOST_STUCK: usize = 16;

        // Whoever asks about something else in between does not free the thread.
        self.stuck.retain(|key, (round, place)| {
            !round.has_answered(*place) || questions.iter().any(|(asked, _)| asked == key)
        });
        let mut answers: Vec<_> = questions.iter().map(|_| None).collect();
        let mut open = Vec::new();
        for (index, (key, question)) in questions.iter().enumerate() {
            let answer = match self.stuck.get(key) {
                Some((round, place)) => match round.take(*place) {
                    Some(answer) => Some(answer),
                    None => continue,
                },
                None => None,
            };
            self.stuck.remove(key);
            match answer {
                // The next answer can take as long, so nobody waits for it.
                Some((answer, took)) if took >= PATIENCE => {
                    answers[index] = Some((answer, took));
                    let round = Round::new();
                    if let Some(thread) = self.spawn()
                        && thread.send((vec![question.clone()], round.clone())).is_ok()
                    {
                        self.stuck.insert(key.clone(), (round, 0));
                    }
                }
                _ => open.push(index),
            }
        }
        let mut open = &open[..];
        while !open.is_empty() && self.stuck.len() < MOST_STUCK {
            let Some(thread) = self.thread.take().or_else(|| self.spawn()) else {
                break;
            };
            let round = Round::new();
            let asked = open.iter().map(|index| questions[*index].1.clone());
            if thread.send((asked.collect(), round.clone())).is_err() {
                break;
            }
            let count = round.wait(open.len());
            for (place, index) in open.iter().enumerate().take(count) {
                answers[*index] = round.take(place);
            }
            if count == open.len() {
                self.thread = Some(thread);
                break;
            }
            // Nobody asks this thread any more, so it ends after this answer.
            round.is_over.store(true, Ordering::Relaxed);
            let (key, _) = &questions[open[count]];
            self.stuck.insert(key.clone(), (round, count));
            open = &open[count + 1..];
        }
        answers
    }

    fn spawn(&self) -> Option<ManyThread<Q, A>> {
        let (send, asked) = channel::<(Vec<Q>, Arc<Round<A>>)>();
        let start = self.start;
        let work = move || {
            let mut answer = start();
            for (questions, round) in asked {
                let last = questions.len();
                for (number, question) in (1..).zip(questions) {
                    let asked = Instant::now();
                    let answer = answer(question);
                    let answer = Some((answer, asked.elapsed()));
                    round.answers.lock().unwrap().push(answer);
                    if number == last {
                        round.is_done.notify_one();
                    }
                    if round.is_over.load(Ordering::Relaxed) {
                        return;
                    }
                }
            }
        };
        let thread = std::thread::Builder::new().name(self.name.into());
        thread.spawn(work).ok()?;
        Some(send)
    }
}

/// Reads files that ask a driver, such as the ones in /sys. They are asked by folder, so that one
/// driver that hangs does not hide what the others say.
#[cfg(target_os = "linux")]
pub(crate) struct Files(Many<InFolder, Wanted, Texts>);

/// A folder, and what kind of question it is. For each there can be one that hangs.
#[cfg(target_os = "linux")]
pub(crate) type InFolder = (PathBuf, &'static str);
/// A folder, and names of files in it.
#[cfg(target_os = "linux")]
type Wanted = (PathBuf, Vec<String>);

/// The content of each file that could be read and has any.
#[cfg(target_os = "linux")]
pub(crate) type Texts = HashMap<String, String>;

#[cfg(target_os = "linux")]
impl Default for Files {
    fn default() -> Self {
        Self(Many::new("drivers", || {
            let mut files: HashMap<PathBuf, Kept> = HashMap::new();
            let mut buffer = Vec::new();
            Box::new(move |(folder, names): Wanted| {
                let texts = names.into_iter().filter_map(|name| {
                    let path = folder.join(&name);
                    let file = files.entry(path);
                    let file = file.or_insert_with_key(|path| Kept::new(path));
                    let text = file.read(&mut buffer)?.trim_end();
                    (!text.is_empty()).then(|| (name, text.to_owned()))
                });
                let texts = texts.collect();
                files.retain(|_, file| file.is_open());
                texts
            })
        }))
    }
}

#[cfg(target_os = "linux")]
impl Files {
    /// Nothing for a driver that does not answer.
    pub(crate) fn read(&mut self, wanted: Vec<(InFolder, Vec<String>)>) -> Vec<Option<Texts>> {
        let wanted = wanted.into_iter().map(|(folder, names)| {
            let path = folder.0.clone();
            (folder, (path, names))
        });
        let answers = self.0.ask(&wanted.collect::<Vec<_>>()).into_iter();
        let in_time = |(texts, took)| (took < LATE).then_some(texts);
        answers.map(|answer| answer.and_then(in_time)).collect()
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

    #[cfg(target_os = "linux")]
    #[test]
    fn asking_about_another_thing_does_not_forget_the_one_that_hangs() {
        static HANGS: std::sync::Mutex<()> = std::sync::Mutex::new(());
        static STARTED: AtomicUsize = AtomicUsize::new(0);

        let mut cards = Many::new("cards", || {
            STARTED.fetch_add(1, Ordering::SeqCst);
            Box::new(|hangs: bool| {
                if hangs {
                    drop(HANGS.lock().unwrap());
                }
                hangs
            })
        });
        let hangs = HANGS.lock().unwrap();
        for _ in 0..20 {
            assert!(cards.ask(&[("stuck", true)])[0].is_none());
            assert!(cards.ask(&[("fine", false)])[0].is_some());
        }
        assert_eq!(STARTED.load(Ordering::SeqCst), 2, "one is stuck, one works");

        drop(hangs);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !cards.stuck.is_empty() {
            assert!(Instant::now() < deadline);
            cards.ask(&[("fine", false)]);
        }
    }
}
