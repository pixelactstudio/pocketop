//! Follows the conditions over time and decides what is worth a message.

use std::collections::{BTreeMap, HashSet};
use std::iter::repeat;
use std::mem;
use std::path::Path;

use pocketop_config::{Config, Recovery, Rule};
use pocketop_core::protocol::Alert;
use pocketop_core::{Event, EventKind, Needs, Severity};
use serde::{Deserialize, Serialize};

use crate::condition::{Condition, Part, Quantity, What};
use crate::keep::Keep;
use crate::time::{self, QuietHours};
use crate::view::{self, Look, Single, View, same};
use crate::{Changes, Notification, Observation, text};

const MINUTE: i64 = 60_000;
/// What can be filled in to `message` and `recovery`.
pub const MESSAGE_NAMES: [&str; 2] = ["subject", "value"];
/// How long a disk or sensor can be missing before its alert ends.
const GONE: i64 = 10 * MINUTE;
/// How long something that was not running when the agent started gets to start.
const GRACE: i64 = 5 * MINUTE;
const DEFAULT_COOLDOWN: i64 = 60 * MINUTE;

pub struct Engine {
    rules: Vec<Active>,
    single: Single,
    /// When each part was last read, and how long a gap can be before it counts as a break.
    clocks: [(Option<i64>, i64); 4],
    /// Goes out with the next evaluation.
    leftover: Vec<Event>,
    file: Option<Keep>,
    minute: fn(i64) -> u16,
}

struct Active {
    rule: Rule,
    condition: Condition,
    severity: Severity,
    quiet_hours: Option<QuietHours>,
    to: Vec<String>,
    states: BTreeMap<String, State>,
}

/// Where one alert stands. A rule about all disks has one for each disk.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct State {
    /// Milliseconds the condition has held. Added up from the time between readings, so neither
    /// a jump of the clock nor a night in standby counts.
    #[serde(skip)]
    held: Option<i64>,
    /// Milliseconds since it last held.
    #[serde(skip)]
    away: i64,
    /// The process or service was running at some time.
    #[serde(skip)]
    seen: bool,
    firing: Option<Firing>,
    /// The receivers think it is firing.
    told: bool,
    /// The recovery message, while it waits for the end of the quiet hours.
    recovery: Option<Notification>,
    /// When it was last sent, until the cooldown is over.
    sent: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Firing {
    since: i64,
    message: String,
}

/// One state on disk. The condition is part of it, because the state of another one says nothing.
#[derive(Serialize, Deserialize)]
struct Saved {
    rule: String,
    when: String,
    subject: String,
    state: State,
}

impl Engine {
    /// The config must have passed [`crate::check`]. Forgets everything when it ends: see
    /// [`Engine::open`].
    pub fn new(config: &Config) -> Self {
        let mut engine = Self {
            rules: Vec::new(),
            single: Single::new(),
            clocks: [(None, 0); 4],
            leftover: Vec::new(),
            file: None,
            minute: time::minute,
        };
        engine.set_config(config);
        engine
    }

    /// Keeps the alerts in a file, so those that are firing are not announced again after a
    /// restart, and those that ended meanwhile get their recovery message.
    pub fn open(config: &Config, state_dir: &Path) -> Self {
        let mut engine = Self::new(config);
        let (file, saved) = Keep::open(state_dir.join("alerts.json"));
        engine.adopt(saved);
        engine.file = Some(file);
        engine
    }

    /// Takes over changed rules. Alerts of rules that did not change stay as they are.
    pub fn set_config(&mut self, config: &Config) {
        let states = self.take_states();
        self.rules = crate::rules(config)
            .into_iter()
            .map(|(rule, condition, _)| Active::new(rule, condition, config))
            .collect();
        self.adopt(states);
        let sampling = &config.sampling;
        // Everything but the readings comes with the processes.
        let intervals = std::iter::once(sampling.system).chain(repeat(sampling.processes));
        for ((_, longest), interval) in self.clocks.iter_mut().zip(intervals) {
            *longest = (interval.millis() * 3).max(MINUTE);
        }
    }

    fn take_states(&mut self) -> Vec<Saved> {
        let mut saved = Vec::new();
        for active in &mut self.rules {
            for (subject, state) in mem::take(&mut active.states) {
                saved.push(Saved {
                    rule: active.rule.name.clone(),
                    when: active.rule.when.clone(),
                    subject,
                    state,
                });
            }
        }
        saved
    }

    fn adopt(&mut self, states: Vec<Saved>) {
        for saved in states {
            let active = self.rules.iter_mut().find(|active| {
                active.rule.name == saved.rule
                    && active.rule.when == saved.when
                    && !active.leaves_out(&saved.subject)
            });
            if let Some(active) = active {
                active.states.insert(saved.subject, saved.state);
            } else if let Some(firing) = saved.state.firing {
                self.leftover.push(Event {
                    // Set when it goes out.
                    time: 0,
                    kind: EventKind::AlertResolved,
                    severity: Severity::Info,
                    subject: saved.rule,
                    message: format!("{} (the rule was changed or removed)", firing.message),
                    about: about(&saved.subject),
                });
            }
        }
    }

    /// What has to be collected for the rules, beyond what is recorded anyway.
    pub fn needs(&self) -> Needs {
        let mut all = Needs::default();
        for active in &self.rules {
            let needs = active.condition.needs();
            all.cpu |= needs.cpu;
            all.memory |= needs.memory;
            all.disks |= needs.disks;
            all.networks |= needs.networks;
            all.temperatures |= needs.temperatures;
            all.batteries |= needs.batteries;
            all.gpus |= needs.gpus;
            all.processes |= needs.processes;
            all.services |= needs.services;
            all.containers |= needs.containers;
            all.fans |= needs.fans;
        }
        all
    }

    pub fn evaluate(&mut self, now: i64, observation: Observation) -> Changes {
        if let Some(readings) = observation.readings {
            self.single = view::single(readings);
        }
        let view = View::new(observation, &self.single);
        let mut steps = [None; 4];
        for part in [
            Part::Readings,
            Part::Processes,
            Part::Services,
            Part::Containers,
        ] {
            if view.has(part) {
                let (last, longest) = &mut self.clocks[part as usize];
                let passed = last.replace(now).map(|last| now - last);
                steps[part as usize] = passed.filter(|passed| (0..=*longest).contains(passed));
            }
        }
        // The system looks for its time zone each time.
        let has_quiet_hours = self.rules.iter().any(|active| active.quiet_hours.is_some());
        let minute = if has_quiet_hours {
            (self.minute)(now)
        } else {
            0
        };
        let mut changes = Changes {
            events: mem::take(&mut self.leftover),
            notifications: Vec::new(),
        };
        for event in &mut changes.events {
            event.time = now;
        }
        for active in &mut self.rules {
            let part = active.condition.part();
            if view.has(part) {
                active.look(now, steps[part as usize], &view, &mut changes);
            }
            active.send(now, minute, &view, &mut changes);
        }
        self.save();
        changes
    }

    fn save(&mut self) {
        let Some(file) = &mut self.file else {
            return;
        };
        let mut saved = Vec::new();
        for active in &self.rules {
            for (subject, state) in &active.states {
                if state.firing.is_some() || state.told || state.sent.is_some() {
                    saved.push(Saved {
                        rule: active.rule.name.clone(),
                        when: active.rule.when.clone(),
                        subject: subject.clone(),
                        state: state.clone(),
                    });
                }
            }
        }
        file.save(&saved);
    }

    /// The worst first, then the latest.
    pub fn firing(&self) -> Vec<Alert> {
        let mut alerts: Vec<_> = self
            .rules
            .iter()
            .flat_map(|active| {
                let firing = |(subject, state): (&String, &State)| {
                    Some(active.alert(subject, state.firing.as_ref()?))
                };
                active.states.iter().filter_map(firing)
            })
            .collect();
        alerts.sort_by_key(|alert| std::cmp::Reverse((alert.severity, alert.since)));
        alerts
    }
}

/// Nothing for an alert about the machine itself.
fn about(subject: &str) -> Option<String> {
    (!subject.is_empty()).then(|| subject.to_owned())
}

/// Names of the receivers that a rule goes to.
pub fn receivers_of(rule: &Rule, config: &Config) -> Vec<String> {
    let routes = &config.alerting.routes;
    let route = match crate::severity(rule) {
        Severity::Info => &routes.info,
        Severity::Warning => &routes.warning,
        Severity::Critical => &routes.critical,
    };
    let mut to = match rule.notify.as_ref().or(route.as_ref()) {
        Some(names) => names.clone(),
        None => config.receivers.keys().cloned().collect(),
    };
    let mut known = HashSet::new();
    to.retain(|name| known.insert(name.clone()));
    to
}

impl Active {
    fn new(rule: Rule, condition: Condition, config: &Config) -> Self {
        let severity = crate::severity(&rule);
        let quiet_hours = rule.quiet_hours.as_ref();
        let quiet_hours = quiet_hours.or(config.alerting.quiet_hours.as_ref());
        Self {
            quiet_hours: quiet_hours
                .filter(|_| severity != Severity::Critical)
                .and_then(|hours| hours.parse().ok()),
            to: receivers_of(&rule, config),
            rule,
            condition,
            severity,
            states: BTreeMap::new(),
        }
    }

    fn leaves_out(&self, subject: &str) -> bool {
        let first = self.condition.first_of(subject);
        let mut except = self.rule.except.iter();
        except.any(|name| same(name, subject) || same(name, first))
    }

    /// How long the condition must hold.
    fn lasting(&self) -> i64 {
        // Without a wait, every restart of a service would be an alert.
        let default = if self.condition.is_stopped() {
            MINUTE
        } else {
            0
        };
        self.rule.lasting.map_or(default, |period| period.millis())
    }

    /// Follows the condition. `step` is the time since the last look, or nothing after a break:
    /// the start of the agent, standby, or a jump of the clock.
    fn look(&mut self, now: i64, step: Option<i64>, view: &View, changes: &mut Changes) {
        if step.is_none() {
            for state in self.states.values_mut() {
                state.held = None;
            }
        }
        let mut looks: BTreeMap<String, Look> = BTreeMap::new();
        for (subject, look) in view.look(&self.condition) {
            let is_news = look == Look::Holds || self.condition.is_stopped();
            if (is_news || self.states.contains_key(subject)) && !self.leaves_out(subject) {
                looks.insert(subject.to_owned(), look);
            }
        }
        // The list of processes or services is complete, so what is not in it is over. A disk or
        // sensor that is missing might come back.
        let missing = match self.condition.part() {
            Part::Readings => Look::Unknown,
            Part::Processes | Part::Services | Part::Containers => Look::Clear,
        };
        for subject in self.states.keys() {
            if !looks.contains_key(subject) {
                looks.insert(subject.clone(), missing);
            }
        }
        for (subject, look) in looks {
            self.follow(now, step.unwrap_or(0), &subject, look, view, changes);
        }
    }

    fn follow(
        &mut self,
        now: i64,
        step: i64,
        subject: &str,
        look: Look,
        view: &View,
        changes: &mut Changes,
    ) {
        let lasting = self.lasting();
        let mut state = self.states.remove(subject).unwrap_or_default();
        if look == Look::Holds {
            state.away = 0;
            let held = state.held.map_or(0, |held| held + step);
            state.held = Some(held);
            let is_new = self.condition.is_stopped() && !state.seen;
            let wait = if is_new { lasting.max(GRACE) } else { lasting };
            if state.firing.is_none() && held >= wait {
                let message = self.message(view, subject);
                changes
                    .events
                    .push(self.event(now, false, subject, &message));
                state.firing = Some(Firing {
                    since: now - held,
                    message,
                });
                // If the receivers still think it is firing, they are right again.
                state.recovery = None;
            }
        } else {
            state.away += step;
            state.seen |= look == Look::Clear;
            let is_over = match (look, &state.firing) {
                (Look::Unknown, _) => state.away >= GONE,
                // Ends only after a while, so a value that hovers around the limit is one alert.
                (_, Some(_)) => state.away >= lasting.clamp(MINUTE, 5 * MINUTE),
                // A short dip does not start a long wait over.
                (_, None) => state.away > (lasting / 10).min(5 * MINUTE),
            };
            if is_over {
                state.held = None;
                if let Some(firing) = state.firing.take() {
                    let message = self.recovery(view, subject);
                    changes
                        .events
                        .push(self.event(now, true, subject, &message));
                    if state.told && self.rule.recovery != Some(Recovery::Send(false)) {
                        state.recovery = Some(Notification {
                            to: Vec::new(),
                            alert: Alert {
                                message,
                                ..self.alert(subject, &firing)
                            },
                            resolved: true,
                            time: now,
                        });
                    } else {
                        state.told = false;
                    }
                }
            }
        }
        self.states.insert(subject.to_owned(), state);
    }

    /// Tells the receivers what they do not know yet, unless they want to be left alone.
    fn send(&mut self, now: i64, minute: u16, view: &View, changes: &mut Changes) {
        let cooldown = self.rule.cooldown;
        let cooldown = cooldown.map_or(DEFAULT_COOLDOWN, |period| period.millis());
        let is_quiet = self.quiet_hours.is_some_and(|hours| hours.contains(minute));
        for (subject, mut state) in mem::take(&mut self.states) {
            // The clock can go back. Nothing happened in the future.
            state.sent = state.sent.map(|sent| sent.min(now));
            state.sent = state
                .sent
                .filter(|sent| now.saturating_sub(*sent) < cooldown);
            if let Some(firing) = &mut state.firing {
                firing.since = firing.since.min(now);
            }
            if self.to.is_empty() {
                state.recovery = None;
                state.told = false;
            } else if !is_quiet {
                if let Some(mut recovery) = state.recovery.take() {
                    recovery.to.clone_from(&self.to);
                    changes.notifications.push(recovery);
                    state.told = false;
                } else if let Some(firing) = &mut state.firing
                    && !state.told
                    && state.sent.is_none()
                {
                    // It may have waited for hours, so say how things are now.
                    if state.away == 0 && view.has(self.condition.part()) {
                        firing.message = self.message(view, &subject);
                    }
                    changes.notifications.push(Notification {
                        to: self.to.clone(),
                        alert: self.alert(&subject, firing),
                        resolved: false,
                        time: now,
                    });
                    state.told = true;
                    state.sent = Some(now);
                }
            }
            let is_needed = state.held.is_some()
                || state.firing.is_some()
                || state.told
                || state.sent.is_some()
                || self.condition.is_stopped();
            if is_needed {
                self.states.insert(subject, state);
            }
        }
    }

    fn alert(&self, subject: &str, firing: &Firing) -> Alert {
        Alert {
            rule: self.rule.name.clone(),
            subject: subject.to_owned(),
            severity: self.severity,
            message: firing.message.clone(),
            since: firing.since,
        }
    }

    fn event(&self, time: i64, resolved: bool, subject: &str, message: &str) -> Event {
        Event {
            time,
            kind: if resolved {
                EventKind::AlertResolved
            } else {
                EventKind::AlertFiring
            },
            severity: self.severity,
            subject: self.rule.name.clone(),
            message: message.to_owned(),
            about: about(subject),
        }
    }

    fn message(&self, view: &View, subject: &str) -> String {
        self.text(self.rule.message.as_deref(), view, subject)
    }

    fn recovery(&self, view: &View, subject: &str) -> String {
        let template = match &self.rule.recovery {
            Some(Recovery::Text(text)) => Some(text.as_str()),
            _ => None,
        };
        self.text(template, view, subject)
    }

    fn text(&self, template: Option<&str>, view: &View, subject: &str) -> String {
        let value = view.describe(&self.condition, subject);
        let shown = text::clean(subject, 200);
        if let Some(template) = template {
            return text::fill(template, |name| match name {
                "subject" => Some(shown.clone()),
                "value" => Some(value.clone()),
                _ => None,
            });
        }
        let area = match &self.condition.what {
            What::Values(tests) => tests
                .first()
                .map_or("", |test| Quantity::area(test.quantity)),
            _ => "",
        };
        let thing = text::thing(self.condition.group(), area, &shown);
        format!("{thing}: {value}")
    }
}

#[cfg(test)]
mod tests;
