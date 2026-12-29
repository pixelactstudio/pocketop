//! Decides when to alert, and tells the receivers.

mod condition;
mod edits;
mod engine;
mod keep;
mod notifier;
mod receivers;
mod text;
mod time;
mod view;

#[cfg(test)]
mod test_server;

use pocketop_config::{Collectors, Config, Recovery, Rule};
use pocketop_core::protocol::Alert;
use pocketop_core::{Container, Event, Process, Reading, Service, Severity};

use condition::Condition;
pub use edits::{Edits, kind};
pub use engine::Engine;
pub use keep::write;
pub use notifier::Notifier;
pub use receivers::http;
use time::QuietHours;
pub use time::{clock, utc_offset};

/// The rules that come with Pocketop.
pub fn presets() -> Vec<Rule> {
    Config::parse(include_str!("presets.toml"))
        .expect("a test reads this file")
        .alerts
}

/// The rules in use: those in the file, and the presets that are not skipped, not replaced by a
/// rule with the same name, and not about something that the user does not want to be collected.
fn rules(config: &Config) -> Vec<(Rule, Condition, bool)> {
    let parse = |rule: Rule, preset| {
        let condition = rule.when.parse().ok()?;
        Some((rule, condition, preset))
    };
    let own = config.alerts.iter().cloned();
    let own = own.filter_map(|rule| parse(rule, false));
    let presets = presets()
        .into_iter()
        .filter(|preset| {
            config.alerting.presets
                && !config.alerting.skip.contains(&preset.name)
                && !config.alerts.iter().any(|rule| rule.name == preset.name)
        })
        .filter_map(|rule| parse(rule, true))
        .filter(|(_, condition, _)| is_collected(condition, &config.collectors));
    own.chain(presets).collect()
}

fn is_collected(condition: &Condition, collectors: &Collectors) -> bool {
    let needs = condition.needs();
    (collectors.temperatures || !needs.temperatures)
        && (collectors.gpus || !needs.gpus)
        && (collectors.processes || !needs.processes)
        && (collectors.services || !needs.services)
}

fn severity(rule: &Rule) -> Severity {
    match rule.severity.as_deref() {
        Some("info") => Severity::Info,
        Some("critical") => Severity::Critical,
        _ => Severity::Warning,
    }
}

/// What is wrong with a condition, or nothing.
pub fn check_condition(when: &str) -> Result<(), String> {
    when.parse::<Condition>().map(|_| ())
}

/// Problems in the alert part of a config that `Config::parse` cannot see, such as a condition
/// that makes no sense.
pub fn check(config: &Config) -> Vec<String> {
    let mut problems = Vec::new();
    let presets: Vec<_> = presets().into_iter().map(|rule| rule.name).collect();
    for name in &config.alerting.skip {
        if !presets.contains(name) {
            let presets = presets.join("`, `");
            problems.push(format!(
                "alerting.skip: there is no preset `{name}`. Possible: `{presets}`"
            ));
        }
    }
    if let Some(Err(problem)) = config
        .alerting
        .quiet_hours
        .as_deref()
        .map(str::parse::<QuietHours>)
    {
        problems.push(format!("alerting.quiet_hours: {problem}"));
    }
    if let Some(heartbeat) = &config.alerting.heartbeat {
        if heartbeat.every.millis() < 10_000 {
            problems.push("alerting.heartbeat.every must be at least 10s".into());
        }
        if let Err(problem) = receivers::check_address(&heartbeat.url) {
            problems.push(format!("alerting.heartbeat.url: {problem}"));
        }
    }
    for rule in &config.alerts {
        let mut add = |problem: String| problems.push(format!("alert `{}`: {problem}", rule.name));
        if let Err(problem) = rule.when.parse::<Condition>() {
            add(problem);
        }
        if let Some(hours) = &rule.quiet_hours {
            if let Err(problem) = hours.parse::<QuietHours>() {
                add(format!("quiet_hours: {problem}"));
            } else if severity(rule) == Severity::Critical {
                add(
                    "critical alerts are sent at any time, so quiet_hours has no effect. \
                     Remove it, or use the severity `warning`"
                        .into(),
                );
            }
        }
        let recovery = match &rule.recovery {
            Some(Recovery::Text(text)) => Some(text),
            _ => None,
        };
        for text in rule.message.iter().chain(recovery) {
            if let Err(problem) = text::check_template(text, &engine::MESSAGE_NAMES) {
                add(problem);
            }
        }
    }
    for (name, receiver) in &config.receivers {
        if let Err(problem) = receivers::check(&receiver.kind) {
            problems.push(format!("receiver `{name}`: {problem}"));
        }
    }
    problems
}

/// What the rules look at. Parts that were not read this time are `None`, and rules about them
/// keep their state.
#[derive(Debug, Clone, Copy, Default)]
pub struct Observation<'a> {
    pub readings: Option<&'a [Reading]>,
    pub processes: Option<&'a [Process]>,
    pub services: Option<&'a [Service]>,
    pub containers: Option<Containers<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Containers<'a> {
    pub found: &'a [Container],
    /// Otherwise an engine did not answer, and one that is not in the list may still run.
    pub are_all: bool,
}

/// What came out of one evaluation.
#[derive(Debug, Default)]
pub struct Changes {
    /// For the history: alerts that started firing or ended.
    pub events: Vec<Event>,
    /// For the [`Notifier`].
    pub notifications: Vec<Notification>,
}

/// One message to send.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Notification {
    /// Names of the receivers.
    pub to: Vec<String>,
    pub alert: Alert,
    /// It is over.
    pub resolved: bool,
    /// Unix milliseconds.
    pub time: i64,
}
