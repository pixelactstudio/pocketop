//! Decides when to alert, and tells the receivers.
#![allow(unused_variables)] // Until it is written.

use std::path::Path;

use pocketop_config::{Config, Rule};
use pocketop_core::protocol::{Alert, AlertRule};
use pocketop_core::{Event, Needs, Process, Reading, Service};

/// The rules that come with Pocketop.
pub fn presets() -> Vec<Rule> {
    todo!()
}

/// Problems in the alert part of a config that `Config::parse` cannot see, such as a condition
/// that makes no sense.
pub fn check(config: &Config) -> Vec<String> {
    todo!()
}

/// What the rules look at. Parts that were not read this time are `None`, and rules about them
/// keep their state.
#[derive(Debug, Clone, Copy, Default)]
pub struct Observation<'a> {
    pub readings: Option<&'a [Reading]>,
    pub processes: Option<&'a [Process]>,
    pub services: Option<&'a [Service]>,
}

pub struct Engine {}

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

impl Engine {
    /// The config must have passed [`check`].
    pub fn new(config: &Config) -> Self {
        todo!()
    }

    /// Takes over changed rules. Alerts of rules that did not change stay as they are.
    pub fn set_config(&mut self, config: &Config) {
        todo!()
    }

    /// What has to be collected for the rules, beyond what is recorded anyway.
    pub fn needs(&self) -> Needs {
        todo!()
    }

    pub fn evaluate(&mut self, now: i64, observation: Observation) -> Changes {
        todo!()
    }

    pub fn firing(&self) -> Vec<Alert> {
        todo!()
    }

    pub fn rules(&self) -> Vec<AlertRule> {
        todo!()
    }
}

/// Sends notifications from its own thread. What cannot be sent is kept on disk and tried again,
/// also after a restart.
pub struct Notifier {}

impl Notifier {
    pub fn start(config: &Config, host_name: &str, state_dir: &Path) -> Self {
        todo!()
    }

    pub fn set_config(&self, config: &Config) {
        todo!()
    }

    pub fn send(&self, notification: Notification) {
        todo!()
    }

    /// Sends a test message right away, without the queue.
    pub fn test(&self, receiver: &str) -> Result<(), String> {
        todo!()
    }
}
