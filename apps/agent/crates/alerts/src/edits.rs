//! Rules and receivers that people change in the interface or the app. The config file belongs to
//! the administrator and the agent cannot write it, so these are in a file of their own. What is
//! in the config file always wins.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

use pocketop_config::{Config, Receiver, ReceiverKind, Rule, Secret};
use pocketop_core::Severity;
use pocketop_core::protocol::{
    AlertRule, ReceiverInfo, ReceiverSettings, Request, RuleSettings, RuleSource,
};
use serde::{Deserialize, Serialize};

use crate::{engine, keep};

const MOST_RULES: usize = 200;
const MOST_RECEIVERS: usize = 50;
const LONGEST_NAME: usize = 60;
const LONGEST_TEXT: usize = 2_000;
const MOST_NAMES: usize = 100;

#[derive(Debug, Clone, Default)]
pub struct Edits {
    path: PathBuf,
    content: Content,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Content {
    rules: Vec<RuleSettings>,
    /// Names of rules that are switched off, presets among them.
    off: Vec<String>,
    receivers: BTreeMap<String, ReceiverSettings>,
}

impl Edits {
    /// Reads the file, and says what is wrong with it. One that cannot be read is moved away
    /// instead of being replaced by the next change.
    pub fn open(state_dir: &Path) -> (Self, Option<String>) {
        let mut edits = Self {
            path: state_dir.join("alert-edits.json"),
            content: Content::default(),
        };
        let content = match fs::read_to_string(&edits.path) {
            Ok(text) => serde_json::from_str(&text).ok(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return (edits, None),
            Err(_) => None,
        };
        // Without the error, which can repeat a token.
        let problem = content.is_none().then(|| {
            let away = edits.path.with_extension("damaged");
            let _ = fs::rename(&edits.path, &away);
            format!(
                "The alert rules and receivers that were made in the interface or the app cannot \
                 be read, and are not in use. They are now in {}",
                away.display()
            )
        });
        edits.content = content.unwrap_or_default();
        (edits, problem)
    }

    /// The settings in use: those of the file, and what was changed here.
    pub fn apply(&self, file: &Config) -> Config {
        self.content.apply(file)
    }

    /// Makes one change and writes it. Nothing has changed after an error.
    pub fn change(&mut self, file: &Config, request: Request) -> Result<(), String> {
        let mut content = self.content.clone();
        content.change(file, request)?;
        let text = serde_json::to_string_pretty(&content).map_err(|error| error.to_string())?;
        keep::write(&self.path, &text).map_err(|error| format!("cannot save it: {error}"))?;
        self.content = content;
        Ok(())
    }

    /// All rules, with those that are switched off.
    pub fn rules(&self, file: &Config) -> Vec<AlertRule> {
        let all = Content {
            off: Vec::new(),
            ..self.content.clone()
        };
        let config = all.apply(file);
        let presets = presets_in(file);
        crate::rules(&config)
            .into_iter()
            .map(|(rule, _, is_preset)| {
                let source = if is_in(file, &rule.name) {
                    RuleSource::File
                } else if is_preset {
                    RuleSource::Preset
                } else if presets.contains(&rule.name) {
                    RuleSource::Changed
                } else {
                    RuleSource::Own
                };
                AlertRule {
                    source,
                    on: source == RuleSource::File || !self.content.off.contains(&rule.name),
                    goes_to: engine::receivers_of(&rule, &config),
                    settings: settings(rule),
                }
            })
            .collect()
    }

    pub fn receivers(&self, file: &Config) -> Vec<ReceiverInfo> {
        let config = self.apply(file);
        let receivers = config.receivers.into_iter();
        receivers
            .map(|(name, receiver)| ReceiverInfo {
                in_file: file.receivers.contains_key(&name),
                name,
                kind: kind(&receiver.kind).into(),
                // Only the notifier knows.
                problem: None,
            })
            .collect()
    }
}

impl Content {
    fn apply(&self, file: &Config) -> Config {
        let mut config = file.clone();
        for (name, settings) in &self.receivers {
            let receivers = config.receivers.entry(name.clone());
            receivers.or_insert_with(|| receiver(settings.clone()));
        }
        for settings in &self.rules {
            if is_in(file, &settings.name) || self.off.contains(&settings.name) {
                continue;
            }
            // It was fine when it was saved, but the file can have lost a receiver since. Then the
            // routes decide, because an alert must not go to nobody without anyone knowing.
            let mut settings = settings.clone();
            if let Some(names) = &mut settings.notify {
                let had_some = !names.is_empty();
                names.retain(|name| config.receivers.contains_key(name));
                if had_some && names.is_empty() {
                    settings.notify = None;
                }
            }
            config.alerts.extend(rule(settings).ok());
        }
        config.alerting.skip.extend(self.off.iter().cloned());
        config
    }

    fn change(&mut self, file: &Config, request: Request) -> Result<(), String> {
        match request {
            Request::SetRule { before, rule } => self.set_rule(file, before, rule),
            Request::RemoveRule { name } => {
                not_in_file(is_in(file, &name), "rule", &name)?;
                let count = self.rules.len();
                self.rules.retain(|rule| rule.name != name);
                if self.rules.len() == count {
                    return Err(if presets_in(file).contains(&name) {
                        "this rule comes with Pocketop, so it can only be switched off".into()
                    } else {
                        format!("there is no rule `{name}`")
                    });
                }
                self.off.retain(|off| *off != name);
                Ok(())
            }
            Request::SwitchRule { name, on } => {
                not_in_file(is_in(file, &name), "rule", &name)?;
                let is_own = self.rules.iter().any(|rule| rule.name == name);
                if !is_own && !presets_in(file).contains(&name) {
                    return Err(format!("there is no rule `{name}`"));
                }
                self.off.retain(|off| *off != name);
                if !on {
                    self.off.push(name);
                }
                Ok(())
            }
            Request::SetReceiver {
                name,
                replace,
                receiver,
            } => self.set_receiver(file, name, replace, receiver),
            Request::RemoveReceiver { name } => {
                not_in_file(file.receivers.contains_key(&name), "receiver", &name)?;
                let before = self.without_receivers(file);
                let removed = self.receivers.remove(&name);
                removed.ok_or_else(|| format!("there is no receiver `{name}`"))?;
                for rule in &mut self.rules {
                    if let Some(names) = &mut rule.notify {
                        let had_some = !names.is_empty();
                        names.retain(|other| *other != name);
                        if had_some && names.is_empty() {
                            rule.notify = None;
                        }
                    }
                }
                // Without any receiver, the lists say so. Otherwise it would go unnoticed.
                let is_last = self.apply(file).receivers.is_empty();
                let after = self.without_receivers(file);
                match after.iter().find(|rule| !before.contains(rule)) {
                    Some(rule) if !is_last => Err(format!(
                        "nobody would get the alert `{rule}` any more. Change who gets it first"
                    )),
                    _ => Ok(()),
                }
            }
            _ => Err("this changes no alerts".into()),
        }
    }

    fn set_rule(
        &mut self,
        file: &Config,
        before: Option<String>,
        mut new: RuleSettings,
    ) -> Result<(), String> {
        new.name = checked_name(&new.name)?;
        for text in [&new.when]
            .into_iter()
            .chain(&new.lasting)
            .chain(&new.cooldown)
            .chain(&new.message)
            .chain(&new.except)
            .chain(new.notify.iter().flatten())
        {
            check_text(text, false)?;
        }
        if new.except.len().max(new.notify.iter().flatten().count()) > MOST_NAMES {
            return Err("that are too many names".into());
        }
        not_in_file(is_in(file, &new.name), "rule", &new.name)?;
        let presets = presets_in(file);
        let exists = |name: &String| {
            self.rules.iter().any(|rule| rule.name == *name) || presets.contains(name)
        };
        if let Some(before) = &before {
            not_in_file(is_in(file, before), "rule", before)?;
            if !exists(before) {
                return Err(format!("there is no rule `{before}`"));
            }
            if *before != new.name && presets.contains(before) {
                return Err("a rule that comes with Pocketop keeps its name".into());
            }
        }
        if before.as_ref() != Some(&new.name) && exists(&new.name) {
            return Err(format!("there is already a rule `{}`", new.name));
        }
        if before.is_none() {
            // Left from a preset that the config file has switched off since.
            self.off.retain(|off| *off != new.name);
        }
        // It stays switched off, also under a new name.
        for off in &mut self.off {
            if Some(&*off) == before.as_ref() {
                off.clone_from(&new.name);
            }
        }

        let receivers = self.apply(file).receivers;
        if let Some(name) = new
            .notify
            .iter()
            .flatten()
            .find(|name| !receivers.contains_key(*name))
        {
            return Err(format!("there is no receiver `{name}`"));
        }
        rule(new.clone())?;
        let before = before.unwrap_or_else(|| new.name.clone());
        match self.rules.iter().position(|rule| rule.name == before) {
            Some(place) => self.rules[place] = new,
            None if self.rules.len() >= MOST_RULES => {
                return Err("there are too many rules".into());
            }
            None => self.rules.push(new),
        }
        self.check(file)
    }

    fn set_receiver(
        &mut self,
        file: &Config,
        name: String,
        replace: bool,
        receiver: ReceiverSettings,
    ) -> Result<(), String> {
        let name = checked_name(&name)?;
        not_in_file(file.receivers.contains_key(&name), "receiver", &name)?;
        check_receiver(&receiver)?;
        match self.receivers.contains_key(&name) {
            // Its address and token would be gone for good.
            true if !replace => return Err(format!("there is already a receiver `{name}`")),
            false if replace => return Err(format!("there is no receiver `{name}`")),
            false if self.receivers.len() >= MOST_RECEIVERS => {
                return Err("there are too many receivers".into());
            }
            _ => {}
        }
        self.receivers.insert(name, receiver);
        self.check(file)
    }

    /// Names of the rules that go to nobody.
    fn without_receivers(&self, file: &Config) -> Vec<String> {
        let config = self.apply(file);
        let rules = crate::rules(&config).into_iter();
        let silent = rules.filter(|(rule, ..)| engine::receivers_of(rule, &config).is_empty());
        silent.map(|(rule, ..)| rule.name).collect()
    }

    /// The same checks as for the config file, also for rules that are switched off.
    fn check(&self, file: &Config) -> Result<(), String> {
        let all = Self {
            off: Vec::new(),
            ..self.clone()
        };
        let config = all.apply(file);
        let mut problems = config.problems();
        problems.extend(crate::check(&config));
        match problems.into_iter().next() {
            // The person sees the form of this rule or receiver, so its name says nothing new.
            Some(problem) => Err(match problem.split_once("`: ") {
                Some((_, problem)) => problem.to_owned(),
                None => problem,
            }),
            None => Ok(()),
        }
    }
}

/// Names of the presets that the config file leaves on. The others are in no list, so nothing may
/// depend on them.
fn presets_in(file: &Config) -> HashSet<String> {
    let rules = crate::rules(file).into_iter();
    let presets = rules.filter(|(_, _, is_preset)| *is_preset);
    presets.map(|(rule, ..)| rule.name).collect()
}

fn is_in(file: &Config, name: &str) -> bool {
    file.alerts.iter().any(|rule| rule.name == name)
}

fn not_in_file(is_in_file: bool, what: &str, name: &str) -> Result<(), String> {
    if is_in_file {
        let path = pocketop_config::path();
        return Err(format!(
            "the {what} `{name}` is in {}, and can only be changed there",
            path.display()
        ));
    }
    Ok(())
}

fn checked_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    check_text(name, false)?;
    // Problems show names in backticks.
    if name.is_empty() || name.chars().count() > LONGEST_NAME || name.contains('`') {
        return Err(format!(
            "the name needs 1 to {LONGEST_NAME} characters, and no backtick"
        ));
    }
    Ok(name.to_owned())
}

fn check_text(text: &str, can_have_lines: bool) -> Result<(), String> {
    if text.len() > LONGEST_TEXT {
        return Err(format!("a text is longer than {LONGEST_TEXT} characters"));
    }
    let is_bad = |c: char| c.is_control() && !(can_have_lines && "\n\r\t".contains(c));
    if text.contains(is_bad) {
        return Err("a text has characters that cannot be shown".into());
    }
    Ok(())
}

fn check_receiver(settings: &ReceiverSettings) -> Result<(), String> {
    use ReceiverSettings as S;
    let (needed, optional): (Vec<&String>, Vec<&Option<String>>) = match settings {
        S::Ntfy { url, token } => (vec![url], vec![token]),
        S::Telegram { token, chat } => (vec![token, chat], vec![]),
        S::Discord { url } | S::Slack { url } => (vec![url], vec![]),
        S::Gotify { url, token } => (vec![url, token], vec![]),
        S::Email {
            host,
            user,
            password,
            from,
            to,
            ..
        } => {
            if to.len() > MOST_NAMES {
                return Err("that are too many addresses".into());
            }
            let needed = [host, from].into_iter().chain(to).collect();
            (needed, vec![user, password])
        }
        S::Webhook { url, body } => {
            check_text(body.as_deref().unwrap_or_default(), true)?;
            (vec![url], vec![])
        }
    };
    if needed.iter().any(|text| text.trim().is_empty()) {
        return Err("something is still empty".into());
    }
    let mut texts = needed.into_iter().chain(optional.into_iter().flatten());
    texts.try_for_each(|text| check_text(text, false))
}

fn rule(settings: RuleSettings) -> Result<Rule, String> {
    let period = |text: Option<String>| text.map(|text| text.parse()).transpose();
    let severity = match settings.severity {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Critical => "critical",
    };
    Ok(Rule {
        name: settings.name,
        when: settings.when,
        except: settings.except,
        lasting: period(settings.lasting)?,
        cooldown: period(settings.cooldown)?,
        severity: Some(severity.into()),
        notify: settings.notify,
        message: settings.message,
        recovery: None,
        quiet_hours: None,
    })
}

fn settings(rule: Rule) -> RuleSettings {
    RuleSettings {
        severity: crate::severity(&rule),
        name: rule.name,
        when: rule.when,
        lasting: rule.lasting.map(|period| period.to_string()),
        cooldown: rule.cooldown.map(|period| period.to_string()),
        except: rule.except,
        notify: rule.notify,
        message: rule.message,
    }
}

fn receiver(settings: ReceiverSettings) -> Receiver {
    use ReceiverSettings as S;
    let text = Secret::Text;
    let kind = match settings {
        S::Ntfy { url, token } => ReceiverKind::Ntfy {
            url: text(url),
            token: token.map(text),
        },
        S::Telegram { token, chat } => ReceiverKind::Telegram {
            token: text(token),
            chat,
        },
        S::Discord { url } => ReceiverKind::Discord { url: text(url) },
        S::Slack { url } => ReceiverKind::Slack { url: text(url) },
        S::Gotify { url, token } => ReceiverKind::Gotify {
            url: text(url),
            token: text(token),
        },
        S::Email {
            host,
            port,
            user,
            password,
            from,
            to,
        } => ReceiverKind::Email {
            host,
            port,
            user,
            password: password.map(text),
            from,
            to,
        },
        S::Webhook { url, body } => ReceiverKind::Webhook {
            url: text(url),
            headers: BTreeMap::new(),
            body,
        },
    };
    Receiver { kind }
}

/// As in `type` in the config file.
pub fn kind(kind: &ReceiverKind) -> &'static str {
    match kind {
        ReceiverKind::Ntfy { .. } => "ntfy",
        ReceiverKind::Webhook { .. } => "webhook",
        ReceiverKind::Telegram { .. } => "telegram",
        ReceiverKind::Discord { .. } => "discord",
        ReceiverKind::Slack { .. } => "slack",
        ReceiverKind::Gotify { .. } => "gotify",
        ReceiverKind::Email { .. } => "email",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;

    struct Fixture {
        edits: Edits,
        file: Config,
        directory: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    impl Fixture {
        fn new(name: &str, file: &str) -> Self {
            let name = format!("pocketop-edits-{}-{name}", std::process::id());
            let directory = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&directory);
            fs::create_dir_all(&directory).unwrap();
            Self {
                edits: Edits::open(&directory).0,
                file: Config::parse(file).unwrap(),
                directory,
            }
        }

        fn change(&mut self, request: Request) -> Result<(), String> {
            self.edits.change(&self.file, request)
        }

        fn set(&mut self, before: Option<&str>, rule: RuleSettings) -> Result<(), String> {
            let before = before.map(String::from);
            self.change(Request::SetRule { before, rule })
        }

        fn switch(&mut self, name: &str, on: bool) -> Result<(), String> {
            let name = name.into();
            self.change(Request::SwitchRule { name, on })
        }

        fn remove(&mut self, name: &str) -> Result<(), String> {
            self.change(Request::RemoveRule { name: name.into() })
        }

        fn add_phone(&mut self, url: &str) -> Result<(), String> {
            self.change(Request::SetReceiver {
                name: "phone".into(),
                replace: false,
                receiver: ReceiverSettings::Ntfy {
                    url: url.into(),
                    token: None,
                },
            })
        }

        fn rule(&self, name: &str) -> Option<AlertRule> {
            let rules = self.edits.rules(&self.file).into_iter();
            { rules }.find(|rule| rule.settings.name == name)
        }

        /// What the engine watches.
        fn watched(&self, name: &str) -> Option<String> {
            let rules = crate::rules(&self.edits.apply(&self.file)).into_iter();
            { rules }
                .find(|(rule, ..)| rule.name == name)
                .map(|(rule, ..)| rule.when)
        }
    }

    fn new(name: &str, when: &str) -> RuleSettings {
        RuleSettings {
            name: name.into(),
            when: when.into(),
            severity: Severity::Warning,
            lasting: Some("5m".into()),
            cooldown: None,
            except: Vec::new(),
            notify: None,
            message: None,
        }
    }

    #[test]
    fn rules_are_made_changed_switched_and_removed() {
        let mut fixture = Fixture::new("rules", "");
        fixture
            .set(None, new("busy", "cpu.used_percent > 50"))
            .unwrap();
        assert_eq!(fixture.watched("busy").unwrap(), "cpu.used_percent > 50");
        assert_eq!(fixture.rule("busy").unwrap().source, RuleSource::Own);
        assert!(fixture.set(None, new("busy", "cpu.load > 1")).is_err());

        fixture.switch("busy", false).unwrap();
        assert_eq!(fixture.watched("busy"), None);
        assert!(!fixture.rule("busy").unwrap().on);
        fixture
            .set(Some("busy"), new("load", "cpu.load > 1"))
            .unwrap();
        assert_eq!(fixture.rule("busy"), None);
        assert!(!fixture.rule("load").unwrap().on, "it stays off");
        fixture.switch("load", true).unwrap();
        assert!(fixture.watched("load").is_some());

        // After a restart.
        let (again, problem) = Edits::open(&fixture.directory);
        assert_eq!(
            (again.content, problem),
            (fixture.edits.content.clone(), None)
        );
        fixture.remove("load").unwrap();
        assert_eq!(fixture.rule("load"), None);
        assert!(fixture.remove("load").is_err());
    }

    #[test]
    fn presets_come_back() {
        let mut fixture = Fixture::new("presets", "");
        let count = fixture.edits.rules(&fixture.file).len();
        let before = fixture.rule("disk full").unwrap();
        assert_eq!((before.source, before.on), (RuleSource::Preset, true));
        assert_eq!(before.settings.lasting.as_deref(), Some("1m"));

        let mut changed = before.settings.clone();
        changed.when = "disk.used_percent > 80".into();
        assert!(fixture.set(None, changed.clone()).is_err(), "it exists");
        fixture.set(Some("disk full"), changed.clone()).unwrap();
        let after = fixture.rule("disk full").unwrap();
        assert_eq!(
            (after.source, after.settings),
            (RuleSource::Changed, changed.clone())
        );
        assert_eq!(fixture.edits.rules(&fixture.file).len(), count);

        // Switching it off must not bring the preset back behind it.
        fixture.switch("disk full", false).unwrap();
        assert_eq!(fixture.watched("disk full"), None);
        assert_eq!(fixture.edits.rules(&fixture.file).len(), count);
        fixture.remove("disk full").unwrap();
        assert_eq!(fixture.rule("disk full").unwrap(), before);
        assert!(fixture.remove("disk full").is_err());

        let own = changed.clone();
        changed.name = "another".into();
        assert!(fixture.set(Some("disk full"), changed).is_err());

        // What the config file leaves out is in no list, so its name is free.
        fixture.switch("disk full", false).unwrap();
        fixture.file = Config::parse("[alerting]\nskip = ['disk full']").unwrap();
        assert!(fixture.switch("disk full", true).is_err());
        fixture.set(None, own).unwrap();
        let rule = fixture.rule("disk full").unwrap();
        assert_eq!((rule.source, rule.on), (RuleSource::Own, true));
    }

    #[test]
    fn the_config_file_wins() {
        let text = "[receivers.phone]\ntype = 'slack'\nurl = 'https://a.b/c'\n\
                    [[alerts]]\nname = 'busy'\nwhen = 'cpu.load > 9'";
        let mut fixture = Fixture::new("file", "");
        fixture.set(None, new("busy", "cpu.load > 1")).unwrap();
        fixture.switch("busy", false).unwrap();
        fixture.add_phone("https://ntfy.sh/a").unwrap();
        fixture.file = Config::parse(text).unwrap();

        assert_eq!(fixture.watched("busy").unwrap(), "cpu.load > 9");
        let rule = fixture.rule("busy").unwrap();
        assert_eq!((rule.source, rule.on), (RuleSource::File, true));
        let receivers = fixture.edits.receivers(&fixture.file);
        assert_eq!(receivers.len(), 1);
        assert!(receivers[0].in_file && receivers[0].kind == "slack");
        for result in [
            fixture.set(Some("busy"), new("busy", "cpu.load > 2")),
            fixture.set(Some("busy"), new("other", "cpu.load > 2")),
            fixture.switch("busy", true),
            fixture.remove("busy"),
            fixture.add_phone("https://ntfy.sh/b"),
        ] {
            assert!(result.unwrap_err().contains("can only be changed there"));
        }
    }

    #[test]
    fn alerts_never_lose_their_receivers_silently() {
        let team = "[receivers.team]\ntype = 'slack'\nurl = 'https://a.b/c'";
        let mut fixture = Fixture::new("receivers", team);
        fixture.add_phone("https://ntfy.sh/a").unwrap();
        let to = |fixture: &Fixture, name: &str| fixture.rule(name).unwrap().goes_to;
        assert_eq!(to(&fixture, "disk full"), ["phone", "team"]);

        for (name, receiver) in [("a", "phone"), ("b", "team")] {
            let mut rule = new(name, "cpu.load > 1");
            rule.notify = Some(vec![receiver.into()]);
            fixture.set(None, rule).unwrap();
            assert_eq!(to(&fixture, name), [receiver]);
        }
        let mut nobody = new("c", "cpu.load > 1");
        nobody.notify = Some(Vec::new());
        fixture.set(None, nobody).unwrap();

        let name = "phone".into();
        fixture.change(Request::RemoveReceiver { name }).unwrap();
        assert_eq!(to(&fixture, "a"), ["team"]);

        // The routes would send it to nobody.
        let info = format!("{team}\n[alerting.routes]\nwarning = []");
        fixture.file = Config::parse(&info).unwrap();
        fixture.add_phone("https://ntfy.sh/a").unwrap();
        assert!(fixture.add_phone("https://ntfy.sh/b").is_err(), "it exists");
        let mut rule = new("a", "cpu.load > 1");
        rule.notify = Some(vec!["phone".into()]);
        fixture.set(Some("a"), rule.clone()).unwrap();
        let remove = || Request::RemoveReceiver {
            name: "phone".into(),
        };
        let error = fixture.change(remove()).unwrap_err();
        assert!(error.contains("nobody would get the alert `a`"), "{error}");
        rule.notify = None;
        fixture.set(Some("a"), rule).unwrap();
        fixture.change(remove()).unwrap();
        fixture.file = Config::default();
        fixture.add_phone("https://ntfy.sh/a").unwrap();
        assert_eq!(to(&fixture, "b"), ["phone"], "the file has lost it");
        assert!(to(&fixture, "c").is_empty(), "this was a choice");
    }

    #[test]
    fn mistakes_change_nothing() {
        let mut fixture = Fixture::new("mistakes", "");
        let mut unknown = new("a", "cpu.load > 1");
        unknown.notify = Some(vec!["nobody".into()]);
        let mut soon = new("a", "cpu.load > 1");
        soon.lasting = Some("soon".into());
        let mut message = new("a", "cpu.load > 1");
        message.message = Some("{what}".into());
        for (rule, expected) in [
            (new("a", "disk.usd > 1"), "unknown `disk.usd`"),
            (new(" ", "cpu.load > 1"), "the name"),
            (new("a\u{1b}[2J", "cpu.load > 1"), "characters"),
            (new(&"a".repeat(61), "cpu.load > 1"), "the name"),
            (unknown, "no receiver `nobody`"),
            (soon, "`soon` is no time"),
            (message, "{what}"),
        ] {
            let error = fixture.set(None, rule).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        for url in ["", "ntfy.sh/a", "https://ntfy.sh/", "file:///etc/shadow"] {
            assert!(fixture.add_phone(url).is_err(), "{url}");
        }
        assert_eq!(fixture.edits.content, Content::default());
        assert!(fs::read_dir(&fixture.directory).unwrap().next().is_none());
    }

    #[test]
    fn a_damaged_file_is_kept() {
        let mut fixture = Fixture::new("damaged", "");
        fixture.add_phone("https://ntfy.sh/hunter2").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&fixture.edits.path).unwrap().permissions();
            assert_eq!(mode.mode() & 0o777, 0o600);
        }
        let text = fs::read_to_string(&fixture.edits.path).unwrap();
        fs::write(&fixture.edits.path, &text[..text.len() - 5]).unwrap();
        let (edits, problem) = Edits::open(&fixture.directory);
        assert_eq!(edits.content, Content::default());
        assert!(!problem.unwrap().contains("hunter2"));
        assert!(fixture.directory.join("alert-edits.damaged").exists());
        assert!(Engine::new(&edits.apply(&fixture.file)).needs().disks);
    }
}
