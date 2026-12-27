//! What is collected, and crash reports without private things. The service sends them: see
//! `telemetry.rs` in the daemon.

mod crash;
mod scrub;

use std::sync::OnceLock;

use serde::Deserialize;

pub use crash::{Unclean, crash_of, exception};
pub use scrub::scrub;

/// The one list that the question in the interface, the app and the website show too.
const LIST: &str = include_str!("../../../../../packages/telemetry/collected.json");

/// Our own address, which passes it on. So another service can take its place without a release.
/// `POCKETOP_INGEST` replaces it, and nothing is sent when that is empty, or from a program that is
/// still being worked on.
pub fn address() -> Option<String> {
    let ours = if cfg!(debug_assertions) {
        ""
    } else {
        "https://pocketop.damnlabs.com/ingest"
    };
    let address = std::env::var("POCKETOP_INGEST").unwrap_or_else(|_| ours.into());
    (!address.is_empty()).then_some(address)
}

#[derive(Deserialize)]
pub struct List {
    pub question: String,
    /// Takes the place of the question where it is on by default.
    pub notice: String,
    pub why: String,
    pub safe: String,
    pub never: Vec<String>,
    pub collected: Vec<Collected>,
}

#[derive(Deserialize)]
pub struct Collected {
    /// `usage`, `crashes` or `both`.
    pub switch: String,
    /// `service`, `app` and `website`.
    pub from: Vec<String>,
    pub label: String,
    pub text: String,
    #[serde(default)]
    pub properties: Vec<String>,
}

pub fn list() -> &'static List {
    static READ: OnceLock<List> = OnceLock::new();
    READ.get_or_init(|| serde_json::from_str(LIST).expect("a test reads the same text"))
}

/// The pages of the interface, by their titles in small letters.
pub const PAGES: [&str; 11] = [
    "overview",
    "processes",
    "services",
    "containers",
    "ports",
    "history",
    "alerts",
    "logs",
    "process",
    "rules",
    "receivers",
];
pub const ACTIONS: [&str; 6] = ["end", "restart", "palette", "filter", "theme", "view"];
/// The ready-made ones. Any other is `own`, because its name can say something about its author.
pub const FACES: [&str; 12] = [
    "blocks",
    "columns",
    "headline",
    "panels",
    "split",
    "spotlight",
    "tiles",
    "timeline",
    "traces",
    "tracks",
    "default",
    "own",
];

/// Whether the interface may count this. Any program of the user can ask for it, so no other text
/// gets through.
pub fn is_known(used: &str) -> bool {
    let is_in = |names: &[&str], name| names.contains(&name);
    match used.split_once(' ') {
        Some(("page", name)) => is_in(&PAGES, name),
        Some(("action", name)) => is_in(&ACTIONS, name),
        Some(("face", name)) => is_in(&FACES, name),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_can_be_read() {
        let list = list();
        assert!(list.collected.len() > 10 && list.never.len() > 3);
        for one in &list.collected {
            assert!(["usage", "crashes", "both"].contains(&&*one.switch));
            assert!(!one.label.is_empty() && !one.text.is_empty() && !one.from.is_empty());
        }
        // It would be a lie: a number of its own is what tells machines apart.
        assert!(!LIST.to_lowercase().contains("anonym"));
    }

    #[test]
    fn only_known_names_are_counted() {
        for known in ["page history", "action end", "face own"] {
            assert!(is_known(known), "{known}");
        }
        for unknown in [
            "",
            "page",
            "page secret",
            "history",
            "face mine",
            "x history",
        ] {
            assert!(!is_known(unknown), "{unknown}");
        }
    }

    #[test]
    fn the_ready_made_faces_are_known() {
        let apps = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../faces");
        for entry in std::fs::read_dir(apps).unwrap() {
            let path = entry.unwrap().path();
            if path.join("face.toml").is_file() {
                let name = path.file_name().unwrap().to_str().unwrap();
                assert!(FACES.contains(&name), "{name}");
            }
        }
    }
}
