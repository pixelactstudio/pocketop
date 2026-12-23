//! Questions to the agent. The interface never waits for an answer: it shows the last one until
//! the next one is there.

use pocketop_core::Needs;
use pocketop_core::protocol::Request;

/// For the thread that has the data.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Watch(Needs),
    Call(u32, Request),
}

#[derive(Default)]
pub struct Outbox {
    last: u32,
    pub asks: Vec<Ask>,
}

impl Outbox {
    /// Asks once, and returns the number that the answer will have.
    pub fn call(&mut self, request: Request) -> u32 {
        self.last = self.last.wrapping_add(1);
        self.asks.push(Ask::Call(self.last, request));
        self.last
    }
}

/// One kind of question. Only one is on its way at a time, so moving through a year of history
/// does not pile up work for the agent.
pub struct Lookup<T> {
    question: Option<Request>,
    waiting: Option<u32>,
    pub answer: Option<T>,
    pub problem: Option<String>,
}

impl<T> Default for Lookup<T> {
    fn default() -> Self {
        Self {
            question: None,
            waiting: None,
            answer: None,
            problem: None,
        }
    }
}

impl<T> Lookup<T> {
    /// Call this with what the screen needs as often as you like.
    pub fn ask(&mut self, question: Request, outbox: &mut Outbox) {
        if self.waiting.is_none() && self.question.as_ref() != Some(&question) {
            self.waiting = Some(outbox.call(question.clone()));
            self.question = Some(question);
        }
    }

    /// Returns whether the reply was for this one.
    pub fn settle(&mut self, id: u32, answer: Result<T, String>) -> bool {
        if self.waiting != Some(id) {
            return false;
        }
        self.waiting = None;
        match answer {
            Ok(answer) => {
                self.answer = Some(answer);
                self.problem = None;
            }
            Err(problem) => {
                // The last answer is for another question, and there will be no new one.
                self.answer = None;
                self.problem = Some(problem);
            }
        }
        true
    }

    pub fn is_for(&self, id: u32) -> bool {
        self.waiting == Some(id)
    }

    /// Asks the same question again.
    pub fn refresh(&mut self) {
        self.question = None;
    }

    /// The agent is gone, or another one is there. Ask again.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_the_newest_question_once_the_last_one_is_answered() {
        let mut outbox = Outbox::default();
        let mut lookup = Lookup::default();
        let at = |time| Request::ProcessesAt { time };
        for time in [1, 1, 2, 3] {
            lookup.ask(at(time), &mut outbox);
        }
        assert_eq!(outbox.asks, [Ask::Call(1, at(1))]);
        assert!(!lookup.settle(9, Ok("other")));
        assert!(lookup.settle(1, Ok("one")));
        lookup.ask(at(3), &mut outbox);
        lookup.ask(at(3), &mut outbox);
        assert_eq!(outbox.asks[1..], [Ask::Call(2, at(3))]);
        assert_eq!(lookup.answer, Some("one"), "still there while it waits");
        lookup.settle(2, Err("broken".into()));
        lookup.ask(at(3), &mut outbox);
        assert_eq!(outbox.asks.len(), 2, "does not repeat what failed");
        assert_eq!(lookup.answer, None);
        assert_eq!(lookup.problem.as_deref(), Some("broken"));
    }
}
