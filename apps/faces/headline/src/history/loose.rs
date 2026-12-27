//! What each program used that belongs to no service and no container. For every column of a graph,
//! the archive adds up services and containers only, and says how much all others used together. This
//! divides it among them, in fewer and longer parts.

use std::collections::BTreeMap;

use kit::clock::MINUTE;
use kit::{Answer, Api, Past, Process, Then, Usage};
use serde_json::{Value, json};

use crate::model::{Gid, Model, Use, count, per_second};

/// Parts of a window.
const PARTS: i64 = 12;

#[derive(Default)]
pub struct Loose {
    /// The length of a part.
    long: i64,
    parts: BTreeMap<i64, Part>,
    asked: Vec<Question>,
}

struct Part {
    to: i64,
    groups: Vec<(Gid, Use)>,
}

struct Question {
    from: i64,
    to: i64,
    /// What ran then, which says who belongs to a service.
    moment: Answer,
    is_met: bool,
    usage: Answer,
}

impl Loose {
    /// Asks for what is missing. The parts are bound to the clock, so when the window moves on with the
    /// present, only the last ones are.
    pub fn need(&mut self, api: &Api, past: &Past) {
        let long = (past.width() / PARTS).max(MINUTE);
        if long != self.long {
            self.long = long;
            self.parts.clear();
            self.asked.clear();
        }
        let first = past.from.div_euclid(long) * long;
        for from in (first..past.to).step_by(long as usize) {
            let to = (from + long).min(past.now);
            // The part of the present grows, and does not have to be exact.
            let is_known = |part: &Part| part.to + long / 4 >= to;
            if self.parts.get(&from).is_some_and(is_known)
                || self.asked.iter().any(|question| question.from == from)
            {
                continue;
            }
            let range = json!({"from": from, "to": to.max(from + 1)});
            let middle = i64::midpoint(from, to);
            self.asked.push(Question {
                from,
                to,
                moment: api.call(json!({"type": "processesAt", "time": middle})),
                is_met: false,
                usage: api.call(json!({"type": "usage", "range": range, "by": "app", "app": null})),
            });
        }
    }

    /// Takes the answers that have arrived. True when a part is complete.
    pub fn woken(&mut self, model: &mut Model) -> bool {
        let before = self.asked.len();
        let parts = &mut self.parts;
        self.asked.retain_mut(|question| {
            if !question.is_met {
                let Some(moment) = question.moment.poll() else {
                    return true;
                };
                question.is_met = true;
                meet(model, moment.unwrap_or_default());
            }
            let Some(usage) = question.usage.poll() else {
                return true;
            };
            let usage = usage.unwrap_or_default();
            let all: Vec<Usage> = serde_json::from_value(usage).unwrap_or_default();
            let seconds = (question.to - question.from) as f64 / 1000.0;
            let mut groups = Vec::new();
            for used in all {
                if let Some(id) = model.of_loose(&used.name) {
                    count(&mut groups, id, &per_second(&used, seconds, model.cores));
                }
            }
            let to = question.to;
            parts.insert(question.from, Part { to, groups });
            false
        });
        self.asked.len() < before
    }

    pub fn at(&self, time: i64) -> &[(Gid, Use)] {
        let part = self
            .parts
            .get(&(time.div_euclid(self.long.max(1)) * self.long));
        part.map_or(&[], |part| &part.groups)
    }
}

fn meet(model: &mut Model, mut moment: Value) {
    let then: Vec<Then> = serde_json::from_value(moment["processes"].take()).unwrap_or_default();
    for then in then.into_iter().filter(|then| then.container.is_none()) {
        model.meet(&Process {
            pid: then.pid,
            parent: then.parent,
            name: then.name,
            service: then.service,
            ..Process::default()
        });
    }
}
