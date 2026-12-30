//! History in SQLite.
//!
//! One row holds everything of one interval, because every question is about a time range. See
//! `schema.sql` for the tables, `blob` for the content of a row, and `write` for how rows turn
//! into averages.

mod blob;
mod query;
mod redact;
#[cfg(test)]
mod tests;
mod write;

pub use query::{Gap, Lived};
pub use write::app_name;

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fs, io};

use pocketop_config::{Commands, History};
use pocketop_core::{Event, EventKind, ProcessUsage, Sample, Severity, Text};
use rusqlite::{Connection, ErrorCode, ffi};

pub type Error = rusqlite::Error;

/// Each entry brings the file to the next version. Never change one that was released.
const MIGRATIONS: &[&str] = &[
    include_str!("schema.sql"),
    include_str!("event-about.sql"),
    include_str!("session-exact.sql"),
];

/// Metrics and processes are recorded at different intervals, so each has its own tables.
const KINDS: [&str; 2] = ["metrics", "scan"];
const METRICS: usize = 0;
const SCANS: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Raw,
    Minute,
    Quarter,
}

impl Tier {
    fn name(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Minute => "minute",
            Self::Quarter => "quarter",
        }
    }
}

/// Nothing is measured for longer than this in one go. See the limits in `Sampling`.
const LONGEST: i64 = 3_600_000;

/// How much can wait in memory. When it is reached, it is written early. When that fails, the
/// oldest samples are dropped.
const MAX_WAITING: usize = 4 << 20;
const MAX_WAITING_EVENTS: usize = 10_000;

/// Longer command lines lose their middle. What matters is mostly at the start or at the end.
const MAX_COMMAND: usize = 1000;

const PAGE: u64 = 4096;
/// Part of the size limit that is left free for the write-ahead log and for the next flush.
const RESERVE: u64 = 5 << 20;
/// When the write-ahead log is moved into the database.
const MAX_LOG: u64 = 1 << 20;
/// Pages that can stay free for later, and how many are given back in one step.
const SPARE: i64 = 1024;
const STEP: i64 = 512;
/// Steps per flush: 16 MB, which takes about a third of a second.
const STEPS: usize = 8;

/// A command line as `commands` allows it to be seen, such as by a paired device.
pub fn shown(commands: Commands, name: &str, command: &str) -> String {
    match commands {
        Commands::Full => command.to_owned(),
        Commands::Redacted => redact::redact(command),
        Commands::Name => name.to_owned(),
    }
}

pub struct Store {
    path: PathBuf,
    db: Connection,
    /// `db` is an empty one in memory, because the file cannot be opened at the moment.
    detached: bool,
    limits: History,
    /// Missing at the start, and after an error.
    state: Option<write::State>,
    waiting: VecDeque<Sample>,
    waiting_bytes: usize,
    waiting_events: VecDeque<Event>,
    /// Length of the last sample and scan.
    last: [i64; 2],
    /// When the last sample or event was taken.
    now: i64,
}

impl Store {
    /// Opens or creates the database. Only the current user can read the file.
    ///
    /// A damaged file is kept next to the new one, with `.damaged` at the end of its name. Fails
    /// when another agent uses the file.
    pub fn open(path: &Path, limits: &History) -> Result<Self, Error> {
        let (db, damaged) = connect_or_replace(path)?;
        let mut store = Self {
            path: path.to_owned(),
            db,
            detached: false,
            limits: limits.clone(),
            state: None,
            waiting: VecDeque::new(),
            waiting_bytes: 0,
            waiting_events: VecDeque::new(),
            last: [0; 2],
            now: 0,
        };
        if damaged {
            store.report_damage();
        }
        Ok(store)
    }

    /// Applies changed limits. They take effect at the next flush.
    pub fn set_limits(&mut self, limits: &History) {
        self.limits = limits.clone();
        // Looks for what has expired now.
        self.state = None;
    }

    /// Keeps a sample in memory until the next flush.
    pub fn record(&mut self, mut sample: Sample) {
        if !self.limits.enabled {
            return;
        }
        fix_start(&mut self.last[METRICS], &mut sample.start, sample.end);
        // Some sensors report nonsense, which would spoil every average.
        sample
            .readings
            .retain(|reading| (reading.value as f32).is_finite());
        if let Some(scan) = &mut sample.scan {
            fix_start(&mut self.last[SCANS], &mut scan.start, scan.end);
            for remote in &mut scan.remotes {
                remote.address = remote.address.to_canonical();
            }
        }
        self.now = sample.end;
        self.waiting_bytes += size_of_sample(&sample);
        self.waiting.push_back(sample);
        if self.waiting_bytes > MAX_WAITING {
            // The next regular flush reports the error.
            let _ = self.flush();
        }
        while self.waiting_bytes > MAX_WAITING
            && let Some(dropped) = self.waiting.pop_front()
        {
            self.waiting_bytes -= size_of_sample(&dropped);
        }
    }

    pub fn record_event(&mut self, mut event: Event) {
        if !self.limits.enabled {
            return;
        }
        event.subject = shorten(event.subject.into()).into();
        event.message = shorten(event.message.into()).into();
        event.about = event.about.map(|about| shorten(about.into()).into());
        self.now = event.time;
        if self.waiting_events.len() == MAX_WAITING_EVENTS {
            // What devices did is the last to go.
            let trail = |kind| matches!(kind, EventKind::Device | EventKind::Action);
            match self.waiting_events.iter().position(|old| !trail(old.kind)) {
                Some(other) => self.waiting_events.remove(other),
                None if trail(event.kind) => self.waiting_events.pop_front(),
                None => return,
            };
        }
        self.waiting_events.push_back(event);
    }

    /// Writes what is waiting, builds averages, and removes what has expired or does not fit.
    ///
    /// After an error everything is still waiting, up to a limit, and the next flush tries again.
    pub fn flush(&mut self) -> Result<(), Error> {
        if self.detached {
            self.reconnect()?;
        }
        match self.write() {
            Err(error) if is_damaged(&error) => {
                // Windows cannot rename a file that is open.
                self.db = prepare(Connection::open_in_memory()?)?;
                self.detached = true;
                set_aside(&self.path)?;
                self.report_damage();
                self.reconnect()?;
                self.write()
            }
            result => result,
        }
    }

    fn reconnect(&mut self) -> Result<(), Error> {
        let (db, damaged) = connect_or_replace(&self.path)?;
        self.db = db;
        self.detached = false;
        if damaged {
            self.report_damage();
        }
        Ok(())
    }

    fn write(&mut self) -> Result<(), Error> {
        // Stays empty when something fails, because it would not match the file any more.
        let mut state = match self.state.take() {
            Some(state) => state,
            None => write::State::load(&self.db)?,
        };
        let changes = self.db.transaction()?;
        for sample in &self.waiting {
            state.sample(&changes, sample, &self.limits)?;
        }
        for event in &self.waiting_events {
            write::insert_event(&changes, event)?;
        }
        if self.now > 0 {
            state.expire(&changes, &self.limits, self.now)?;
        }
        changes.commit()?;
        self.waiting.clear();
        self.waiting_bytes = 0;
        self.waiting_events.clear();

        self.fit(&mut state)?;
        self.state = Some(state);
        Ok(())
    }

    /// Keeps the files below the size limit.
    fn fit(&mut self, state: &mut write::State) -> Result<(), Error> {
        let limit = (self.limits.max_size.0.saturating_sub(RESERVE) / PAGE) as i64;
        let (pages, free) = write::pages(&self.db)?;
        if pages - free > limit {
            // A little more than needed, so that this does not happen at every flush. After the
            // limit was lowered, in several turns.
            let goal = (limit - STEP / 2).max(pages - free - STEP * STEPS as i64);
            let changes = self.db.transaction()?;
            state.shrink(&changes, goal, self.now)?;
            changes.commit()?;
        }
        for _ in 0..STEPS {
            let (pages, free) = write::pages(&self.db)?;
            let extra = (free - SPARE).max(free.min(pages - limit)).min(STEP);
            if extra <= 0 {
                break;
            }
            let mut statement = self
                .db
                .prepare(&format!("PRAGMA incremental_vacuum({extra})"))?;
            let mut rows = statement.query([])?;
            while rows.next()?.is_some() {}
            drop(rows);
            drop(statement);
            self.empty_log()?;
        }
        if file_size(&with_suffix(&self.path, "-wal")) > MAX_LOG {
            self.empty_log()?;
        }
        Ok(())
    }

    fn empty_log(&self) -> Result<(), Error> {
        self.db
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
    }

    fn report_damage(&mut self) {
        let kept = with_suffix(&self.path, ".damaged");
        self.record_event(Event {
            time: if self.now > 0 {
                self.now
            } else {
                pocketop_core::now()
            },
            kind: EventKind::Agent,
            severity: Severity::Warning,
            subject: "history".into(),
            message: format!(
                "The history file was damaged, so a new one was started. The old one is {}",
                kept.display()
            ),
            about: None,
        });
    }

    /// Bytes on disk, with the write-ahead log.
    pub fn size(&self) -> u64 {
        file_size(&self.path) + file_size(&with_suffix(&self.path, "-wal"))
    }
}

/// Also says whether a damaged file was in the way.
fn connect_or_replace(path: &Path) -> Result<(Connection, bool), Error> {
    match connect(path) {
        Err(error) if is_damaged(&error) => {
            set_aside(path)?;
            Ok((connect(path)?, true))
        }
        result => Ok((result?, false)),
    }
}

fn connect(path: &Path) -> Result<Connection, Error> {
    // SQLite gives its other files the permissions of this one.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(path)
            .and_then(|file| file.set_permissions(fs::Permissions::from_mode(0o600)))
            .map_err(|error| cannot_open(path, &error))?;
    }
    prepare(Connection::open(path)?)
}

fn prepare(mut db: Connection) -> Result<Connection, Error> {
    db.set_prepared_statement_cache_capacity(64);
    // Has to come before the first table.
    db.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
    // Two agents must not write at the same time.
    db.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
    db.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
    // Waits for the disk only when the log is moved. After a power cut the last minutes can be
    // missing, but the file is intact.
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.pragma_update_and_check(None, "wal_autocheckpoint", 0, |_| Ok(()))?;
    db.pragma_update(None, "cache_size", -1024)?;
    db.pragma_update(None, "temp_store", "MEMORY")?;

    let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version as usize > MIGRATIONS.len() {
        let text = "the history was written by a newer version of Pocketop";
        return Err(failure(ffi::SQLITE_SCHEMA, text.into()));
    }
    for (version, migration) in (1..).zip(MIGRATIONS).skip(version as usize) {
        let version: u32 = version;
        let changes = db.transaction()?;
        changes.execute_batch(migration)?;
        changes.pragma_update(None, "user_version", version)?;
        changes.commit()?;
    }
    Ok(db)
}

fn failure(code: i32, text: String) -> Error {
    Error::SqliteFailure(ffi::Error::new(code), Some(text))
}

fn cannot_open(path: &Path, error: &io::Error) -> Error {
    let text = format!("cannot open {}: {error}", path.display());
    failure(ffi::SQLITE_CANTOPEN, text)
}

fn is_damaged(error: &Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

/// Renames a damaged file and its log. Only the last one is kept.
fn set_aside(path: &Path) -> Result<(), Error> {
    let kept = with_suffix(path, ".damaged");
    fs::rename(path, &kept).map_err(|error| cannot_open(path, &error))?;
    let log = with_suffix(path, "-wal");
    if fs::rename(&log, with_suffix(&kept, "-wal")).is_err() {
        // An old log must not be applied to the new file.
        let _ = fs::remove_file(&log);
    }
    Ok(())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |data| data.len())
}

/// Moves the start of a sample when it cannot be right: the clock was set back, or the machine
/// slept, which is no time in which anything was measured.
fn fix_start(last: &mut i64, start: &mut i64, end: i64) {
    let length = end.saturating_sub(*start);
    let before = std::mem::replace(last, length).max(1);
    let slept = before > 1 && length > before.saturating_mul(4).max(120_000);
    let length = if length <= 0 || slept { before } else { length };
    *start = end - length.min(LONGEST);
}

/// How a command line may leave the memory of the agent.
fn command(process: &ProcessUsage, commands: Commands) -> Text {
    match commands {
        Commands::Full => shorten(process.command.clone()),
        Commands::Redacted => shorten(redact::redact(&process.command).into()),
        Commands::Name => process.name.clone(),
    }
}

fn shorten(text: Text) -> Text {
    if text.len() <= MAX_COMMAND {
        return text;
    }
    let start = text.floor_char_boundary(MAX_COMMAND * 2 / 3);
    let end = text.ceil_char_boundary(text.len() - MAX_COMMAND / 3 + 5);
    format!("{} … {}", &text[..start], &text[end..]).into()
}

/// Roughly, in memory.
fn size_of_sample(sample: &Sample) -> usize {
    let processes = sample.scan.iter().flat_map(|scan| &scan.processes);
    let remotes = sample.scan.as_ref().map_or(0, |scan| scan.remotes.len());
    sample.readings.len() * 64
        + remotes * 80
        + processes
            .map(|process| 320 + process.command.len())
            .sum::<usize>()
}

/// Numbers in the database, so they must never change.
fn kind_code(kind: EventKind) -> u8 {
    match kind {
        EventKind::Agent => 0,
        EventKind::Service => 1,
        EventKind::Container => 2,
        EventKind::Port => 3,
        EventKind::AlertFiring => 4,
        EventKind::AlertResolved => 5,
        EventKind::Device => 6,
        EventKind::Action => 7,
        EventKind::Crash => 8,
        EventKind::OutOfMemory => 9,
    }
}

const EVENT_KINDS: [EventKind; 10] = [
    EventKind::Agent,
    EventKind::Service,
    EventKind::Container,
    EventKind::Port,
    EventKind::AlertFiring,
    EventKind::AlertResolved,
    EventKind::Device,
    EventKind::Action,
    EventKind::Crash,
    EventKind::OutOfMemory,
];

fn severity_code(severity: Severity) -> u8 {
    match severity {
        Severity::Info => 0,
        Severity::Warning => 1,
        Severity::Critical => 2,
    }
}

const SEVERITIES: [Severity; 3] = [Severity::Info, Severity::Warning, Severity::Critical];
