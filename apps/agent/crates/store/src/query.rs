//! Questions about the past.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;

use pocketop_core::{
    Event, EventKind, GroupBy, HistoryQuery, Metric, Point, ProcessUsage, ProcessesAt, Run, Series,
    Text, TimeRange, UsagePoint, UsageQuery, UsageSeries, UsageTotal,
};
use rusqlite::{CachedStatement, Connection, OptionalExtension, params};

use crate::blob::{self, Item, OTHER, Usage, Value};
use crate::write::{MINUTE, QUARTER, RUNNING, app_name};
use crate::{EVENT_KINDS, Error, KINDS, LONGEST, METRICS, SCANS, SEVERITIES, Store, Tier};

/// Clients can ask for anything, but an answer has to fit into memory.
const MAX_POINTS: i64 = 2000;
const MAX_EVENTS: u32 = 10_000;
/// Addresses to tell apart while adding up, and in the answer.
const MAX_REMOTES: usize = 20_000;
const REMOTES: usize = 1000;

/// Programs, services or containers to follow at the same time.
const MAX_NAMES: usize = 10;
const MAX_RUNS: usize = 200;

const OTHER_NAME: &str = "other";

/// A process in the table of sessions. Times are Unix milliseconds.
struct Entry {
    id: u32,
    pid: u32,
    started: i64,
    appeared: i64,
    ended: i64,
    exact: bool,
}

impl Entry {
    /// Whether the next entry of the same program with this PID is about the same process. One that
    /// was moved to a service has two entries.
    ///
    /// So has one whose start has moved. It is worked out from the clock, so it goes along when
    /// somebody sets that, and rounding can change it when the agent starts again.
    // shortcut: a clock that goes ahead by more than the age of a process, in its first minutes,
    // still makes two of it, because that looks like a restart of the machine. Store the time since
    // boot if it matters.
    fn goes_on_as(&self, next: &Self) -> bool {
        const ROUNDING: i64 = 2_000;
        const LATE: i64 = 5_000;
        const NOT_NEW: i64 = 5 * MINUTE;
        if self.pid != next.pid {
            return false;
        }
        // One process cannot start while another one still has its PID.
        let overlaps = next.started + ROUNDING < self.ended;
        // After the clock was set back, a younger process could seem to do so.
        let was_set_back = next.appeared < self.ended;
        let (then, now) = (self.ended - self.started, next.appeared - next.started);
        next.started.abs_diff(self.started) <= ROUNDING as u64
            || (overlaps && (!was_set_back || now + LATE >= then))
            // After the clock was set ahead by a lot. Another process is new when it appears.
            || (now >= NOT_NEW && now.abs_diff(then) <= LATE as u64)
    }
}

/// A process that started or ended in a range.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lived {
    pub pid: u32,
    pub parent: Option<u32>,
    /// Unix milliseconds, known to the second.
    pub started: i64,
    /// Nothing while it still runs.
    pub ended: Option<i64>,
    /// Whether it ended right then. Otherwise it was seen for the last time then.
    pub exact: bool,
    pub name: String,
    pub service: Option<String>,
    pub container: Option<String>,
}

/// A time in which nothing was recorded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    pub range: TimeRange,
    /// The end of the last process scan before it, or 0 without one.
    pub scanned: i64,
}

const SECOND: i64 = 1000;

/// Shorter holes are not worth a mention, such as an update of the agent.
const GAP: i64 = MINUTE;

struct Row<'a> {
    tier: Tier,
    start: i64,
    stop: i64,
    data: &'a [u8],
}

impl Store {
    pub fn history(&self, query: &HistoryQuery) -> Result<Vec<Series>, Error> {
        let range = sensible(query.range);
        let span = range.to - range.from;
        if span <= 0 || query.metrics.is_empty() {
            return Ok(Vec::new());
        }
        let points = i64::from(query.points).clamp(1, MAX_POINTS);
        let (origin, step, tier) = steps_for(range, points);

        let mut series = Vec::<(Metric, String)>::new();
        let mut index = HashMap::new();
        let mut by_id = HashMap::new();
        self.texts("series", |id, key| {
            let (name, label) = key.split_once('\n').unwrap_or((key, ""));
            if let Ok(metric) = name.parse()
                && query.metrics.contains(&metric)
            {
                by_id.insert(id, series.len());
                index.insert((metric, label.to_owned()), series.len());
                series.push((metric, label.to_owned()));
            }
        })?;

        let mut sums = vec![BTreeMap::<i64, Value>::new(); series.len()];
        // A row goes to the points whose middle it covers, or else to the one that its own middle is
        // in. So a row that is longer than a step leaves no gap, and no other row counts twice. The
        // start would not do: rows start a little after the full minute, which is already too late.
        let steps = |start: i64, stop: i64| {
            let (start, stop) = (start.max(range.from), stop.min(range.to));
            let middle = origin + step / 2;
            let first = (start - middle + step - 1).div_euclid(step);
            let last = (stop - 1 - middle).div_euclid(step);
            if first <= last {
                first..=last
            } else {
                let own = ((start + stop) / 2 - origin).div_euclid(step);
                own..=own
            }
        };
        self.rows(METRICS, range, tier, |row| {
            let steps = steps(row.start, row.stop);
            let share = share(range, row.start, row.stop);
            blob::read_values(row.data, |id, value| {
                if let Some(series) = by_id.get(&id) {
                    for step in steps.clone() {
                        let sum = sums[*series].entry(step).or_default();
                        sum.follow(value.part(share));
                    }
                }
            });
            Ok(())
        })?;
        for sample in &self.waiting {
            if !overlaps(range, sample.start, sample.end) {
                continue;
            }
            for reading in &sample.readings {
                if !query.metrics.contains(&reading.metric) {
                    continue;
                }
                let key = (reading.metric, reading.label.clone());
                let series = *index.entry(key).or_insert_with_key(|key| {
                    series.push(key.clone());
                    sums.push(BTreeMap::new());
                    series.len() - 1
                });
                let value = Value::new(reading.value, (sample.end - sample.start) as u64)
                    .part(share(range, sample.start, sample.end));
                for step in steps(sample.start, sample.end) {
                    sums[series].entry(step).or_default().follow(value);
                }
            }
        }

        let mut result: Vec<_> = series
            .into_iter()
            .zip(sums)
            .filter(|(_, sums)| !sums.is_empty())
            .map(|((metric, label), sums)| Series {
                metric,
                label,
                points: sums
                    .into_iter()
                    .map(|(index, value)| Point {
                        time: (origin + index * step).max(range.from),
                        average: value.average(),
                        peak: value.peak,
                    })
                    .collect(),
            })
            .collect();
        // Shorter labels first, so that core 2 comes before core 10.
        let order = |series: &Series| {
            let metric = query.metrics.iter().position(|m| *m == series.metric);
            (metric, series.label.len(), series.label.clone())
        };
        result.sort_by_cached_key(order);
        Ok(result)
    }

    /// The process scan closest to a moment.
    ///
    /// `exact` is false when only quarter hours are left. Those have one entry per app, with PID
    /// 0, like the entries for everything that was not worth a line of its own.
    pub fn processes_at(&self, time: i64) -> Result<Option<ProcessesAt>, Error> {
        let neighbor = |sql: &str| {
            self.db
                .prepare_cached(&format!("SELECT start, stop FROM scan_quarter WHERE {sql}"))?
                .query_row([time], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()
        };
        let before: Option<(i64, i64)> = neighbor("start <= ?1 ORDER BY start DESC LIMIT 1")?;
        let after: Option<(i64, i64)> = neighbor("start > ?1 ORDER BY start LIMIT 1")?;
        let nearby = TimeRange {
            from: before.map_or(0, |(start, _)| start),
            to: after.map_or(i64::MAX, |(_, stop)| stop),
        };
        // A scan tells what happened up to its end.
        let distance = |start: i64, stop: i64| {
            if time > stop {
                time.saturating_sub(stop)
            } else {
                start.saturating_sub(time).saturating_add(1).max(0)
            }
        };

        let mut best: Option<(i64, Tier, TimeRange, Vec<u8>)> = None;
        self.rows(SCANS, nearby, Tier::Raw, |row| {
            let distance = distance(row.start, row.stop);
            if best.as_ref().is_none_or(|best| distance < best.0) {
                let range = TimeRange {
                    from: row.start,
                    to: row.stop,
                };
                best = Some((distance, row.tier, range, row.data.to_vec()));
            }
            Ok(())
        })?;
        let waiting = self
            .waiting
            .iter()
            .filter_map(|sample| sample.scan.as_ref())
            .min_by_key(|scan| distance(scan.start, scan.end));
        if let Some(scan) = waiting
            && best
                .as_ref()
                .is_none_or(|best| distance(scan.start, scan.end) < best.0)
        {
            return Ok(Some(ProcessesAt {
                range: TimeRange {
                    from: scan.start,
                    to: scan.end,
                },
                exact: true,
                processes: scan
                    .processes
                    .iter()
                    .map(|process| ProcessUsage {
                        command: crate::command(process, self.limits.commands),
                        ..process.clone()
                    })
                    .collect(),
            }));
        }
        let Some((_, tier, range, data)) = best else {
            return Ok(None);
        };
        Ok(Some(ProcessesAt {
            range,
            exact: tier != Tier::Quarter,
            processes: self.processes(tier, range, &data)?,
        }))
    }

    fn processes(
        &self,
        tier: Tier,
        range: TimeRange,
        data: &[u8],
    ) -> Result<Vec<ProcessUsage>, Error> {
        let mut used = HashMap::new();
        let mut apps = Vec::new();
        let weight = blob::read_totals(data, |item| match item {
            Item::Process(session, usage) => {
                used.insert(session, usage);
            }
            Item::App(app, usage) => apps.push((app, ProcessUsage::default(), usage)),
            Item::Remote(..) => {}
        })
        .unwrap_or(0);

        let mut found = Vec::new();
        if tier != Tier::Quarter {
            // With those that did nothing worth recording, but were there.
            let mut statement = self.db.prepare_cached(
                "SELECT id, app, pid, started, parent, command FROM session
                 WHERE ended >= ?2 AND appeared < ?2 OR id IN (SELECT value FROM json_each(?1))",
            )?;
            let ids: Vec<_> = used.keys().map(u32::to_string).collect();
            let ids = format!("[{}]", ids.join(","));
            let mut rows = statement.query(params![ids, range.to])?;
            while let Some(row) = rows.next()? {
                let process = ProcessUsage {
                    pid: row.get(2)?,
                    started: row.get::<_, i64>(3)? as u64,
                    parent: row.get(4)?,
                    command: row.get::<_, Option<String>>(5)?.unwrap_or_default().into(),
                    ..ProcessUsage::default()
                };
                let usage = used.remove(&row.get(0)?).unwrap_or_default();
                found.push((row.get(1)?, process, usage));
            }
        }
        found.extend(apps);

        let wanted: HashSet<u32> = found.iter().map(|(app, ..)| *app).collect();
        let mut names = HashMap::new();
        self.texts("app", |id, key| {
            if wanted.contains(&id) {
                names.insert(id, key.to_owned());
            }
        })?;
        Ok(found
            .into_iter()
            .map(|(app, mut process, usage)| {
                let mut parts = names
                    .get(&app)
                    .map_or(OTHER_NAME, String::as_str)
                    .split('\n');
                let mut part = || Text::from(parts.next().unwrap_or_default());
                process.name = part();
                process.user = part();
                process.service = Some(part()).filter(|text| !text.is_empty());
                process.container = Some(part()).filter(|text| !text.is_empty());
                if process.command.is_empty() {
                    process.command.clone_from(&process.name);
                }
                [
                    process.cpu_ms,
                    process.read_bytes,
                    process.written_bytes,
                    process.down_bytes,
                    process.up_bytes,
                ] = usage.amounts;
                process.memory = (usage.memory / weight.max(1) as f64).round() as u64;
                process
            })
            .collect())
    }

    /// The largest first. Averages of memory are over the whole time that was recorded, so an app
    /// that ran for half of it with 1 GB has 512 MB. What belongs to no service or container, or
    /// was cut off, is in `other`.
    /// With `app`, only what this program used.
    pub fn usage(
        &self,
        range: TimeRange,
        by: GroupBy,
        app: Option<&str>,
    ) -> Result<Vec<UsageTotal>, Error> {
        let range = sensible(range);
        if by == GroupBy::Remote {
            return self.remote_usage(range, app);
        }
        let is_wanted = |name: &str| app.is_none_or(|app| app == name);
        let mut sums = Sums::default();
        let mut by_app = HashMap::new();
        self.texts("app", |id, key| {
            let is_wanted = is_wanted(key.split('\n').next().unwrap_or_default());
            by_app.insert(id, is_wanted.then(|| sums.group(group_in(key, by))));
        })?;
        let other = app.is_none().then(|| sums.group(""));

        let mut app_of = AppOf::new(&self.db)?;
        self.rows(SCANS, range, Tier::Quarter, |row| {
            let share = share(range, row.start, row.stop);
            let weight = blob::read_totals(row.data, |item| {
                let (app, usage) = match item {
                    Item::App(app, usage) => (app, usage),
                    Item::Process(session, usage) => (app_of.session(session), usage),
                    Item::Remote(..) => return,
                };
                if let Some(group) = by_app.get(&app).copied().unwrap_or(other) {
                    sums.add(group, &usage, share);
                }
            });
            sums.end_row(weight.unwrap_or(0) as f64 * share);
            app_of.check()
        })?;
        for scan in self
            .waiting
            .iter()
            .filter_map(|sample| sample.scan.as_ref())
        {
            if !overlaps(range, scan.start, scan.end) {
                continue;
            }
            let share = share(range, scan.start, scan.end);
            let weight = (scan.end - scan.start) as u64;
            let wanted = scan.processes.iter();
            for process in wanted.filter(|process| is_wanted(app_name(&process.name))) {
                let group = sums.group(group_of(process, by));
                sums.add(group, &Usage::of(process, weight), share);
            }
            sums.end_row(weight as f64 * share);
        }
        Ok(sums.finish())
    }

    /// What each of some groups used, in steps. The points of one add up to what
    /// [`Store::usage`] says about the same range. What is in no group has no series here, so
    /// `other` is no name.
    pub fn usage_over(&self, query: &UsageQuery) -> Result<Vec<UsageSeries>, Error> {
        let range = sensible(query.range);
        let mut names: Vec<&str> = Vec::new();
        for name in &query.names {
            if !name.is_empty() && name != OTHER_NAME && !names.contains(&name.as_str()) {
                names.push(name);
            }
        }
        names.truncate(MAX_NAMES);
        if range.to <= range.from || names.is_empty() {
            return Ok(Vec::new());
        }
        let points = i64::from(query.points).clamp(1, MAX_POINTS);
        let (origin, step, tier) = steps_for(range, points);
        let place = |name: &str| names.iter().position(|wanted| *wanted == name);

        // By number of the app, or by address.
        let mut by_app = HashMap::new();
        if query.by != GroupBy::Remote {
            self.texts("app", |id, key| {
                if let Some(place) = place(group_in(key, query.by)) {
                    by_app.insert(id, place);
                }
            })?;
        }
        let place_of_address = |address: Option<IpAddr>| place(&address?.to_string());

        let mut over = Over {
            range,
            origin,
            step,
            steps: BTreeMap::new(),
            names: names.len(),
        };
        let mut app_of = AppOf::new(&self.db)?;
        let mut row_sums = vec![Usage::default(); names.len()];
        self.rows(SCANS, range, tier, |row| {
            row_sums.fill(Usage::default());
            let weight = blob::read_totals(row.data, |item| {
                let (place, usage) = match item {
                    Item::Remote((_, address), usage) if query.by == GroupBy::Remote => {
                        (place_of_address(address), usage)
                    }
                    Item::App(app, usage) => (by_app.get(&app).copied(), usage),
                    Item::Process(session, usage) if !by_app.is_empty() => {
                        (by_app.get(&app_of.session(session)).copied(), usage)
                    }
                    Item::Remote(..) | Item::Process(..) => return,
                };
                if let Some(place) = place {
                    row_sums[place].join(&usage);
                }
            });
            over.add((row.start, row.stop), weight.unwrap_or(0), &row_sums);
            app_of.check()
        })?;
        for scan in self
            .waiting
            .iter()
            .filter_map(|sample| sample.scan.as_ref())
        {
            if !overlaps(range, scan.start, scan.end) {
                continue;
            }
            row_sums.fill(Usage::default());
            let weight = (scan.end - scan.start) as u64;
            if query.by == GroupBy::Remote {
                for remote in &scan.remotes {
                    if let Some(place) = place_of_address(Some(remote.address)) {
                        row_sums[place].join(&Usage::traffic(remote.down_bytes, remote.up_bytes));
                    }
                }
            } else {
                for process in &scan.processes {
                    if let Some(place) = place(group_of(process, query.by)) {
                        row_sums[place].join(&Usage::of(process, weight));
                    }
                }
            }
            over.add((scan.start, scan.end), weight, &row_sums);
        }
        let series = names.iter().enumerate();
        Ok(series
            .map(|(place, name)| UsageSeries {
                name: (*name).to_owned(),
                points: over.points(place),
            })
            .collect())
    }

    /// The processes that started or ended in a range, in no order. The last minute may be
    /// missing, because it is not written yet. At most about `limit`.
    pub fn lived(&self, range: TimeRange, limit: usize) -> Result<Vec<Lived>, Error> {
        let range = sensible(range);
        let mut apps = HashMap::new();
        self.texts("app", |id, key| {
            apps.insert(id, key.to_owned());
        })?;
        // A process can appear a while after its start, when it used too little to get a line of
        // its own at first.
        let mut statement = self.db.prepare_cached(
            "SELECT id, pid, started, appeared, ended, exact, parent, app FROM session
             WHERE ended >= ?1 AND appeared < ?2 LIMIT ?3",
        )?;
        let mut rows = statement.query(params![
            range.from,
            range.to.saturating_add(10 * MINUTE),
            limit as i64,
        ])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            entries.push((
                Entry {
                    id: row.get(0)?,
                    pid: row.get(1)?,
                    started: row.get::<_, i64>(2)?.saturating_mul(1000),
                    appeared: row.get(3)?,
                    ended: row.get(4)?,
                    exact: row.get(5)?,
                },
                row.get::<_, Option<u32>>(6)?,
                row.get::<_, u32>(7)?,
            ));
        }
        // The newest entry of each process first, as in `runs`. It says what the process is now.
        entries.sort_by_key(|(entry, ..)| (entry.pid, std::cmp::Reverse(entry.id)));
        let mut lived: Vec<Lived> = Vec::new();
        let mut first: Option<Entry> = None;
        for (entry, parent, app) in entries {
            if first.as_ref().is_some_and(|first| entry.goes_on_as(first)) {
                first = Some(entry);
                continue;
            }
            let mut parts = apps.get(&app).map_or("", String::as_str).split('\n');
            let mut part = || parts.next().unwrap_or_default().to_owned();
            let name = part();
            let _user = part();
            lived.push(Lived {
                pid: entry.pid,
                parent,
                started: entry.started,
                ended: (entry.ended != RUNNING).then_some(entry.ended.max(entry.started)),
                exact: entry.exact,
                name,
                service: Some(part()).filter(|text| !text.is_empty()),
                container: Some(part()).filter(|text| !text.is_empty()),
            });
            first = Some(entry);
        }
        // Only now, because a process that moved or changed its name has an entry that ended.
        lived.retain(|one| {
            one.started > range.from - SECOND || one.ended.is_some_and(|ended| ended < range.to)
        });
        Ok(lived)
    }

    /// How many processes of each program ran in a range, by name and container.
    pub fn starts(&self, range: TimeRange) -> Result<HashMap<(String, String), u32>, Error> {
        let range = sensible(range);
        let mut apps = HashMap::new();
        self.texts("app", |id, key| {
            let mut parts = key.split('\n');
            let name = parts.next().unwrap_or_default().to_owned();
            apps.insert(id, (name, parts.nth(2).unwrap_or_default().to_owned()));
        })?;
        let mut statement = self.db.prepare_cached(
            "SELECT app, count(*) FROM session WHERE ended >= ?1 AND appeared < ?2 GROUP BY app",
        )?;
        let mut rows = statement.query(params![range.from, range.to])?;
        let mut starts = HashMap::new();
        while let Some(row) = rows.next()? {
            if let Some(app) = apps.get(&row.get(0)?) {
                *starts.entry(app.clone()).or_default() += row.get::<_, u32>(1)?;
            }
        }
        Ok(starts)
    }

    /// From when on single processes are kept. Before that there are only sums by app.
    pub fn processes_since(&self) -> Result<Option<i64>, Error> {
        // As `remove_sessions` sees it.
        let kept: Option<i64> = self
            .db
            .prepare_cached(
                "SELECT ifnull((SELECT start FROM scan_quarter
                     WHERE +id >= (SELECT min(id) FROM scan_minute) ORDER BY start LIMIT 1),
                 (SELECT min(start) FROM scan_raw))",
            )?
            .query_row([], |row| row.get(0))?;
        let waiting = self
            .waiting
            .iter()
            .filter_map(|sample| sample.scan.as_ref());
        Ok(kept.into_iter().chain(waiting.map(|scan| scan.start)).min())
    }

    /// The times in a range in which nothing was recorded.
    pub fn gaps(&self, range: TimeRange) -> Result<Vec<Gap>, Error> {
        let range = sensible(range);
        let mut recorded = Vec::new();
        for kind in [METRICS, SCANS] {
            self.rows(kind, range, Tier::Raw, |row| {
                recorded.push((row.start, row.stop, kind == SCANS));
                Ok(())
            })?;
        }
        for sample in &self.waiting {
            recorded.push((sample.start, sample.end, false));
            recorded.extend(
                sample
                    .scan
                    .as_ref()
                    .map(|scan| (scan.start, scan.end, true)),
            );
        }
        recorded.sort_unstable();
        let mut gaps = Vec::new();
        let (mut until, mut scanned) = (range.from, 0);
        for (start, stop, is_scan) in recorded.into_iter().chain([(range.to, range.to, false)]) {
            if start.min(range.to) - until > GAP {
                let range = TimeRange {
                    from: until,
                    to: start.min(range.to),
                };
                gaps.push(Gap { range, scanned });
            }
            until = until.max(stop);
            if is_scan {
                scanned = scanned.max(stop);
            }
        }
        Ok(gaps)
    }

    /// Processes of a program that ran in a range, the one that started last comes first. What they
    /// used counts from their start, as far back as there are records about single processes. The
    /// last minute may be missing, because it is not written yet.
    pub fn runs(&self, range: TimeRange, app: &str, limit: u32) -> Result<Vec<Run>, Error> {
        let range = sensible(range);
        let limit = (limit as usize).min(MAX_RUNS);
        let mut apps = Vec::new();
        self.texts("app", |id, key| {
            if group_in(key, GroupBy::App) == app {
                apps.push(id.to_string());
            }
        })?;
        // The newest entry of each process first. The numbers of the entries go up, whatever the
        // clock does.
        let mut statement = self.db.prepare_cached(
            "SELECT id, pid, started, appeared, ended, exact FROM session
             WHERE ended >= ?1 AND appeared < ?2 AND app IN (SELECT value FROM json_each(?3))
             ORDER BY pid, id DESC",
        )?;
        let apps = format!("[{}]", apps.join(","));
        let entry = |row: &rusqlite::Row| {
            Ok::<_, Error>(Entry {
                id: row.get(0)?,
                pid: row.get(1)?,
                started: row.get::<_, i64>(2)?.saturating_mul(1000),
                appeared: row.get(3)?,
                ended: row.get(4)?,
                exact: row.get(5)?,
            })
        };
        // The entries of each run, the last one first.
        let mut found: Vec<Vec<Entry>> = Vec::new();
        let newest = |found: &mut Vec<Vec<Entry>>| {
            found.sort_by_key(|run| (std::cmp::Reverse(run[0].started), run[0].pid));
            found.truncate(limit);
        };
        let mut rows = statement.query(params![range.from, range.to, apps])?;
        while let Some(row) = rows.next()? {
            let entry = entry(row)?;
            match found.last_mut() {
                Some(run) if entry.goes_on_as(&run[run.len() - 1]) => run.push(entry),
                _ => {
                    // A program can have run very often. Only between two PIDs, because the last
                    // run may go on.
                    let is_other = found.last().is_some_and(|run| run[0].pid != entry.pid);
                    if is_other && found.len() > 2 * MAX_RUNS {
                        newest(&mut found);
                    }
                    found.push(vec![entry]);
                }
            }
        }
        drop(rows);
        newest(&mut found);
        // An entry from before it was moved can lie before the range.
        let starts = found.iter().flatten().map(|entry| entry.started);
        let oldest = starts.min().unwrap_or(range.from);
        if oldest < range.from {
            let mut rows = statement.query(params![oldest, range.to, apps])?;
            while let Some(row) = rows.next()? {
                let entry = entry(row)?;
                let run = found.iter_mut().find(|run| {
                    let first = &run[run.len() - 1];
                    entry.id < first.id && entry.goes_on_as(first)
                });
                if let Some(run) = run
                    && entry.ended < range.from
                {
                    run.push(entry);
                }
            }
        }

        let mut run_of = HashMap::new();
        let mut time: Option<TimeRange> = None;
        for (place, run) in found.iter().enumerate() {
            for entry in run {
                run_of.insert(entry.id, place);
                let time = time.get_or_insert(TimeRange {
                    from: entry.appeared,
                    to: entry.ended,
                });
                time.from = time.from.min(entry.appeared);
                time.to = time.to.max(entry.ended);
            }
        }
        let runs = found.iter().map(|run| {
            let last = &run[0];
            Run {
                pid: last.pid,
                started: last.started,
                // The start is only known to the second.
                ended: (last.ended != RUNNING).then_some(last.ended.max(last.started)),
                exact: last.exact,
                cpu_ms: 0,
                memory_peak: 0,
            }
        });
        let mut runs: Vec<Run> = runs.collect();
        if let Some(time) = time {
            // Minutes still know each process.
            self.rows(SCANS, sensible(time), Tier::Minute, |row| {
                blob::read_totals(row.data, |item| {
                    if let Item::Process(session, usage) = item
                        && let Some(run) = run_of.get(&session)
                    {
                        let run: &mut Run = &mut runs[*run];
                        run.cpu_ms += usage.amounts[0];
                        run.memory_peak = run.memory_peak.max(usage.peak);
                    }
                });
                Ok(())
            })?;
        }
        Ok(runs)
    }

    fn remote_usage(&self, range: TimeRange, app: Option<&str>) -> Result<Vec<UsageTotal>, Error> {
        let mut wanted = HashSet::new();
        if let Some(app) = app {
            self.texts("app", |id, key| {
                if key.split('\n').next() == Some(app) {
                    wanted.insert(id);
                }
            })?;
        }
        let mut sums = HashMap::<Option<IpAddr>, [f64; 2]>::new();
        let mut add = |address: Option<IpAddr>, down: u64, up: u64, share: f64| {
            let sum = sums.entry(address).or_default();
            sum[0] += down as f64 * share;
            sum[1] += up as f64 * share;
            if sums.len() > MAX_REMOTES {
                largest(&mut sums, MAX_REMOTES / 4);
            }
        };
        self.rows(SCANS, range, Tier::Quarter, |row| {
            let share = share(range, row.start, row.stop);
            blob::read_totals(row.data, |item| {
                if let Item::Remote((program, address), usage) = item
                    && (app.is_none() || wanted.contains(&program))
                {
                    let [.., down, up] = usage.amounts;
                    add(address, down, up, share);
                }
            });
            Ok(())
        })?;
        for scan in self
            .waiting
            .iter()
            .filter_map(|sample| sample.scan.as_ref())
        {
            if overlaps(range, scan.start, scan.end) {
                let share = share(range, scan.start, scan.end);
                let wanted = |name| app.is_none_or(|app| app == app_name(name));
                for remote in scan.remotes.iter().filter(|remote| wanted(&remote.name)) {
                    let address = Some(remote.address);
                    add(address, remote.down_bytes, remote.up_bytes, share);
                }
            }
        }
        largest(&mut sums, REMOTES);
        let mut totals: Vec<_> = sums
            .into_iter()
            .map(|(address, [down, up])| UsageTotal {
                name: address.map_or_else(|| OTHER_NAME.into(), |address| address.to_string()),
                down_bytes: down.round() as u64,
                up_bytes: up.round() as u64,
                ..UsageTotal::default()
            })
            .collect();
        totals.sort_by_key(|total| std::cmp::Reverse(total.down_bytes + total.up_bytes));
        Ok(totals)
    }

    /// Newest first. All kinds when `kinds` is empty.
    pub fn events(
        &self,
        range: TimeRange,
        kinds: &[EventKind],
        limit: u32,
    ) -> Result<Vec<Event>, Error> {
        let limit = limit.min(MAX_EVENTS);
        let wanted = |kind: &EventKind| kinds.is_empty() || kinds.contains(kind);
        let codes: Vec<_> = EVENT_KINDS
            .into_iter()
            .filter(wanted)
            .map(|kind| crate::kind_code(kind).to_string())
            .collect();
        let mut events: Vec<Event> = self
            .waiting_events
            .iter()
            .filter(|event| (range.from..=range.to).contains(&event.time) && wanted(&event.kind))
            .cloned()
            .collect();
        // The one that was recorded last comes first, also when the time is the same.
        events.reverse();
        let mut statement = self.db.prepare_cached(&format!(
            "SELECT time, kind, severity, subject, message, about FROM event
             WHERE time BETWEEN ?1 AND ?2 AND kind IN ({}) ORDER BY time DESC, id DESC LIMIT ?3",
            codes.join(",")
        ))?;
        let mut rows = statement.query(params![range.from, range.to, limit])?;
        while let Some(row) = rows.next()? {
            let (kind, severity): (u8, u8) = (row.get(1)?, row.get(2)?);
            events.push(Event {
                time: row.get(0)?,
                kind: EVENT_KINDS[usize::from(kind)],
                severity: SEVERITIES
                    .get(usize::from(severity))
                    .copied()
                    .unwrap_or_default(),
                subject: row.get(3)?,
                message: row.get(4)?,
                about: row.get(5)?,
            });
        }
        events.sort_by_key(|event| std::cmp::Reverse(event.time));
        events.truncate(limit as usize);
        Ok(events)
    }

    /// Start of the oldest record. Events do not count.
    pub fn oldest(&self) -> Result<Option<i64>, Error> {
        let mut oldest = None;
        let mut add = |time: Option<i64>| {
            if let Some(time) = time {
                oldest = Some(oldest.map_or(time, |oldest: i64| oldest.min(time)));
            }
        };
        for kind in KINDS {
            for sql in [
                format!("SELECT min(start) FROM {kind}_quarter"),
                format!(
                    "SELECT min(start) FROM {kind}_raw
                     WHERE id > (SELECT ifnull(max(id), 0) FROM {kind}_quarter)"
                ),
            ] {
                add(self
                    .db
                    .prepare_cached(&sql)?
                    .query_row([], |row| row.get(0))?);
            }
        }
        for sample in &self.waiting {
            add(Some(sample.start));
            add(sample.scan.as_ref().map(|scan| scan.start));
        }
        Ok(oldest)
    }

    /// End of the measurement or scan that was recorded last, also when the clock was set back since
    /// then. Events do not count.
    pub fn newest(&self) -> Result<Option<i64>, Error> {
        let waiting = self.waiting.back().map(|sample| sample.end);
        let mut newest = waiting;
        for kind in KINDS {
            // Averages are only of what is older, so they count when nothing else is left.
            for level in ["raw", "quarter"] {
                let sql = format!("SELECT stop FROM {kind}_{level} ORDER BY id DESC LIMIT 1");
                let mut query = self.db.prepare_cached(&sql)?;
                let stop: Option<i64> = query.query_row([], |row| row.get(0)).optional()?;
                if let Some(stop) = stop {
                    newest = waiting.or(newest.max(Some(stop)));
                    break;
                }
            }
        }
        Ok(newest)
    }

    /// Calls `each` for rows that cover a range, so that every moment comes exactly once: from
    /// `tier`, or from a coarser one where that has expired. Rows that are only partly in the
    /// range are replaced by finer ones if there are any.
    fn rows(
        &self,
        kind: usize,
        range: TimeRange,
        tier: Tier,
        mut each: impl FnMut(Row) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let kind = KINDS[kind];
        let mut quarters = self.db.prepare_cached(&format!(
            "SELECT id, start, stop FROM {kind}_quarter
             WHERE start > ?1 AND start < ?2 AND stop > ?3 ORDER BY start"
        ))?;
        let mut details = self.db.prepare_cached(&format!(
            "SELECT (SELECT ifnull(max(id), 0) FROM {kind}_quarter WHERE id < ?1),
                EXISTS (SELECT 1 FROM {kind}_raw WHERE id = ?1),
                EXISTS (SELECT 1 FROM {kind}_minute WHERE id = ?1)"
        ))?;
        // A quarter hour can begin with a sample that is as long as it gets.
        let earliest = range.from.saturating_sub(2 * LONGEST);
        let mut quarters = quarters.query([earliest, range.to, range.from])?;
        while let Some(quarter) = quarters.next()? {
            let (id, start, stop): (i64, i64, i64) =
                (quarter.get(0)?, quarter.get(1)?, quarter.get(2)?);
            let inside = start >= range.from && stop <= range.to;
            let wanted = if inside { tier } else { Tier::Raw };
            let (tier, after) = if wanted == Tier::Quarter {
                (Tier::Quarter, id - 1)
            } else {
                let (before, raw, minute): (i64, bool, bool) =
                    details.query_row([id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
                if raw && wanted == Tier::Raw {
                    (Tier::Raw, before)
                } else if minute {
                    (Tier::Minute, before)
                } else {
                    (Tier::Quarter, id - 1)
                }
            };
            self.rows_between(kind, tier, (after, id), range, &mut each)?;
        }
        // Those of the quarter hour that is not over yet.
        let last = self
            .db
            .prepare_cached(&format!("SELECT ifnull(max(id), 0) FROM {kind}_quarter"))?
            .query_row([], |row| row.get(0))?;
        self.rows_between(kind, Tier::Raw, (last, i64::MAX), range, &mut each)
    }

    fn rows_between(
        &self,
        kind: &str,
        tier: Tier,
        (after, last): (i64, i64),
        range: TimeRange,
        each: &mut impl FnMut(Row) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut statement = self.db.prepare_cached(&format!(
            "SELECT start, stop, data FROM {kind}_{}
             WHERE id > ?1 AND id <= ?2 AND start < ?4 AND stop > ?3 ORDER BY id",
            tier.name()
        ))?;
        let mut rows = statement.query([after, last, range.from, range.to])?;
        while let Some(row) = rows.next()? {
            each(Row {
                tier,
                start: row.get(0)?,
                stop: row.get(1)?,
                data: row.get_ref(2)?.as_blob()?,
            })?;
        }
        Ok(())
    }

    fn texts(&self, table: &str, mut each: impl FnMut(u32, &str)) -> Result<(), Error> {
        let mut statement = self
            .db
            .prepare_cached(&format!("SELECT id, key FROM {table}"))?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            each(row.get(0)?, row.get_ref(1)?.as_str()?);
        }
        Ok(())
    }
}

/// Where the points of a chart start, how far apart they are, and what they are made from.
fn steps_for(range: TimeRange, points: i64) -> (i64, i64, Tier) {
    let span = range.to - range.from;
    // Points start at multiples of the step, so that a chart that moves on does not flicker. That
    // can take one point more than the range alone.
    let (origin, step) = match points {
        1 => (range.from, span),
        _ => (0, (span + points - 2) / (points - 1)),
    };
    let tier = if step < MINUTE {
        Tier::Raw
    } else if step < QUARTER {
        Tier::Minute
    } else {
        Tier::Quarter
    };
    (origin, step, tier)
}

/// The part of the key of an app that it is grouped by.
fn group_in(key: &str, by: GroupBy) -> &str {
    let part = match by {
        GroupBy::App | GroupBy::Remote => 0,
        GroupBy::User => 1,
        GroupBy::Service => 2,
        GroupBy::Container => 3,
    };
    key.split('\n').nth(part).unwrap_or_default()
}

fn group_of(process: &ProcessUsage, by: GroupBy) -> &str {
    match by {
        GroupBy::App | GroupBy::Remote => app_name(&process.name),
        GroupBy::User => &process.user,
        GroupBy::Service => process.service.as_deref().unwrap_or_default(),
        GroupBy::Container => process.container.as_deref().unwrap_or_default(),
    }
}

/// Finds the app of a process, and remembers it.
struct AppOf<'a> {
    find: CachedStatement<'a>,
    known: HashMap<u32, u32>,
    failed: Option<Error>,
}

impl<'a> AppOf<'a> {
    fn new(db: &'a Connection) -> Result<Self, Error> {
        Ok(Self {
            find: db.prepare_cached("SELECT app FROM session WHERE id = ?1")?,
            known: HashMap::new(),
            failed: None,
        })
    }

    fn session(&mut self, session: u32) -> u32 {
        *self.known.entry(session).or_insert_with(|| {
            let found = self.find.query_row([session], |row| row.get(0));
            found
                .optional()
                .unwrap_or_else(|error| {
                    self.failed = Some(error);
                    None
                })
                .unwrap_or(OTHER)
        })
    }

    /// Whether everything was found since the last call.
    fn check(&mut self) -> Result<(), Error> {
        self.failed.take().map_or(Ok(()), Err)
    }
}

/// Usage of a few groups in steps.
struct Over {
    range: TimeRange,
    origin: i64,
    step: i64,
    steps: BTreeMap<i64, Step>,
    names: usize,
}

struct Step {
    /// Milliseconds that were recorded.
    weight: f64,
    /// Amounts and memory by group.
    sums: Vec<([f64; 5], f64)>,
}

impl Over {
    /// Spreads a row evenly over the steps that it covers, so nothing is lost or counts twice.
    fn add(&mut self, (start, stop): (i64, i64), weight: u64, usages: &[Usage]) {
        let length = (stop - start).max(1) as f64;
        let (from, to) = (start.max(self.range.from), stop.min(self.range.to));
        let mut at = from;
        while at < to {
            let index = (at - self.origin).div_euclid(self.step);
            let end = (self.origin + (index + 1) * self.step).min(to);
            let share = (end - at) as f64 / length;
            let step = self.steps.entry(index).or_insert_with(|| Step {
                weight: 0.0,
                sums: vec![Default::default(); self.names],
            });
            step.weight += weight as f64 * share;
            for ((amounts, memory), usage) in step.sums.iter_mut().zip(usages) {
                for (sum, amount) in amounts.iter_mut().zip(usage.amounts) {
                    *sum += amount as f64 * share;
                }
                *memory += usage.memory * share;
            }
            at = end;
        }
    }

    fn points(&self, group: usize) -> Vec<UsagePoint> {
        // Rounds the sum up to each point and not the point, so that the points still add up.
        let mut before = [0.0; 5];
        let steps = self.steps.iter();
        steps
            .map(|(index, step)| {
                let (amounts, memory) = &step.sums[group];
                let [cpu_ms, read_bytes, written_bytes, down_bytes, up_bytes] =
                    std::array::from_fn(|kind| {
                        let sum = before[kind] + amounts[kind];
                        let last = std::mem::replace(&mut before[kind], sum);
                        sum.round() as u64 - last.round() as u64
                    });
                UsagePoint {
                    time: (self.origin + index * self.step).max(self.range.from),
                    lasting: step.weight.round() as u64,
                    cpu_ms,
                    memory: (memory / step.weight.max(1.0)).round() as u64,
                    read_bytes,
                    written_bytes,
                    down_bytes,
                    up_bytes,
                }
            })
            .collect()
    }
}

/// Keeps calculations with times from a client far away from overflow.
fn sensible(range: TimeRange) -> TimeRange {
    TimeRange {
        from: range.from.clamp(0, 1 << 53),
        to: range.to.clamp(0, 1 << 53),
    }
}

fn overlaps(range: TimeRange, start: i64, stop: i64) -> bool {
    start < range.to && stop > range.from
}

/// How much of an interval lies in a range.
fn share(range: TimeRange, start: i64, stop: i64) -> f64 {
    let inside = stop.min(range.to) - start.max(range.from);
    inside as f64 / (stop - start).max(1) as f64
}

/// Keeps the largest and adds up the others.
fn largest(sums: &mut HashMap<Option<IpAddr>, [f64; 2]>, limit: usize) {
    if sums.len() <= limit {
        return;
    }
    let mut ranked: Vec<_> = sums.drain().collect();
    ranked.sort_unstable_by(|(_, a), (_, b)| (b[0] + b[1]).total_cmp(&(a[0] + a[1])));
    let rest = ranked.split_off(limit);
    sums.extend(ranked);
    let other = sums.entry(None).or_default();
    for (_, sum) in rest {
        other[0] += sum[0];
        other[1] += sum[1];
    }
}

/// Usage by group. Fractions, because an interval can lie partly in the range.
#[derive(Default)]
struct Sums {
    index: HashMap<String, usize>,
    names: Vec<String>,
    sums: Vec<Sum>,
    /// Groups in the current row.
    touched: Vec<usize>,
    weight: f64,
}

#[derive(Default, Clone)]
struct Sum {
    amounts: [f64; 5],
    memory: f64,
    peak: f64,
    /// Memory in the current row. Nothing when the group is not in it.
    now: Option<f64>,
}

impl Sums {
    fn group(&mut self, name: &str) -> usize {
        let name = if name.is_empty() { OTHER_NAME } else { name };
        if let Some(index) = self.index.get(name) {
            return *index;
        }
        self.index.insert(name.to_owned(), self.names.len());
        self.names.push(name.to_owned());
        self.sums.push(Sum::default());
        self.names.len() - 1
    }

    fn add(&mut self, group: usize, usage: &Usage, share: f64) {
        let sum = &mut self.sums[group];
        for (sum, amount) in sum.amounts.iter_mut().zip(usage.amounts) {
            *sum += amount as f64 * share;
        }
        sum.memory += usage.memory * share;
        match &mut sum.now {
            Some(now) => *now += usage.peak as f64,
            now => {
                *now = Some(usage.peak as f64);
                self.touched.push(group);
            }
        }
    }

    fn end_row(&mut self, weight: f64) {
        self.weight += weight;
        for group in self.touched.drain(..) {
            let sum = &mut self.sums[group];
            sum.peak = sum.peak.max(sum.now.take().unwrap_or(0.0));
        }
    }

    fn finish(self) -> Vec<UsageTotal> {
        let mut ranked: Vec<_> = self
            .names
            .into_iter()
            .zip(self.sums)
            .filter(|(_, sum)| sum.peak > 0.0 || sum.amounts != [0.0; 5])
            .collect();
        ranked.sort_by(|(_, a), (_, b)| {
            b.amounts[0]
                .total_cmp(&a.amounts[0])
                .then(b.memory.total_cmp(&a.memory))
        });
        ranked
            .into_iter()
            .map(|(name, sum)| {
                let [cpu, read, written, down, up] = sum.amounts.map(|sum| sum.round() as u64);
                UsageTotal {
                    name,
                    cpu_ms: cpu,
                    memory_average: (sum.memory / self.weight.max(1.0)).round() as u64,
                    memory_peak: sum.peak as u64,
                    read_bytes: read,
                    written_bytes: written,
                    down_bytes: down,
                    up_bytes: up,
                }
            })
            .collect()
    }
}
