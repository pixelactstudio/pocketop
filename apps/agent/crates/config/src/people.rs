use std::collections::BTreeMap;

use serde::Deserialize;

use crate::values::set;
use crate::{Config, Error};

/// By a name of your choice, which the log shows.
pub type People = BTreeMap<String, Person>;

/// Somebody whose devices get in without pairing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// How to recognize them, such as `tailscale:maya@example.com`.
    pub is: Vec<String>,
    /// What their devices may do besides looking.
    #[serde(default)]
    pub may: Vec<Right>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    /// Changes nothing, because everybody here may do it. It can be written to make it clear.
    Look,
    Kill,
    Services,
    Alerts,
    Logs,
    Settings,
    Invite,
}

/// Who can say whose device it is.
const PROVIDERS: [&str; 1] = ["tailscale"];

impl Person {
    pub fn is(&self, provider: &str, id: &str) -> bool {
        let mut all = self.is.iter().filter_map(|one| one.split_once(':'));
        all.any(|one| one == (provider, id))
    }

    pub fn is_from(&self, provider: &str) -> bool {
        let mut all = self.is.iter().filter_map(|one| one.split_once(':'));
        all.any(|(name, _)| name == provider)
    }
}

/// The text of a config file with this person in it, who may only look. The rest stays as it is.
pub fn let_in(text: &str, provider: &str, id: &str) -> Result<String, Error> {
    let before = Config::parse(text)?;
    if before.people.values().any(|person| person.is(provider, id)) {
        return Ok(text.into());
    }
    let short: String = id
        .split('@')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let short = if short.is_empty() { "me".into() } else { short };
    let name = (1..)
        .map(|number| match number {
            1 => short.clone(),
            _ => format!("{short}{number}"),
        })
        .find(|name| !before.people.contains_key(name))
        .expect("numbers do not run out");
    // TOML reads a JSON string of ASCII the same way. Others are written as they are.
    let quoted = format!("{provider}:{id}")
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let text = set(
        text,
        &format!("people.{name}"),
        "is",
        &format!("[\"{quoted}\"]"),
    )?;

    let mut expected = before;
    let person = Person {
        is: vec![format!("{provider}:{id}")],
        may: Vec::new(),
    };
    expected.people.insert(name, person);
    match Config::parse(&text) {
        Ok(config) if config == expected => Ok(text),
        _ => Err(Error::Invalid(
            "the section people is written in a way that only you can change".into(),
        )),
    }
}

pub(crate) fn check(people: &People, problems: &mut Vec<String>) {
    for (name, person) in people {
        if person.is.is_empty() {
            problems.push(format!("people.{name}.is must say how to recognize them"));
        }
        for way in &person.is {
            let is_known = way.split_once(':').is_some_and(|(provider, id)| {
                PROVIDERS.contains(&provider) && !id.trim().is_empty()
            });
            if !is_known {
                problems.push(format!(
                    "people.{name}.is has `{way}`, but it must be `tailscale:` and the login there, \
                     such as `tailscale:maya@example.com`"
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lets_somebody_in_once_and_keeps_the_rest() {
        let text = "# Mine.\n[remote]\nport = 7000\n";
        let once = let_in(text, "tailscale", "maya.k@example.com").unwrap();
        assert_eq!(
            once,
            "# Mine.\n[remote]\nport = 7000\n\n[people.mayak]\nis = [\"tailscale:maya.k@example.com\"]\n"
        );
        assert_eq!(
            let_in(&once, "tailscale", "maya.k@example.com").unwrap(),
            once
        );
        // Another one with the same short name.
        let twice = let_in(&once, "tailscale", "mayak@example.org").unwrap();
        let people = Config::parse(&twice).unwrap().people;
        assert!(people["mayak2"].is("tailscale", "mayak@example.org"));
        assert!(people["mayak2"].may.is_empty());
        // What Tailscale says must not write other settings.
        let odd = "a\"]\nmay = [\"kill\"]\n#";
        assert!(let_in("", "tailscale", odd).is_err());
    }

    #[test]
    fn names_mistakes() {
        for (text, expected) in [
            ("[people.maya]\nis = []", "people.maya.is"),
            (
                "[people.maya]\nis = [\"maya@example.com\"]",
                "tailscale:maya",
            ),
            ("[people.maya]\nis = [\"other:maya\"]", "other:maya"),
            (
                "[people.maya]\nis = [\"tailscale:m\"]\nmay = [\"all\"]",
                "all",
            ),
            ("[people.maya]\nmay = [\"kill\"]", "is"),
        ] {
            let error = Config::parse(text).unwrap_err().to_string();
            assert!(error.contains(expected), "{text}: {error}");
        }
    }
}
