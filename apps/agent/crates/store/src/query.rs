//! Questions about the past.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;

use pocketop_core::{
    Event, EventKind, GroupBy, HistoryQuery, Metric, Point, ProcessUsage, ProcessesAt, Series,
    TimeRange, UsageTotal,
};
use rusqlite::{OptionalExtension, params};

use crate::blob::{self, Item, OTHER, Usage, Value};
use crate::write::{MINUTE, QUARTER, app_name};
use crate::{EVENT_KINDS, Error, KINDS, LONGEST, METRICS, SCANS, SEVERITIES, Store, Tier};

/// Clients can ask for anything, but an answer has to fit into memory.
const MAX_POINTS: i64 = 2000;
const MAX_EVENTS: u32 = 10_000;
/// Addresses to tell apart while adding up, and in the answer.
const MAX_REMOTES: usize = 20_000;
const REMOTES: usize = 1000;

const OTHER_NAME: &str = "other";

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
        // Points start at multiples of the step, so that a chart that moves on does not flicker.
        // That can take one point more than the range alone.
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
        // A row goes to the points that start in it, or else to the one that it lies in. So a row
        // that is longer than a step leaves no gap, and no other row counts twice.
        let steps = |start: i64, stop: i64| {
            let (start, stop) = (start.max(range.from), stop.min(range.to));
            let first = (start - origin + step - 1).div_euclid(step);
            let last = (stop - 1 - origin).div_euclid(step);
            if first <= last {
                first..=last
            } else {
                last..=last
            }
        };
        self.rows(METRICS, range, tier, |row| {
            let steps = steps(row.start, row.stop);
            blob::read_values(row.data, |id, value| {
                if let Some(series) = by_id.get(&id) {
                    for step in steps.clone() {
                        sums[*series].entry(step).or_default().follow(value);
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
                let value = Value::new(reading.value, (sample.end - sample.start) as u64);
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
                    command: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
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
                let mut part = || parts.next().unwrap_or_default().to_owned();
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
        let group = |key: &str| {
            let part = match by {
                GroupBy::App | GroupBy::Remote => 0,
                GroupBy::User => 1,
                GroupBy::Service => 2,
                GroupBy::Container => 3,
            };
            key.split('\n').nth(part).unwrap_or_default().to_owned()
        };
        let mut sums = Sums::default();
        let mut by_app = HashMap::new();
        self.texts("app", |id, key| {
            let is_wanted = is_wanted(key.split('\n').next().unwrap_or_default());
            by_app.insert(id, is_wanted.then(|| sums.group(&group(key))));
        })?;
        let other = app.is_none().then(|| sums.group(""));

        let mut app_of = HashMap::new();
        let mut find_app = self
            .db
            .prepare_cached("SELECT app FROM session WHERE id = ?1")?;
        self.rows(SCANS, range, Tier::Quarter, |row| {
            let share = share(range, row.start, row.stop);
            let mut failed = None;
            let weight = blob::read_totals(row.data, |item| {
                let (app, usage) = match item {
                    Item::App(app, usage) => (app, usage),
                    Item::Process(session, usage) => {
                        let app = *app_of.entry(session).or_insert_with(|| {
                            find_app
                                .query_row([session], |row| row.get(0))
                                .optional()
                                .unwrap_or_else(|error| {
                                    failed = Some(error);
                                    None
                                })
                                .unwrap_or(OTHER)
                        });
                        (app, usage)
                    }
                    Item::Remote(..) => return,
                };
                if let Some(group) = by_app.get(&app).copied().unwrap_or(other) {
                    sums.add(group, &usage, share);
                }
            });
            sums.end_row(weight.unwrap_or(0) as f64 * share);
            failed.map_or(Ok(()), Err)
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
                let name = match by {
                    GroupBy::App | GroupBy::Remote => app_name(&process.name),
                    GroupBy::User => &process.user,
                    GroupBy::Service => process.service.as_deref().unwrap_or_default(),
                    GroupBy::Container => process.container.as_deref().unwrap_or_default(),
                };
                let group = sums.group(name);
                sums.add(group, &Usage::of(process, weight), share);
            }
            sums.end_row(weight as f64 * share);
        }
        Ok(sums.finish())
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
            "SELECT time, kind, severity, subject, message FROM event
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
