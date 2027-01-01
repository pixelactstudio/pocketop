//! The config file. Every setting has a default, so an empty file is valid.

mod alerts;
mod face;
mod history;
mod people;
mod remote;
mod sampling;
mod section;
mod telemetry;
mod ui;
mod values;
mod web;

use std::path::{Path, PathBuf};
use std::{env, fmt, fs, io};

use serde::Deserialize;

pub use alerts::{Alerting, Heartbeat, Receiver, ReceiverKind, Recovery, Routes, Rule};
pub use face::{Face, Manifest};
pub use history::{Commands, History};
pub use people::{People, Person, Right, let_in};
pub use remote::Remote;
pub use sampling::{Collectors, Sampling, Sensors};
pub use telemetry::Telemetry;
pub use ui::Ui;
pub use values::{Period, Secret, Size};
pub use web::Web;

/// The documented file that `pocketop install` writes. It spells out the defaults.
pub const TEMPLATE: &str = include_str!("template.toml");

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub sampling: Sampling,
    pub collectors: Collectors,
    pub sensors: Sensors,
    pub history: History,
    pub remote: Remote,
    pub people: People,
    pub telemetry: Telemetry,
    pub updates: Updates,
    pub alerting: Alerting,
    pub receivers: std::collections::BTreeMap<String, Receiver>,
    pub alerts: Vec<Rule>,
    pub ui: Ui,
    pub web: Web,
}

/// Looking for a newer release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Updates {
    pub check: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Self { check: true }
    }
}

/// Why a config file cannot be used. The text is meant for the person who wrote it.
#[derive(Debug)]
pub enum Error {
    Read(PathBuf, io::Error),
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(path, error) => write!(f, "cannot read {}: {error}", path.display()),
            Self::Invalid(text) => f.write_str(text.trim_end()),
        }
    }
}

impl std::error::Error for Error {}

impl Config {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let config: Self =
            toml::from_str(text).map_err(|error| Error::Invalid(error.to_string()))?;
        let problems = config.problems();
        if problems.is_empty() {
            Ok(config)
        } else {
            Err(Error::Invalid(problems.join("\n")))
        }
    }

    /// Reads a file. A file that does not exist gives the defaults.
    pub fn load(path: &Path) -> Result<Self, Error> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(Error::Read(path.to_owned(), error)),
        }
    }

    /// What is wrong beyond syntax. Alert conditions are checked by the alerts crate.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        self.sampling.check(&mut problems);
        self.history.check(&mut problems);
        self.remote.check(&mut problems);
        people::check(&self.people, &mut problems);
        alerts::check(self, &mut problems);
        self.ui.check(&mut problems);
        self.web.check(&mut problems);
        problems
    }
}

/// The file in use: `POCKETOP_CONFIG`, or the one of the system.
pub fn path() -> PathBuf {
    if let Some(path) = env::var_os("POCKETOP_CONFIG") {
        return path.into();
    }
    if cfg!(windows) {
        program_data().join("config.toml")
    } else if cfg!(target_os = "macos") {
        "/usr/local/etc/pocketop/config.toml".into()
    } else {
        "/etc/pocketop/config.toml".into()
    }
}

/// Where the agent keeps its database, certificate and paired devices: `POCKETOP_STATE`, or the
/// directory of the system.
pub fn state_dir() -> PathBuf {
    if let Some(path) = env::var_os("POCKETOP_STATE") {
        return path.into();
    }
    if cfg!(windows) {
        program_data().join("state")
    } else if cfg!(target_os = "macos") {
        "/usr/local/var/pocketop".into()
    } else {
        "/var/lib/pocketop".into()
    }
}

fn program_data() -> PathBuf {
    env::var_os("ProgramData")
        .map_or_else(|| r"C:\ProgramData".into(), PathBuf::from)
        .join("pocketop")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_spells_out_the_defaults() {
        assert_eq!(Config::parse(TEMPLATE).unwrap(), Config::default());
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn mistakes_are_named() {
        for (text, expected) in [
            ("[sampling]\nsytem = \"1s\"", "sytem"),
            ("[sampling]\nsystem = \"soon\"", "soon"),
            ("[sampling]\nlive = \"1ms\"", "sampling.live"),
            (
                "[history]\nraw = \"30d\"\nminute = \"1d\"",
                "history.minute",
            ),
            ("[remote]\nport = 0", "remote.port"),
        ] {
            let error = Config::parse(text).unwrap_err().to_string();
            assert!(error.contains(expected), "{text}: {error}");
        }
    }

    #[test]
    fn the_example_from_the_documentation_works() {
        let config = Config::parse(
            r#"
            [receivers.ntfy-phone]
            type = "ntfy"
            url = "https://ntfy.sh/my-topic"
            token = { env = "NTFY_TOKEN" }

            [receivers.team-webhook]
            type = "webhook"
            url = "https://example.com/hook"
            headers = { Authorization = { file = "/etc/pocketop/hook.token" } }
            body = '{"text": "{message}"}'

            [[alerts]]
            name = "disk almost full"
            when = "disk.used_percent > 90"
            for = "5m"
            cooldown = "1h"
            notify = ["ntfy-phone", "team-webhook"]
            "#,
        )
        .unwrap();
        assert_eq!(config.receivers.len(), 2);
        assert_eq!(config.alerts[0].notify.as_ref().unwrap().len(), 2);

        let unknown = "[[alerts]]\nname = \"a\"\nwhen = \"cpu.used_percent > 1\"\nnotify = [\"x\"]";
        let error = Config::parse(unknown).unwrap_err().to_string();
        assert!(error.contains("no receiver `x`"), "{error}");
    }
}
