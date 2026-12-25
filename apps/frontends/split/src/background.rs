//! Questions that take a moment, asked from threads of their own.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use kit::clock::{MINUTE, SECOND};
use kit::{Api, Archive, Event, Failure, LogLine, Part, ProcessDetails, Rule, Then, Usage};
use serde_json::json;

/// What came back.
pub enum Told {
    /// All rules after one was turned on or off.
    Rules(Result<Vec<Rule>, Failure>),
    Events(Vec<Event>),
    Details(u32, ProcessDetails),
    /// The last lines that a service wrote, newest first.
    Lines(String, Vec<LogLine>),
    /// What each program used in a part of the past, and what ran in the middle of it.
    Loose(Part, Vec<Then>),
}

/// The archive adds up services and containers for every column of History, see [`kit::Past::part`]. This
/// is what the programs used that belong to neither. It takes longer, so there are only so many parts.
const LOOKS: i64 = 12;
/// The archive has the processes about this often, so shorter parts say no more.
const LEAST: i64 = 30 * SECOND;

pub struct Background {
    api: Api,
    archive: Archive,
    tell: Sender<Told>,
    told: Receiver<Told>,
    /// The service whose lines were asked for, and when.
    lines: (String, i64),
    /// Milliseconds of each part, and the parts by their start, with the time when they were asked for.
    part: i64,
    parts: BTreeMap<i64, (i64, Option<Part>)>,
}

impl Background {
    pub fn new(api: &Api, archive: &Archive) -> Self {
        let (tell, told) = channel();
        Self {
            api: api.clone(),
            archive: archive.clone(),
            tell,
            told,
            lines: (String::new(), 0),
            part: 0,
            parts: BTreeMap::new(),
        }
    }

    pub fn poll(&self) -> Option<Told> {
        self.told.try_recv().ok()
    }

    fn run(&self, job: impl FnOnce(&Api, &Sender<Told>) + Send + 'static) {
        let (api, tell) = (self.api.clone(), self.tell.clone());
        thread::spawn(move || {
            job(&api, &tell);
            api.wake();
        });
    }

    pub fn switch_rule(&self, name: &str, is_on: bool) {
        let request = json!({"type": "switchRule", "name": name, "on": is_on});
        self.run(move |api, tell| {
            let switched = api.ask::<()>(request);
            let rules = switched.and_then(|()| api.ask(json!({"type": "alertRules"})));
            let _ = tell.send(Told::Rules(rules));
        });
    }

    /// Everything that happened, for the pages that show more than the last hours.
    pub fn ask_events(&self, from: i64, to: i64) {
        let range = json!({"from": from, "to": to});
        let request = json!({"type": "events", "range": range, "kinds": [], "limit": 1000});
        self.run(move |api, tell| {
            if let Ok(events) = api.ask(request) {
                let _ = tell.send(Told::Events(events));
            }
        });
    }

    pub fn ask_details(&self, pid: u32) {
        self.run(move |api, tell| {
            if let Ok(details) = api.ask(json!({"type": "processDetails", "pid": pid})) {
                let _ = tell.send(Told::Details(pid, details));
            }
        });
    }

    /// What a service wrote, for as long as somebody looks at it.
    pub fn need_lines(&mut self, service: &str, now: i64) {
        if self.lines.0 == service && now - self.lines.1 < MINUTE / 2 {
            return;
        }
        self.lines = (service.into(), now);
        let service = service.to_owned();
        self.run(move |api, tell| {
            let query = json!({"service": service, "after": null, "before": null, "limit": 60});
            let lines = api.ask::<Vec<LogLine>>(json!({"type": "logs", "query": query}));
            let mut lines = lines.unwrap_or_default();
            lines.reverse();
            let _ = tell.send(Told::Lines(service, lines));
        });
    }

    /// Asks for the parts of a window that are missing.
    pub fn need_loose(&mut self, from: i64, to: i64, now: i64) {
        let part = ((to - from) / LOOKS).max(LEAST);
        if part != self.part {
            self.part = part;
            self.parts.clear();
        }
        let far = part * LOOKS;
        self.parts
            .retain(|start, _| (from - far..=to + far).contains(start));
        let first = from.div_euclid(part) * part;
        let mut missing = Vec::new();
        for start in (first..to).step_by(part as usize) {
            let end = start + part;
            // The newest part is not over yet.
            let is_done = |asked: i64| asked > end + MINUTE || now - asked < part / 4;
            let known = self.parts.get(&start);
            if known.is_some_and(|known| is_done(known.0)) {
                continue;
            }
            let old = known.and_then(|known| known.1.clone());
            self.parts.insert(start, (now, old));
            missing.push((start, end.min(now)));
        }
        if missing.is_empty() {
            return;
        }
        let archive = self.archive.clone();
        self.run(move |api, tell| {
            let asked: Vec<_> = missing
                .into_iter()
                .map(|(from, to)| {
                    let range = json!({"from": from, "to": to});
                    let usage = json!({"type": "usage", "range": range, "by": "app", "app": null});
                    (from, to, api.call(usage))
                })
                .collect();
            for (from, to, usage) in asked {
                let Ok(groups) = usage.wait::<Vec<Usage>>() else {
                    return;
                };
                let moment = archive.moment(i64::midpoint(from, to)).unwrap_or_default();
                let part = Part { from, to, groups };
                if tell.send(Told::Loose(part, moment.processes)).is_err() {
                    return;
                }
            }
        });
    }

    pub fn put_loose(&mut self, part: Part) {
        if let Some(known) = self.parts.get_mut(&part.from) {
            known.1 = Some(part);
        }
    }

    pub fn loose(&self, time: i64) -> Option<&Part> {
        let start = time.div_euclid(self.part.max(1)) * self.part;
        self.parts.get(&start)?.1.as_ref()
    }

    /// The archive is another one now.
    pub fn forget(&mut self) {
        self.parts.clear();
    }
}
