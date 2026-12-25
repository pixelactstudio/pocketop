//! What is known about the last minutes: the computer, its programs and their colors. A program is a
//! container, a service, or everything with the same name.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use kit::rows::group_of;
use kit::{Event, Extra, Gpu, Process, Snapshot, Then, Usage};

use crate::paint::HUES;

/// Percent of the whole processor, bytes of memory, disk read, disk write, down, up.
pub type Use = [f64; 6];
/// A program, as its place in [`Model::groups`].
pub type Gid = usize;

/// The threads of the system itself.
pub const KERNEL: &str = "kernel";
/// Seconds that are kept. The graphs show a little less.
const KEEP: usize = 330;
/// What the graphs show, in seconds.
const SHOWN: usize = 242;
/// A longer time without readings stays empty.
const HOLE: i64 = 15_000;
/// Numbers and order are averages of so many seconds, so that they are calm.
const RECENT: u64 = 4;
/// So many programs get a color from the start. The other colors are for those that come later.
const FIRST: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Cpu,
    Memory,
    Disk,
    Network,
}

impl What {
    pub const ALL: [Self; 4] = [Self::Cpu, Self::Memory, Self::Disk, Self::Network];

    pub fn title(self) -> &'static str {
        ["CPU", "MEMORY", "DISK", "NETWORK"][self as usize]
    }

    pub fn word(self) -> &'static str {
        ["cpu", "memory", "disk", "network"][self as usize]
    }

    pub fn of(self, used: &Use) -> f64 {
        match self {
            Self::Cpu => used[0],
            Self::Memory => used[1],
            Self::Disk => used[2] + used[3],
            Self::Network => used[4] + used[5],
        }
    }
}

pub fn add(to: &mut Use, more: &Use, times: f64) {
    for (to, more) in to.iter_mut().zip(more) {
        *to += more * times;
    }
}

/// Adds to the entry of a program, or makes one.
pub fn count(groups: &mut Vec<(Gid, Use)>, id: Gid, used: &Use, times: f64) {
    let at = groups.iter().position(|group| group.0 == id);
    let at = at.unwrap_or_else(|| {
        groups.push((id, Use::default()));
        groups.len() - 1
    });
    add(&mut groups[at].1, used, times);
}

/// The place of something in a list that only grows.
fn place<T>(list: &mut Vec<T>, is_same: impl Fn(&T) -> bool, new: impl Fn() -> T) -> usize {
    list.iter().position(is_same).unwrap_or_else(|| {
        list.push(new());
        list.len() - 1
    })
}

/// What one process or program did, second by second without a gap. The seconds have numbers.
#[derive(Debug, Default)]
pub struct Track {
    first: u64,
    values: VecDeque<Use>,
}

impl Track {
    fn end(&self) -> u64 {
        self.first + self.values.len() as u64
    }

    /// Several processes of a program add up.
    fn push(&mut self, second: u64, used: &Use) {
        if self.values.is_empty() {
            self.first = second;
        }
        while self.end() <= second {
            self.values.push_back(Use::default());
        }
        if let Some(last) = self.values.back_mut() {
            add(last, used, 1.0);
        }
    }

    fn forget_before(&mut self, second: u64) {
        while self.first < second && self.values.pop_front().is_some() {
            self.first += 1;
        }
    }

    /// The average over these seconds. It did nothing when it did not run.
    fn mean(&self, from: u64, to: u64) -> Use {
        let mut sum = Use::default();
        let start = from.max(self.first) - self.first;
        let end = to.min(self.end()).saturating_sub(self.first);
        if start < end {
            let own = self.values.range(start as usize..end as usize);
            own.for_each(|used| add(&mut sum, used, 1.0));
        }
        sum.map(|sum| sum / to.saturating_sub(from).max(1) as f64)
    }
}

/// One second of the computer.
#[derive(Debug, Default, Clone)]
pub struct Second {
    pub time: i64,
    pub total: Use,
    pub cores: Vec<f32>,
    /// How busy each graphics card is, in percent.
    pub cards: Vec<f32>,
    /// What comes in and goes out, for each of `Model::drives` and of `Model::adapters`.
    drives: Vec<[f64; 2]>,
    adapters: Vec<[f64; 2]>,
    /// False when only the computer is known, and not its programs.
    is_known: bool,
}

/// Several seconds that share a column of a graph, or a column of History.
#[derive(Debug, Default, Clone)]
pub struct Column {
    /// How many readings there are. Nothing is known without one.
    pub count: usize,
    /// Whether the programs are known.
    pub is_known: bool,
    pub total: Use,
    pub groups: Vec<(Gid, Use)>,
    pub cores: Vec<f32>,
    pub cards: Vec<f32>,
    pub drives: Vec<[f64; 2]>,
    pub adapters: Vec<[f64; 2]>,
    /// The readings by their number, up to the one before `to`. Only while they are live.
    pub from: u64,
    pub to: u64,
}

impl Column {
    pub fn of(&self, id: Gid) -> Use {
        let own = self.groups.iter().find(|group| group.0 == id);
        own.map_or(Use::default(), |group| group.1)
    }
}

pub struct Group {
    pub name: String,
    /// `service`, `container`, or empty for a program that belongs to neither.
    pub kind: &'static str,
    pub hue: Option<usize>,
    track: Track,
}

/// A process that is in the graphs. It may have ended.
pub struct Seen {
    pub process: Process,
    pub group: Gid,
    track: Track,
}

/// A program that runs or is in the graphs.
#[derive(Debug, Clone)]
pub struct Row {
    pub id: Gid,
    /// Average of the last seconds.
    pub now: Use,
    /// Average of all that the graphs show.
    pub long: Use,
    pub pids: Vec<u32>,
    /// How much it matters to the computer, over all resources.
    pub weight: f64,
}

#[derive(Default)]
pub struct Model {
    pub extra: Extra,
    pub now: Snapshot,
    pub groups: Vec<Group>,
    ids: HashMap<String, Gid>,
    pub seen: HashMap<u32, Seen>,
    pub seconds: VecDeque<Second>,
    /// The number of the oldest second.
    first: u64,
    /// All programs, those that matter most first.
    pub rows: Vec<Row>,
    /// The average of the whole computer over the graphs.
    pub usual: Use,
    /// Every drive that was seen, by where it is mounted.
    pub drives: Vec<String>,
    /// Every network adapter, and whether it is a real one with a plug or an antenna.
    pub adapters: Vec<(String, bool)>,
    /// What happened in all the time that was recorded, newest first.
    pub events: Vec<Event>,
    /// Programs by their own name, for the sums of the archive. Nothing when it belongs to a service or
    /// a container.
    programs: HashMap<String, Option<Gid>>,
    /// What the names in the sums of the archive stand for.
    archived: HashMap<String, Option<Gid>>,
    /// The columns of graphs by their width, until there is a new reading.
    drawn: RefCell<HashMap<usize, Rc<[Column]>>>,
    /// See [`Model::used`], also until then.
    sums: RefCell<HashMap<u32, (Use, Use)>>,
}

impl Model {
    pub fn new(extra: Extra, past: &[Snapshot]) -> Self {
        let mut model = Self {
            events: extra.events.clone(),
            extra,
            ..Self::default()
        };
        for snapshot in &past[past.len().saturating_sub(KEEP)..] {
            model.add(snapshot.clone());
        }
        model.sum_up();
        model
    }

    pub fn push(&mut self, snapshot: Snapshot) {
        self.add(snapshot);
        self.sum_up();
    }

    fn end(&self) -> u64 {
        self.first + self.seconds.len() as u64
    }

    pub fn cores(&self) -> usize {
        let cpu = self.now.cpu.as_ref();
        cpu.map_or(1, |cpu| cpu.cores.len().max(1))
    }

    fn add(&mut self, snapshot: Snapshot) {
        self.drawn.borrow_mut().clear();
        self.sums.borrow_mut().clear();
        self.now = snapshot;
        self.bridge();
        let number = self.end();
        let mut second = Second {
            time: self.now.time,
            total: totals(&self.now),
            is_known: !self.now.processes.is_empty(),
            ..Second::default()
        };
        if let Some(cpu) = &self.now.cpu {
            second.cores.clone_from(&cpu.cores);
        }
        let busy = |card: &Gpu| card.usage.unwrap_or(0.0);
        second.cards = self.now.gpus.iter().map(busy).collect();
        for disk in &self.now.disks {
            let new = || disk.mount.clone();
            let at = place(&mut self.drives, |mount| *mount == disk.mount, new);
            second.drives.resize(self.drives.len(), [0.0; 2]);
            second.drives[at] = [disk.read_rate, disk.write_rate];
        }
        for network in &self.now.networks {
            let new = || (network.name.clone(), network.physical);
            let at = place(&mut self.adapters, |one| one.0 == network.name, new);
            second.adapters.resize(self.adapters.len(), [0.0; 2]);
            second.adapters[at] = [network.down_rate, network.up_rate];
        }
        self.seconds.push_back(second);
        let cores = self.cores();
        for process in std::mem::take(&mut self.now.processes) {
            let used = use_of(&process, cores);
            let is_same = |seen: &Seen| {
                let old = &seen.process;
                (old.started, &old.name, &old.container)
                    == (process.started, &process.name, &process.container)
            };
            if !self.seen.get(&process.pid).is_some_and(is_same) {
                let new = Seen {
                    process: process.clone(),
                    group: self.group(&process),
                    track: Track::default(),
                };
                self.seen.insert(process.pid, new);
            }
            if let Some(seen) = self.seen.get_mut(&process.pid) {
                seen.track.push(number, &used);
                self.groups[seen.group].track.push(number, &used);
            }
            self.now.processes.push(process);
        }
        while self.seconds.len() > KEEP {
            self.seconds.pop_front();
            self.first += 1;
        }
        let first = self.first;
        self.seen.retain(|_, seen| {
            seen.track.forget_before(first);
            !seen.track.values.is_empty()
        });
        for group in &mut self.groups {
            group.track.forget_before(first);
        }
    }

    /// Some seconds without a reading are no silence: the last one is carried on. That happens at the
    /// start, between what the archive has and the first reading.
    fn bridge(&mut self) {
        let Some(last) = self.seconds.back().cloned() else {
            return;
        };
        if self.now.time - last.time > HOLE {
            return;
        }
        for time in (last.time + 1000..self.now.time - 500).step_by(1000) {
            let number = self.end();
            self.seconds.push_back(Second {
                time,
                ..last.clone()
            });
            let processes = self.seen.values_mut().map(|seen| &mut seen.track);
            let groups = self.groups.iter_mut().map(|group| &mut group.track);
            for track in processes.chain(groups) {
                if track.end() == number
                    && let Some(last) = track.values.back().copied()
                {
                    track.push(number, &last);
                }
            }
        }
    }

    /// The place of a program with this name.
    pub fn by_name(&self, name: &str) -> Option<Gid> {
        self.ids.get(name).copied()
    }

    /// The program that a process belongs to.
    pub fn group(&mut self, process: &Process) -> Gid {
        let name = group_of(process);
        let kind = kind_of(process);
        let own = self.by_name(&name);
        let id = own.unwrap_or_else(|| {
            self.groups.push(Group {
                name: name.clone(),
                kind,
                hue: None,
                track: Track::default(),
            });
            self.ids.insert(name, self.groups.len() - 1);
            self.groups.len() - 1
        });
        let program = self.programs.entry(process.name.clone());
        let loose = kind.is_empty().then_some(id);
        // It can run by itself, and also in a container. Then nobody knows how much was whose.
        program
            .and_modify(|known| *known = known.and(loose))
            .or_insert(loose);
        id
    }

    /// The program that the sums of the archive call by this name: a service or a container. Nothing for
    /// units that hold many programs, such as the session of a person.
    pub fn of_archive(&mut self, name: &str) -> Option<Gid> {
        if let Some(known) = self.archived.get(name) {
            return *known;
        }
        let is_container = self.now.containers.iter().any(|one| one.name == name)
            || name.len() >= 12 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
        let process = if is_container {
            Process {
                container: Some(name.into()),
                ..Process::default()
            }
        } else {
            of_service(name)
        };
        let id = (!kind_of(&process).is_empty()).then(|| self.group(&process));
        self.archived.insert(name.into(), id);
        id
    }

    /// A program by its own name, if it belongs to no service and no container.
    pub fn of_program(&self, name: &str) -> Option<Gid> {
        self.programs.get(name).copied().flatten()
    }

    /// The program that is a service.
    pub fn of_service(&self, unit: &str) -> Option<Gid> {
        self.by_name(&group_of(&of_service(unit)))
    }

    /// Seconds per column, so that a graph is full from the start.
    pub fn step(width: usize) -> i64 {
        (SHOWN / width.max(1)).max(1) as i64
    }

    /// Columns are bound to the clock, so that old ones never change their shape.
    pub fn columns(&self, width: usize) -> Rc<[Column]> {
        let mut drawn = self.drawn.borrow_mut();
        let own = drawn.entry(width);
        own.or_insert_with(|| self.make_columns(width).into())
            .clone()
    }

    fn make_columns(&self, width: usize) -> Vec<Column> {
        let step = Self::step(width) * 1000;
        let last = self.seconds.back().map_or(0, |second| second.time) / step;
        let mut out = vec![Column::default(); width];
        for (number, second) in (self.first..).zip(&self.seconds) {
            let age = (last - second.time / step).max(0) as usize;
            if age >= width {
                continue;
            }
            let column = &mut out[width - 1 - age];
            if column.count == 0 {
                column.from = number;
            }
            column.to = number + 1;
            column.count += 1;
            column.is_known |= second.is_known;
            add(&mut column.total, &second.total, 1.0);
            sum(&mut column.cores, &second.cores, |a, b| a + b);
            sum(&mut column.cards, &second.cards, |a, b| a + b);
            let both = |a: [f64; 2], b: [f64; 2]| [a[0] + b[0], a[1] + b[1]];
            sum(&mut column.drives, &second.drives, both);
            sum(&mut column.adapters, &second.adapters, both);
        }
        for column in out.iter_mut().filter(|column| column.count > 0) {
            let count = column.count as f64;
            column.total = column.total.map(|sum| sum / count);
            let loads = column.cores.iter_mut().chain(&mut column.cards);
            loads.for_each(|sum| *sum /= count as f32);
            let rates = column.drives.iter_mut().chain(&mut column.adapters);
            rates.for_each(|both| *both = both.map(|sum| sum / count));
            for (id, group) in self.groups.iter().enumerate() {
                if group.track.first < column.to && group.track.end() > column.from {
                    let mean = group.track.mean(column.from, column.to);
                    column.groups.push((id, mean));
                }
            }
        }
        out
    }

    /// What some processes did together, in the same columns.
    pub fn lane(&self, pids: &[u32], columns: &[Column]) -> Vec<Use> {
        let mut out = vec![Use::default(); columns.len()];
        for seen in pids.iter().filter_map(|pid| self.seen.get(pid)) {
            for (out, column) in out.iter_mut().zip(columns) {
                add(out, &seen.track.mean(column.from, column.to), 1.0);
            }
        }
        out
    }

    /// What a process used in the last seconds, and on average over the graphs.
    pub fn used(&self, pid: u32) -> (Use, Use) {
        let mut sums = self.sums.borrow_mut();
        *sums.entry(pid).or_insert_with(|| {
            let seen = self.seen.get(&pid);
            seen.map_or_else(Default::default, |seen| self.two(&seen.track))
        })
    }

    fn two(&self, track: &Track) -> (Use, Use) {
        let end = self.end();
        let recent = end.saturating_sub(RECENT).max(self.first);
        (track.mean(recent, end), track.mean(self.first, end))
    }

    /// How much something matters to the computer, over all resources.
    pub fn weight(&self, used: &Use) -> f64 {
        const MEGA: f64 = 1024.0 * 1024.0;
        let memory = self.now.memory.as_ref();
        let memory = memory.map_or(1.0, |memory| memory.total as f64);
        let part = |what: What, least: f64| what.of(used) / what.of(&self.usual).max(least);
        part(What::Cpu, 10.0) * 0.5
            + used[1] / memory.max(1.0) * 0.6
            + part(What::Disk, 20.0 * MEGA) * 0.15
            + part(What::Network, MEGA) * 0.15
    }

    /// Averages, order and colors, once for each reading.
    fn sum_up(&mut self) {
        self.usual = Use::default();
        let times = 1.0 / self.seconds.len().max(1) as f64;
        for second in &self.seconds {
            add(&mut self.usual, &second.total, times);
        }
        let mut pids = vec![Vec::new(); self.groups.len()];
        for process in &self.now.processes {
            if let Some(seen) = self.seen.get(&process.pid) {
                pids[seen.group].push(process.pid);
            }
        }
        let mut rows = Vec::new();
        for (id, (group, pids)) in self.groups.iter().zip(pids).enumerate() {
            if group.track.values.is_empty() {
                continue;
            }
            let (now, long) = self.two(&group.track);
            let weight = self.weight(&long);
            rows.push(Row {
                id,
                now,
                long,
                pids,
                weight,
            });
        }
        rows.sort_by(|a, b| {
            let name = |row: &Row| &self.groups[row.id].name;
            let order = b.weight.total_cmp(&a.weight);
            order.then_with(|| name(a).cmp(name(b)))
        });
        self.rows = rows;
        let heavy = self
            .rows
            .iter()
            .filter(|row| row.weight > 0.008 && self.groups[row.id].name != KERNEL);
        let heavy: Vec<Gid> = heavy.take(FIRST).map(|row| row.id).collect();
        self.lend(&heavy);
    }

    /// Gives free colors to these programs, in this order. Who has one keeps it.
    pub fn lend(&mut self, ids: &[Gid]) {
        for id in ids {
            if self.groups[*id].hue.is_none() {
                let is_free = |hue: &usize| self.groups.iter().all(|one| one.hue != Some(*hue));
                self.groups[*id].hue = (0..HUES.len()).find(is_free);
            }
        }
    }

    pub fn row(&self, id: Gid) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// A process that runs now.
    pub fn process(&self, pid: u32) -> Option<&Process> {
        let running = &self.now.processes;
        running.iter().find(|process| process.pid == pid)
    }

    /// The hottest sensor of the processor.
    pub fn heat(&self) -> Option<f32> {
        let sensors = self.now.temperatures.iter();
        let own = sensors.filter(|sensor| is_of_processor(&sensor.label));
        own.map(|sensor| sensor.celsius).reduce(f32::max)
    }

    /// Adds what happened since the last time.
    pub fn learn_events(&mut self, new: &[Event]) {
        let last = self.events.first().map_or(i64::MIN, |event| event.time);
        let newer = new.iter().filter(|event| event.time > last);
        self.events = newer.chain(&self.events).cloned().collect();
    }

    /// Learns which programs ran in the past, and what they belong to.
    pub fn learn_programs(&mut self, all: &[Then]) {
        // Some were too short or too small to have a name in the archive.
        let is_named = |then: &&Then| !["other", "unknown"].contains(&then.name.as_str());
        for then in all.iter().filter(is_named) {
            self.group(&Process {
                pid: then.pid,
                parent: then.parent,
                name: then.name.clone(),
                service: then.service.clone(),
                container: then.container.clone(),
                ..Process::default()
            });
        }
    }

    /// Who ran in a part of the last minutes, if they cover it.
    pub fn programs_between(&self, from: i64, to: i64) -> Option<Vec<(Gid, Use)>> {
        let place = |time: i64| self.seconds.partition_point(|second| second.time < time);
        let (first, last) = (place(from), place(to));
        let known = self.seconds.range(first..last.max(first));
        let known = known.filter(|second| second.is_known).count() as i64;
        if known == 0 || known * 1500 < to - from {
            return None;
        }
        let (first, last) = (self.first + first as u64, self.first + last as u64);
        let groups = self.groups.iter().enumerate();
        let groups = groups.filter(|(_, group)| group.track.end() > first);
        Some(
            groups
                .map(|(id, group)| (id, group.track.mean(first, last)))
                .collect(),
        )
    }

    /// Whether the network use of single programs is measured.
    pub fn knows_network(&self) -> bool {
        self.now
            .processes
            .iter()
            .any(|process| process.down_rate.is_some())
    }
}

/// Whether a sensor belongs to the processor, by its name.
pub fn is_of_processor(label: &str) -> bool {
    let label = label.to_lowercase();
    ["k10temp", "coretemp", "cpu", "zenpower", "package"]
        .iter()
        .any(|name| label.contains(name))
}

fn sum<T: Copy>(to: &mut Vec<T>, more: &[T], add: impl Fn(T, T) -> T) {
    for (to, more) in to.iter_mut().zip(more) {
        *to = add(*to, *more);
    }
    to.extend(more.iter().skip(to.len()));
}

/// A process of which only the service is known.
fn of_service(unit: &str) -> Process {
    let is_whole = [".service", ".scope", ".slice"]
        .iter()
        .any(|kind| unit.ends_with(kind));
    let unit = if is_whole {
        unit.into()
    } else {
        format!("{unit}.service")
    };
    Process {
        service: Some(unit),
        ..Process::default()
    }
}

/// `service`, `container`, or nothing. Some units, such as the session of a person, hold many programs.
/// Those speak for themselves.
fn kind_of(process: &Process) -> &'static str {
    match (&process.container, &process.service) {
        (Some(_), _) => "container",
        (None, Some(unit)) if !group_of(&of_service(unit)).is_empty() => "service",
        _ => "",
    }
}

fn use_of(process: &Process, cores: usize) -> Use {
    [
        f64::from(process.cpu) / cores as f64,
        process.memory as f64,
        process.read_rate,
        process.write_rate,
        process.down_rate.unwrap_or(0.0),
        process.up_rate.unwrap_or(0.0),
    ]
}

/// What something in the sums of the archive used, per second.
pub fn use_in(usage: &Usage, milliseconds: i64, cores: usize) -> Use {
    let per_second = |amount: u64| amount as f64 * 1000.0 / milliseconds.max(1) as f64;
    [
        per_second(usage.cpu_ms) / 10.0 / cores as f64,
        usage.memory_average as f64,
        per_second(usage.read_bytes),
        per_second(usage.written_bytes),
        per_second(usage.down_bytes),
        per_second(usage.up_bytes),
    ]
}

/// The whole computer. What passes a virtual adapter also passes a real one.
pub fn totals(now: &Snapshot) -> Use {
    let real = || now.networks.iter().filter(|network| network.physical);
    [
        now.cpu.as_ref().map_or(0.0, |cpu| f64::from(cpu.usage)),
        now.memory.as_ref().map_or(0.0, |memory| memory.used as f64),
        now.disks.iter().map(|disk| disk.read_rate).sum(),
        now.disks.iter().map(|disk| disk.write_rate).sum(),
        real().map(|network| network.down_rate).sum(),
        real().map(|network| network.up_rate).sum(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, name: &str, service: Option<&str>, cpu: f32) -> Process {
        Process {
            pid,
            name: name.into(),
            service: service.map(Into::into),
            cpu,
            memory: 1 << 20,
            ..Process::default()
        }
    }

    fn at(second: i64, processes: Vec<Process>) -> Snapshot {
        Snapshot {
            time: second * 1000,
            processes,
            ..Snapshot::default()
        }
    }

    #[test]
    fn a_color_is_never_handed_on() {
        let web = vec![
            process(10, "a", Some("web.service"), 50.0),
            process(11, "b", Some("web.service"), 40.0),
        ];
        let mut model = Model::new(Extra::default(), &[at(1, web)]);
        assert_eq!(model.groups.len(), 1);
        assert_eq!(model.rows[0].now[0], 90.0);
        let hue = model.groups[0].hue;
        assert!(hue.is_some());
        for second in 2..400 {
            model.push(at(second, vec![process(20, "c", None, 90.0)]));
        }
        assert_eq!(model.groups[0].hue, hue);
        assert_ne!(model.groups[1].hue, hue);
        assert_eq!(model.rows.len(), 1, "what ended long ago is gone");
        assert!(!model.seen.contains_key(&10));
        let columns = model.columns(10);
        assert_eq!(columns[9].groups.len(), 1);
        assert_eq!(model.lane(&[20], &columns)[9][0], 90.0);
    }

    #[test]
    fn short_holes_close_and_long_ones_stay() {
        let run = || vec![process(1, "a", None, 10.0)];
        let mut model = Model::new(Extra::default(), &[at(1, run()), at(2, run())]);
        model.push(at(8, run()));
        let times: Vec<i64> = model.seconds.iter().map(|s| s.time / 1000).collect();
        assert_eq!(times, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(model.used(1).1[0], 10.0);
        model.push(at(60, run()));
        assert_eq!(model.seconds.len(), 9);
    }

    #[test]
    fn names_of_the_archive_find_their_program() {
        let all = vec![
            process(10, "nginx", Some("nginx.service"), 1.0),
            process(11, "firefox", Some("user@1000.service"), 1.0),
            process(12, "node", None, 1.0),
            process(13, "node", Some("web.service"), 1.0),
        ];
        let mut model = Model::new(Extra::default(), &[at(1, all)]);
        let name = |model: &Model, id: Option<Gid>| id.map(|id| model.groups[id].name.clone());
        let nginx = model.of_archive("nginx");
        assert_eq!(name(&model, nginx).as_deref(), Some("nginx"));
        assert_eq!(model.of_archive("user@1000"), None);
        let firefox = model.of_program("firefox");
        assert_eq!(name(&model, firefox).as_deref(), Some("firefox"));
        assert_eq!(model.of_program("nginx"), None);
        assert_eq!(model.of_program("node"), None, "it is in two places");
    }
}
