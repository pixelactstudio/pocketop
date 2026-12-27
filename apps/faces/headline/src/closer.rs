//! What Pocketop says about one thing when one looks at it: the folder and the connections of a process,
//! what a service wrote to the log, and what happened to it or around it.

use kit::clock::{DAY, HOUR, SECOND};
use kit::{Answer, Api, Event, LogLine, ProcessDetails};
use serde_json::{Value, from_value, json};

/// More lines and events than have room.
const MOST: usize = 200;
/// So often one asks again, for as long as one looks at it.
const FRESH: i64 = 30 * SECOND;

/// What one wants to know. Everything is optional.
#[derive(Default, PartialEq, Clone)]
pub struct Subject {
    pub pid: Option<u32>,
    /// The full name of a service.
    pub service: Option<String>,
    pub events: Option<Events>,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Events {
    /// Those of one kind in the last month.
    Lately(&'static str),
    /// All in the hours around a time.
    Around(i64),
}

/// What was refused is left out, such as the details of a process that belongs to somebody else.
#[derive(Default)]
pub struct Found {
    pub details: Option<ProcessDetails>,
    /// Oldest first.
    pub log: Vec<LogLine>,
    /// Newest first.
    pub events: Vec<Event>,
}

#[derive(Default)]
pub struct Closer {
    /// Whom the answers are about.
    pub subject: Subject,
    /// When the answers came, of which `found` is made.
    answered: Option<i64>,
    asked: Option<Asked>,
    pub found: Found,
}

struct Asked {
    subject: Subject,
    time: i64,
    details: Option<Answer>,
    log: Option<Answer>,
    events: Option<Answer>,
    found: Found,
}

impl Closer {
    /// Call it when this is on the screen. Does not ask before the last question has its answer: who runs
    /// through a long list does not start a search in the log for every row.
    pub fn need(&mut self, api: &Api, now: i64, subject: Subject) {
        if subject != self.subject {
            self.subject = subject;
            self.found = Found::default();
            self.answered = None;
        }
        if self.subject == Subject::default() {
            // There is nothing to ask, and nothing to wait for.
            self.answered = Some(now);
        }
        let is_old = self.answered.is_none_or(|time| now - time > FRESH);
        if is_old && self.asked.is_none() {
            self.asked = Some(Asked::new(api, now, self.subject.clone()));
        }
    }

    /// Nothing is known yet, which is not the same as that there is nothing.
    pub fn is_waiting(&self) -> bool {
        self.answered.is_none()
    }

    /// Takes the answers that have arrived. True when they are complete.
    pub fn woken(&mut self) -> bool {
        if !self.asked.as_mut().is_some_and(Asked::is_complete) {
            return false;
        }
        if let Some(asked) = self.asked.take()
            && asked.subject == self.subject
        {
            self.found = asked.found;
            self.answered = Some(asked.time);
        }
        true
    }
}

impl Asked {
    fn new(api: &Api, now: i64, subject: Subject) -> Self {
        let details = |pid| api.call(json!({"type": "processDetails", "pid": pid}));
        let log = |service: &String| {
            let query = json!({"service": service, "after": null, "before": null, "limit": MOST});
            api.call(json!({"type": "logs", "query": query}))
        };
        let events = |events: Events| {
            let (from, to, kinds) = match events {
                Events::Lately(kind) => (now - 30 * DAY, now, vec![kind]),
                Events::Around(time) => (time - 6 * HOUR, time + 6 * HOUR, Vec::new()),
            };
            let range = json!({"from": from, "to": to});
            api.call(json!({"type": "events", "range": range, "kinds": kinds, "limit": MOST}))
        };
        Self {
            details: subject.pid.map(details),
            log: subject.service.as_ref().map(log),
            events: subject.events.map(events),
            subject,
            time: now,
            found: Found::default(),
        }
    }

    fn is_complete(&mut self) -> bool {
        if let Some(details) = take(&mut self.details) {
            self.found.details = from_value(details).ok();
        }
        if let Some(log) = take(&mut self.log) {
            self.found.log = from_value(log).unwrap_or_default();
        }
        if let Some(events) = take(&mut self.events) {
            self.found.events = from_value(events).unwrap_or_default();
            if let Some(Events::Lately(kind)) = self.subject.events {
                self.found.events.retain(|event| event.kind == kind);
            }
        }
        self.details.is_none() && self.log.is_none() && self.events.is_none()
    }
}

/// The answer, when it is there. It is not waited for again.
fn take(asked: &mut Option<Answer>) -> Option<Value> {
    let result = asked.as_ref()?.poll()?;
    *asked = None;
    result.ok()
}
