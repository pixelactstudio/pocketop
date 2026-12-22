//! What does not work and why, for the status and the log.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// One line on stderr. systemd adds the time.
pub fn log(text: &str) {
    // The log can be gone, and that is no reason to end.
    let _ = std::io::Write::write_all(&mut std::io::stderr(), format!("{text}\n").as_bytes());
}

/// One problem per part. Clients can read them, so they must not hold secrets.
#[derive(Clone, Default)]
pub struct Problems(Arc<Mutex<BTreeMap<&'static str, String>>>);

impl Problems {
    /// Logs it once, however often it is reported.
    pub fn set(&self, part: &'static str, text: String) {
        let mut problems = self.0.lock().unwrap();
        if problems.get(part) != Some(&text) {
            log(&text);
            problems.insert(part, text);
        }
    }

    pub fn clear(&self, part: &str) {
        self.0.lock().unwrap().remove(part);
    }

    pub fn get(&self, part: &str) -> Option<String> {
        self.0.lock().unwrap().get(part).cloned()
    }

    pub fn list(&self) -> Vec<String> {
        self.0.lock().unwrap().values().cloned().collect()
    }
}
