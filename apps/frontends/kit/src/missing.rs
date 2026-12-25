use std::collections::BTreeMap;

use crate::{Alert, Failure};

/// Something that one question is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Topic {
    Alerts,
    Rules,
    Events,
    /// Values over time, such as the load of the processor.
    History,
    /// What programs used.
    Usage,
    /// What ran at one moment.
    Moment,
    Log,
}

impl Topic {
    fn words(self) -> &'static str {
        match self {
            Self::Alerts => "alerts",
            Self::Rules => "alert rules",
            Self::Events => "events",
            Self::History => "readings of the past",
            Self::Usage => "records of single programs",
            Self::Moment => "processes of this moment",
            Self::Log => "lines of the system log",
        }
    }
}

/// Which questions failed, and why. What was asked for is then empty, but not because there is nothing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Missing(BTreeMap<Topic, Failure>);

impl Missing {
    pub(crate) fn add(&mut self, topic: Topic, why: Failure) {
        self.0.insert(topic, why);
    }

    pub(crate) fn remove(&mut self, topic: Topic) {
        self.0.remove(&topic);
    }

    /// The answer, or nothing and a note about it.
    pub(crate) fn take<T: Default>(&mut self, topic: Topic, answer: Result<T, Failure>) -> T {
        answer.unwrap_or_else(|why| {
            self.add(topic, why);
            T::default()
        })
    }

    pub fn why(&self, topic: Topic) -> Option<&str> {
        self.0.get(&topic).map(String::as_str)
    }

    /// A sentence for the place of what is missing.
    pub fn say(&self, topic: Topic) -> Option<String> {
        self.why(topic).map(|why| sentence(&[topic], why))
    }

    /// These words, or the reason why nobody knows whether they are true.
    pub fn or(&self, topic: Topic, words: &str) -> String {
        self.say(topic).unwrap_or_else(|| words.into())
    }

    /// The same for places with little room.
    pub fn or_brief(&self, topic: Topic, words: String) -> String {
        match self.why(topic) {
            Some(_) => format!("{} not available", topic.words()),
            None => words,
        }
    }

    /// One sentence for each reason.
    pub(crate) fn sentences(&self) -> Vec<String> {
        let mut reasons: Vec<(&str, Vec<Topic>)> = Vec::new();
        for (topic, why) in &self.0 {
            match reasons.iter_mut().find(|one| one.0 == why) {
                Some((_, topics)) => topics.push(*topic),
                None => reasons.push((why, vec![*topic])),
            }
        }
        let all = reasons.iter();
        all.map(|(why, topics)| sentence(topics, why)).collect()
    }

    /// Nobody may think that all is well only because a question failed, so it needs a look itself.
    pub(crate) fn alerts(&self, now: i64) -> Vec<Alert> {
        let alert = |message| Alert {
            rule: "answers of the agent".into(),
            subject: "agent".into(),
            severity: "warning".into(),
            message,
            since: now,
        };
        self.sentences().into_iter().map(alert).collect()
    }
}

fn sentence(topics: &[Topic], why: &str) -> String {
    let words: Vec<&str> = topics.iter().map(|topic| topic.words()).collect();
    let words = match words.split_last() {
        Some((last, others)) if !others.is_empty() => format!("{} and {last}", others.join(", ")),
        _ => words.concat(),
    };
    format!("The {words} are not available: {why}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_that_failed_for_one_reason_are_one_sentence() {
        let mut missing = Missing::default();
        let none: Vec<Alert> = missing.take(Topic::Rules, Err("It is old.".into()));
        assert!(none.is_empty());
        missing.add(Topic::Events, "It is old.".into());
        missing.add(Topic::Usage, "No time.".into());
        let all = [
            "The alert rules and events are not available: It is old.",
            "The records of single programs are not available: No time.",
        ];
        assert_eq!(missing.sentences(), all);
        assert_eq!(missing.alerts(7)[1].since, 7);
        assert_eq!(missing.or(Topic::Usage, "None."), all[1]);
        let brief = missing.or_brief(Topic::Rules, "0 rules".into());
        assert_eq!(brief, "alert rules not available");
        missing.remove(Topic::Usage);
        assert_eq!(missing.or(Topic::Usage, "None."), "None.");
        assert_eq!(missing.say(Topic::Usage), None);
    }
}
