//! Questions to drivers, which can take forever: when a graphics card fails, a call to its driver
//! may never return, and not even the system can end the thread that waits. So another thread asks,
//! and the collector goes on without the answer.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::Duration;

/// How long one answer may take.
const PATIENCE: Duration = Duration::from_secs(2);

type Answers<Q, A> = Box<dyn FnMut(Q) -> A>;

pub(crate) struct Aside<Q, A> {
    name: &'static str,
    /// Runs on the other thread, so what it opens stays there.
    start: fn() -> Answers<Q, A>,
    thread: Option<(Sender<Q>, Receiver<A>)>,
    /// The last question has no answer yet. There is only ever one, so threads do not pile up.
    waits: bool,
}

impl<Q: Send + 'static, A: Send + 'static> Aside<Q, A> {
    pub(crate) fn new(name: &'static str, start: fn() -> Answers<Q, A>) -> Self {
        Self {
            name,
            start,
            thread: None,
            waits: false,
        }
    }

    /// Nothing when there is no answer in time.
    pub(crate) fn ask(&mut self, question: Q) -> Option<A> {
        if let (true, Some((_, answers))) = (self.waits, &self.thread) {
            match answers.try_recv() {
                Err(TryRecvError::Empty) => return None,
                // Too old by now. But it works again.
                Ok(_) => {}
                Err(TryRecvError::Disconnected) => self.thread = None,
            }
        }
        self.waits = false;
        if self.thread.is_none() {
            self.thread = self.spawn();
        }
        let (questions, answers) = self.thread.as_ref()?;
        let answer = match questions.send(question) {
            Ok(()) => answers.recv_timeout(PATIENCE),
            Err(_) => Err(RecvTimeoutError::Disconnected),
        };
        match answer {
            Ok(answer) => return Some(answer),
            Err(RecvTimeoutError::Timeout) => self.waits = true,
            Err(RecvTimeoutError::Disconnected) => self.thread = None,
        }
        None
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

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
        };
        assert_eq!(answer, 8, "not the late answer to an old question");
        assert_eq!(STARTED.load(Ordering::SeqCst), 1);
    }
}
