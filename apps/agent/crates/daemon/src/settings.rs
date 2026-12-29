//! The config file while the agent runs, and a copy of the last one that worked.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pocketop_config::{Config, History, Period, Remote, Size};
use pocketop_core::log;

/// When a file was changed, and how long it is. Nothing without a file.
type Stamp = Option<(SystemTime, u64)>;

pub struct File {
    path: PathBuf,
    /// The last content that worked. It can hold passwords, like the file itself.
    copy: PathBuf,
    applied: Stamp,
    seen: Stamp,
}

pub enum Look {
    Same,
    /// Somebody may still be writing it. Look again soon.
    Changing,
    /// Or where the mistake is.
    New(Result<Box<Config>, String>),
}

impl File {
    /// The settings to start with, and what is wrong with the file.
    pub fn open(path: PathBuf, state_dir: &Path) -> (Self, Box<Config>, Option<String>) {
        let mut file = Self {
            path,
            copy: state_dir.join("last-config.toml"),
            applied: None,
            seen: None,
        };
        file.applied = file.stamp();
        file.seen = file.applied;
        let mistake = match file.read() {
            Ok(config) => return (file, config, None),
            Err(mistake) => mistake,
        };
        let last = fs::read_to_string(&file.copy).ok();
        let (config, used) = match last.and_then(|text| parse(&text).ok()) {
            Some(config) => (config, "the last settings that worked are used"),
            None => (
                Box::new(without_limits()),
                "the defaults are used, and no history is removed for now",
            ),
        };
        let problem = problem(&mistake, used);
        (file, config, Some(problem))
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
        Look::New(
            self.read()
                .map_err(|mistake| problem(&mistake, "the old settings stay")),
        )
    }

    fn stamp(&self) -> Stamp {
        let file = fs::metadata(&self.path).ok()?;
        Some((file.modified().ok()?, file.len()))
    }

    fn read(&self) -> Result<Box<Config>, String> {
        let text = match fs::read_to_string(&self.path) {
            // No file means the defaults.
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            read => read.map_err(|error| error.to_string())?,
        };
        let config = parse(&text)?;
        if let Err(error) = self.keep(&text) {
            let copy = self.copy.display();
            log(&format!(
                "Cannot keep a copy of the settings in {copy}: {error}"
            ));
        }
        Ok(config)
    }

    /// Replaces the copy in one step. Only the owner can read it. On Windows that comes from the
    /// directory, which the installer makes.
    fn keep(&self, text: &str) -> io::Result<()> {
        if fs::read_to_string(&self.copy).is_ok_and(|kept| kept == text) {
            return Ok(());
        }
        let new = self.copy.with_extension("new");
        let _ = fs::remove_file(&new);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&new)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&new, &self.copy)
    }
}

/// Defaults that remove nothing. Those for the history are limits that nobody chose, and what is
/// removed because of them would be gone for good. The file may also say that no device gets in.
fn without_limits() -> Config {
    let forever = Period::days(100 * 365);
    Config {
        history: History {
            raw: forever,
            minute: forever,
            quarter_hour: forever,
            events: forever,
            alerts: forever,
            max_size: Size(u64::MAX),
            ..History::default()
        },
        remote: Remote {
            enabled: false,
            ..Remote::default()
        },
        ..Config::default()
    }
}

fn problem(mistake: &str, used: &str) -> String {
    format!(
        "The config file has a mistake ({mistake}), so {used}. `pocketop config check` shows it."
    )
}

/// The error says where the mistake is.
fn parse(text: &str) -> Result<Box<Config>, String> {
    let config = Config::parse(text).map_err(|error| place(&error.to_string()))?;
    let problems = pocketop_alerts::check(&config);
    if problems.is_empty() {
        Ok(Box::new(config))
    } else {
        // Some repeat a rule in the lines after the first.
        let lines = problems.iter().filter_map(|problem| problem.lines().next());
        Err(place(&lines.collect::<Vec<_>>().join("\n")))
    }
}

/// Only the places out of an error. The rest can repeat what is in the file, such as a password
/// that is in the wrong line, and this goes to the log and to paired devices.
fn place(error: &str) -> String {
    let Some(rest) = error.strip_prefix("TOML parse error at ") else {
        // Such as `receiver `phone`: the address must look like …`, or a whole sentence about a
        // number that is too large.
        let places = error.lines().map(|line| match line.split_once(": ") {
            Some((place, _)) => place,
            None => line,
        });
        return places.collect::<Vec<_>>().join(", ");
    };
    let mut lines = rest.lines();
    let position = lines.next().unwrap_or_default().to_owned();
    // The line of the file is shown as `12 | key = "value"`.
    let line = lines.find_map(|line| {
        let (number, line) = line.split_once(" | ")?;
        number.trim().parse::<u32>().ok().map(|_| line)
    });
    match line.and_then(key) {
        Some(key) => format!("{position}, {key}"),
        None => position,
    }
}

/// `key` of `key = "value"` or `[table]`. All settings are in small letters, so most other text
/// that has an equals sign, such as a token, is none.
fn key(line: &str) -> Option<&str> {
    let line = line.trim();
    let key = match line.strip_prefix('[') {
        Some(table) => table.trim_start_matches('[').split(']').next()?,
        None => {
            let key = line.split_once('=')?.0.trim_end();
            let is_setting = key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
            is_setting.then_some(key)?
        }
    };
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    ((1..=40).contains(&key.len()) && key.chars().all(is_plain)).then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of its own, removed at the end.
    struct Directory(PathBuf);

    impl Directory {
        fn new(name: &str) -> Self {
            let name = format!("pocketop-settings-{}-{name}", std::process::id());
            let path = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn open(&self) -> (File, Box<Config>, Option<String>) {
            File::open(self.0.join("config.toml"), &self.0)
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn changes_are_read_once_they_are_complete() {
        let directory = Directory::new("changes");
        let path = directory.0.join("config.toml");
        let (mut file, config, problem) = directory.open();
        assert_eq!((*config, problem), (Config::default(), None));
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
        assert!(error.contains("line 2, column 16, port"), "{error}");
        assert!(matches!(file.look(), Look::Same), "reported only once");

        fs::remove_file(&path).unwrap();
        assert!(matches!(file.look(), Look::Changing));
        let Look::New(Ok(config)) = file.look() else {
            panic!("the file is gone");
        };
        assert_eq!(*config, Config::default());
    }

    #[test]
    fn a_mistake_at_the_start_does_not_bring_the_defaults_back() {
        let directory = Directory::new("start");
        let path = directory.0.join("config.toml");

        // Nothing has worked before.
        fs::write(&path, "[history]\nraw = 5").unwrap();
        let (_, config, problem) = directory.open();
        assert!(problem.unwrap().contains("line 2"));
        assert!(config.history.quarter_hour > History::default().quarter_hour);
        assert!(config.history.max_size > History::default().max_size);
        assert!(!config.remote.enabled, "the file may forbid it");

        let good = "[history]\nquarter_hour = \"5y\"\n[receivers.a]\ntype = \"ntfy\"\n\
                    url = \"https://ntfy.sh/a\"";
        fs::write(&path, good).unwrap();
        let (_, config, problem) = directory.open();
        assert_eq!(problem, None);
        let last = config;

        // Neither syntax, nor an unknown setting, nor a rule that makes no sense.
        for mistake in [
            "[history",
            "[history]\nrow = 1",
            "[alerting]\nskip = [\"x\"]",
        ] {
            fs::write(&path, mistake).unwrap();
            let (_, config, problem) = directory.open();
            assert_eq!(config, last, "{mistake}");
            assert!(problem.unwrap().contains("last settings that worked"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let copy = fs::metadata(directory.0.join("last-config.toml")).unwrap();
            assert_eq!(copy.permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn mistakes_name_the_place_and_never_the_content() {
        for (text, expected) in [
            ("[remote]\nport = \"hunter2", "line 2, column 16, port"),
            ("[remote]\nport = \"hunter2\"", "line 2, column 8, port"),
            ("[remote]\nhunter2 = 1", "line 2, column 1"),
            (
                "[receivers.a]\ntype = \"webhook\"\nurl = \"https://a.b/c\"\n\
                 headers = \"Authorization: Bearer hunter2\"",
                "line 1, column 1, receivers.a",
            ),
            (
                "[receivers.a]\ntype = \"telegram\"\ntoken = [\"hunter2\"]\nchat = \"1\"",
                "line 1, column 1, receivers.a",
            ),
            (
                "[receivers.a]\ntype = \"slack\"\nurl = \"hunter2\"",
                "receiver `a`",
            ),
            (
                "[[alerts]]\nname = \"a\"\nwhen = \"hunter2 > 1\"\nseverity = \"warning\"",
                "alert `a`",
            ),
            (
                "[receivers.a]\ntype = \"webhook\"\nurl = \"https://a.b/c\"\n\
                 body = \"\"\"\nHUNTER2=\\q\"\"\"",
                "line 5, column 10",
            ),
            ("[remote]\nport = 0", "remote.port must not be 0"),
        ] {
            let mistake = parse(text).unwrap_err();
            assert_eq!(mistake, expected, "{text}");
        }
    }
}
