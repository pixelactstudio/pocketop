//! What the archive has of a time in the past, in the same columns as the live minutes.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use kit::clock::MINUTE;
use kit::{Archive, Failure, Past, Point, Process, Series, Then, Usage};

use crate::model::{
    CPU, Column, DOWN, Field, Gid, Kind, MEMORY, Model, Part, READ, Trace, UP, Use, Vitals, WRITE,
    add, count, is_of_processor, unit_name,
};
use crate::paint::CHALK;

/// The sums of the archive name services and containers. What other programs used is asked for in this
/// many steps.
const LOOKS: i64 = 12;

/// A program of the past, and what it used: in seconds of one core and bytes for a whole time, or per
/// second at the cursor. Memory is an average.
#[derive(Debug, Clone, Copy)]
pub struct Ran {
    pub id: Gid,
    pub used: Use,
}

/// What programs used in a part of the time, by their own names.
struct Look {
    from: i64,
    to: i64,
    usage: Vec<Usage>,
    /// Some processes of that time. They tell which programs belong to no service.
    ran: Vec<Then>,
}

/// The same, with the groups that these programs are.
struct Loose {
    from: i64,
    to: i64,
    programs: Vec<(Gid, Use)>,
    /// What all of them used, and what the machine used without its services and containers.
    named: Use,
    whole: Use,
}

type Span = (i64, i64);

/// The time that the graphs of a page show, and who did what in it.
pub struct Scene {
    pub from: i64,
    pub to: i64,
    pub columns: Vec<Column>,
    /// What the numbers say: the average of all of the time, or the column of the cursor.
    pub here: Column,
    /// The column of the cursor.
    pub cursor: Option<u16>,
    /// The programs that ran then, those that worked the most first.
    pub ran: Vec<Ran>,
}

impl Scene {
    pub fn width(&self) -> u16 {
        self.columns.len() as u16
    }

    /// The column of a time.
    fn place(&self, time: i64) -> Option<u16> {
        let at = (time - self.from) as f64 / (self.to - self.from).max(1) as f64;
        (0.0..1.0)
            .contains(&at)
            .then(|| (at * f64::from(self.width())) as u16)
    }

    /// The highest value of all columns.
    pub fn highest(&self, of: impl Fn(&Column) -> f64) -> f64 {
        self.columns.iter().map(of).fold(0.0, f64::max)
    }

    pub fn trace(&self, of: impl Fn(&Column) -> f64) -> Trace {
        let one = |column: &Column| column.is_there.then(|| of(column));
        self.columns.iter().map(one).collect()
    }

    /// The graph of a program, for a width of its own.
    pub fn trace_of(&self, id: Gid, width: u16, field: Field) -> Trace {
        let (own, all) = (usize::from(width.max(1)), self.columns.len());
        (0..usize::from(width))
            .map(|n| {
                let from = n * all / own;
                let part = &self.columns[from..((n + 1) * all / own).max(from + 1).min(all)];
                let known: Vec<f64> = part
                    .iter()
                    .filter(|column| column.is_known)
                    .map(|column| column.group(id)[field])
                    .collect();
                (!known.is_empty()).then(|| known.iter().sum::<f64>() / known.len() as f64)
            })
            .collect()
    }
}

pub struct Records {
    asks: Sender<Span>,
    told: Receiver<Vec<Look>>,
    asked: Option<Span>,
    looks: Vec<Look>,
    /// Which group a name in the sums means. None for the sessions of users, whose programs go by their
    /// own names.
    names: HashMap<String, Option<Gid>>,
    is_stale: bool,
    made: Option<(Stamp, Rc<Scene>)>,
}

/// What a scene was made for: its time, its width and the cursor.
type Stamp = (Span, u16, Option<i64>);

impl Records {
    pub fn new(archive: &Archive, wake: impl Fn() + Send + 'static) -> Self {
        let (asks, inbox) = channel();
        let (tell, told) = channel();
        let archive = archive.clone();
        thread::spawn(move || {
            while let Some(looks) = look(&archive, &inbox) {
                if tell.send(looks).is_err() {
                    return;
                }
                wake();
            }
        });
        Self {
            asks,
            told,
            asked: None,
            looks: Vec::new(),
            names: HashMap::new(),
            is_stale: true,
            made: None,
        }
    }

    /// Something new came from the archive.
    pub fn renew(&mut self) {
        self.is_stale = true;
    }

    /// Takes the answers that have arrived. True when there were any.
    pub fn woken(&mut self, model: &mut Model) -> bool {
        let Some(looks) = self.told.try_iter().last() else {
            return false;
        };
        for then in looks.iter().flat_map(|look| &look.ran) {
            model.group(&Process {
                pid: then.pid,
                parent: then.parent,
                name: then.name.clone(),
                service: then.service.clone(),
                container: then.container.clone(),
                ..Process::default()
            });
        }
        self.looks = looks;
        self.is_stale = true;
        true
    }

    fn need(&mut self, past: &Past) {
        let want = (past.from, past.to);
        let near = (past.to - past.from) / LOOKS;
        let is_near = |asked: Span| {
            (asked.0 - want.0).abs() < near.max(MINUTE / 2)
                && (asked.1 - want.1).abs() < near.max(MINUTE / 2)
        };
        if !self.asked.is_some_and(is_near) {
            self.asked = Some(want);
            let _ = self.asks.send(want);
        }
    }

    /// The scene of the time that the page shows.
    pub fn scene(&mut self, model: &mut Model, past: &Past, width: u16) -> Rc<Scene> {
        self.need(past);
        let stamp = ((past.from, past.to), width, past.cursor);
        if let Some((old, scene)) = &self.made
            && *old == stamp
            && !self.is_stale
        {
            return scene.clone();
        }
        let loose = self.loose(model, past);
        let mut columns = columns(model, past, width);
        let span = past.to - past.from;
        let at = |n: usize| past.from + span * n as i64 / i64::from(width.max(1));
        for (n, column) in columns.iter_mut().enumerate() {
            let groups = model.groups_between(at(n), at(n + 1));
            let groups = groups.or_else(|| {
                let time = i64::midpoint(at(n), at(n + 1));
                self.groups(model, past.part(time)?, &loose)
            });
            column.is_known = groups.is_some();
            column.groups = groups.unwrap_or_default();
        }
        let mut scene = Scene {
            from: past.from,
            to: past.to,
            columns,
            here: Column::default(),
            cursor: None,
            ran: Vec::new(),
        };
        let cursor = past.cursor.map(|time| time.min(past.to - 1));
        scene.cursor = cursor.and_then(|time| scene.place(time));
        if let Some(at) = scene.cursor {
            scene.here = scene.columns[usize::from(at)].clone();
            let groups = scene.here.groups.iter();
            scene.ran = groups
                .map(|(id, used)| Ran {
                    id: *id,
                    used: *used,
                })
                .collect();
        } else {
            let there = scene.columns.iter().filter(|column| column.is_there);
            scene.here = Column::average(there);
            scene.ran = self.sums(model, past);
        }
        scene
            .ran
            .sort_by(|a, b| b.used[CPU].total_cmp(&a.used[CPU]));
        color(model, &scene);
        let scene = Rc::new(scene);
        self.made = Some((stamp, scene.clone()));
        self.is_stale = false;
        scene
    }

    fn name(&mut self, model: &mut Model, name: &str) -> Option<Gid> {
        if let Some(known) = self.names.get(name) {
            return *known;
        }
        let mut containers = model.now.containers.iter();
        let is_id = name.len() >= 12 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
        let id = if is_id {
            let container = Some(name.into());
            Some(model.group(&Process {
                container,
                ..Process::default()
            }))
        } else if containers.any(|one| one.name == name) {
            Some(model.group_named(name, Kind::Container))
        } else {
            unit_name(name).map(|name| model.group_named(&name, Kind::Service))
        };
        self.names.insert(name.into(), id);
        id
    }

    /// What each service and container used in a part of the archive, per second, and all the rest.
    fn split(&mut self, model: &mut Model, part: &kit::Part) -> (Vec<(Gid, Use)>, Use) {
        let seconds = (part.to - part.from) as f64 / 1000.0;
        let (mut groups, mut rest) = (Vec::new(), Use::default());
        for usage in &part.groups {
            let used = rate(usage, seconds, model.cores);
            let id = if usage.name == "other" {
                None
            } else {
                self.name(model, &usage.name)
            };
            match id {
                Some(id) => count(&mut groups, id, &used, 1.0),
                None => add(&mut rest, &used, 1.0),
            }
        }
        (groups, rest)
    }

    fn loose(&mut self, model: &mut Model, past: &Past) -> Vec<Loose> {
        let looks = std::mem::take(&mut self.looks);
        let mut all = Vec::new();
        for look in &looks {
            let seconds = (look.to - look.from) as f64 / 1000.0;
            let mut loose = Loose {
                from: look.from,
                to: look.to,
                programs: Vec::new(),
                named: Use::default(),
                whole: Use::default(),
            };
            for usage in &look.usage {
                if let Some(id) = own_group(model, &usage.name) {
                    let used = rate(usage, seconds, model.cores);
                    add(&mut loose.named, &used, 1.0);
                    count(&mut loose.programs, id, &used, 1.0);
                }
            }
            let parts: Vec<Use> = parts(past, look.from, look.to)
                .map(|part| self.split(model, part).1)
                .collect();
            for part in &parts {
                add(&mut loose.whole, part, 1.0 / parts.len() as f64);
            }
            all.push(loose);
        }
        self.looks = looks;
        all
    }

    /// Who used the machine in a part of the archive. The programs without a service are known in long
    /// steps only, so they follow the exact rest of each part.
    fn groups(
        &mut self,
        model: &mut Model,
        part: &kit::Part,
        loose: &[Loose],
    ) -> Option<Vec<(Gid, Use)>> {
        let (mut groups, rest) = self.split(model, part);
        let middle = i64::midpoint(part.from, part.to);
        if let Some(loose) = loose
            .iter()
            .find(|loose| (loose.from..=loose.to).contains(&middle))
        {
            for (id, used) in &loose.programs {
                let used = std::array::from_fn(|field| {
                    let whole = loose.whole[field].max(loose.named[field]);
                    used[field] * rest[field] / whole.max(1e-9)
                });
                count(&mut groups, *id, &used, 1.0);
            }
        }
        (!groups.is_empty()).then_some(groups)
    }

    /// What each program used in all of the time.
    fn sums(&mut self, model: &mut Model, past: &Past) -> Vec<Ran> {
        let mut sums: Vec<(Gid, Use)> = Vec::new();
        let parts: Vec<&kit::Part> = parts(past, past.from, past.to).collect();
        for part in &parts {
            let inside = part.to.min(past.to) - part.from.max(past.from);
            for (id, used) in self.split(model, part).0 {
                let mut sum = used.map(|rate| rate * inside as f64 / 1000.0);
                sum[MEMORY] = used[MEMORY] / parts.len() as f64;
                count(&mut sums, id, &sum, 1.0);
            }
        }
        for usage in &past.window.usage {
            if let Some(id) = own_group(model, &usage.name) {
                count(&mut sums, id, &rate(usage, 1.0, model.cores), 1.0);
            }
        }
        let seconds_of_a_core = model.cores as f64 / 100.0;
        for (_, used) in &mut sums {
            used[CPU] *= seconds_of_a_core;
        }
        sums.into_iter()
            .map(|(id, used)| Ran { id, used })
            .collect()
    }
}

/// The group of a program that belongs to no service and no container, if it is known as such.
fn own_group(model: &Model, name: &str) -> Option<Gid> {
    model
        .id(name)
        .filter(|id| model.groups[*id].kind == Kind::Program)
}

/// The parts of the archive in a range, one after the other.
fn parts(past: &Past, from: i64, to: i64) -> impl Iterator<Item = &kit::Part> {
    let mut at = from;
    let step = ((past.to - past.from) / 400).max(1000);
    std::iter::from_fn(move || {
        while at < to {
            let part = past.part(at);
            at = part.map_or(at + step, |part| part.to.max(at + 1));
            if part.is_some() {
                return part;
            }
        }
        None
    })
}

/// Everything that makes a visible peak of work or of memory gets a color, also what no longer runs.
fn color(model: &mut Model, scene: &Scene) {
    let work = scene.highest(|column| column.total[CPU]).max(4.0);
    let memory = scene.highest(|column| column.total[MEMORY]).max(1.0);
    let mut heavy: HashMap<Gid, f64> = HashMap::new();
    for column in &scene.columns {
        for (id, used) in &column.groups {
            let part = (used[CPU] / work).max(used[MEMORY] / memory * 0.4);
            let most = heavy.entry(*id).or_default();
            *most = most.max(part);
        }
    }
    let mut heavy: Vec<(f64, Gid)> = heavy.into_iter().map(|(id, part)| (part, id)).collect();
    heavy.retain(|one| one.0 > 0.04);
    heavy.sort_by(|a, b| b.0.total_cmp(&a.0));
    let ids: Vec<Gid> = heavy.iter().map(|one| one.1).take(CHALK.len()).collect();
    model.color(&ids);
}

/// What a name in the sums used per second.
fn rate(usage: &Usage, seconds: f64, cores: usize) -> Use {
    let rate = |amount: u64| amount as f64 / seconds.max(0.001);
    [
        rate(usage.cpu_ms) / 10.0 / cores as f64,
        usage.memory_average as f64,
        rate(usage.read_bytes),
        rate(usage.written_bytes),
        rate(usage.down_bytes),
        rate(usage.up_bytes),
    ]
}

/// Waits for a question and answers it. Starts again when a newer one comes. Nothing when nobody asks
/// any more.
fn look(archive: &Archive, asks: &Receiver<Span>) -> Option<Vec<Look>> {
    let mut ask = asks.recv().ok()?;
    'again: loop {
        let mut looks = Vec::new();
        for n in 0..LOOKS {
            if let Some(newer) = asks.try_iter().last() {
                ask = newer;
                continue 'again;
            }
            let at = |n: i64| ask.0 + (ask.1 - ask.0) * n / LOOKS;
            // The page says it when the archive cannot be read.
            looks.extend(one_look(archive, at(n), at(n + 1)).ok());
        }
        return Some(looks);
    }
}

fn one_look(archive: &Archive, from: i64, to: i64) -> Result<Look, Failure> {
    let usage = archive.window_of(from, to, 1, &[])?.usage;
    let moment = archive.moment(i64::midpoint(from, to))?;
    // Old records do not say what a process belonged to.
    let ran = if moment.exact {
        moment.processes
    } else {
        Vec::new()
    };
    Ok(Look {
        from,
        to,
        usage,
        ran,
    })
}

/// Average and highest value in a column. Nothing where nothing was recorded.
type Slot = Option<(f64, f64)>;

/// The usual time between two records. A longer silence means that nothing was recorded.
fn pace(points: &[Point], least: i64) -> i64 {
    let mut gaps: Vec<i64> = points
        .windows(2)
        .map(|two| two[1].time - two[0].time)
        .collect();
    gaps.sort_unstable();
    gaps.get(gaps.len() / 2).copied().unwrap_or(0).max(least)
}

/// Puts records into columns. A record holds until the next one is due.
pub fn slots(points: &[Point], from: i64, to: i64, width: u16) -> Vec<Slot> {
    let count = usize::from(width);
    let span = (to - from).max(1);
    let pace = pace(points, span / i64::from(width.max(1)));
    // Sum, highest value, and how many records began here. None began in a column that one only passes.
    let mut all: Vec<Option<(f64, f64, f64)>> = vec![None; count];
    // Records can stand at the very start of a column, and rounding must not move them out.
    let place =
        |time: i64| ((time - from) as f64 / span as f64 * count as f64 + 0.02).floor() as i64;
    for point in points {
        let first = place(point.time);
        let last = place(point.time + pace * 5 / 4).min(count as i64 - 1);
        for at in first.max(0)..=last {
            let begins = at == first || (at == 0 && point.time < from);
            let slot = &mut all[at as usize];
            match slot {
                Some(old) if begins && old.2 > 0.0 => {
                    *old = (old.0 + point.average, old.1.max(point.peak), old.2 + 1.0);
                }
                Some(old) if !begins && old.2 > 0.0 => {}
                _ => *slot = Some((point.average, point.peak, f64::from(u8::from(begins)))),
            }
        }
    }
    // The archive takes its finer records also when they start up to a minute after the window.
    if let (Some(first), Some(point)) = (all.iter().position(Option::is_some), points.first())
        && point.time - from <= MINUTE
    {
        let value = all[first];
        all[..first].fill(value);
    }
    let slot = |(sum, peak, number): (f64, f64, f64)| {
        let average = sum / number.max(1.0);
        (average, peak.max(average))
    };
    all.into_iter().map(|one| one.map(slot)).collect()
}

/// What the machine did, without its programs.
fn columns(model: &Model, past: &Past, width: u16) -> Vec<Column> {
    let (from, to) = (past.from, past.to);
    let empty = Column {
        cards: vec![[0.0; 2]; model.now.gpus.len()],
        drives: vec![Part::default(); model.drives.len()],
        adapters: vec![Part::default(); model.adapters.len()],
        ..Column::default()
    };
    let mut all = vec![empty; width.into()];
    let mut read = |series: &Series, put: &dyn Fn(&mut Column, f64, f64)| {
        let slots = slots(&series.points, from, to, width);
        for (column, slot) in all.iter_mut().zip(slots) {
            if let Some((average, peak)) = slot {
                put(column, average, peak);
            }
        }
    };
    let memory = model.now.memory.as_ref();
    let part = |total: u64| total as f64 / 100.0;
    let full = memory.map_or(1.0, |memory| part(memory.total));
    let swap = memory.map_or(0.0, |memory| part(memory.swap_total));
    let sum = |field: usize| {
        move |column: &mut Column, average: f64, peak: f64| {
            column.total[field] += average;
            column.peak[field] = column.peak[field].max(peak).max(column.total[field]);
        }
    };
    let vital = |of: fn(&mut Vitals) -> &mut Option<f64>, times: f64| {
        move |column: &mut Column, average: f64, _: f64| {
            let old = of(&mut column.vitals);
            *old = Some(old.unwrap_or(0.0).max(average * times));
        }
    };
    let flow = |of: fn(&mut Column) -> &mut Vec<Part>, at: usize, side: usize| {
        move |column: &mut Column, average: f64, peak: f64| {
            let part = &mut of(column)[at];
            (part.flow[side], part.peak[side]) = (average, peak);
        }
    };
    let drive = |label: &str| model.drives.iter().position(|name| name == label);
    let adapter = |label: &str| model.adapters.iter().position(|one| one.0 == label);
    let card = |label: &str| model.now.gpus.iter().position(|gpu| gpu.name == label);
    for series in &past.window.series {
        let label = &series.label;
        match series.metric.as_str() {
            "cpu.used_percent" => read(series, &|column, average, peak| {
                column.is_there = true;
                sum(CPU)(column, average, peak);
            }),
            "memory.used_percent" => read(series, &|column, average, peak| {
                sum(MEMORY)(column, average * full, peak * full);
            }),
            "cpu.load" => read(series, &vital(|vitals| &mut vitals.load, 1.0)),
            "swap.used_percent" if swap > 0.0 => {
                read(series, &vital(|vitals| &mut vitals.swap, swap));
            }
            "temperature.celsius" if is_of_processor(label) => {
                read(series, &vital(|vitals| &mut vitals.heat, 1.0));
            }
            "disk.used_percent" => {
                if let Some(at) = drive(label) {
                    read(series, &|column, average, _| {
                        column.drives[at].full = Some(average / 100.0);
                    });
                }
            }
            metric @ ("disk.read_rate" | "disk.write_rate") => {
                let side = usize::from(metric == "disk.write_rate");
                read(series, &sum([READ, WRITE][side]));
                if let Some(at) = drive(label) {
                    read(series, &flow(|column| &mut column.drives, at, side));
                }
            }
            metric @ ("network.up_rate" | "network.down_rate") => {
                let side = usize::from(metric == "network.up_rate");
                if let Some(at) = adapter(label) {
                    // What passes a bridge also passes a real adapter.
                    if model.adapters[at].1 {
                        read(series, &sum([DOWN, UP][side]));
                    }
                    read(series, &flow(|column| &mut column.adapters, at, side));
                }
            }
            metric @ ("gpu.used_percent" | "gpu.memory_used_percent") => {
                let side = usize::from(metric == "gpu.memory_used_percent");
                if let Some(at) = card(label) {
                    read(series, &|column, average, _| {
                        column.cards[at][side] = average
                    });
                }
            }
            _ => {}
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(times: &[i64]) -> Vec<Point> {
        let point = |time: &i64| Point {
            time: *time,
            average: 1.0,
            peak: 3.0,
        };
        times.iter().map(point).collect()
    }

    #[test]
    fn silence_stays_empty() {
        // One record per minute, and none between the third and the eighth.
        let points = points(&[0, 60_000, 120_000, 480_000, 540_000]);
        let slots = slots(&points, 0, 600_000, 10);
        let known: Vec<u8> = slots.iter().map(|slot| slot.is_some().into()).collect();
        assert_eq!(known, [1, 1, 1, 1, 0, 0, 0, 0, 1, 1]);
    }

    #[test]
    fn long_steps_fill_a_short_window() {
        let points = points(&[-3_600_000, 0, 3_600_000]);
        let slots = slots(&points, 600_000, 1_200_000, 20);
        assert!(slots.iter().all(|slot| *slot == Some((1.0, 3.0))));
    }
}
