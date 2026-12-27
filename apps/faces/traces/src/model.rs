//! What the computer did in the last minutes, added up by program, and the color of each program.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::Hash;
use std::ops::Range;
use std::rc::Rc;

use kit::rows::group_of;
use kit::{Gpu, Process, Snapshot};

/// Percent of the whole processor, bytes of memory, and bytes per second: read, written, down and up.
pub type Use = [f64; 6];
/// One of these numbers.
pub type Field = usize;
pub const CPU: Field = 0;
pub const MEMORY: Field = 1;
pub const READ: Field = 2;
pub const WRITE: Field = 3;
pub const DOWN: Field = 4;
pub const UP: Field = 5;

/// A group of processes, as a place in [`Model::groups`].
pub type Gid = usize;

/// The threads of the kernel itself.
pub const KERNEL: &str = "kernel";
/// Readings that are kept: the time of the graphs, and some more.
const KEEP: usize = 330;
/// What all live graphs show.
const SHOWN: i64 = 235_000;
/// Graphs of so many widths stay ready. No page has more.
const WIDTHS: usize = 4;
/// Some seconds without a reading are no silence. A longer time stays empty.
const HOLE: i64 = 15_000;
/// The last readings together, so that numbers are calm.
const RECENT: usize = 4;
/// So many programs get a color from the start. The other colors are for those that come later.
const FIRST: usize = 10;

pub fn add(to: &mut Use, more: &Use, times: f64) {
    for (a, b) in to.iter_mut().zip(more) {
        *a += b * times;
    }
}

/// Adds to the entry of the same program.
pub fn count(groups: &mut Vec<(Gid, Use)>, id: Gid, used: &Use, times: f64) {
    let at = groups.iter().position(|one| one.0 == id);
    let at = at.unwrap_or_else(|| {
        groups.push((id, Use::default()));
        groups.len() - 1
    });
    add(&mut groups[at].1, used, times);
}

/// Readings that belong to a moment, but to no graph. Not every system has them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vitals {
    pub heat: Option<f64>,
    pub watts: Option<f64>,
    pub ghz: Option<f64>,
    pub load: Option<f64>,
    pub free: Option<f64>,
    pub cached: Option<f64>,
    pub swap: Option<f64>,
}

impl Vitals {
    fn each(&mut self) -> [&mut Option<f64>; 7] {
        [
            &mut self.heat,
            &mut self.watts,
            &mut self.ghz,
            &mut self.load,
            &mut self.free,
            &mut self.cached,
            &mut self.swap,
        ]
    }
}

/// A drive or an adapter.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Part {
    /// Read and written, or up and down.
    pub flow: [f64; 2],
    pub peak: [f64; 2],
    /// How full a drive is, from 0 to 1.
    pub full: Option<f64>,
}

/// What happened in one column of a graph.
#[derive(Debug, Clone, Default)]
pub struct Column {
    /// False when there is no reading from this time.
    pub is_there: bool,
    /// False when only the machine is known, not its programs.
    pub is_known: bool,
    pub total: Use,
    pub peak: Use,
    pub groups: Vec<(Gid, Use)>,
    /// By PID, in order.
    pub processes: Vec<(u32, Use)>,
    /// Percent of each core.
    pub cores: Vec<f32>,
    /// Percent of each graphics card, and of its memory.
    pub cards: Vec<[f64; 2]>,
    /// Degrees of each sensor, in the order of [`Model::sensors`].
    pub heats: Vec<Option<f64>>,
    /// In the order of [`Model::drives`] and [`Model::adapters`].
    pub drives: Vec<Part>,
    pub adapters: Vec<Part>,
    pub vitals: Vitals,
}

impl Column {
    pub fn group(&self, id: Gid) -> Use {
        let own = self.groups.iter().find(|one| one.0 == id);
        own.map_or(Use::default(), |one| one.1)
    }

    pub fn process(&self, pid: u32) -> Use {
        find(&self.processes, pid)
    }

    /// All of them together: averages, and the highest of the highest values.
    pub fn average<'a>(columns: impl Iterator<Item = &'a Self> + Clone) -> Self {
        let mut sum = Self::default();
        let part = 1.0 / columns.clone().count().max(1) as f64;
        // Not every reading has all of these.
        let mut found = [0.0; 7];
        for column in columns {
            sum.is_there = true;
            sum.is_known |= column.is_known;
            add(&mut sum.total, &column.total, part);
            for (most, value) in sum.peak.iter_mut().zip(column.peak) {
                *most = most.max(value);
            }
            for (id, used) in &column.groups {
                count(&mut sum.groups, *id, used, part);
            }
            sum.cores.resize(column.cores.len(), 0.0);
            for (sum, core) in sum.cores.iter_mut().zip(&column.cores) {
                *sum += core * part as f32;
            }
            sum.cards.resize(column.cards.len(), [0.0; 2]);
            for (sum, card) in sum.cards.iter_mut().zip(&column.cards) {
                *sum = [sum[0] + card[0] * part, sum[1] + card[1] * part];
            }
            sum.heats
                .resize(sum.heats.len().max(column.heats.len()), None);
            for (sum, heat) in sum.heats.iter_mut().zip(&column.heats) {
                *sum = sum.zip(*heat).map(|(a, b)| a.max(b)).or(*heat).or(*sum);
            }
            sum_parts(&mut sum.drives, &column.drives, part);
            sum_parts(&mut sum.adapters, &column.adapters, part);
            merge(&mut sum.processes, &column.processes, part);
            let mut vitals = column.vitals;
            let pairs = sum.vitals.each().into_iter().zip(vitals.each());
            for ((sum, value), found) in pairs.zip(&mut found) {
                if let Some(value) = value {
                    *found += 1.0;
                    // The average so far, moved by the share of the new one.
                    let old = sum.unwrap_or(0.0);
                    *sum = Some(old + (*value - old) / *found);
                }
            }
        }
        sum
    }
}

fn find(processes: &[(u32, Use)], pid: u32) -> Use {
    let at = processes.binary_search_by_key(&pid, |one| one.0);
    at.map_or(Use::default(), |at| processes[at].1)
}

/// One reading.
#[derive(Debug, Clone, Default)]
struct Frame {
    time: i64,
    column: Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Service,
    Container,
    /// Belongs to neither.
    Program,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Container => "container",
            Self::Program => "program",
        }
    }
}

pub struct Group {
    pub name: Rc<str>,
    pub kind: Kind,
    /// Who has a color keeps it as long as the program runs.
    pub hue: Option<usize>,
}

/// A group that runs, or that is still in the graphs.
#[derive(Debug, Clone)]
pub struct Program {
    pub id: Gid,
    /// The average of the last seconds, and of all that the graphs show.
    pub now: Use,
    pub long: Use,
    pub pids: Vec<u32>,
}

/// Sums over all readings, with how many there are.
type Sums<K> = HashMap<K, (usize, Use)>;

fn tally<K: Copy + Eq + Hash>(sums: &mut Sums<K>, list: &[(K, Use)], is_new: bool) {
    for (key, used) in list {
        let sum = sums.entry(*key).or_default();
        if is_new {
            sum.0 += 1;
            add(&mut sum.1, used, 1.0);
        } else {
            sum.0 = sum.0.saturating_sub(1);
            add(&mut sum.1, used, -1.0);
        }
        if sum.0 == 0 {
            sums.remove(key);
        }
    }
}

/// Columns of one width. Old ones never change, so they are made only once.
struct Made {
    step: i64,
    /// Time of the newest reading in them.
    last: i64,
    columns: BTreeMap<i64, Rc<Column>>,
}

pub struct Model {
    frames: VecDeque<Frame>,
    pub now: Snapshot,
    pub groups: Vec<Group>,
    ids: HashMap<String, Gid>,
    /// All programs, heaviest first.
    pub programs: Vec<Program>,
    /// Processes that are in the graphs, also when they ended.
    seen: HashMap<u32, Rc<Process>>,
    group_sums: Sums<Gid>,
    process_sums: Sums<u32>,
    pub cores: usize,
    /// All drives by where they are mounted, and all adapters. True for a real one, false for a
    /// virtual one. They keep their place.
    pub drives: Vec<String>,
    pub adapters: Vec<(String, bool)>,
    pub sensors: Vec<String>,
    made: RefCell<Vec<Made>>,
}

/// What a unit of the system is called here. Nothing for one that says nothing, such as the session of
/// a user: its programs go by their own names.
pub fn unit_name(unit: &str) -> Option<String> {
    let name = group_of(&Process {
        service: Some(unit.into()),
        ..Process::default()
    });
    (!name.is_empty()).then_some(name)
}

impl Model {
    /// The live graphs have no more samples than seconds.
    pub const MOST: u16 = (SHOWN / 1000) as u16;

    pub fn new(past: Vec<Snapshot>) -> Self {
        let mut model = Self {
            frames: VecDeque::new(),
            now: Snapshot::default(),
            groups: Vec::new(),
            ids: HashMap::new(),
            programs: Vec::new(),
            seen: HashMap::new(),
            group_sums: Sums::new(),
            process_sums: Sums::new(),
            cores: 1,
            drives: Vec::new(),
            adapters: Vec::new(),
            sensors: Vec::new(),
            made: RefCell::default(),
        };
        for snapshot in past {
            model.add(snapshot);
        }
        model.sum_up();
        model
    }

    pub fn push(&mut self, now: Snapshot) {
        self.add(now);
        self.sum_up();
    }

    fn add(&mut self, now: Snapshot) {
        // The clock of the machine can be set back. Then the graphs start again.
        if self.newest() > now.time {
            self.frames.clear();
            self.made.take();
            (self.group_sums, self.process_sums) = (Sums::new(), Sums::new());
        }
        if let Some(cpu) = &now.cpu {
            self.cores = cpu.cores.len().max(1);
        }
        for disk in now.disks.iter().filter(|disk| disk.total > 0) {
            if !self.drives.contains(&disk.mount) {
                self.drives.push(disk.mount.clone());
            }
        }
        for network in &now.networks {
            if self.adapters.iter().all(|one| one.0 != network.name) {
                self.adapters.push((network.name.clone(), network.physical));
            }
        }
        for sensor in &now.temperatures {
            if !self.sensors.contains(&sensor.label) {
                self.sensors.push(sensor.label.clone());
            }
        }
        let column = self.read(&now);
        self.bridge(now.time);
        self.keep(Frame {
            time: now.time,
            column,
        });
        self.now = now;
    }

    fn read(&mut self, now: &Snapshot) -> Column {
        let total = totals(now);
        let part = |flow: [f64; 2], full| Part {
            flow,
            peak: flow,
            full,
        };
        let drives = self.drives.iter().map(|name| {
            let disk = now.disks.iter().find(|disk| disk.mount == *name);
            disk.map_or(Part::default(), |disk| {
                let full = disk.used as f64 / disk.total.max(1) as f64;
                part([disk.read_rate, disk.write_rate], Some(full))
            })
        });
        let adapters = self.adapters.iter().map(|(name, _)| {
            let network = now.networks.iter().find(|network| network.name == *name);
            network.map_or(Part::default(), |network| {
                part([network.up_rate, network.down_rate], None)
            })
        });
        let heats = self.sensors.iter().map(|label| {
            let sensor = now.temperatures.iter().find(|one| one.label == *label);
            sensor.map(|one| f64::from(one.celsius))
        });
        let mut column = Column {
            is_there: true,
            is_known: !now.processes.is_empty(),
            total,
            peak: total,
            cores: now.cpu.as_ref().map_or(Vec::new(), |cpu| cpu.cores.clone()),
            cards: now.gpus.iter().map(card).collect(),
            heats: heats.collect(),
            drives: drives.collect(),
            adapters: adapters.collect(),
            vitals: vitals(now),
            ..Column::default()
        };
        for process in &now.processes {
            let used = self.use_of(process);
            let id = self.group(process);
            count(&mut column.groups, id, &used, 1.0);
            column.processes.push((process.pid, used));
            let is_same = |old: &Rc<Process>| {
                old.started == process.started && old.container == process.container
            };
            if !self.seen.get(&process.pid).is_some_and(is_same) {
                self.seen.insert(process.pid, Rc::new(process.clone()));
            }
        }
        column.processes.sort_unstable_by_key(|one| one.0);
        column
    }

    fn keep(&mut self, frame: Frame) {
        tally(&mut self.group_sums, &frame.column.groups, true);
        tally(&mut self.process_sums, &frame.column.processes, true);
        self.frames.push_back(frame);
        while self.frames.len() > KEEP
            && let Some(old) = self.frames.pop_front()
        {
            tally(&mut self.group_sums, &old.column.groups, false);
            tally(&mut self.process_sums, &old.column.processes, false);
            for (pid, _) in &old.column.processes {
                if !self.process_sums.contains_key(pid) {
                    self.seen.remove(pid);
                }
            }
        }
    }

    /// The last reading is carried on over a short time without one. That happens at the start, between
    /// what the archive has and the first reading.
    fn bridge(&mut self, to: i64) {
        let Some(last) = self.frames.back().cloned() else {
            return;
        };
        if to - last.time <= HOLE {
            for time in (last.time + 1000..to - 500).step_by(1000) {
                self.keep(Frame {
                    time,
                    ..last.clone()
                });
            }
        }
    }

    fn use_of(&self, process: &Process) -> Use {
        [
            f64::from(process.cpu) / self.cores as f64,
            process.memory as f64,
            process.read_rate,
            process.write_rate,
            process.down_rate.unwrap_or(0.0),
            process.up_rate.unwrap_or(0.0),
        ]
    }

    pub fn group(&mut self, process: &Process) -> Gid {
        let name = group_of(process);
        if let Some(id) = self.ids.get(&name) {
            return *id;
        }
        let kind = match &process.service {
            _ if process.container.is_some() => Kind::Container,
            Some(unit) if unit_name(unit).is_some() => Kind::Service,
            _ => Kind::Program,
        };
        self.group_named(&name, kind)
    }

    /// `kind` is only for a group that nobody has seen yet.
    pub fn group_named(&mut self, name: &str, kind: Kind) -> Gid {
        if let Some(id) = self.ids.get(name) {
            return *id;
        }
        self.groups.push(Group {
            name: name.into(),
            kind,
            hue: None,
        });
        self.ids.insert(name.into(), self.groups.len() - 1);
        self.groups.len() - 1
    }

    pub fn id(&self, name: &str) -> Option<Gid> {
        self.ids.get(name).copied()
    }

    pub fn id_of(&self, process: &Process) -> Option<Gid> {
        self.id(&group_of(process))
    }

    pub fn newest(&self) -> i64 {
        self.frames.back().map_or(0, |frame| frame.time)
    }

    pub fn oldest(&self) -> i64 {
        self.frames.front().map_or(0, |frame| frame.time)
    }

    /// Milliseconds per column, so that the graphs are full from the start.
    pub fn step(width: u16) -> i64 {
        (SHOWN / i64::from(width.max(1)) / 100 * 100).max(1000)
    }

    /// Columns are bound to the clock, so that old ones never change their shape.
    pub fn columns(&self, width: u16) -> Vec<Rc<Column>> {
        let step = Self::step(width);
        let newest = self.newest();
        let mut all = self.made.borrow_mut();
        let old = all.iter().position(|made| made.step == step);
        let mut made = old.map_or_else(
            || Made {
                step,
                last: i64::MIN,
                columns: BTreeMap::new(),
            },
            |at| all.remove(at),
        );
        let end = newest.div_euclid(step) + 1;
        let start = end - i64::from(width);
        made.columns = made.columns.split_off(&start);
        // Many readings go up and down every second. Short columns look back a little further, or they
        // would show only that.
        let look = step.max(3000);
        let columns = (start..end).map(|n| {
            let to = (n + 1) * step;
            if to > made.last {
                made.columns.remove(&n);
            }
            let new = || {
                let own = self.between(to - step, to);
                if own.is_empty() {
                    return Rc::default();
                }
                Rc::new(self.average(self.between(to - look, to)))
            };
            made.columns.entry(n).or_insert_with(new).clone()
        });
        let columns = columns.collect();
        made.last = newest;
        all.push(made);
        if all.len() > WIDTHS {
            all.remove(0);
        }
        columns
    }

    fn between(&self, from: i64, to: i64) -> Range<usize> {
        let place = |time: i64| self.frames.partition_point(|frame| frame.time < time);
        place(from)..place(to)
    }

    /// Who did what between two times, when the readings cover all of it.
    pub fn groups_between(&self, from: i64, to: i64) -> Option<Vec<(Gid, Use)>> {
        let span = self.between(from, to);
        if span.is_empty() || (span.len() as i64) * 1500 < to - from {
            return None;
        }
        Some(self.average(span))
            .filter(|column| column.is_known)
            .map(|column| column.groups)
    }

    pub fn recent(&self) -> Column {
        self.average(self.frames.len().saturating_sub(RECENT)..self.frames.len())
    }

    fn average(&self, span: Range<usize>) -> Column {
        Column::average(self.frames.range(span).map(|frame| &frame.column))
    }

    /// What a process used in the last seconds.
    pub fn recent_of(&self, pid: u32) -> Use {
        let mut sum = Use::default();
        let last = self.frames.len().min(RECENT);
        for frame in self.frames.iter().rev().take(last) {
            add(
                &mut sum,
                &find(&frame.column.processes, pid),
                1.0 / last as f64,
            );
        }
        sum
    }

    /// What it used on average over the time of the graphs. A list in this order does not jump around.
    pub fn long_of(&self, pid: u32) -> Use {
        let sum = self
            .process_sums
            .get(&pid)
            .map_or(Use::default(), |sum| sum.1);
        self.per_frame(&sum)
    }

    /// Adding and taking away again leaves a tiny rest, which can be below zero.
    fn per_frame(&self, sum: &Use) -> Use {
        let frames = self.frames.len().max(1) as f64;
        sum.map(|value| if value < 1e-3 { 0.0 } else { value / frames })
    }

    fn sum_up(&mut self) {
        let recent = self.recent();
        let mut programs: BTreeMap<Gid, Program> = BTreeMap::new();
        for (id, sum) in &self.group_sums {
            let program = Program {
                id: *id,
                now: recent.group(*id),
                long: self.per_frame(&sum.1),
                pids: Vec::new(),
            };
            programs.insert(*id, program);
        }
        for process in &self.now.processes {
            if let Some(id) = self.id_of(process)
                && let Some(program) = programs.get_mut(&id)
            {
                program.pids.push(process.pid);
            }
        }
        let mut all = Use::default();
        for frame in &self.frames {
            add(
                &mut all,
                &frame.column.total,
                1.0 / self.frames.len() as f64,
            );
        }
        self.programs = programs.into_values().collect();
        let weights: HashMap<Gid, f64> = self
            .programs
            .iter()
            .map(|program| (program.id, self.weight(&program.long, &all)))
            .collect();
        self.programs
            .sort_by(|a, b| weights[&b.id].total_cmp(&weights[&a.id]));
        let first: Vec<Gid> = self
            .programs
            .iter()
            .map(|program| program.id)
            .filter(|id| weights[id] > 0.008)
            .take(FIRST)
            .collect();
        self.color(&first);
    }

    /// How much something matters to the machine, over all resources.
    pub fn weight(&self, used: &Use, all: &Use) -> f64 {
        const MEGA: f64 = 1024.0 * 1024.0;
        let memory = self.now.memory.as_ref().map_or(1.0, |m| m.total as f64);
        let part = |own: f64, all: f64, least: f64| own / all.max(least);
        part(used[CPU], all[CPU], 10.0) * 0.5
            + part(used[MEMORY], memory, 1.0) * 0.6
            + part(
                used[READ] + used[WRITE],
                all[READ] + all[WRITE],
                20.0 * MEGA,
            ) * 0.15
            + part(used[DOWN] + used[UP], all[DOWN] + all[UP], MEGA) * 0.15
    }

    /// Gives colors to these groups, in this order. When there is none left, one that belongs to a
    /// program of another time is taken.
    pub fn color(&mut self, ids: &[Gid]) {
        for id in ids {
            if self.groups[*id].hue.is_some() || &*self.groups[*id].name == KERNEL {
                continue;
            }
            let is_free = |hue: &usize| self.groups.iter().all(|one| one.hue != Some(*hue));
            let free = (0..crate::paint::HUES.len()).find(is_free);
            let is_gone = |other: &Gid| {
                let has_hue = self.groups[*other].hue.is_some();
                has_hue && !ids.contains(other) && self.program(*other).is_none()
            };
            let other = (0..self.groups.len()).find(is_gone);
            self.groups[*id].hue = free.or_else(|| self.groups[other?].hue.take());
        }
    }

    pub fn program(&self, id: Gid) -> Option<&Program> {
        self.programs.iter().find(|program| program.id == id)
    }

    pub fn process(&self, pid: u32) -> Option<&Process> {
        self.now.processes.iter().find(|one| one.pid == pid)
    }

    /// Also one that ended, as long as it is in the graphs.
    pub fn known(&self, pid: u32) -> Option<&Process> {
        self.process(pid)
            .or_else(|| self.seen.get(&pid).map(|one| &**one))
    }

    /// Processes that ended, but had so much work that they still stand out in the graphs.
    pub fn ended(&self) -> Vec<Process> {
        let runs: std::collections::HashSet<u32> =
            self.now.processes.iter().map(|one| one.pid).collect();
        let gone = self.process_sums.keys().filter(|pid| !runs.contains(pid));
        let mut gone: Vec<(f64, u32)> = gone
            .map(|pid| (self.long_of(*pid)[CPU], *pid))
            .filter(|one| one.0 > 0.12)
            .collect();
        gone.sort_by(|a, b| b.0.total_cmp(&a.0));
        gone.iter()
            .take(8)
            .filter_map(|one| self.seen.get(&one.1))
            .map(|one| Process::clone(one))
            .collect()
    }

    /// False without the agent: then nobody knows which program used the network.
    pub fn knows_network(&self) -> bool {
        self.now.processes.iter().any(|one| one.down_rate.is_some())
    }

    /// The program that kept the machine busy last: when, and which one.
    pub fn last_busy(&self) -> Option<(i64, Gid)> {
        self.frames.iter().rev().find_map(|frame| {
            let busy = frame
                .column
                .groups
                .iter()
                .filter(|one| one.1[CPU] >= 25.0 && &*self.groups[one.0].name != KERNEL);
            let most = busy.max_by(|a, b| a.1[CPU].total_cmp(&b.1[CPU]))?;
            Some((frame.time, most.0))
        })
    }

    /// The name of the processor, without the words that say nothing.
    pub fn processor(&self) -> String {
        const DULL: [&str; 6] = ["AMD", "Intel(R)", "Core(TM)", "Processor", "Intel", "Apple"];
        let model = self.now.cpu.as_ref().map_or("", |cpu| cpu.model.as_str());
        let words = model
            .split_whitespace()
            .take_while(|word| !word.contains("-Core") && *word != "CPU" && *word != "@");
        let words: Vec<&str> = words.filter(|word| !DULL.contains(word)).collect();
        words.join(" ")
    }
}

fn sum_parts(sums: &mut Vec<Part>, more: &[Part], times: f64) {
    sums.resize(sums.len().max(more.len()), Part::default());
    for (sum, one) in sums.iter_mut().zip(more) {
        for side in 0..2 {
            sum.flow[side] += one.flow[side] * times;
            sum.peak[side] = sum.peak[side].max(one.peak[side]);
        }
        sum.full = one.full;
    }
}

/// Both lists are in order.
fn merge(sums: &mut Vec<(u32, Use)>, more: &[(u32, Use)], times: f64) {
    let is_same = sums.len() == more.len() && sums.iter().zip(more).all(|(a, b)| a.0 == b.0);
    if is_same {
        for (sum, one) in sums.iter_mut().zip(more) {
            add(&mut sum.1, &one.1, times);
        }
        return;
    }
    for (pid, used) in more {
        let at = sums
            .binary_search_by_key(pid, |one| one.0)
            .unwrap_or_else(|at| {
                sums.insert(at, (*pid, Use::default()));
                at
            });
        add(&mut sums[at].1, used, times);
    }
}

pub fn totals(now: &Snapshot) -> Use {
    // What passes a bridge also passes a real adapter.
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

/// Whether a sensor sits in the processor.
pub fn is_of_processor(sensor: &str) -> bool {
    let sensor = sensor.to_lowercase();
    ["k10temp", "coretemp", "cpu", "zenpower", "package", "soc"]
        .iter()
        .any(|name| sensor.contains(name))
}

fn vitals(now: &Snapshot) -> Vitals {
    let sensors = now.temperatures.iter();
    let heat = sensors
        .filter(|sensor| is_of_processor(&sensor.label))
        .map(|sensor| f64::from(sensor.celsius));
    let cpu = now.cpu.as_ref();
    let mhz = cpu
        .and_then(|cpu| cpu.mhz.as_ref())
        .filter(|all| !all.is_empty());
    let memory = now.memory.as_ref();
    Vitals {
        heat: heat.reduce(f64::max),
        watts: cpu.and_then(|cpu| cpu.watts).map(f64::from),
        ghz: mhz.map(|all| {
            all.iter().map(|one| f64::from(*one)).sum::<f64>() / all.len() as f64 / 1000.0
        }),
        load: cpu.and_then(|cpu| cpu.load).map(|load| load[0]),
        free: memory.map(|memory| {
            let left = memory.total.saturating_sub(memory.used);
            memory.available.unwrap_or(left) as f64
        }),
        cached: memory
            .and_then(|memory| memory.cached)
            .map(|cached| cached as f64),
        swap: memory
            .filter(|memory| memory.swap_total > 0)
            .map(|memory| memory.swap_used as f64),
    }
}

fn card(gpu: &Gpu) -> [f64; 2] {
    let memory = match (gpu.memory_used, gpu.memory_total) {
        (Some(used), Some(total)) if total > 0 => used as f64 / total as f64 * 100.0,
        _ => 0.0,
    };
    [gpu.usage.map_or(0.0, f64::from), memory]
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
        let web = Some("web.service");
        let mut model = Model::new(vec![at(
            1,
            vec![process(10, "a", web, 50.0), process(11, "b", web, 40.0)],
        )]);
        assert_eq!(
            (model.groups.len(), model.groups[0].kind),
            (1, Kind::Service)
        );
        let hue = model.groups[0].hue;
        assert!(hue.is_some());
        for second in 2..400 {
            model.push(at(second, vec![process(20, "c", None, 90.0)]));
        }
        assert_eq!(model.groups[0].hue, hue);
        assert_ne!(model.groups[1].hue, hue);
        assert_eq!(
            model.programs.len(),
            1,
            "what is in no graph any more is forgotten"
        );
        assert!(model.known(10).is_none() && model.known(20).is_some());
        assert!((model.long_of(20)[CPU] - 90.0).abs() < 1e-6);
    }

    #[test]
    fn short_holes_close_and_long_ones_stay() {
        let mut model = Model::new(vec![at(1, Vec::new()), at(2, Vec::new())]);
        model.push(at(8, Vec::new()));
        let times: Vec<i64> = model.frames.iter().map(|frame| frame.time / 1000).collect();
        assert_eq!(times, [1, 2, 3, 4, 5, 6, 7, 8]);
        model.push(at(60, Vec::new()));
        assert_eq!(model.frames.len(), 9);
        model.push(at(30, Vec::new()));
        assert_eq!(model.frames.len(), 1, "the clock was set back");
    }

    #[test]
    fn columns_are_the_same_when_they_are_made_again() {
        let mut model = Model::new(Vec::new());
        for second in 1..500 {
            let busy = (second % 17) as f32;
            model.push(at(
                second,
                vec![
                    process(1, "a", None, busy),
                    process(second as u32 + 9, "b", None, 3.0),
                ],
            ));
            let _ = model.columns(60);
        }
        let kept = model.columns(60);
        model.made.take();
        let fresh = model.columns(60);
        assert_eq!(kept.len(), 60);
        for (kept, fresh) in kept.iter().zip(&fresh) {
            assert_eq!(
                (kept.is_there, kept.group(0)),
                (fresh.is_there, fresh.group(0))
            );
            assert_eq!(kept.process(1), fresh.process(1));
        }
    }

    #[test]
    fn sessions_go_by_their_programs() {
        assert_eq!(unit_name("nginx").as_deref(), Some("nginx"));
        assert_eq!(unit_name("user@1000"), None);
        assert_eq!(unit_name("session-2.scope"), None);
    }
}
