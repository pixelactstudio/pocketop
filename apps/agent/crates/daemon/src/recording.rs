//! What a client changed about the recording. The config file belongs to the administrator and the
//! agent cannot write it, so this is in a file of its own.
//!
//! `pocketop install` writes a config file with all defaults. So a setting that has its default
//! there counts as not set, and a change applies. Any other value in the config file wins.

use std::path::{Path, PathBuf};
use std::{fs, io};

use pocketop_config::{Config, Period};
use pocketop_core::protocol::{Recording, RecordingValues};
use serde_json::{Map, Value};

/// Every field, by its name in the protocol and in the config file.
const FIELDS: [(&str, &str); 17] = [
    ("history", "history.enabled"),
    ("temperatures", "collectors.temperatures"),
    ("gpus", "collectors.gpus"),
    ("processes", "collectors.processes"),
    ("traffic", "collectors.traffic"),
    ("services", "collectors.services"),
    ("ports", "collectors.ports"),
    ("containers", "collectors.containers"),
    ("everySystem", "sampling.system"),
    ("everyProcesses", "sampling.processes"),
    ("keepRaw", "history.raw"),
    ("keepMinute", "history.minute"),
    ("keepQuarterHour", "history.quarter_hour"),
    ("keepEvents", "history.events"),
    ("keepAlerts", "history.alerts"),
    ("maxSize", "history.max_size"),
    ("quietHours", "alerting.quiet_hours"),
];

/// The limits while nobody knows what somebody has chosen. Large enough for any machine.
const KEEP_ALL: [(&str, &str); 6] = [
    ("keepRaw", "100y"),
    ("keepMinute", "100y"),
    ("keepQuarterHour", "100y"),
    ("keepEvents", "100y"),
    ("keepAlerts", "100y"),
    ("maxSize", "1024TB"),
];

/// See [`FIELDS`].
pub type Values = Map<String, Value>;

const OUTDATED: &str = "the settings were changed meanwhile. Load them again";

pub struct Changes {
    path: PathBuf,
    /// Only what is not as in the config file.
    changed: Values,
    trouble: Option<Trouble>,
}

/// Why nobody knows what was changed.
enum Trouble {
    /// It stays where it is until something new is saved, so that a restart finds it again.
    Damaged,
    /// The next look can work.
    Unreadable(String),
}

impl Changes {
    pub fn open(state_dir: &Path) -> Self {
        let mut changes = Self {
            path: state_dir.join("recording-edits.json"),
            changed: Values::new(),
            trouble: None,
        };
        changes.read();
        changes
    }

    /// Without the file, the limits of the config file could delete what somebody wanted to keep.
    /// So then everything stays, like with a mistake in the config file.
    fn read(&mut self) {
        let is_fine = |changed: &Values| with(&Config::default(), changed).is_ok();
        let found = match fs::read(&self.path) {
            Ok(text) => serde_json::from_slice(&text)
                .ok()
                .filter(is_fine)
                .ok_or(Trouble::Damaged),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Values::new()),
            Err(error) => Err(Trouble::Unreadable(error.to_string())),
        };
        self.trouble = None;
        self.changed = found.unwrap_or_else(|trouble| {
            self.trouble = Some(trouble);
            KEEP_ALL
                .map(|(field, all)| (field.into(), all.into()))
                .into_iter()
                .collect()
        });
    }

    /// Tries it once more when the file could not be read. Whether that worked.
    pub fn read_again(&mut self) -> bool {
        if !matches!(self.trouble, Some(Trouble::Unreadable(_))) {
            return false;
        }
        self.read();
        !matches!(self.trouble, Some(Trouble::Unreadable(_)))
    }

    pub fn problem(&self) -> Option<String> {
        let path = self.path.display();
        self.trouble.as_ref().map(|trouble| match trouble {
            Trouble::Damaged => format!(
                "{path} is damaged. It had what was changed about the recording in the app. That \
                 is not in use, and everything in the history stays until somebody sets there \
                 again what to keep"
            ),
            Trouble::Unreadable(error) => format!(
                "Cannot read {path}, which has what was changed about the recording in the app: \
                 {error}. Until that works, everything in the history stays"
            ),
        })
    }

    /// The settings in use: those of the config file, and what was changed here.
    ///
    /// While the file has a mistake, nobody knows what it says about the history. Then no change
    /// from here may be the reason that something is deleted.
    pub fn apply(&self, file: &Config, has_mistake: bool) -> Config {
        let mut changed = self.changed.clone();
        changed.retain(|field, _| !is_in(file, field));
        // All of it was fine when it was saved or read.
        let mut config = with(file, &changed).unwrap_or_else(|_| file.clone());
        let (history, before) = (&mut config.history, &file.history);
        let ages = [
            &mut history.raw,
            &mut history.minute,
            &mut history.quarter_hour,
        ];
        let in_file = ["keepRaw", "keepMinute", "keepQuarterHour"].map(|field| is_in(file, field));
        put_in_order(ages, in_file);
        if has_mistake {
            history.raw = history.raw.max(before.raw);
            history.minute = history.minute.max(before.minute);
            history.quarter_hour = history.quarter_hour.max(before.quarter_hour);
            history.events = history.events.max(before.events);
            history.alerts = history.alerts.max(before.alerts);
            history.max_size = history.max_size.max(before.max_size);
        }
        config
    }

    pub fn recording(&self, file: &Config) -> Recording {
        let in_file = FIELDS.iter().filter(|(field, _)| is_in(file, field));
        Recording {
            values: values(&self.apply(file, false)),
            before: values(file),
            in_file: in_file.map(|(field, _)| (*field).to_owned()).collect(),
        }
    }

    /// Makes a change and writes it. `from` are the values that the client had when it made the
    /// change. Nothing has changed after an error. Returns what is different now, for people, or
    /// nothing.
    pub fn change(
        &mut self,
        file: &Config,
        from: &RecordingValues,
        wanted: &RecordingValues,
    ) -> Result<String, String> {
        if let Some(Trouble::Unreadable(_)) = self.trouble {
            // A file that may be fine must not be replaced.
            return Err(self.problem().unwrap_or_default());
        }
        let before = map(&values(&self.apply(file, false)));
        // Written the same way as the others, so that `60s` equals `1m`.
        let same_way = |given| Ok::<_, String>(map(&values(&with(file, &map(given))?)));
        if same_way(from).as_ref() != Ok(&before) {
            return Err(OUTDATED.into());
        }
        let wanted = same_way(wanted)?;
        let in_file = map(&values(file));
        let mut differences = Vec::new();
        let mut changed = Values::new();
        for (field, name) in FIELDS {
            let (old, new) = (&before[field], &wanted[field]);
            if old != new {
                if is_in(file, field) {
                    let path = pocketop_config::path();
                    return Err(format!(
                        "{name} is in {}, and can only be changed there",
                        path.display()
                    ));
                }
                differences.push(format!("{name} from {} to {}", shown(old), shown(new)));
            }
            if *new != in_file[field] {
                changed.insert(field.into(), new.clone());
            }
        }
        // The same checks as for the config file.
        let config = with(file, &changed)?;
        let mut problems = config.problems();
        problems.extend(pocketop_alerts::check(&config));
        if let Some(problem) = problems.into_iter().next() {
            return Err(problem);
        }
        let text = serde_json::to_string_pretty(&changed).map_err(|error| error.to_string())?;
        if self.trouble.is_some() {
            let _ = fs::rename(&self.path, self.path.with_extension("damaged"));
        }
        pocketop_alerts::write(&self.path, &text)
            .map_err(|error| format!("cannot save it: {error}"))?;
        self.changed = changed;
        self.trouble = None;
        Ok(differences.join(", "))
    }
}

/// Each level has to be kept at least as long as the one before. The file can have changed since a
/// client chose a time. Then what is not in the file gives way.
fn put_in_order(ages: [&mut Period; 3], in_file: [bool; 3]) {
    let mut found = ages.each_ref().map(|age| **age);
    for (finer, coarser) in [(0, 1), (0, 2), (1, 2)] {
        if in_file[coarser] && !in_file[finer] {
            found[finer] = found[finer].min(found[coarser]);
        } else if in_file[finer] {
            found[coarser] = found[coarser].max(found[finer]);
        }
    }
    found[1] = found[1].max(found[0]);
    found[2] = found[2].max(found[1]);
    for (age, found) in ages.into_iter().zip(found) {
        *age = found;
    }
}

/// Whether the config file sets a field to something else than the default.
fn is_in(file: &Config, field: &str) -> bool {
    // Up to version 0.2, `pocketop install` wrote `containers = false`, so neither value is a choice.
    if field == "containers" {
        return false;
    }
    map(&values(file)).get(field) != map(&values(&Config::default())).get(field)
}

pub fn map(values: &RecordingValues) -> Values {
    match serde_json::to_value(values) {
        Ok(Value::Object(values)) => values,
        _ => Values::new(),
    }
}

fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "none".into(),
        other => other.to_string(),
    }
}

pub fn values(config: &Config) -> RecordingValues {
    let (collectors, history) = (&config.collectors, &config.history);
    RecordingValues {
        history: history.enabled,
        temperatures: collectors.temperatures,
        gpus: collectors.gpus,
        processes: collectors.processes,
        traffic: collectors.traffic,
        services: collectors.services,
        ports: collectors.ports,
        containers: collectors.containers,
        every_system: config.sampling.system.to_string(),
        every_processes: config.sampling.processes.to_string(),
        keep_raw: history.raw.to_string(),
        keep_minute: history.minute.to_string(),
        keep_quarter_hour: history.quarter_hour.to_string(),
        keep_events: history.events.to_string(),
        keep_alerts: history.alerts.to_string(),
        max_size: history.max_size.to_string(),
        quiet_hours: config.alerting.quiet_hours.clone(),
    }
}

/// The config with some fields changed, and everything else as it is. Fails when a value cannot be
/// read, but does not check whether it makes sense.
fn with(config: &Config, changed: &Values) -> Result<Config, String> {
    let mut all = map(&values(config));
    for (field, value) in changed {
        *all.get_mut(field).ok_or("there is an unknown setting")? = value.clone();
    }
    let values: RecordingValues =
        serde_json::from_value(Value::Object(all)).map_err(|error| error.to_string())?;
    let mut config = config.clone();
    let (collectors, history) = (&mut config.collectors, &mut config.history);
    history.enabled = values.history;
    collectors.temperatures = values.temperatures;
    collectors.gpus = values.gpus;
    collectors.processes = values.processes;
    collectors.traffic = values.traffic;
    collectors.services = values.services;
    collectors.ports = values.ports;
    collectors.containers = values.containers;
    config.sampling.system = values.every_system.parse()?;
    config.sampling.processes = values.every_processes.parse()?;
    history.raw = values.keep_raw.parse()?;
    history.minute = values.keep_minute.parse()?;
    history.quarter_hour = values.keep_quarter_hour.parse()?;
    history.events = values.keep_events.parse()?;
    history.alerts = values.keep_alerts.parse()?;
    history.max_size = values.max_size.parse()?;
    config.alerting.quiet_hours = values.quiet_hours;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        changes: Changes,
        file: Config,
        directory: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let name = format!("pocketop-recording-{}-{name}", std::process::id());
            let directory = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&directory);
            fs::create_dir_all(&directory).unwrap();
            Self {
                changes: Changes::open(&directory),
                // What `pocketop install` writes.
                file: Config::parse(pocketop_config::TEMPLATE).unwrap(),
                directory,
            }
        }

        fn used(&self) -> Config {
            self.changes.apply(&self.file, false)
        }

        /// What a client does: it sends everything back, with some of it changed.
        fn change(&mut self, change: impl FnOnce(&mut RecordingValues)) -> Result<String, String> {
            let from = self.changes.recording(&self.file).values;
            let mut values = from.clone();
            change(&mut values);
            self.changes.change(&self.file, &from, &values)
        }

        fn write(&mut self, file: &str) {
            self.file = Config::parse(file).unwrap();
        }
    }

    #[test]
    fn every_field_is_known_by_its_name() {
        let values = map(&values(&Config::default()));
        assert_eq!(values.len(), FIELDS.len());
        for (field, name) in FIELDS {
            assert!(values.contains_key(field), "{field}");
            // The name in the config file is a real one.
            let (table, key) = name.split_once('.').unwrap();
            let value = match &values[field] {
                Value::Null => "\"22:00-07:00\"".to_owned(),
                value => value.to_string(),
            };
            Config::parse(&format!("[{table}]\n{key} = {value}")).unwrap();
        }
    }

    #[test]
    fn a_change_applies_over_a_file_with_the_defaults() {
        let mut fixture = Fixture::new("change");
        let recording = fixture.changes.recording(&fixture.file);
        assert_eq!(recording.values, recording.before);
        assert_eq!(recording.in_file, [""; 0]);

        let what = fixture.change(|values| {
            values.keep_raw = "24h".into();
            values.gpus = false;
            values.quiet_hours = Some("22:00-07:00".into());
        });
        assert_eq!(
            what.unwrap(),
            "collectors.gpus from true to false, history.raw from 2d to 1d, \
             alerting.quiet_hours from none to 22:00-07:00"
        );
        let used = fixture.used();
        assert_eq!(used.history.raw, Period::days(1));
        assert!(!used.collectors.gpus && used.alerting.quiet_hours.is_some());
        // Nothing else is touched.
        let mut same = used.clone();
        same.history.raw = fixture.file.history.raw;
        same.collectors.gpus = true;
        same.alerting.quiet_hours = None;
        assert_eq!(same, fixture.file);
        assert_eq!(fixture.change(|_| {}).unwrap(), "");

        // After a restart.
        let again = Changes::open(&fixture.directory);
        assert_eq!(again.apply(&fixture.file, false), used);
        assert_eq!(again.problem(), None);

        // What is as in the file follows it again.
        let default = |values: &mut RecordingValues| values.keep_raw = "2d".into();
        fixture.change(default).unwrap();
        fixture.write("[history]\nraw = '5d'");
        assert_eq!(fixture.used().history.raw, Period::days(5));
        assert!(!fixture.used().collectors.gpus);
    }

    #[test]
    fn another_value_in_the_file_wins_and_cannot_be_changed() {
        let mut fixture = Fixture::new("file");
        fixture
            .change(|values| (values.keep_raw, values.ports) = ("5d".into(), false))
            .unwrap();
        fixture.write("[history]\nraw = '3d'\n[collectors]\ngpus = false\nports = true");
        let recording = fixture.changes.recording(&fixture.file);
        assert_eq!(recording.in_file, ["gpus", "keepRaw"]);
        assert_eq!(recording.values.keep_raw, "3d");
        assert!(!recording.values.ports, "the default is no choice");

        let error = fixture.change(|values| values.gpus = true).unwrap_err();
        assert!(error.starts_with("collectors.gpus is in "), "{error}");
        let error = fixture.change(|values| values.keep_raw = "1d".into());
        assert!(error.unwrap_err().contains("can only be changed there"));
        assert_eq!(fixture.used().history.raw, Period::days(3));
        // The same value in other words is no change.
        let what = fixture.change(|values| values.keep_raw = "72h".into());
        assert_eq!(what.unwrap(), "");
    }

    #[test]
    fn containers_can_be_changed_over_the_file_of_an_older_version() {
        let mut fixture = Fixture::new("containers");
        assert!(fixture.used().collectors.containers);
        fixture.write("[collectors]\ncontainers = false");
        assert!(!fixture.used().collectors.containers);
        assert_eq!(fixture.changes.recording(&fixture.file).in_file, [""; 0]);
        fixture.change(|values| values.containers = true).unwrap();
        assert!(fixture.used().collectors.containers);
    }

    #[test]
    fn what_is_not_in_the_file_gives_way() {
        let mut fixture = Fixture::new("order");
        let set = |values: &mut RecordingValues| {
            values.keep_raw = "10d".into();
            values.keep_minute = "20d".into();
            values.keep_quarter_hour = "30d".into();
        };
        fixture.change(set).unwrap();
        for (file, expected) in [
            ("", [10, 20, 30]),
            ("minute = '5d'", [5, 5, 30]),
            ("minute = '60d'", [10, 60, 60]),
            ("quarter_hour = '15d'", [10, 15, 15]),
            ("raw = '14d'\nminute = '25d'", [14, 25, 30]),
            ("raw = '1d'\nquarter_hour = '14d'", [1, 14, 14]),
        ] {
            fixture.write(&format!("[history]\n{file}"));
            let used = fixture.used();
            assert_eq!(used.problems(), [""; 0], "{file}");
            let History {
                raw,
                minute,
                quarter_hour,
                ..
            } = used.history;
            assert_eq!(
                [raw, minute, quarter_hour],
                expected.map(Period::days),
                "{file}"
            );
        }
    }

    use pocketop_config::{History, Size};

    #[test]
    fn a_broken_file_never_lets_a_change_delete_anything() {
        let mut fixture = Fixture::new("broken");
        let set = |values: &mut RecordingValues| {
            values.keep_raw = "1h".into();
            values.keep_minute = "20d".into();
            values.keep_events = "1d".into();
            values.max_size = "10MB".into();
        };
        fixture.change(set).unwrap();
        // The last file that worked had the defaults.
        let history = fixture.changes.apply(&fixture.file, true).history;
        let defaults = History::default();
        assert_eq!(
            history,
            History {
                minute: Period::days(20),
                ..defaults
            }
        );
        // There was none that worked.
        let forever = Period::days(100 * 365);
        fixture.file.history = History {
            raw: forever,
            minute: forever,
            quarter_hour: forever,
            events: forever,
            alerts: forever,
            max_size: Size(u64::MAX),
            ..History::default()
        };
        let history = fixture.changes.apply(&fixture.file, true).history;
        assert_eq!(history, fixture.file.history);
    }

    #[test]
    fn mistakes_change_nothing() {
        let mut fixture = Fixture::new("mistakes");
        type Change = fn(&mut RecordingValues);
        let changes: [(Change, &str); 6] = [
            (|v| v.keep_raw = "soon".into(), "`soon` is no time"),
            (|v| v.keep_raw = "30d".into(), "history.minute"),
            (|v| v.max_size = "1MB".into(), "at least 10MB"),
            (|v| v.max_size = "lots".into(), "no size"),
            (|v| v.every_system = "1ms".into(), "sampling.system"),
            (|v| v.quiet_hours = Some("late".into()), "quiet_hours"),
        ];
        for (change, expected) in changes {
            let error = fixture.change(change).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        assert_eq!(fixture.used(), fixture.file);
        assert!(fs::read_dir(&fixture.directory).unwrap().next().is_none());
    }

    #[test]
    fn an_old_screen_undoes_nothing() {
        let mut fixture = Fixture::new("outdated");
        let old = fixture.changes.recording(&fixture.file).values;
        fixture
            .change(|values| values.keep_raw = "10d".into())
            .unwrap();
        // It only wants to switch something else.
        let wanted = RecordingValues {
            gpus: false,
            ..old.clone()
        };
        let error = fixture.changes.change(&fixture.file, &old, &wanted);
        assert_eq!(error, Err(OUTDATED.into()));
        assert_eq!(fixture.used().history.raw, Period::days(10));
        assert!(fixture.used().collectors.gpus);
        // The config file can be faster too.
        let old = fixture.changes.recording(&fixture.file).values;
        fixture.write("[history]\nminute = '20d'");
        let error = fixture.changes.change(&fixture.file, &old, &old);
        assert_eq!(error, Err(OUTDATED.into()));
        // Other words for the same are fine.
        let mut from = fixture.changes.recording(&fixture.file).values;
        from.keep_raw = "240h".into();
        let done = fixture.changes.change(&fixture.file, &from, &from);
        assert_eq!(done, Ok(String::new()));
    }

    #[test]
    fn a_damaged_file_deletes_nothing() {
        for text in [
            "{",
            r#"{"keepRaw":"soon"}"#,
            r#"{"commands":"full"}"#,
            "[]",
            "\0",
        ] {
            let mut fixture = Fixture::new("damaged");
            fs::write(&fixture.changes.path, text).unwrap();
            let forever = Period::days(100 * 365);
            // Also after the next restart.
            for _ in 0..2 {
                fixture.changes = Changes::open(&fixture.directory);
                let problem = fixture.changes.problem().unwrap();
                assert!(
                    problem.contains("recording-edits.json is damaged"),
                    "{problem}"
                );
                let used = fixture.used();
                assert_eq!(used.problems(), [""; 0]);
                let History {
                    raw,
                    minute,
                    quarter_hour,
                    events,
                    alerts,
                    max_size,
                    ..
                } = used.history;
                assert_eq!([raw, minute, quarter_hour, events, alerts], [forever; 5]);
                assert_eq!(max_size, Size(1 << 50));
            }
            // Whoever changes something else sees these values and deletes nothing with it.
            fixture.change(|values| values.gpus = false).unwrap();
            assert_eq!(fixture.changes.problem(), None);
            assert_eq!(fixture.used().history.raw, forever);
            let kept = fixture.directory.join("recording-edits.damaged");
            assert_eq!(fs::read_to_string(kept).unwrap(), text);
            let before = fixture.changes.recording(&fixture.file).before;
            fixture.change(|values| *values = before).unwrap();
            assert_eq!(fixture.used(), fixture.file);
            assert_eq!(Changes::open(&fixture.directory).problem(), None);
        }
        // What the config file says still counts.
        let mut fixture = Fixture::new("damaged");
        fs::write(&fixture.changes.path, "{").unwrap();
        fixture.changes = Changes::open(&fixture.directory);
        fixture.write("[history]\nminute = '20d'");
        let history = fixture.used().history;
        assert_eq!(
            (history.raw, history.minute),
            (Period::days(20), Period::days(20))
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_for_a_moment_stays() {
        let mut fixture = Fixture::new("unreadable");
        fixture
            .change(|values| values.keep_raw = "10d".into())
            .unwrap();
        // Reading a directory fails, also for root.
        let (path, away) = (fixture.changes.path.clone(), fixture.directory.join("away"));
        fs::rename(&path, &away).unwrap();
        fs::create_dir(&path).unwrap();
        fixture.changes = Changes::open(&fixture.directory);
        assert!(
            fixture
                .changes
                .problem()
                .unwrap()
                .starts_with("Cannot read ")
        );
        assert!(fixture.used().history.raw > Period::days(10));
        assert!(!fixture.changes.read_again());
        let error = fixture.change(|values| values.gpus = false).unwrap_err();
        assert!(error.starts_with("Cannot read "), "{error}");
        assert!(path.is_dir());

        fs::remove_dir(&path).unwrap();
        fs::rename(&away, &path).unwrap();
        assert!(fixture.changes.read_again());
        assert_eq!(fixture.changes.problem(), None);
        assert_eq!(fixture.used().history.raw, Period::days(10));
        assert!(!fixture.changes.read_again(), "only once");
    }
}
