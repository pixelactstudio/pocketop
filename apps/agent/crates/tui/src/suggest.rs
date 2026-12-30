//! What a form offers while a condition is typed, so nobody has to know its language. Everything
//! offered is checked first, so choosing one never makes a mistake.

use pocketop_alerts::check_condition;
use pocketop_core::Snapshot;

use crate::fuzzy::Fuzzy;

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub about: String,
    /// How it is written, when that says more.
    pub example: &'static str,
    /// The whole text once it is chosen, and where the cursor is then.
    pub text: String,
    pub cursor: usize,
}

/// Suggestions, and whether the text is fine without them.
pub type Suggestions = (Vec<Suggestion>, bool);

/// Everything that can be watched, with a limit to start from. The most common ones first.
const OFFERS: &[(&str, &str)] = &[
    ("Disk: how full", "disk.used_percent > 90"),
    ("Disk: space left", "disk.free_bytes < 10GB"),
    (
        "Disk: how many inodes are used",
        "disk.inodes_used_percent > 90",
    ),
    ("Disk: a drive says that it fails", "disk.failing > 0"),
    ("Disk: how worn an SSD is", "disk.wear_percent > 90"),
    ("Service: is not running", "service[\"\"] stopped"),
    ("Service: any of them failed", "service failed"),
    ("Process: is not running", "process[\"\"] stopped"),
    ("Container: is not running", "container[\"\"] stopped"),
    ("Process: processor use", "process.cpu_percent > 100"),
    (
        "Process: memory use in percent",
        "process.memory_percent > 50",
    ),
    ("Process: memory use in bytes", "process.memory_bytes > 2GB"),
    ("Processor: how busy", "cpu.used_percent > 90"),
    (
        "Processor: how busy one core is",
        "cpu.core_used_percent > 95",
    ),
    ("Processor: load", "cpu.load > 8"),
    ("Processor: power", "cpu.watts > 150"),
    ("Memory: use in percent", "memory.used_percent > 90"),
    ("Memory: use in bytes", "memory.used_bytes > 8GB"),
    ("Swap: how full", "swap.used_percent > 80"),
    ("Temperature of a sensor", "temperature.celsius > 90"),
    ("Fan: turns per minute", "fan.rpm < 200"),
    ("Network: download", "network.down_rate > 50MB"),
    ("Network: upload", "network.up_rate > 50MB"),
    ("Disk: reading", "disk.read_rate > 100MB"),
    ("Disk: writing", "disk.write_rate > 100MB"),
    ("Disk: how busy", "disk.busy_percent > 90"),
    ("Graphics card: how busy", "gpu.used_percent > 95"),
    ("Graphics card: memory use", "gpu.memory_used_percent > 90"),
    ("Graphics card: temperature", "gpu.celsius > 85"),
    ("Graphics card: power", "gpu.watts > 250"),
    ("Battery: charge left", "battery.percent < 20"),
    ("Battery: power", "battery.watts > 40"),
    ("Battery: runs down", "battery.discharging > 0"),
    (
        "Battery: what it holds of its original capacity",
        "battery.health_percent < 60",
    ),
    ("Battery: charge cycles", "battery.cycles > 1000"),
];

const AND: &str = " and ";
/// Where a name goes. The cursor is between the quotes then.
const NO_NAME: &str = "[\"\"]";

/// For the condition of a rule, with the cursor at a place in it.
pub fn condition(text: &str, cursor: usize, now: &Snapshot) -> Suggestions {
    let (before, after) = text.split_at(cursor);
    if let Some(start) = open_name(before) {
        return name(text, start, cursor, now);
    }
    let plain = without_names(text);
    let mut found = Vec::new();
    let mut offer = |about: &str, example, text: String, cursor| {
        if check_condition(&text.replace(NO_NAME, "[\"x\"]")).is_ok() {
            found.push(Suggestion {
                about: about.into(),
                example,
                text,
                cursor,
            });
        }
    };

    if check_condition(text).is_err() {
        let start = plain[..cursor].rfind(AND).map_or(0, |at| at + AND.len());
        let end = plain[cursor..].find(AND);
        let end = end.map_or(text.len(), |at| cursor + at).max(start);
        let words = plain[start..end].trim();
        if !words.contains(['<', '>', '=', '[']) {
            let mut fuzzy = Fuzzy::new(words);
            let mut offers: Vec<_> = OFFERS
                .iter()
                .filter_map(|offer| {
                    Some((fuzzy.score(&format!("{} {}", offer.0, offer.1))?, offer))
                })
                .collect();
            // Stable, so equal ones stay in the order of the list.
            offers.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            for (_, (about, example)) in offers {
                let inside = example.find(NO_NAME).map(|at| at + 2);
                let cursor = start + inside.unwrap_or(example.len());
                let text = format!("{}{example}{}", &text[..start], &text[end..]);
                offer(about, example, text, cursor);
            }
        }
        return (found, false);
    }

    if !plain.contains(AND) {
        if let Some(at) = plain.find(['<', '>']) {
            let (about, other) = if plain[at..].starts_with('>') {
                ("Below this number instead of above", "<")
            } else {
                ("Above this number instead of below", ">")
            };
            let text = format!("{}{other}{}", &text[..at], &text[at + 1..]);
            offer(about, "", text, cursor);
        }
        if let Some((start, end)) = plain.find('[').zip(plain.find(']')) {
            let text = format!("{}{}", &text[..start], &text[end + 1..]);
            let end = text.len();
            offer("All of them, each on its own", "", text, end);
        } else {
            let is_name = |c: char| c.is_ascii_alphanumeric() || "._ ".contains(c);
            let start = text.len() - text.trim_start().len();
            let end = plain[start..].find(|c| !is_name(c) || c == ' ');
            let end = end.map_or(text.len(), |at| start + at);
            let text = format!("{}{NO_NAME}{}", &text[..end], &text[end..]);
            offer("Only one of them, by its name", "", text, end + 2);
        }
    }
    // Some cannot be combined, not even with themselves.
    if after.trim().is_empty() && check_condition(&[text, text].join(AND)).is_ok() {
        let text = text.trim_end().to_owned() + AND;
        let cursor = text.len();
        found.push(Suggestion {
            about: "Something else must hold at the same time".into(),
            example: "",
            text,
            cursor,
        });
    }
    (found, true)
}

/// For the name in quotes that begins at `start`.
fn name(text: &str, start: usize, cursor: usize, now: &Snapshot) -> Suggestions {
    let quote = if text[..start].ends_with('\'') {
        '\''
    } else {
        '"'
    };
    let typed = &text[start..cursor];
    let rest = text[cursor..].split_once(quote);
    let rest = rest.map_or(&text[cursor..], |(_, rest)| {
        rest.strip_prefix(']').unwrap_or(rest)
    });
    let plain = without_names(&text[..start]);
    let term = plain.rsplit(AND).next().unwrap_or(&plain);
    let all = names(term, now);
    let fits = |name: &&String| {
        let name = name.to_lowercase();
        name.contains(&typed.to_lowercase()) && !name.contains(quote)
    };
    let found = all.iter().filter(fits).filter(|name| *name != typed);
    let suggestion = |name: &String| {
        let text = format!("{}{name}{quote}]{rest}", &text[..start]);
        Suggestion {
            about: name.clone(),
            example: "",
            cursor: text.len(),
            text,
        }
    };
    let is_known = all.iter().any(|name| name == typed);
    (found.map(suggestion).collect(), is_known)
}

/// For the names to leave out, which have commas between them.
pub fn left_out(text: &str, cursor: usize, when: &str, now: &Snapshot) -> Suggestions {
    if cursor < text.len() {
        return (Vec::new(), true);
    }
    let (before, typed) = match text.rsplit_once(',') {
        Some((before, typed)) => (format!("{before}, "), typed.trim()),
        None => (String::new(), text.trim()),
    };
    let plain = without_names(when);
    let all = plain.split(AND).map(|term| names(term, now));
    let all = all.into_iter().find(|names| !names.is_empty());
    let all = all.unwrap_or_default();
    let is_there = |name: &str| before.split(',').any(|other| other.trim() == name);
    let found = all.iter().filter(|name| {
        let fits = name.to_lowercase().contains(&typed.to_lowercase());
        fits && *name != typed && !name.contains(',') && !is_there(name)
    });
    let suggestion = |name: &String| {
        let text = format!("{before}{name}");
        Suggestion {
            about: name.clone(),
            example: "",
            cursor: text.len(),
            text,
        }
    };
    let is_done = typed.is_empty() || all.iter().any(|name| name == typed);
    (found.map(suggestion).collect(), is_done)
}

/// What this machine has of the thing that a part of a condition begins with.
fn names(term: &str, now: &Snapshot) -> Vec<String> {
    let is_name = |c: char| c.is_ascii_alphanumeric() || "._".contains(c);
    let term = term.trim_start();
    let quantity = &term[..term.find(|c| !is_name(c)).unwrap_or(term.len())];
    let mut names: Vec<String> = match quantity.split('.').next() {
        Some("process") => {
            let processes = now.processes.iter();
            processes.map(|item| item.name.to_string()).collect()
        }
        Some("service") => now.services.iter().map(|item| item.name.clone()).collect(),
        Some("container") => {
            let containers = now.containers.iter();
            containers.map(|item| item.name.clone()).collect()
        }
        None | Some("") => Vec::new(),
        Some(_) => {
            let readings = now.readings().into_iter();
            readings
                .filter(|reading| reading.metric.name().starts_with(quantity))
                .map(|reading| reading.label)
                .collect()
        }
    };
    names.retain(|name| !name.is_empty() && !name.contains(char::is_control));
    names.sort_unstable();
    names.dedup();
    names
}

/// Where the name in quotes starts that is not over yet.
fn open_name(before: &str) -> Option<usize> {
    let mut open: Option<(char, usize)> = None;
    for (at, char) in before.char_indices() {
        match open {
            Some((quote, _)) if quote == char => open = None,
            None if "\"'".contains(char) => open = Some((char, at + 1)),
            _ => {}
        }
    }
    open.map(|(_, start)| start)
}

/// As long as before, but names cannot be taken for a part of the language.
fn without_names(text: &str) -> String {
    let mut quote = None;
    let mut plain = String::new();
    for char in text.chars() {
        match quote {
            Some(open) if open != char => {
                plain.extend(std::iter::repeat_n('_', char.len_utf8()));
                continue;
            }
            Some(_) => quote = None,
            None if "\"'".contains(char) => quote = Some(char),
            None => {}
        }
        plain.push(char);
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use pocketop_core::Metric;

    fn now() -> Snapshot {
        demo::snapshot(1_798_111_800_000)
    }

    /// Chooses the first suggestion that has this in it.
    #[track_caller]
    fn choose(text: &str, cursor: usize, wanted: &str) -> (String, usize) {
        let (found, _) = condition(text, cursor, &now());
        let one = found.iter().find(|one| one.about.contains(wanted));
        let one = one.unwrap_or_else(|| panic!("{wanted} is not in {found:?}"));
        (one.text.clone(), one.cursor)
    }

    #[test]
    fn everything_that_can_be_watched_is_offered() {
        let processes = ["cpu_percent", "memory_bytes", "memory_percent"];
        let processes = processes.map(|name| format!("process.{name}"));
        let metrics = Metric::ALL.iter().map(|metric| metric.name().to_owned());
        for name in metrics.chain(processes) {
            let start = format!("{name} ");
            assert!(
                OFFERS.iter().any(|(_, text)| text.starts_with(&start)),
                "{name}"
            );
        }
        let (all, is_done) = condition("", 0, &now());
        assert_eq!((all.len(), is_done), (OFFERS.len(), false), "all are valid");
    }

    #[test]
    fn a_condition_can_be_put_together_without_typing() {
        let (text, cursor) = choose("space left", 10, "space left");
        assert_eq!(text, "disk.free_bytes < 10GB");
        let (text, cursor) = choose(&text, cursor, "Only one");
        assert_eq!(text, "disk.free_bytes[\"\"] < 10GB");
        let (text, cursor) = choose(&text, cursor, "/media");
        assert_eq!(text, "disk.free_bytes[\"/media\"] < 10GB");
        let (above, _) = choose(&text, cursor, "Above");
        assert_eq!(above, "disk.free_bytes[\"/media\"] > 10GB");
        assert_eq!(
            choose(&text, cursor, "All of them").0,
            "disk.free_bytes < 10GB"
        );
        let (text, cursor) = choose(&text, cursor, "Something else");
        let (found, _) = condition(&text, cursor, &now());
        assert!(found.iter().all(|one| !one.about.starts_with("Process:")));
        let (text, _) = choose(&text, cursor, "Disk: how full");
        assert_eq!(
            text,
            "disk.free_bytes[\"/media\"] < 10GB and disk.used_percent > 90"
        );
        assert_eq!(check_condition(&text), Ok(()));
    }

    #[test]
    fn names_come_from_this_machine() {
        let (text, cursor) = choose("", 0, "Service: is not running");
        assert_eq!(&text[..cursor], "service[\"");
        let (text, _) = choose(&text, cursor, "nginx.service");
        assert_eq!(text, "service[\"nginx.service\"] stopped");
        // One that does not run now can still be typed.
        let text = "process[\"zzz\"] stopped";
        assert_eq!(condition(text, 12, &now()).0, []);
        assert!(condition(text, text.len(), &now()).1);
        // A name can look like the language.
        let text = "disk.used_percent[\"/a > and b\"] > 5";
        let (all, _) = choose(text, text.len(), "All of them");
        assert_eq!(all, "disk.used_percent > 5");

        let (found, is_done) = left_out("/boot, /me", 10, "disk.used_percent > 5", &now());
        assert_eq!(found[0].text, "/boot, /media");
        assert!(!is_done);
        let nothing = left_out("", 0, "cpu.used_percent > 5", &now()).0;
        assert_eq!(nothing, [], "there is only one");
    }

    #[test]
    fn any_text_and_place_is_fine() {
        for text in [
            "é and \"ü' and",
            "[\"é",
            " and  and ",
            "disk[\"ü\"] and é > 5",
            "]> [",
        ] {
            for cursor in (0..=text.len()).filter(|at| text.is_char_boundary(*at)) {
                condition(text, cursor, &now());
                left_out(text, cursor, text, &now());
            }
        }
    }
}
