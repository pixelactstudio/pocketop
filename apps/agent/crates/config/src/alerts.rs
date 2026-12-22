use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;

use crate::{Config, Period, Secret};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Alerting {
    /// The rules that come with Pocketop. A rule in this file with the same name replaces one.
    pub presets: bool,
    /// Names of presets to leave out.
    pub skip: Vec<String>,
    /// Where alerts without `notify` go, by severity.
    pub routes: Routes,
    /// Such as `22:00-07:00`, in local time. Critical alerts are still sent.
    pub quiet_hours: Option<String>,
    pub heartbeat: Option<Heartbeat>,
}

impl Default for Alerting {
    fn default() -> Self {
        Self {
            presets: true,
            skip: Vec::new(),
            routes: Routes::default(),
            quiet_hours: None,
            heartbeat: None,
        }
    }
}

/// Names of receivers by severity. Without any, alerts go to every receiver.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Routes {
    pub info: Option<Vec<String>>,
    pub warning: Option<Vec<String>>,
    pub critical: Option<Vec<String>>,
}

/// An address that is requested regularly. When the requests stop, the service behind it can
/// report that the machine is dead.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heartbeat {
    pub url: Secret,
    #[serde(default = "five_minutes")]
    pub every: Period,
}

fn five_minutes() -> Period {
    Period::seconds(300)
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    /// Such as `disk.used_percent > 90` or `service["nginx"] stopped`.
    pub when: String,
    /// How long it must hold before the alert fires.
    #[serde(default, rename = "for")]
    pub lasting: Option<Period>,
    /// How long to stay silent after the alert was sent.
    #[serde(default)]
    pub cooldown: Option<Period>,
    /// `info`, `warning` or `critical`.
    #[serde(default)]
    pub severity: Option<String>,
    /// Names of receivers. Without it, the routes decide.
    #[serde(default)]
    pub notify: Option<Vec<String>>,
    /// Replaces the text of the alert.
    #[serde(default)]
    pub message: Option<String>,
    /// Text for when it is over, or `false` to send nothing.
    #[serde(default)]
    pub recovery: Option<Recovery>,
    #[serde(default)]
    pub quiet_hours: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Recovery {
    Send(bool),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Receiver {
    #[serde(flatten)]
    pub kind: ReceiverKind,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum ReceiverKind {
    Ntfy {
        /// With the topic, such as `https://ntfy.sh/my-topic`.
        url: Secret,
        token: Option<Secret>,
    },
    Webhook {
        url: Secret,
        #[serde(default)]
        headers: BTreeMap<String, Secret>,
        /// JSON or any text. `{message}` and the other names in braces are filled in.
        body: Option<String>,
    },
    Telegram {
        token: Secret,
        chat: String,
    },
    Discord {
        url: Secret,
    },
    Slack {
        url: Secret,
    },
    Gotify {
        url: Secret,
        token: Secret,
    },
    Email {
        host: String,
        port: Option<u16>,
        user: Option<String>,
        password: Option<Secret>,
        from: String,
        to: Vec<String>,
    },
}

pub(crate) fn check(config: &Config, problems: &mut Vec<String>) {
    let mut names = HashSet::new();
    let known = |names: &[String], place: &str, problems: &mut Vec<String>| {
        for name in names {
            if !config.receivers.contains_key(name) {
                problems.push(format!("{place}: there is no receiver `{name}`"));
            }
        }
    };
    for rule in &config.alerts {
        let place = format!("alert `{}`", rule.name);
        if !names.insert(&rule.name) {
            problems.push(format!("{place} is there twice"));
        }
        if let Some(severity) = &rule.severity
            && !["info", "warning", "critical"].contains(&severity.as_str())
        {
            problems.push(format!("{place}: `{severity}` is no severity"));
        }
        known(rule.notify.as_deref().unwrap_or(&[]), &place, problems);
    }
    let routes = &config.alerting.routes;
    for (severity, names) in [
        ("info", &routes.info),
        ("warning", &routes.warning),
        ("critical", &routes.critical),
    ] {
        let place = format!("alerting.routes.{severity}");
        known(names.as_deref().unwrap_or(&[]), &place, problems);
    }
}
