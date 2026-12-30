use serde::Deserialize;

use crate::{Period, Size};

/// What is kept, and for how long.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct History {
    pub enabled: bool,
    /// Every sample as it was taken. Kept at least until its quarter hour is over.
    pub raw: Period,
    /// 1-minute averages.
    pub minute: Period,
    /// 15-minute averages.
    pub quarter_hour: Period,
    /// The files never grow beyond this. The most detailed records go first, then the oldest.
    pub max_size: Size,
    /// Service, container and port changes, and what paired devices did.
    pub events: Period,
    pub alerts: Period,
    pub commands: Commands,
    /// The most processes that one interval lists by name, with half as many apps and a fifth as
    /// many remote addresses. The rest is added up.
    pub names: usize,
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
            names: 2048,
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
        // Far below the range of a time in milliseconds.
        for (name, period) in [
            ("quarter_hour", self.quarter_hour),
            ("events", self.events),
            ("alerts", self.alerts),
        ] {
            if period > Period::days(100 * 365) {
                problems.push(format!("history.{name} must not be longer than 100y"));
            }
        }
        if self.max_size < Size(10 << 20) {
            problems.push("history.max_size must be at least 10MB".into());
        }
        // Each one costs space and time in every interval.
        if !(64..=20_000).contains(&self.names) {
            problems.push("history.names must be from 64 to 20000".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_that_make_no_sense_are_refused() {
        let problems = |history: History| {
            let mut problems = Vec::new();
            history.check(&mut problems);
            problems.join("\n")
        };
        let defaults = History::default();
        assert_eq!(problems(defaults.clone()), "");
        for (history, expected) in [
            (
                History {
                    events: Period(std::time::Duration::MAX),
                    ..defaults.clone()
                },
                "history.events",
            ),
            (
                History {
                    max_size: Size(1 << 20),
                    ..defaults.clone()
                },
                "history.max_size",
            ),
            (
                History {
                    names: 63,
                    ..defaults.clone()
                },
                "history.names",
            ),
            (
                History {
                    names: 20_001,
                    ..defaults
                },
                "history.names",
            ),
        ] {
            assert!(problems(history).contains(expected));
        }
    }
}
