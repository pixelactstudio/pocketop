//! Recording, averaging and expiry.

use std::collections::{BTreeMap, HashMap};

use pocketop_config::{Commands, History};
use pocketop_core::{ByNumber, Event, ProcessUsage, Sample, Scan};
use rusqlite::{Connection, OptionalExtension, params};

use crate::blob::{self, Item, OTHER, Totals, Usage, Value};
use crate::{Error, KINDS, METRICS, SCANS, Tier};

pub const MINUTE: i64 = 60_000;
pub const QUARTER: i64 = 15 * MINUTE;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const WEEK: i64 = 7 * DAY;

/// How many processes that ran for less than one scan are listed one by one. A compiler starts
/// thousands. The rest is added up by app.
const SHORT_LIVED: usize = 10;
const SHORT_LIVED_APPS: usize = 64;

/// `ended` of a session that still runs.
pub const RUNNING: i64 = i64::MAX;

/// Quarter hours to remove per flush and tier because of their age, besides as many as are new.
/// After a long time off there can be many, and if the clock is wrong for a moment, little is
/// lost.
const EXPIRE: usize = 2;
/// Events that expire per flush. More than are ever recorded in the same time.
const EXPIRE_EVENTS: usize = 20;

/// What devices did stays at least this long, whatever the settings say. Otherwise one that may
/// change them could hide what it did.
const TRAIL: i64 = 30 * DAY;

/// Enough for any use of the program, and small compared to the size limit. What devices did is
/// counted apart from all other events, so that nothing else pushes it out.
const EVENTS: i64 = 100_000;
/// The numbers of `Device` and `Action`.
const TRAIL_KINDS: &str = "6, 7";
/// Events that are removed in one go when only they are left to make room.
const EVENT_STEP: usize = 1000;
/// Of what devices did, this many stay whatever the size limit: about 1 MB. Otherwise one that may
/// lower the limit could hide what it did.
const TRAIL_KEPT: usize = 10_000;

/// What is known about the file, to keep recording cheap.
pub struct State {
    apps: Texts,
    series: Texts,
    /// By PID and start time.
    running: ByNumber<(u32, u64), Running>,
    next_session: u32,
    next_row: [i64; 2],
    /// End of the last scan.
    scanned: i64,
    /// More has expired than one flush removes.
    behind: bool,
    /// The day on which unused texts were removed.
    cleaned: i64,
}

struct Running {
    session: u32,
    app: u32,
    /// Row of the last scan that saw it.
    row: i64,
}

impl State {
    pub fn load(db: &Connection) -> Result<Self, Error> {
        let number = |sql: &str| db.query_row(sql, [], |row| row.get::<_, Option<i64>>(0));
        let mut next_row = [1; 2];
        for (next, kind) in next_row.iter_mut().zip(KINDS) {
            for tier in ["raw", "quarter"] {
                let last = number(&format!("SELECT max(id) FROM {kind}_{tier}"))?;
                *next = (*next).max(last.unwrap_or(0) + 1);
            }
        }
        let running = db
            .prepare("SELECT pid, started, id, app FROM session WHERE ended = ?1")?
            .query_map([RUNNING], |row| {
                let running = Running {
                    session: row.get(2)?,
                    app: row.get(3)?,
                    row: 0,
                };
                Ok(((row.get(0)?, row.get::<_, i64>(1)? as u64), running))
            })?
            .collect::<Result<_, _>>()?;
        let scanned = db
            .query_row(
                "SELECT stop FROM scan_raw ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(Self {
            apps: Texts::load(db, "app")?,
            series: Texts::load(db, "series")?,
            running,
            next_session: number("SELECT max(id) FROM session")?.unwrap_or(0) as u32 + 1,
            next_row,
            scanned: scanned.unwrap_or(0),
            behind: true,
            cleaned: 0,
        })
    }

    fn insert_raw(
        &mut self,
        db: &Connection,
        kind: usize,
        (start, stop): (i64, i64),
        data: &[u8],
    ) -> Result<(), Error> {
        insert(
            db,
            kind,
            Tier::Raw,
            self.next_row[kind],
            (start, stop),
            data,
        )?;
        self.next_row[kind] += 1;
        Ok(())
    }

    pub fn sample(
        &mut self,
        db: &Connection,
        sample: &Sample,
        limits: &History,
    ) -> Result<(), Error> {
        if !sample.readings.is_empty() {
            let weight = (sample.end - sample.start) as u64;
            let mut values = BTreeMap::new();
            for reading in &sample.readings {
                let key = join([reading.metric.name(), &reading.label]);
                let id = self.series.id(db, &key, sample.end)?;
                values.insert(id, Value::new(reading.value, weight));
            }
            let data = blob::write_values(weight, &values);
            self.insert_raw(db, METRICS, (sample.start, sample.end), &data)?;
        }
        if let Some(scan) = &sample.scan {
            self.scan(db, scan, limits)?;
        }
        Ok(())
    }

    fn scan(&mut self, db: &Connection, scan: &Scan, limits: &History) -> Result<(), Error> {
        let commands = limits.commands;
        let mut totals = Totals {
            weight: (scan.end - scan.start) as u64,
            ..Totals::default()
        };
        let mut apps = HashMap::new();
        let mut short_lived = HashMap::new();
        let mut other = Usage::default();
        for (index, process) in scan.processes.iter().enumerate() {
            let usage = Usage::of(process, totals.weight);
            let known = self.running.contains_key(&(process.pid, process.started));
            let started = (process.started as i64).saturating_mul(1000);
            if !known && started.saturating_add(1000) > scan.start {
                short_lived.insert(index, usage);
                continue;
            }
            let (session, app) = self.session(db, process, scan, commands)?;
            if usage.idle() {
                other.join(&usage);
            } else {
                apps.insert(session, app);
                totals.insert(Item::Process(session, usage));
            }
        }

        let mut rest: HashMap<String, Usage> = HashMap::new();
        for (index, usage) in blob::cut(&mut short_lived, SHORT_LIVED) {
            let key = app_key(&scan.processes[index]);
            rest.entry(key).or_default().join(&usage);
        }
        for (index, usage) in short_lived {
            let (session, app) = self.session(db, &scan.processes[index], scan, commands)?;
            apps.insert(session, app);
            totals.insert(Item::Process(session, usage));
        }
        for (_, usage) in blob::cut(&mut rest, SHORT_LIVED_APPS) {
            other.join(&usage);
        }
        for (key, usage) in rest {
            totals.insert(Item::App(self.apps.id(db, &key, scan.end)?, usage));
        }
        if other != Usage::default() {
            totals.insert(Item::App(OTHER, other));
        }

        let mut remotes = HashMap::new();
        for remote in &scan.remotes {
            remotes
                .entry((app_name(&remote.name), Some(remote.address)))
                .or_insert_with(Usage::default)
                .join(&Usage::traffic(remote.down_bytes, remote.up_bytes));
        }
        for ((name, _), usage) in blob::cut(&mut remotes, blob::remotes(limits.names)) {
            remotes.entry((name, None)).or_default().join(&usage);
        }
        for ((name, address), usage) in remotes {
            let program = self.apps.id(db, &join([name]), scan.end)?;
            totals.insert(Item::Remote((program, address), usage));
        }

        totals.trim(limits.names, |session| {
            Ok::<_, Error>(apps.get(&session).copied().unwrap_or(OTHER))
        })?;
        let row = self.next_row[SCANS];
        self.insert_raw(db, SCANS, (scan.start, scan.end), &totals.encode())?;

        for end in &scan.ended {
            if let Some(running) = self.running.remove(&(end.pid, end.started)) {
                end_session(db, running.session, end.time, true)?;
            }
        }
        let mut ended = Vec::new();
        self.running.retain(|_, running| {
            if running.row != row {
                ended.push(running.session);
            }
            running.row == row
        });
        for session in ended {
            end_session(db, session, self.scanned, false)?;
        }
        self.scanned = scan.end;
        Ok(())
    }

    /// The number of a process and its app. A process that turned into another program, or was
    /// moved to a service, counts as a new one.
    fn session(
        &mut self,
        db: &Connection,
        process: &ProcessUsage,
        scan: &Scan,
        commands: Commands,
    ) -> Result<(u32, u32), Error> {
        let key = (process.pid, process.started);
        let app = self.apps.id(db, &app_key(process), scan.end)?;
        let row = self.next_row[SCANS];
        if let Some(running) = self.running.get_mut(&key) {
            if running.app == app {
                running.row = row;
                return Ok((running.session, app));
            }
            end_session(db, running.session, self.scanned, false)?;
        }
        let command = crate::command(process, commands);
        let session = self.next_session;
        self.next_session += 1;
        db.prepare_cached("INSERT INTO session VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)")?
            .execute(params![
                session,
                process.pid,
                process.started as i64,
                process.parent,
                app,
                (command != process.name).then_some(command.as_str()),
                scan.start,
                RUNNING,
            ])?;
        self.running.insert(key, Running { session, app, row });
        Ok((session, app))
    }

    /// Removes what is too old, and what nothing refers to any more.
    pub fn expire(&mut self, db: &Connection, limits: &History, now: i64) -> Result<(), Error> {
        let rolled = roll(db, limits.names)?;
        if rolled == 0 && !self.behind {
            return Ok(());
        }
        self.behind = false;
        for (tier, age) in [
            (Tier::Raw, limits.raw),
            (Tier::Minute, limits.minute),
            (Tier::Quarter, limits.quarter_hour),
        ] {
            for kind in KINDS {
                for turn in 0..=EXPIRE + rolled {
                    let Some(old) = oldest(db, kind, tier, now.saturating_sub(age.millis()))?
                    else {
                        break;
                    };
                    if turn == EXPIRE + rolled {
                        self.behind = true;
                    } else {
                        remove(db, kind, tier, old.id)?;
                    }
                }
            }
        }
        // Few per flush, so that a clock that is far ahead for a moment cannot take everything.
        let events = limits.events.millis();
        for (kinds, age) in [
            ("0, 1, 2, 3, 8, 9", events),
            ("4, 5", limits.alerts.millis()),
            (TRAIL_KINDS, events.max(TRAIL)),
        ] {
            let removed = db
                .prepare_cached(&format!(
                    "DELETE FROM event WHERE id IN (SELECT id FROM event
                     WHERE time < ?1 AND kind IN ({kinds}) ORDER BY time LIMIT {EXPIRE_EVENTS})"
                ))?
                .execute([now.saturating_sub(age)])?;
            self.behind |= removed == EXPIRE_EVENTS;
        }
        for not in ["NOT", ""] {
            let kinds = format!("kind {not} IN ({TRAIL_KINDS})");
            db.prepare_cached(&format!(
                "DELETE FROM event WHERE {kinds} AND id <=
                 (SELECT id FROM event WHERE {kinds} ORDER BY id DESC LIMIT 1 OFFSET {EVENTS})"
            ))?
            .execute([])?;
        }
        remove_sessions(db)?;
        if self.cleaned != now.div_euclid(DAY) {
            self.remove_texts(db)?;
            self.cleaned = now.div_euclid(DAY);
        }
        Ok(())
    }

    fn remove_texts(&mut self, db: &Connection) -> Result<(), Error> {
        self.apps.remove_unused(
            db,
            "(SELECT min(start) FROM scan_quarter)",
            "AND id NOT IN (SELECT app FROM session)",
        )?;
        self.series
            .remove_unused(db, "(SELECT min(start) FROM metrics_quarter)", "")
    }

    /// Removes the oldest details until no more than `goal` pages are in use, the most detailed
    /// ones first. Each tier keeps its newest part for as long as possible, so that one large
    /// tier does not take the place of all others.
    pub fn shrink(&mut self, db: &Connection, goal: i64, now: i64) -> Result<(), Error> {
        for (tier, keep) in [
            (Tier::Raw, 6 * HOUR),
            (Tier::Minute, 2 * DAY),
            (Tier::Quarter, 30 * DAY),
            (Tier::Raw, 0),
            (Tier::Minute, 0),
            (Tier::Quarter, 0),
        ] {
            let before = if keep == 0 { i64::MAX } else { now - keep };
            for turn in 1.. {
                let (pages, free) = pages(db)?;
                if pages - free <= goal {
                    return Ok(());
                }
                let mut candidates = Vec::new();
                for kind in KINDS {
                    candidates.extend(oldest(db, kind, tier, before)?.map(|old| (old, kind)));
                }
                let Some((old, kind)) = candidates.into_iter().min_by_key(|(old, _)| old.stop)
                else {
                    break;
                };
                remove(db, kind, tier, old.id)?;
                // What only the removed rows used. Processes that have ended can fill more of the
                // file than the rows that name them, so theirs go each time, or all averages would
                // go before the goal is reached. Finding unused texts takes longer than removing a
                // row.
                match tier {
                    Tier::Minute => remove_sessions(db)?,
                    Tier::Quarter if turn % 1024 == 0 => self.remove_texts(db)?,
                    _ => {}
                }
            }
        }
        // Events last, the oldest first, and what devices did after all others.
        for (not, keep) in [("NOT", 0), ("", TRAIL_KEPT)] {
            let kinds = format!("kind {not} IN ({TRAIL_KINDS})");
            let oldest = format!(
                "DELETE FROM event WHERE id IN
                 (SELECT id FROM event WHERE {kinds} ORDER BY id LIMIT {EVENT_STEP})
                 AND id <= (SELECT id FROM event WHERE {kinds} ORDER BY id DESC LIMIT 1 OFFSET {keep})"
            );
            loop {
                let (pages, free) = pages(db)?;
                if pages - free <= goal {
                    return Ok(());
                }
                if db.prepare_cached(&oldest)?.execute([])? == 0 {
                    break;
                }
            }
        }
        Ok(())
    }
}

/// Pages in the file, and how many of them are free.
pub fn pages(db: &Connection) -> Result<(i64, i64), Error> {
    let number = |sql| db.prepare_cached(sql)?.query_row([], |row| row.get(0));
    Ok((
        number("PRAGMA page_count")?,
        number("PRAGMA freelist_count")?,
    ))
}

fn insert(
    db: &Connection,
    kind: usize,
    tier: Tier,
    id: i64,
    (start, stop): (i64, i64),
    data: &[u8],
) -> Result<(), Error> {
    let (kind, tier) = (KINDS[kind], tier.name());
    db.prepare_cached(&format!(
        "INSERT INTO {kind}_{tier} VALUES (?1, ?2, ?3, ?4)"
    ))?
    .execute(params![id, start, stop, data])?;
    Ok(())
}

fn end_session(db: &Connection, session: u32, time: i64, exact: bool) -> Result<(), Error> {
    db.prepare_cached("UPDATE session SET ended = ?2, exact = ?3 WHERE id = ?1")?
        .execute(params![session, time, exact])?;
    Ok(())
}

/// Texts, separated by line breaks. The last ones are left out when they are empty.
fn join<const N: usize>(parts: [&str; N]) -> String {
    let length = parts.iter().map(|part| part.len() + 1).sum();
    let mut key = String::with_capacity(length);
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            key.push('\n');
        }
        match part.contains('\n') {
            true => key.push_str(&part.replace('\n', " ")),
            false => key.push_str(part),
        }
    }
    key.truncate(key.trim_end_matches('\n').len());
    key
}

fn app_key(process: &ProcessUsage) -> String {
    join([
        app_name(&process.name),
        &process.user,
        process.service.as_deref().unwrap_or_default(),
        process.container.as_deref().unwrap_or_default(),
    ])
}

/// Linux adds the core and the current work to the names of its own threads, such as
/// `kworker/3:1-events`. Nobody wants to see hundreds of those.
pub fn app_name(name: &str) -> &str {
    match name.split_once('/') {
        Some((start, _)) if !start.is_empty() => start,
        _ => name,
    }
}

struct Row {
    id: i64,
    start: i64,
    stop: i64,
    data: Vec<u8>,
}

/// Builds the averages of all quarter hours that are complete: when a row follows that starts in
/// another one. Returns how many there were.
fn roll(db: &Connection, names: usize) -> Result<usize, Error> {
    let mut rolled = 0;
    let mut apps = HashMap::new();
    let mut app_of = |session: u32| -> Result<u32, Error> {
        if let Some(app) = apps.get(&session) {
            return Ok(*app);
        }
        let app = db
            .prepare_cached("SELECT app FROM session WHERE id = ?1")?
            .query_row([session], |row| row.get(0))
            .optional()?
            .unwrap_or(OTHER);
        apps.insert(session, app);
        Ok(app)
    };
    for kind in [METRICS, SCANS] {
        while let Some(rows) = complete_quarter(db, KINDS[kind])? {
            let mut add = |tier, rows: &[Row]| {
                let data = if kind == METRICS {
                    merge_values(rows)
                } else {
                    merge_totals(rows, tier == Tier::Quarter, names, &mut app_of)?
                };
                let start = rows.iter().map(|row| row.start).min().unwrap_or(0);
                let stop = rows.iter().map(|row| row.stop).max().unwrap_or(0);
                let id = rows.last().map_or(0, |row| row.id);
                insert(db, kind, tier, id, (start, stop), &data)
            };
            let minute = |row: &Row| row.start.div_euclid(MINUTE);
            for rows in rows.chunk_by(|a, b| minute(a) == minute(b)) {
                add(Tier::Minute, rows)?;
            }
            add(Tier::Quarter, &rows)?;
            rolled += 1;
        }
    }
    Ok(rolled)
}

fn complete_quarter(db: &Connection, kind: &str) -> Result<Option<Vec<Row>>, Error> {
    let last = db
        .prepare_cached(&format!(
            "SELECT start FROM {kind}_raw ORDER BY id DESC LIMIT 1"
        ))?
        .query_row([], |row| row.get::<_, i64>(0))
        .optional()?;
    let mut statement = db.prepare_cached(&format!(
        "SELECT id, start, stop, data FROM {kind}_raw
         WHERE id > (SELECT ifnull(max(id), 0) FROM {kind}_quarter) ORDER BY id"
    ))?;
    let mut found = statement.query([])?;
    let mut rows = Vec::<Row>::new();
    let quarter = |start: i64| start.div_euclid(QUARTER);
    while let Some(row) = found.next()? {
        let start = row.get(1)?;
        match rows.first() {
            Some(first) if quarter(first.start) != quarter(start) => return Ok(Some(rows)),
            // Not over yet, which is so nearly every time.
            None if last.is_none_or(|last| quarter(last) == quarter(start)) => return Ok(None),
            _ => {}
        }
        rows.push(Row {
            id: row.get(0)?,
            start,
            stop: row.get(2)?,
            data: row.get(3)?,
        });
    }
    Ok(None)
}

fn merge_values(rows: &[Row]) -> Vec<u8> {
    let mut weight = 0;
    let mut values = BTreeMap::<u32, Value>::new();
    for row in rows {
        weight += blob::read_values(&row.data, |id, value| {
            values.entry(id).or_default().follow(value);
        })
        .unwrap_or(0);
    }
    blob::write_values(weight, &values)
}

/// Adds up by app for quarter hours. That happens per scan, so that peaks are real: the most that
/// all processes of an app used at the same time.
fn merge_totals(
    rows: &[Row],
    by_app: bool,
    names: usize,
    app_of: &mut impl FnMut(u32) -> Result<u32, Error>,
) -> Result<Vec<u8>, Error> {
    let mut sum = Totals::default();
    for row in rows {
        let mut scan = Totals::default();
        scan.weight = blob::read_totals(&row.data, |item| scan.insert(item)).unwrap_or(0);
        if by_app {
            for (session, usage) in std::mem::take(&mut scan.processes) {
                scan.insert(Item::App(app_of(session)?, usage));
            }
        }
        sum.follow(scan);
    }
    sum.trim(names, app_of)?;
    Ok(sum.encode())
}

struct Old {
    id: i64,
    stop: i64,
}

/// The oldest quarter hour that has rows in a tier and ended before a moment.
fn oldest(db: &Connection, kind: &str, tier: Tier, before: i64) -> Result<Option<Old>, Error> {
    let sql = if tier == Tier::Quarter {
        format!(
            "SELECT id, stop FROM {kind}_quarter
             WHERE start < ?1 AND stop < ?1 ORDER BY start LIMIT 1"
        )
    } else {
        let tier = tier.name();
        format!(
            "SELECT id, stop FROM {kind}_quarter AS quarter
             WHERE id >= (SELECT min(id) FROM {kind}_{tier}) AND stop < ?1
             AND EXISTS (SELECT 1 FROM {kind}_{tier} AS tier WHERE tier.id = quarter.id)
             ORDER BY id LIMIT 1"
        )
    };
    db.prepare_cached(&sql)?
        .query_row([before], |row| {
            Ok(Old {
                id: row.get(0)?,
                stop: row.get(1)?,
            })
        })
        .optional()
}

/// Removes a quarter hour from a tier, and from the more detailed ones.
fn remove(db: &Connection, kind: &str, tier: Tier, id: i64) -> Result<(), Error> {
    let before: i64 = db
        .prepare_cached(&format!(
            "SELECT ifnull(max(id), 0) FROM {kind}_quarter WHERE id < ?1"
        ))?
        .query_row([id], |row| row.get(0))?;
    for finer in [Tier::Raw, Tier::Minute, Tier::Quarter] {
        if finer <= tier {
            let finer = finer.name();
            db.prepare_cached(&format!(
                "DELETE FROM {kind}_{finer} WHERE id > ?1 AND id <= ?2"
            ))?
            .execute([before, id])?;
        }
    }
    Ok(())
}

/// Removes processes that ended before the oldest row that lists processes. The plus keeps SQLite
/// on the index by time, which has all it needs.
fn remove_sessions(db: &Connection) -> Result<(), Error> {
    db.prepare_cached(
        "DELETE FROM session WHERE ended < ifnull(
            (SELECT start FROM scan_quarter
             WHERE +id >= (SELECT min(id) FROM scan_minute) ORDER BY start LIMIT 1),
            (SELECT min(start) FROM scan_raw))",
    )?
    .execute([])?;
    Ok(())
}

pub fn insert_event(db: &Connection, event: &Event) -> Result<(), Error> {
    db.prepare_cached(
        "INSERT INTO event (time, kind, severity, subject, message, about)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![
        event.time,
        crate::kind_code(event.kind),
        crate::severity_code(event.severity),
        event.subject,
        event.message,
        event.about,
    ])?;
    Ok(())
}

/// A table with texts that repeat, and a part of it in memory.
struct Texts {
    table: &'static str,
    next: u32,
    known: HashMap<String, (u32, i64)>,
}

impl Texts {
    fn load(db: &Connection, table: &'static str) -> Result<Self, Error> {
        let last: Option<u32> =
            db.query_row(&format!("SELECT max(id) FROM {table}"), [], |row| {
                row.get(0)
            })?;
        Ok(Self {
            table,
            next: last.unwrap_or(OTHER) + 1,
            known: HashMap::new(),
        })
    }

    fn id(&mut self, db: &Connection, key: &str, time: i64) -> Result<u32, Error> {
        if let Some((id, seen)) = self.known.get(key)
            && time - seen < WEEK
        {
            return Ok(*id);
        }
        let table = self.table;
        let found = db
            .prepare_cached(&format!("SELECT id, seen FROM {table} WHERE key = ?1"))?
            .query_row([key], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        let entry = match found {
            Some((id, seen)) if time - seen < WEEK => (id, seen),
            Some((id, _)) => {
                db.prepare_cached(&format!("UPDATE {table} SET seen = ?2 WHERE key = ?1"))?
                    .execute(params![key, time])?;
                (id, time)
            }
            None => {
                let id = self.next;
                self.next += 1;
                db.prepare_cached(&format!("INSERT INTO {table} VALUES (?1, ?2, ?3)"))?
                    .execute(params![key, id, time])?;
                (id, time)
            }
        };
        if self.known.len() >= 2000 {
            self.known.clear();
        }
        self.known.insert(key.to_owned(), entry);
        Ok(entry.0)
    }

    fn remove_unused(&mut self, db: &Connection, oldest: &str, rule: &str) -> Result<(), Error> {
        let table = self.table;
        let sql = format!("DELETE FROM {table} WHERE seen < {oldest} - {WEEK} {rule}");
        if db.execute(&sql, [])? > 0 {
            self.known.clear();
        }
        Ok(())
    }
}
