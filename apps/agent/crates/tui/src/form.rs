//! The two forms of the alerts: for a rule and for a receiver. What was typed stays until the agent
//! has taken it.

use std::ops::Range;

use pocketop_config::Period;
use pocketop_core::protocol::{
    AlertRule, ReceiverInfo, ReceiverSettings, Request, RuleSettings, RuleSource,
};
use pocketop_core::{Severity, Snapshot};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use crate::app::Action;
use crate::commands;
use crate::suggest::{self, Suggestion};

/// More than the agent takes, so it is the one that says so and nothing is cut in silence.
const LONGEST: usize = 10_000;

const LEVELS: &[&str] = &["info", "warning", "critical"];
pub const KINDS: &[&str] = &[
    "ntfy", "telegram", "discord", "slack", "gotify", "email", "webhook",
];

// Places in the form of a rule.
const NAME: usize = 0;
const WHEN: usize = 1;
const LASTING: usize = 2;
const LEVEL: usize = 3;
const COOLDOWN: usize = 4;
const TO: usize = 5;
const EXCEPT: usize = 6;
const MESSAGE: usize = 7;
// Places in the form of a receiver. The others depend on the type.
const KIND: usize = 0;
const RECEIVER: usize = 1;
const FIRST: usize = 2;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    /// Never shown.
    Secret(String),
    One(&'static [&'static str], usize),
    /// Names of receivers. Without a list, the config file decides.
    To(Option<Vec<String>>),
}

pub struct Field {
    pub label: &'static str,
    hint: &'static str,
    /// What it means to leave it empty. It is needed when there is nothing here.
    pub empty: &'static str,
    pub value: Value,
    pub fixed: bool,
}

impl Field {
    fn new(label: &'static str, value: Value, empty: &'static str, hint: &'static str) -> Self {
        Self {
            label,
            hint,
            empty,
            value,
            fixed: false,
        }
    }

    fn text(&self) -> &str {
        match &self.value {
            Value::Text(text) | Value::Secret(text) => text,
            Value::One(names, at) => names[*at],
            Value::To(_) => "",
        }
    }
}

enum About {
    /// The one to change, if it is not new.
    Rule(Option<AlertRule>),
    /// The name of the one to replace.
    Receiver(Option<String>),
}

pub struct Form {
    about: About,
    pub fields: Vec<Field>,
    /// The values at the start.
    before: Vec<Value>,
    pub focus: usize,
    /// Place in the text, or the receiver to mark.
    pub cursor: usize,
    /// Receivers that can be chosen.
    receivers: Vec<String>,
    /// What the agent did not like.
    pub problem: Option<String>,
    /// The number of the request that saves it.
    pub saving: Option<u32>,
    /// It has changes, and the question is whether to throw them away.
    pub leaving: bool,

    pub list: Vec<Suggestion>,
    pub pick: Option<usize>,
    /// First suggestion on screen.
    pub offset: usize,
}

impl Form {
    pub fn rule(rule: Option<AlertRule>, receivers: &[ReceiverInfo], now: &Snapshot) -> Self {
        let settings = rule
            .as_ref()
            .map_or_else(blank, |rule| rule.settings.clone());
        let text = |text: Option<String>| Value::Text(text.unwrap_or_default());
        let mut fields = vec![
            Field::new(
                "Name",
                Value::Text(settings.name),
                "",
                "The title of the message.",
            ),
            Field::new(
                "When",
                Value::Text(settings.when),
                "",
                "What to watch for. Type a word such as disk or service, or choose with ↓ and Enter.",
            ),
            Field::new(
                "How long",
                text(settings.lasting),
                "at once, or 1m for `stopped`",
                "It must hold this long before the alert, such as 30s, 5m or 2h.",
            ),
            Field::new(
                "Severity",
                Value::One(LEVELS, settings.severity as usize),
                "",
                "← and → choose. Critical ones are also sent during the quiet hours.",
            ),
            Field::new(
                "Cooldown",
                text(settings.cooldown),
                "1h",
                "Time between two messages about the same thing, such as 30m or 1d.",
            ),
            Field::new(
                "Sent to",
                Value::To(settings.notify),
                "",
                "← and → move, Space chooses.",
            ),
            Field::new(
                "Leave out",
                Value::Text(settings.except.join(", ")),
                "nothing",
                "Names of disks, sensors, services and so on, with commas between them.",
            ),
            Field::new(
                "Message",
                text(settings.message),
                "written by Pocketop",
                "Your own text. {subject} and {value} are filled in.",
            ),
        ];
        match rule.as_ref().map(|rule| rule.source) {
            Some(RuleSource::File) => fields.iter_mut().for_each(|field| field.fixed = true),
            Some(RuleSource::Preset | RuleSource::Changed) => {
                fields[NAME].fixed = true;
                fields[NAME].hint = "It comes with Pocketop, so it keeps its name.";
            }
            _ => {}
        }
        let focus = if rule.is_some() { WHEN } else { NAME };
        let mut form = Self::new(About::Rule(rule), fields);
        form.know(receivers);
        form.go(focus, now);
        form
    }

    pub fn receiver(replaced: Option<&ReceiverInfo>, now: &Snapshot) -> Self {
        let kind = replaced.and_then(|old| KINDS.iter().position(|kind| *kind == old.kind));
        let mut name = Field::new(
            "Name",
            Value::Text(replaced.map_or(String::new(), |old| old.name.clone())),
            "",
            "Rules choose it by this name, such as phone or team.",
        );
        if replaced.is_some() {
            name.fixed = true;
            name.hint = "It keeps its name, because rules choose it by that.";
        }
        let about = About::Receiver(replaced.map(|old| old.name.clone()));
        let mut form = Self::new(about, receiver_fields(kind.unwrap_or(0), name));
        form.go(if replaced.is_some() { FIRST } else { KIND }, now);
        form
    }

    fn new(about: About, fields: Vec<Field>) -> Self {
        Self {
            about,
            before: fields.iter().map(|field| field.value.clone()).collect(),
            fields,
            focus: 0,
            cursor: 0,
            receivers: Vec::new(),
            problem: None,
            saving: None,
            leaving: false,
            list: Vec::new(),
            pick: None,
            offset: 0,
        }
    }

    pub fn is_rule(&self) -> bool {
        matches!(self.about, About::Rule(_))
    }

    pub fn is_read_only(&self) -> bool {
        self.fields.iter().all(|field| field.fixed)
    }

    /// For the agent or for an answer, so nothing can be typed.
    fn is_waiting(&self) -> bool {
        self.saving.is_some() || self.leaving
    }

    pub fn is_changed(&self) -> bool {
        let values = self.fields.iter().map(|field| &field.value);
        !values.eq(&self.before)
    }

    /// Saving it would only turn a rule of Pocketop into a changed one.
    pub fn is_untouched_rule(&self) -> bool {
        matches!(self.about, About::Rule(Some(_))) && !self.is_changed()
    }

    pub fn title(&self) -> String {
        match &self.about {
            About::Rule(None) => "New rule".into(),
            About::Rule(Some(rule)) => {
                let state = if rule.on { "" } else { ", switched off" };
                format!("Rule: {}{state}", rule.settings.name)
            }
            About::Receiver(None) => "New receiver".into(),
            About::Receiver(Some(name)) => format!("Receiver: {name}"),
        }
    }

    pub fn is_replacement(&self) -> bool {
        matches!(self.about, About::Receiver(Some(_)))
    }

    /// The name that it has once it is saved.
    pub fn name(&self) -> &str {
        let place = if self.is_rule() { NAME } else { RECEIVER };
        self.fields[place].text().trim()
    }

    /// Receivers can arrive after the form was opened.
    pub fn know(&mut self, receivers: &[ReceiverInfo]) {
        let Some(Value::To(chosen)) = self.before.get(TO) else {
            return;
        };
        let known = receivers.iter().map(|receiver| &receiver.name);
        for name in known.chain(chosen.iter().flatten()) {
            if !self.receivers.contains(name) {
                self.receivers.push(name.clone());
            }
        }
    }

    /// The choices of `Sent to`, and which ones are chosen.
    pub fn choices(&self, to: &Option<Vec<String>>) -> Vec<(String, bool)> {
        let is_chosen = |name| to.as_ref().is_some_and(|names| names.contains(name));
        let names = self.receivers.iter();
        let names = names.map(|name| (name.clone(), is_chosen(name)));
        let config = ("as the config says".to_owned(), to.is_none());
        std::iter::once(config).chain(names).collect()
    }

    /// What helps with the field in focus.
    pub fn hint(&self) -> String {
        let field = &self.fields[self.focus];
        match &field.value {
            Value::Secret(text) if !text.is_empty() => {
                format!("{} {} characters.", field.hint, text.chars().count())
            }
            Value::To(Some(names)) if names.is_empty() => {
                format!("{} Now nobody gets a message.", field.hint)
            }
            Value::To(None) => match &self.about {
                About::Rule(Some(rule)) if rule.settings.notify.is_none() => {
                    let names = match rule.goes_to.join(", ") {
                        names if names.is_empty() => "nobody".into(),
                        names => names,
                    };
                    format!("{} The config sends it to {names}.", field.hint)
                }
                _ => field.hint.into(),
            },
            Value::Text(text) if self.is_rule() && self.focus == WHEN && !text.is_empty() => {
                match self.mistake(WHEN) {
                    None => "This works. Change the number, or choose with ↓ and Enter.".into(),
                    Some(_) if self.list.is_empty() => String::new(),
                    Some(_) => "Choose with ↑ ↓ and Enter, or go on typing.".into(),
                }
            }
            _ => field.hint.into(),
        }
    }

    // ---- Mistakes ----

    /// What is wrong with a field, as far as that can be said without the agent.
    pub fn mistake(&self, place: usize) -> Option<String> {
        let field = &self.fields[place];
        let text = field.text().trim();
        if text.is_empty() {
            let needed = field.empty.is_empty() && !matches!(field.value, Value::To(_));
            return needed.then(|| "This cannot be empty.".into());
        }
        if self.is_rule() {
            return match place {
                WHEN => {
                    let problem = pocketop_alerts::check_condition(text).err()?;
                    problem.lines().next().map(str::to_owned)
                }
                LASTING | COOLDOWN => text.parse::<Period>().err(),
                _ => None,
            };
        }
        let is_port = |text: &str| text.parse::<u16>().is_ok_and(|port| port > 0);
        (field.label == "Port" && !is_port(text)).then(|| format!("`{text}` is no port"))
    }

    /// Where the mistake in the condition is, in characters.
    pub fn marked(&self, place: usize) -> Range<usize> {
        let text = self.fields[place].text();
        if !self.is_rule() || place != WHEN || text.trim().is_empty() {
            return 0..0;
        }
        let problem = pocketop_alerts::check_condition(text).err();
        let marks = problem.as_ref().and_then(|problem| problem.lines().nth(2));
        let marks = marks.and_then(|marks| marks.strip_prefix("    "));
        marks.map_or(0..0, |marks| {
            let start = marks.len() - marks.trim_start().len();
            start..marks.len()
        })
    }

    // ---- Input ----

    /// Returns what the form cannot do itself.
    pub fn on_key(&mut self, event: KeyEvent, now: &Snapshot) -> Option<Action> {
        let control = commands::is_control(event);
        if self.leaving {
            return match event.code {
                KeyCode::Char('y') => Some(Action::Confirm(false)),
                KeyCode::Char('n') | KeyCode::Esc => Some(Action::Close),
                _ => None,
            };
        }
        if event.code == KeyCode::Esc {
            return Some(Action::Close);
        }
        // What the agent has is what is on screen.
        if self.saving.is_some() {
            return None;
        }
        let last = self.fields.len() - 1;
        let next = (self.focus + 1) % self.fields.len();
        match event.code {
            KeyCode::Char('s') if control => return Some(Action::Save),
            KeyCode::Enter => match self.pick {
                Some(pick) => self.choose(pick, now),
                None if self.is_read_only() => return Some(Action::Close),
                None if self.focus == last => return Some(Action::Save),
                None => self.go(next, now),
            },
            KeyCode::Tab => self.go(next, now),
            KeyCode::BackTab => self.go((self.focus + last) % self.fields.len(), now),
            KeyCode::Down => match self.pick.map_or(0, |pick| pick + 1) {
                pick if pick < self.list.len() => self.pick = Some(pick),
                _ => self.go((self.focus + 1).min(last), now),
            },
            KeyCode::Up => match self.pick {
                Some(pick) => self.pick = pick.checked_sub(1),
                None => self.go(self.focus.saturating_sub(1), now),
            },
            _ => self.edit(event, control, now),
        }
        None
    }

    fn edit(&mut self, event: KeyEvent, control: bool, now: &Snapshot) {
        let choices = self.receivers.len() + 1;
        let field = &mut self.fields[self.focus];
        if field.fixed {
            return;
        }
        let code = event.code;
        match &mut field.value {
            Value::One(names, at) => {
                let at = match code {
                    KeyCode::Left => (*at + names.len() - 1) % names.len(),
                    KeyCode::Right | KeyCode::Char(' ') => (*at + 1) % names.len(),
                    _ => return,
                };
                self.mark(self.focus, at, now);
            }
            Value::To(_) => match code {
                KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
                KeyCode::Right => self.cursor = (self.cursor + 1).min(choices - 1),
                KeyCode::Char(' ') => self.mark(self.focus, self.cursor, now),
                _ => {}
            },
            Value::Text(text) | Value::Secret(text) => {
                let (before, after) = text.split_at(self.cursor);
                let left = before.chars().next_back().map_or(0, char::len_utf8);
                let right = after.chars().next().map_or(0, char::len_utf8);
                match code {
                    KeyCode::Char('u') if control => {
                        text.clear();
                        self.cursor = 0;
                    }
                    KeyCode::Char(typed) if !control => {
                        return self.insert(typed.encode_utf8(&mut [0; 4]), now);
                    }
                    KeyCode::Backspace if left > 0 => {
                        self.cursor -= left;
                        text.remove(self.cursor);
                    }
                    KeyCode::Delete if right > 0 => _ = text.remove(self.cursor),
                    KeyCode::Left => self.cursor -= left,
                    KeyCode::Right => self.cursor += right,
                    KeyCode::Home => self.cursor = 0,
                    KeyCode::End => self.cursor = text.len(),
                    _ => return,
                }
                self.typed(now);
            }
        }
    }

    pub fn paste(&mut self, pasted: &str, now: &Snapshot) {
        if self.is_waiting() || self.fields[self.focus].fixed {
            return;
        }
        let pasted = pasted.trim_matches(['\r', '\n']);
        let is_secret = matches!(self.fields[self.focus].value, Value::Secret(_));
        // A token that was broken into lines is still one token.
        let pasted = match is_secret {
            true => pasted.replace(['\r', '\n'], ""),
            false => pasted.replace("\r\n", " ").replace(['\r', '\n', '\t'], " "),
        };
        self.insert(&pasted.replace(char::is_control, ""), now);
    }

    fn insert(&mut self, new: &str, now: &Snapshot) {
        if let Value::Text(text) | Value::Secret(text) = &mut self.fields[self.focus].value
            && text.len() + new.len() <= LONGEST
        {
            text.insert_str(self.cursor, new);
            self.cursor += new.len();
            self.typed(now);
        }
    }

    pub fn go(&mut self, focus: usize, now: &Snapshot) {
        self.focus = focus;
        self.cursor = match &self.fields[focus].value {
            Value::Text(text) | Value::Secret(text) => text.len(),
            _ => 0,
        };
        self.suggest(now);
    }

    fn typed(&mut self, now: &Snapshot) {
        self.problem = None;
        self.suggest(now);
    }

    fn suggest(&mut self, now: &Snapshot) {
        let (list, is_fine) = self.suggestions(now);
        // Enter takes the best one, unless the text needs none.
        self.pick = (!is_fine && !list.is_empty()).then_some(0);
        self.list = list;
        self.offset = 0;
    }

    /// Names can arrive or go while someone chooses.
    pub fn refresh(&mut self, now: &Snapshot) {
        if self.list.is_empty() {
            return self.suggest(now);
        }
        let picked = self.pick.and_then(|pick| self.list.get(pick)).cloned();
        self.list = self.suggestions(now).0;
        self.pick = self
            .list
            .iter()
            .position(|one| Some(one) == picked.as_ref());
    }

    fn suggestions(&self, now: &Snapshot) -> suggest::Suggestions {
        if !self.is_rule() || self.is_read_only() {
            return (Vec::new(), true);
        }
        let text = self.fields[self.focus].text();
        match self.focus {
            WHEN => suggest::condition(text, self.cursor, now),
            EXCEPT => suggest::left_out(text, self.cursor, self.fields[WHEN].text(), now),
            _ => (Vec::new(), true),
        }
    }

    /// Moves through the suggestions.
    pub fn scroll(&mut self, by: isize) {
        let last = self.list.len().saturating_sub(1);
        let pick = self.pick.map_or(0, |pick| pick.saturating_add_signed(by));
        self.pick = (!self.list.is_empty()).then_some(pick.min(last));
    }

    /// Takes a suggestion.
    pub fn choose(&mut self, pick: usize, now: &Snapshot) {
        let Some(chosen) = self.list.get(pick).cloned() else {
            return;
        };
        if self.is_waiting() {
            return;
        }
        if let Value::Text(text) = &mut self.fields[self.focus].value {
            *text = chosen.text;
            self.cursor = chosen.cursor;
            self.typed(now);
        }
    }

    /// Chooses one of the choices of a field, or no longer.
    pub fn mark(&mut self, place: usize, choice: usize, now: &Snapshot) {
        if self.is_waiting() || self.fields[place].fixed {
            return;
        }
        self.go(place, now);
        self.problem = None;
        let name = choice.checked_sub(1).and_then(|at| self.receivers.get(at));
        match &mut self.fields[place].value {
            Value::One(_, at) => {
                *at = choice;
                if !self.is_rule() {
                    self.set_kind(choice);
                }
            }
            Value::To(to) => {
                self.cursor = choice;
                match name {
                    None => *to = if to.is_some() { None } else { Some(Vec::new()) },
                    Some(name) => {
                        let names = to.get_or_insert_default();
                        match names.iter().position(|other| other == name) {
                            Some(at) => _ = names.remove(at),
                            None => names.push(name.clone()),
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// The fields of another type. What both have stays.
    fn set_kind(&mut self, kind: usize) {
        let mut old = std::mem::take(&mut self.fields);
        self.fields = receiver_fields(kind, old.remove(RECEIVER));
        self.before.truncate(FIRST);
        self.before[KIND] = self.fields[KIND].value.clone();
        for field in &mut self.fields[FIRST..] {
            self.before.push(field.value.clone());
            if let Some(same) = old.iter().find(|other| other.label == field.label) {
                field.value = same.value.clone();
            }
        }
    }

    // ---- Saving ----

    /// What to ask the agent for. Goes to the first field with a mistake if there is one.
    pub fn request(&mut self, now: &Snapshot) -> Option<Request> {
        self.problem = None;
        for place in 0..self.fields.len() {
            if let Some(mistake) = self.mistake(place) {
                self.go(place, now);
                self.problem = Some(mistake);
                return None;
            }
        }
        Some(match &self.about {
            About::Rule(rule) => Request::SetRule {
                before: rule.as_ref().map(|rule| rule.settings.name.clone()),
                rule: self.rule_settings(rule.as_ref().map(|rule| &rule.settings)),
            },
            About::Receiver(before) => Request::SetReceiver {
                name: self.name().to_owned(),
                replace: before.is_some(),
                receiver: self.receiver_settings(),
            },
        })
    }

    /// What was not touched stays exactly as it was, such as a name with a comma in it.
    fn rule_settings(&self, before: Option<&RuleSettings>) -> RuleSettings {
        let mut rule = before.cloned().unwrap_or_else(blank);
        for (place, field) in self.fields.iter().enumerate() {
            if field.value == self.before[place] {
                continue;
            }
            let text = || field.text().trim().to_owned();
            match (place, &field.value) {
                (NAME, _) => rule.name = text(),
                (WHEN, _) => rule.when = text(),
                (LASTING, _) => rule.lasting = optional(text()),
                (LEVEL, Value::One(_, at)) => {
                    rule.severity = [Severity::Info, Severity::Warning, Severity::Critical][*at];
                }
                (COOLDOWN, _) => rule.cooldown = optional(text()),
                (TO, Value::To(to)) => rule.notify.clone_from(to),
                (EXCEPT, _) => rule.except = names_like(&text(), &rule.except),
                (MESSAGE, _) => rule.message = optional(text()),
                _ => {}
            }
        }
        rule
    }

    fn receiver_settings(&self) -> ReceiverSettings {
        use ReceiverSettings as S;
        let text = |label| {
            let field = self.fields[FIRST..].iter().find(|one| one.label == label);
            field.map_or(String::new(), |field| match &field.value {
                // A password can end with a space.
                Value::Secret(secret) if label == "Password" => secret.clone(),
                _ => field.text().trim().to_owned(),
            })
        };
        let url = text("Address");
        let token = text("Token");
        match self.fields[KIND].text() {
            "ntfy" => S::Ntfy {
                url,
                token: optional(token),
            },
            "telegram" => S::Telegram {
                token,
                chat: text("Chat"),
            },
            "discord" => S::Discord { url },
            "slack" => S::Slack { url },
            "gotify" => S::Gotify { url, token },
            "email" => S::Email {
                host: text("Server"),
                port: text("Port").parse().ok(),
                user: optional(text("User")),
                password: optional(text("Password")),
                from: text("From"),
                to: names(&text("To")),
            },
            _ => S::Webhook {
                url,
                body: optional(text("Body")),
            },
        }
    }
}

fn blank() -> RuleSettings {
    RuleSettings {
        name: String::new(),
        when: String::new(),
        severity: Severity::Warning,
        lasting: None,
        cooldown: None,
        except: Vec::new(),
        notify: None,
        message: None,
    }
}

fn optional(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

fn names(text: &str) -> Vec<String> {
    let names = text.split(',').map(str::trim);
    names
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Names from before can have a comma in them, so they are found first.
fn names_like(text: &str, before: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let old = before.iter().find(|name| {
            let after = rest.strip_prefix(name.as_str());
            name.contains(',')
                && after.is_some_and(|after| after.is_empty() || after.starts_with(','))
        });
        let end = old.map_or_else(|| rest.find(',').unwrap_or(rest.len()), String::len);
        found.push(rest[..end].trim().to_owned());
        rest = rest[end..].trim_start_matches(',').trim_start();
    }
    found.retain(|name| !name.is_empty());
    found
}

fn receiver_fields(kind: usize, name: Field) -> Vec<Field> {
    let text = |label, empty, hint| Field::new(label, Value::Text(String::new()), empty, hint);
    let secret = |label, empty, hint| Field::new(label, Value::Secret(String::new()), empty, hint);
    let address = |hint| text("Address", "", hint);
    let others = match KINDS[kind] {
        "ntfy" => vec![
            address("With the topic, such as https://ntfy.sh/my-secret-topic."),
            secret("Token", "none", "Only if the topic needs one."),
        ],
        "telegram" => vec![
            secret("Token", "", "Of your bot, from @BotFather."),
            text(
                "Chat",
                "",
                "Its number, or @ and the name of a channel. Write to the bot first.",
            ),
        ],
        "discord" => vec![address(
            "Of a webhook, such as https://discord.com/api/webhooks/...",
        )],
        "slack" => vec![address(
            "Of a webhook, such as https://hooks.slack.com/services/...",
        )],
        "gotify" => vec![
            address("Of the server, such as https://gotify.example.com."),
            secret("Token", "", "Of an application, not of a client."),
        ],
        "email" => vec![
            text("Server", "", "Such as smtp.example.com."),
            text("Port", "587", "587 for STARTTLS, 465 for TLS."),
            text("User", "no login", "Often the address."),
            secret("Password", "no login", "Some need an app password."),
            text("From", "", "Such as Pocketop <me@example.com>."),
            text("To", "", "One or more addresses, with commas between them."),
        ],
        _ => vec![
            address("It gets a POST for every message."),
            text(
                "Body",
                "everything as JSON",
                "{message}, {title}, {severity} and more are filled in, see docs/alerts.md.",
            ),
        ],
    };
    let kind = Field::new(
        "Type",
        Value::One(KINDS, kind),
        "",
        "← and → choose where the messages go.",
    );
    [kind, name].into_iter().chain(others).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(form: &mut Form, code: KeyCode) -> Option<Action> {
        form.on_key(KeyEvent::from(code), &Snapshot::default())
    }

    #[test]
    fn names_with_a_comma_survive_a_change_next_to_them() {
        let before = ["Core 0, left".to_owned(), "Tctl".to_owned()];
        for (text, expected) in [
            (
                "Core 0, left, Tctl, new",
                vec!["Core 0, left", "Tctl", "new"],
            ),
            ("new,Core 0, left", vec!["new", "Core 0, left"]),
            ("Core 0, leftover", vec!["Core 0", "leftover"]),
            (" , ", vec![]),
        ] {
            assert_eq!(names_like(text, &before), expected, "{text}");
        }
    }

    #[test]
    fn text_is_edited_at_the_cursor() {
        let now = Snapshot::default();
        let mut form = Form::rule(None, &[], &now);
        form.paste("dïsk\nfull\r\n", &now);
        for _ in 0..8 {
            press(&mut form, KeyCode::Left);
        }
        press(&mut form, KeyCode::Backspace);
        press(&mut form, KeyCode::Char('D'));
        press(&mut form, KeyCode::Delete);
        press(&mut form, KeyCode::Char('i'));
        assert_eq!(form.name(), "Disk full");
        press(&mut form, KeyCode::Home);
        press(&mut form, KeyCode::Backspace);
        press(&mut form, KeyCode::End);
        press(&mut form, KeyCode::Delete);
        assert_eq!(form.name(), "Disk full");
        assert!(form.is_changed());
        let clear = KeyEvent::new(
            KeyCode::Char('u'),
            ratatui::crossterm::event::KeyModifiers::CONTROL,
        );
        form.on_key(clear, &now);
        assert!(!form.is_changed());
    }

    #[test]
    fn what_was_not_touched_is_saved_as_it_was() {
        let now = Snapshot::default();
        let mut settings = blank();
        settings.name = "odd".into();
        settings.when = " temperature.celsius>97 and temperature.celsius<120 ".into();
        settings.except = vec!["Core 0, left".into()];
        settings.notify = Some(vec!["gone".into()]);
        settings.lasting = Some("90s".into());
        let rule = AlertRule {
            settings: settings.clone(),
            source: RuleSource::Own,
            on: true,
            goes_to: Vec::new(),
        };
        let mut form = Form::rule(Some(rule), &[], &now);
        assert!(!form.is_changed());
        form.mark(LEVEL, 2, &now);
        let Some(Request::SetRule { before, rule }) = form.request(&now) else {
            panic!("{:?}", form.problem);
        };
        settings.severity = Severity::Critical;
        assert_eq!((before.as_deref(), rule), (Some("odd"), settings));
    }

    #[test]
    fn another_type_keeps_what_both_have() {
        let now = Snapshot::default();
        let mut form = Form::receiver(None, &now);
        assert_eq!(form.request(&now), None);
        assert_eq!(form.focus, RECEIVER, "the first one that is empty");
        form.paste("phone", &now);
        form.go(FIRST, &now);
        form.paste("https://a.b/c", &now);
        for (kind, name) in KINDS.iter().enumerate() {
            form.mark(KIND, kind, &now);
            assert_eq!(form.name(), "phone");
            assert_eq!(form.fields.len(), form.before.len(), "{name}");
            for place in FIRST..form.fields.len() {
                form.go(place, &now);
                let text = if form.fields[place].label == "Port" {
                    "25"
                } else {
                    "x"
                };
                form.paste(text, &now);
            }
            let Some(Request::SetReceiver { receiver, .. }) = form.request(&now) else {
                panic!("{name}: {:?}", form.problem);
            };
            let sent = format!("{receiver:?}").to_lowercase();
            assert!(sent.starts_with(name), "{sent}");
            assert!(!sent.contains("\"\"") && !sent.contains("none"), "{sent}");
        }
        form.mark(KIND, 5, &now);
        form.go(3, &now);
        form.paste("9", &now);
        form.paste("99999", &now);
        assert_eq!(form.request(&now), None, "no such port");
    }
}
