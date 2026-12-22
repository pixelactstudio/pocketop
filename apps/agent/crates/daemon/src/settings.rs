//! The config file while the agent runs.

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use pocketop_config::Config;

/// When a file was changed, and how long it is. Nothing without a file.
type Stamp = Option<(SystemTime, u64)>;

pub struct File {
    path: PathBuf,
    applied: Stamp,
    seen: Stamp,
}

pub enum Look {
    Same,
    /// Somebody may still be writing it. Look again soon.
    Changing,
    New(Result<Box<Config>, String>),
}

impl File {
    pub fn open(path: PathBuf) -> (Self, Result<Box<Config>, String>) {
        let mut file = Self {
            path,
            applied: None,
            seen: None,
        };
        file.applied = file.stamp();
        file.seen = file.applied;
        let config = file.read();
        (file, config)
    }

    /// Reads the file when it changed and stayed the same for two looks. Without this, an editor
    /// that writes it at that moment would leave half a file, or none, which is also valid.
    pub fn look(&mut self) -> Look {
        let stamp = self.stamp();
        let before = std::mem::replace(&mut self.seen, stamp);
        if stamp == self.applied {
            return Look::Same;
        }
        if stamp != before {
            return Look::Changing;
        }
        self.applied = stamp;
        Look::New(self.read())
    }

    fn stamp(&self) -> Stamp {
        let file = fs::metadata(&self.path).ok()?;
        Some((file.modified().ok()?, file.len()))
    }

    fn read(&self) -> Result<Box<Config>, String> {
        let config = Config::load(&self.path).map_err(|error| without_lines(&error.to_string()))?;
        let problems = pocketop_alerts::check(&config);
        if problems.is_empty() {
            Ok(Box::new(config))
        } else {
            Err(problems.join("; "))
        }
    }
}

/// Syntax errors show the line of the file, and it can hold a password.
fn without_lines(error: &str) -> String {
    let is_line = |line: &str| {
        let rest = line.trim_start_matches(|c: char| c == ' ' || c.is_ascii_digit());
        rest.starts_with('|')
    };
    let lines: Vec<&str> = error.lines().filter(|line| !is_line(line)).collect();
    lines.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_read_once_they_are_complete() {
        let path = std::env::temp_dir().join(format!("pocketop-settings-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        let (mut file, config) = File::open(path.clone());
        assert_eq!(*config.unwrap(), Config::default());
        assert!(matches!(file.look(), Look::Same));

        fs::write(&path, "[remote]\nport = 7000").unwrap();
        assert!(matches!(file.look(), Look::Changing));
        let Look::New(Ok(config)) = file.look() else {
            panic!("the change was not read");
        };
        assert_eq!(config.remote.port, 7000);
        assert!(matches!(file.look(), Look::Same));

        fs::write(&path, "[remote]\nport = \"hunter2").unwrap();
        assert!(matches!(file.look(), Look::Changing));
        let Look::New(Err(error)) = file.look() else {
            panic!("the mistake was not noticed");
        };
        assert!(error.contains("line 2"), "{error}");
        assert!(!error.contains("hunter2"), "{error}");
        assert!(matches!(file.look(), Look::Same), "reported only once");

        fs::remove_file(&path).unwrap();
        assert!(matches!(file.look(), Look::Changing));
        let Look::New(Ok(config)) = file.look() else {
            panic!("the file is gone");
        };
        assert_eq!(*config, Config::default());
    }
}
