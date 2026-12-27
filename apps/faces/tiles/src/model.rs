//! Turns readings into groups: the container, service or program that every process belongs to.
//! Keeps the last minutes small, and hands out the colors.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use kit::rows::group_of;
use kit::{Extra, Gpu, Process, Snapshot, Usage};

use crate::paint::HUES;

/// Percent of the whole processor, bytes of memory, disk read, disk written, down, up.
pub type Use = [f64; 6];
/// A group, as a position in `Model::groups`.
pub type Gid = usize;

/// Seconds to remember: a little more than the graphs show.
const KEEP: usize = 330;
/// Seconds that make up the numbers of now, so that they and the order are calm.
const NOW: usize = 4;
/// A longer time without readings stays empty.
const HOLE: i64 = 15_000;
/// So many of the heaviest programs always have a color.
const FIRST: usize = 6;
/// What the archive calls all together that belongs to no service and no container.
const OTHER: &str = "other";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Cpu,
    Memory,
    Disk,
    Network,
}

impl What {
    pub const ALL: [Self; 4] = [Self::Cpu, Self::Memory, Self::Disk, Self::Network];

    pub fn of(self, all: &Use) -> f64 {
        match self {
            Self::Cpu => all[0],
            Self::Memory => all[1],
            Self::Disk => all[2] + all[3],
            Self::Network => all[4] + all[5],
        }
    }
}

pub fn add(to: &mut Use, more: &Use, times: f64) {
    for (a, b) in to.iter_mut().zip(more) {
        *a += b * times;
    }
}

/// Adds to what the group has already in this list.
pub fn count(groups: &mut Vec<(Gid, Use)>, id: Gid, used: &Use) {
    match groups.iter_mut().find(|group| group.0 == id) {
        Some((_, sum)) => add(sum, used, 1.0),
        None => groups.push((id, *used)),
    }
}

/// One second of the machine.
#[derive(Default, Clone)]
pub struct Frame {
    pub time: i64,
    pub total: Use,
    pub groups: Vec<(Gid, Use)>,
    pub processes: HashMap<u32, Use>,
    cores: Vec<f32>,
    /// Use and memory of every graphics card, in percent.
    cards: Vec<(f32, f32)>,
    /// What came in and went out of every drive and adapter, by its position in `Model::places`.
    flows: Vec<(usize, f64, f64)>,
}

/// Several seconds that share a column of a graph.
#[derive(Default, Clone)]
pub struct Column {
    /// Nothing was recorded without any.
    pub seconds: usize,
    /// False when only the machine is known, not its programs.
    pub is_known: bool,
    pub total: Use,
    pub groups: Vec<(Gid, Use)>,
    pub cores: Vec<f32>,
    pub cards: Vec<(f32, f32)>,
    /// The frames in it.
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Container,
    Service,
    Program,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Container => "container",
            Self::Service => "service",
            Self::Program => "program",
        }
    }
}

pub struct Group {
    pub name: Rc<str>,
    pub kind: Kind,
    /// Its place in [`HUES`].
    pub hue: Option<usize>,
    sum: Sum,
}

/// The sum of all frames that are remembered.
#[derive(Default, Clone, Copy)]
struct Sum {
    used: Use,
    frames: usize,
}

impl Sum {
    fn add(&mut self, used: &Use) {
        add(&mut self.used, used, 1.0);
        self.frames += 1;
    }

    fn remove(&mut self, used: &Use) {
        add(&mut self.used, used, -1.0);
        self.frames = self.frames.saturating_sub(1);
        if self.frames == 0 {
            // What rounding left over.
            self.used = Use::default();
        }
    }
}

/// A process that is in the graphs, also when it has ended.
struct Track {
    process: Process,
    sum: Sum,
}

/// A group that runs or is in the graphs.
#[derive(Clone)]
pub struct Row {
    pub id: Gid,
    pub now: Use,
    /// Average of all that the graphs show.
    pub long: Use,
    pub pids: Vec<u32>,
    pub weight: f64,
}

pub struct Model {
    pub extra: Extra,
    pub now: Snapshot,
    pub frames: VecDeque<Frame>,
    pub groups: Vec<Group>,
    /// All groups that run or are in the graphs, heaviest first.
    pub rows: Vec<Row>,
    /// The average of the whole machine over the graphs.
    pub usual: Use,
    pub cores: usize,
    total: Sum,
    tracks: HashMap<u32, Track>,
    ids: HashMap<String, Gid>,
    /// Services and containers, as the archive calls them. Nothing for those that say nothing, such as
    /// the login of a person: their programs count on their own.
    units: HashMap<String, Option<Gid>>,
    /// Programs that belong to no such unit.
    loose: HashMap<String, Gid>,
    places: Vec<(What, String)>,
    /// The columns of graphs by their width, until the next reading. Many graphs are equally wide.
    drawn: RefCell<HashMap<usize, Rc<Vec<Column>>>>,
}

/// The name of a service without its usual ending.
pub fn unit(name: &str) -> &str {
    name.strip_suffix(".service").unwrap_or(name)
}

fn unit_of(process: &Process) -> Option<&str> {
    let service = process.service.as_deref().map(unit);
    process.container.as_deref().or(service)
}

/// The group of whatever runs in a service with this name.
fn group_of_unit(name: &str) -> Option<String> {
    const ANYTHING: &str = "?";
    let group = group_of(&Process {
        name: ANYTHING.into(),
        service: Some(name.into()),
        ..Process::default()
    });
    (group != ANYTHING).then_some(group)
}

pub fn totals(now: &Snapshot) -> Use {
    let sum = |of: fn(&kit::Disk) -> f64| now.disks.iter().map(of).sum::<f64>();
    let real = now.networks.iter().filter(|network| network.physical);
    let (down, up) = real.fold((0.0, 0.0), |sum, network| {
        (sum.0 + network.down_rate, sum.1 + network.up_rate)
    });
    [
        now.cpu.as_ref().map_or(0.0, |cpu| f64::from(cpu.usage)),
        now.memory.as_ref().map_or(0.0, |memory| memory.used as f64),
        sum(|disk| disk.read_rate),
        sum(|disk| disk.write_rate),
        down,
        up,
    ]
}

/// How full the memory of a card is, in percent.
fn share(card: &Gpu) -> f32 {
    match (card.memory_used, card.memory_total) {
        (Some(used), Some(total)) if total > 0 => used as f32 / total as f32 * 100.0,
        _ => 0.0,
    }
}

/// Whether a sensor belongs to the processor.
pub fn is_of_processor(sensor: &str) -> bool {
    const NAMES: [&str; 5] = ["k10temp", "coretemp", "cpu", "zenpower", "package"];
    let sensor = sensor.to_lowercase();
    NAMES.iter().any(|name| sensor.contains(name))
}

impl Model {
    pub fn new(extra: Extra, past: Vec<Snapshot>) -> Self {
        let mut model = Self {
            extra,
            now: Snapshot::default(),
            frames: VecDeque::new(),
            groups: Vec::new(),
            rows: Vec::new(),
            usual: Use::default(),
            cores: 1,
            total: Sum::default(),
            tracks: HashMap::new(),
            ids: HashMap::new(),
            units: HashMap::new(),
            loose: HashMap::new(),
            places: Vec::new(),
            drawn: RefCell::default(),
        };
        let skip = past.len().saturating_sub(KEEP);
        for reading in past.into_iter().skip(skip) {
            model.take(reading);
        }
        model.weigh();
        model
    }

    pub fn push(&mut self, reading: Snapshot) {
        self.take(reading);
        self.weigh();
    }

    fn take(&mut self, mut now: Snapshot) {
        self.drawn.get_mut().clear();
        now.processes.sort_unstable_by_key(|process| process.pid);
        self.cores = now.cpu.as_ref().map_or(1, |cpu| cpu.cores.len().max(1));
        let mut frame = Frame {
            time: now.time,
            total: totals(&now),
            cores: now
                .cpu
                .as_ref()
                .map(|cpu| cpu.cores.clone())
                .unwrap_or_default(),
            cards: now
                .gpus
                .iter()
                .map(|card| (card.usage.unwrap_or(0.0), share(card)))
                .collect(),
            ..Frame::default()
        };
        for disk in &now.disks {
            let place = self.place(What::Disk, &disk.mount);
            frame.flows.push((place, disk.read_rate, disk.write_rate));
        }
        for network in &now.networks {
            let place = self.place(What::Network, &network.name);
            frame
                .flows
                .push((place, network.down_rate, network.up_rate));
        }
        for process in &now.processes {
            let used = [
                f64::from(process.cpu) / self.cores as f64,
                process.memory as f64,
                process.read_rate,
                process.write_rate,
                process.down_rate.unwrap_or(0.0),
                process.up_rate.unwrap_or(0.0),
            ];
            count(&mut frame.groups, self.meet(process), &used);
            frame.processes.insert(process.pid, used);
            let track = self.tracks.get(&process.pid).map(|track| &track.process);
            // The number of one that ended can belong to a new one, and one can turn into another.
            let is_new =
                |old: &Process| old.started != process.started || old.command != process.command;
            if track.is_none_or(is_new) {
                let track = self.tracks.entry(process.pid).or_insert_with(|| Track {
                    process: Process::default(),
                    sum: Sum::default(),
                });
                track.process = process.clone();
            }
        }
        // Some seconds without a reading are no silence: the last one is carried on. The archive
        // often has only one for every ten seconds.
        if let Some(last) = self.frames.back().cloned()
            && now.time - last.time <= HOLE
        {
            for time in (last.time + 1000..now.time - 500).step_by(1000) {
                self.keep(Frame {
                    time,
                    ..last.clone()
                });
            }
        }
        self.keep(frame);
        self.now = now;
    }

    fn keep(&mut self, frame: Frame) {
        self.total.add(&frame.total);
        for (id, used) in &frame.groups {
            self.groups[*id].sum.add(used);
        }
        for (pid, used) in &frame.processes {
            if let Some(track) = self.tracks.get_mut(pid) {
                track.sum.add(used);
            }
        }
        self.frames.push_back(frame);
        while self.frames.len() > KEEP
            && let Some(old) = self.frames.pop_front()
        {
            self.total.remove(&old.total);
            for (id, used) in &old.groups {
                self.groups[*id].sum.remove(used);
            }
            for (pid, used) in &old.processes {
                if let Some(track) = self.tracks.get_mut(pid) {
                    track.sum.remove(used);
                    if track.sum.frames == 0 {
                        self.tracks.remove(pid);
                    }
                }
            }
        }
    }

    fn place(&mut self, what: What, name: &str) -> usize {
        let is_it = |place: &(What, String)| place.0 == what && place.1 == name;
        self.places.iter().position(is_it).unwrap_or_else(|| {
            self.places.push((what, name.into()));
            self.places.len() - 1
        })
    }

    /// The group of a process that was met before.
    pub fn group(&self, process: &Process) -> Option<Gid> {
        match unit_of(process).map(|unit| self.units.get(unit)) {
            Some(None) => None,
            Some(Some(Some(id))) => Some(*id),
            _ => self.loose.get(&process.name).copied(),
        }
    }

    /// The group of a process, which can be a new one.
    pub fn meet(&mut self, process: &Process) -> Gid {
        if let Some(id) = self.group(process) {
            return id;
        }
        let service = process
            .service
            .as_deref()
            .filter(|name| group_of_unit(name).is_some());
        let (kind, unit) = match (&process.container, service) {
            (Some(container), _) => (Kind::Container, Some(container.as_str())),
            (None, Some(service)) => (Kind::Service, Some(unit(service))),
            _ => (Kind::Program, None),
        };
        let id = self.name(&group_of(process), kind);
        if let Some(unit) = unit {
            self.units.insert(unit.into(), Some(id));
        } else {
            if let Some(vague) = unit_of(process) {
                self.units.insert(vague.into(), None);
            }
            self.loose.insert(process.name.clone(), id);
        }
        id
    }

    /// The group with this name, which can be a new one.
    fn name(&mut self, name: &str, kind: Kind) -> Gid {
        if let Some(id) = self.ids.get(name) {
            return *id;
        }
        self.groups.push(Group {
            name: name.into(),
            kind,
            hue: None,
            sum: Sum::default(),
        });
        self.ids.insert(name.into(), self.groups.len() - 1);
        self.groups.len() - 1
    }

    /// Learns the services and containers that the archive has sums of.
    pub fn meet_unit(&mut self, name: &str) {
        if self.units.contains_key(name) {
            return;
        }
        if name == OTHER {
            self.units.insert(name.into(), None);
            return;
        }
        let is_container = self
            .now
            .containers
            .iter()
            .any(|container| container.name == name || container.id == name);
        let id = if is_container {
            Some(self.name(name, Kind::Container))
        } else {
            group_of_unit(name).map(|group| self.name(&group, Kind::Service))
        };
        self.units.insert(name.into(), id);
    }

    /// The group of a service or a container that was met before.
    pub fn of_unit(&self, name: &str) -> Option<Gid> {
        self.units.get(unit(name)).copied().flatten()
    }

    /// The group of a program that belongs to no service and no container.
    pub fn of_loose(&self, program: &str) -> Option<Gid> {
        self.loose.get(program).copied()
    }

    pub fn by_name(&self, name: &str) -> Option<Gid> {
        self.ids.get(name).copied()
    }

    pub fn row(&self, id: Gid) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// One that runs now.
    pub fn process(&self, pid: u32) -> Option<&Process> {
        let all = &self.now.processes;
        let at = all.binary_search_by_key(&pid, |process| process.pid);
        at.ok().map(|at| &all[at])
    }

    /// One that runs, or that ended and still is in the graphs.
    pub fn known(&self, pid: u32) -> Option<&Process> {
        let ended = || self.tracks.get(&pid).map(|track| &track.process);
        self.process(pid).or_else(ended)
    }

    /// Processes that ended, but had so much work that they still stand out in the graphs.
    pub fn ended(&self) -> Vec<u32> {
        const MOST: usize = 8;
        const LEAST: f64 = 0.12;
        let mut all: Vec<(u32, f64)> = self
            .tracks
            .iter()
            .filter(|(pid, _)| self.process(**pid).is_none())
            .map(|(pid, track)| (*pid, track.sum.used[0] / self.frames.len() as f64))
            .filter(|(_, cpu)| *cpu > LEAST)
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        all.into_iter().take(MOST).map(|(pid, _)| pid).collect()
    }

    fn last(&self) -> impl Iterator<Item = &Frame> {
        self.frames.iter().rev().take(NOW)
    }

    /// What a process uses now.
    pub fn used(&self, pid: u32) -> Use {
        let mut sum = Use::default();
        let count = self.last().count() as f64;
        for used in self.last().filter_map(|frame| frame.processes.get(&pid)) {
            add(&mut sum, used, 1.0 / count);
        }
        sum
    }

    /// What a process used on average, over all that the graphs show.
    pub fn used_long(&self, pid: u32) -> Use {
        let sum = self
            .tracks
            .get(&pid)
            .map_or(Use::default(), |track| track.sum.used);
        sum.map(|sum| sum / self.frames.len().max(1) as f64)
    }

    /// Columns of a graph are so many milliseconds long, so that it is full from the start.
    pub fn step(&self, width: usize) -> i64 {
        (230_000 / width.max(1) as i64 / 10 * 10).max(1000)
    }

    pub fn columns(&self, width: usize) -> Rc<Vec<Column>> {
        let mut drawn = self.drawn.borrow_mut();
        let columns = drawn
            .entry(width)
            .or_insert_with(|| Rc::new(self.fill(width)));
        Rc::clone(columns)
    }

    /// Columns are bound to the clock, so that old ones never change their shape.
    fn fill(&self, width: usize) -> Vec<Column> {
        let step = self.step(width);
        let last = self.frames.back().map_or(0, |frame| frame.time) / step;
        let mut columns = vec![Column::default(); width];
        for (at, frame) in self.frames.iter().enumerate() {
            let age = usize::try_from(last - frame.time / step).unwrap_or(0);
            if age >= width {
                continue;
            }
            let column = &mut columns[width - 1 - age];
            if column.seconds == 0 {
                column.from = at;
                column.cores = vec![0.0; frame.cores.len()];
                column.cards = vec![(0.0, 0.0); frame.cards.len()];
            }
            column.seconds += 1;
            column.to = at + 1;
            column.is_known |= !frame.groups.is_empty();
            add(&mut column.total, &frame.total, 1.0);
            for (id, used) in &frame.groups {
                count(&mut column.groups, *id, used);
            }
            for (sum, core) in column.cores.iter_mut().zip(&frame.cores) {
                *sum += core;
            }
            for (sum, card) in column.cards.iter_mut().zip(&frame.cards) {
                *sum = (sum.0 + card.0, sum.1 + card.1);
            }
        }
        for column in columns.iter_mut().filter(|column| column.seconds > 0) {
            let n = column.seconds as f64;
            column.total = column.total.map(|sum| sum / n);
            for (_, used) in &mut column.groups {
                *used = used.map(|sum| sum / n);
            }
            let n = n as f32;
            column.cores.iter_mut().for_each(|sum| *sum /= n);
            for card in &mut column.cards {
                *card = (card.0 / n, card.1 / n);
            }
        }
        columns
    }

    /// What some processes did together, on the same columns.
    pub fn lane(&self, pids: &[u32], columns: &[Column]) -> Vec<Use> {
        let one = |column: &Column| {
            let mut sum = Use::default();
            for frame in self.frames.range(column.from..column.to) {
                for used in pids.iter().filter_map(|pid| frame.processes.get(pid)) {
                    add(&mut sum, used, 1.0 / column.seconds.max(1) as f64);
                }
            }
            sum
        };
        columns.iter().map(one).collect()
    }

    /// What came in and went out of these drives or adapters, on the columns of a graph.
    pub fn flow(&self, what: What, names: &[String], columns: &[Column]) -> Vec<(f64, f64)> {
        let is_wanted = |place: usize| {
            let (kind, name) = &self.places[place];
            *kind == what && names.contains(name)
        };
        let wanted: Vec<bool> = (0..self.places.len()).map(is_wanted).collect();
        let one = |column: &Column| {
            let frames = self.frames.range(column.from..column.to);
            let flows = frames
                .flat_map(|frame| &frame.flows)
                .filter(|flow| wanted[flow.0]);
            let sum = flows.fold((0.0, 0.0), |sum, flow| (sum.0 + flow.1, sum.1 + flow.2));
            let n = column.seconds.max(1) as f64;
            (sum.0 / n, sum.1 / n)
        };
        columns.iter().map(one).collect()
    }

    /// How much something matters to a machine that used all of this, over all resources.
    pub fn weight(&self, used: &Use, all: &Use) -> f64 {
        const MB: f64 = 1024.0 * 1024.0;
        let memory = self.now.memory.as_ref().map_or(0, |memory| memory.total);
        let part = |what: What, least: f64| what.of(used) / what.of(all).max(least);
        part(What::Cpu, 10.0) * 0.5
            + used[1] / memory.max(1) as f64 * 0.6
            + part(What::Disk, 20.0 * MB) * 0.15
            + part(What::Network, MB) * 0.15
    }

    /// Orders the groups, and gives a color to the heaviest ones.
    fn weigh(&mut self) {
        let frames = self.frames.len().max(1) as f64;
        self.usual = self.total.used.map(|sum| sum / frames);
        let mut rows: Vec<Option<Row>> = Vec::new();
        for (id, group) in self.groups.iter().enumerate() {
            rows.push((group.sum.frames > 0).then(|| {
                let long = group.sum.used.map(|sum| sum / frames);
                Row {
                    id,
                    now: Use::default(),
                    long,
                    pids: Vec::new(),
                    weight: self.weight(&long, &self.usual),
                }
            }));
        }
        let count = self.last().count() as f64;
        for (id, used) in self.last().flat_map(|frame| &frame.groups) {
            if let Some(row) = &mut rows[*id] {
                add(&mut row.now, used, 1.0 / count);
            }
        }
        for process in &self.now.processes {
            if let Some(row) = self.group(process).and_then(|id| rows[id].as_mut()) {
                row.pids.push(process.pid);
            }
        }
        self.rows = rows.into_iter().flatten().collect();
        self.rows
            .sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.id.cmp(&b.id)));
        let heavy = self.rows.iter().filter(|row| row.weight > 0.008);
        let heavy = heavy.map(|row| row.id).filter(|id| !self.is_kernel(*id));
        self.lend(&heavy.take(FIRST).collect::<Vec<_>>());
    }

    /// The threads of the kernel are no program.
    pub fn is_kernel(&self, id: Gid) -> bool {
        &*self.groups[id].name == "kernel"
    }

    /// Gives colors to these groups, in this order. Who has one keeps it as long as enough others are
    /// free, or belong to programs that need them less.
    pub fn lend(&mut self, ids: &[Gid]) {
        for id in ids {
            if self.groups[*id].hue.is_some() {
                continue;
            }
            let owner = |hue: usize| {
                let is_it = |group: &Group| group.hue == Some(hue);
                self.groups.iter().position(is_it)
            };
            let free = (0..HUES.len()).find(|hue| owner(*hue).is_none());
            // One that is gone, or one that runs and is far from the heaviest.
            let heavy = self.rows.iter().take(FIRST);
            let kept: Vec<Gid> = heavy.map(|row| row.id).chain(ids.iter().copied()).collect();
            let left = || {
                let owners = (0..HUES.len()).filter_map(owner);
                let owners = owners.filter(|own| !kept.contains(own));
                owners.min_by_key(|own| self.groups[*own].sum.frames)
            };
            if let Some(hue) = free {
                self.groups[*id].hue = Some(hue);
            } else if let Some(left) = left() {
                self.groups[*id].hue = self.groups[left].hue.take();
            }
        }
    }

    /// The hottest sensor of the processor.
    pub fn heat(&self) -> Option<f32> {
        let sensors = self.now.temperatures.iter();
        sensors
            .filter(|sensor| is_of_processor(&sensor.label))
            .map(|sensor| sensor.celsius)
            .reduce(f32::max)
    }
}

/// What the archive counted in some seconds, for each second.
pub fn per_second(used: &Usage, seconds: f64, cores: usize) -> Use {
    let per = |n: u64| n as f64 / seconds.max(1.0);
    [
        per(used.cpu_ms) / 10.0 / cores.max(1) as f64,
        used.memory_average as f64,
        per(used.read_bytes),
        per(used.written_bytes),
        per(used.down_bytes),
        per(used.up_bytes),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, name: &str, service: Option<&str>, cpu: f32) -> Process {
        Process {
            pid,
            parent: Some(1),
            name: name.into(),
            command: name.into(),
            service: service.map(Into::into),
            cpu,
            memory: 1 << 20,
            ..Process::default()
        }
    }

    fn reading(seconds: i64, processes: Vec<Process>) -> Snapshot {
        Snapshot {
            time: seconds * 1000,
            processes,
            ..Snapshot::default()
        }
    }

    fn model(readings: Vec<Snapshot>) -> Model {
        Model::new(Extra::default(), readings)
    }

    #[test]
    fn colors_stay_until_nobody_needs_them() {
        let web = vec![
            process(10, "a", Some("web.service"), 50.0),
            process(11, "b", Some("web.service"), 40.0),
        ];
        let mut model = model(vec![reading(1, web)]);
        assert_eq!(model.groups.len(), 1);
        let hue = model.groups[0].hue;
        assert!(hue.is_some());
        for second in 2..400 {
            model.push(reading(second, vec![process(20, "c", None, 90.0)]));
        }
        assert_eq!(model.groups[0].hue, hue, "others are still free");
        assert_ne!(model.groups[1].hue, hue);
        assert_eq!(model.columns(10)[9].groups[0].0, 1);
        assert_eq!(model.rows.len(), 1, "the first one is in no graph any more");
        assert!(model.known(10).is_none() && model.known(20).is_some());

        // More programs than there are colors, but only a few of them at the same time.
        for second in 400..2000 {
            let name = format!("program {}", second / 100);
            model.push(reading(
                second,
                vec![process(second as u32, &name, None, 90.0)],
            ));
            let newest = model.by_name(&name).unwrap();
            assert!(model.groups[newest].hue.is_some(), "{name} has no color");
        }
    }

    #[test]
    fn short_holes_close_and_long_ones_stay() {
        let mut model = model(vec![reading(1, Vec::new()), reading(2, Vec::new())]);
        model.push(reading(8, Vec::new()));
        let times: Vec<i64> = model.frames.iter().map(|frame| frame.time / 1000).collect();
        assert_eq!(times, [1, 2, 3, 4, 5, 6, 7, 8]);
        model.push(reading(60, Vec::new()));
        assert_eq!(model.frames.len(), 9);
    }

    #[test]
    fn a_login_is_no_group() {
        let login = Some("session-3.scope");
        let mut model = model(vec![reading(
            1,
            vec![
                process(10, "editor", login, 5.0),
                process(11, "browser", login, 9.0),
                process(12, "sshd", Some("sshd.service"), 1.0),
            ],
        )]);
        let names: Vec<&str> = model.groups.iter().map(|group| &*group.name).collect();
        assert_eq!(names, ["editor", "browser", "sshd"]);
        assert_eq!(model.of_unit("session-3.scope"), None);
        assert_eq!(model.of_unit("sshd.service"), Some(2));
        assert_eq!(
            (model.of_loose("editor"), model.of_loose("sshd")),
            (Some(0), None)
        );
        model.meet_unit("backup");
        assert_eq!(&*model.groups[3].name, "backup");
        assert_eq!(model.groups[3].kind, Kind::Service);
    }

    #[test]
    fn averages_forget_what_is_old() {
        let mut model = model(vec![reading(1, vec![process(10, "a", None, 100.0)])]);
        for second in 2..1000 {
            model.push(reading(second, vec![process(10, "a", None, 10.0)]));
        }
        assert!((model.used_long(10)[0] - 10.0).abs() < 1e-6);
        assert!((model.used(10)[0] - 10.0).abs() < 1e-6);
    }
}
