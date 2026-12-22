use serde::Deserialize;

use crate::{Period, Size};

/// What is kept, and for how long.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct History {
    pub enabled: bool,
    /// Every sample as it was taken.
    pub raw: Period,
    /// 1-minute averages.
    pub minute: Period,
    /// 15-minute averages.
    pub quarter_hour: Period,
    /// The database never grows beyond this. The oldest records go first.
    pub max_size: Size,
    /// Service, container and port changes, and what paired devices did.
    pub events: Period,
    pub alerts: Period,
    pub commands: Commands,
}

/// How much of each command line is kept. Arguments can hold passwords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Commands {
    /// Everything as it is.
    Full,
    /// Values that look like passwords or tokens are replaced.
    Redacted,
    /// Only the name of the program.
    Name,
}

impl Default for History {
    fn default() -> Self {
        Self {
            enabled: true,
            raw: Period::days(2),
            minute: Period::days(14),
            quarter_hour: Period::days(365),
            max_size: Size(500 << 20),
            events: Period::days(90),
            alerts: Period::days(365),
            commands: Commands::Redacted,
        }
    }
}

impl History {
    pub(crate) fn check(&self, problems: &mut Vec<String>) {
        if self.minute < self.raw {
            problems.push("history.minute must not be shorter than history.raw".into());
        }
        if self.quarter_hour < self.minute {
            problems.push("history.quarter_hour must not be shorter than history.minute".into());
        }
        if self.max_size < Size(10 << 20) {
            problems.push("history.max_size must be at least 10MB".into());
        }
    }
}
