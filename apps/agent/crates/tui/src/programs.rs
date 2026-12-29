//! What runs, on the overview: by program, as a list, or as a tree. CPU is the share of the whole
//! computer here, so that everything adds up to the number at the top of the screen.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use pocketop_core::Process;
use ratatui::layout::Constraint::{Fill, Max};

use crate::processes;
use crate::table::{Column, Entry, Table, Value, hash};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One line for all processes of a program. It opens to show them.
    Programs,
    Processes,
    Tree,
}

pub const KINDS: [(&str, Kind); 3] = [
    ("Programs", Kind::Programs),
    ("Processes", Kind::Processes),
    ("Tree", Kind::Tree),
];

/// Which line this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// A program, by its key.
    Program(u64),
    /// A process below its program.
    Below(u64),
    /// A process in a list or a tree.
    Process,
}

pub struct Item {
    /// Of a program with several processes: the sums, and the rest from the one that began first.
    process: Process,
    place: Place,
    pub count: usize,
    name: String,
    runs_as: String,
}

impl Item {
    fn new(process: &Process, place: Place, cores: f32) -> Self {
        let mut process = process.clone();
        process.cpu /= cores;
        Self {
            name: process.name.to_string(),
            runs_as: String::new(),
            count: 1,
            place,
            process,
        }
    }

    fn describe(&mut self, is_open: bool) {
        let process = &self.process;
        self.runs_as = match (&process.container, &process.service) {
            (Some(container), _) => format!("container {container}"),
            (_, Some(service)) => format!("service {}", service.trim_end_matches(".service")),
            _ => String::new(),
        };
        if self.count > 1 {
            let comma = if self.runs_as.is_empty() { "" } else { ", " };
            self.runs_as += &format!("{comma}{} processes", self.count);
        }
        if let Place::Program(_) = self.place {
            let mark = match (self.count, is_open) {
                (1, _) => " ",
                (_, true) => "▾",
                (_, false) => "▸",
            };
            self.name = format!("{mark} {}", self.name);
        }
    }

    /// The process that this line is about, unless there are several.
    pub fn process_key(&self) -> Option<u64> {
        (self.count == 1).then(|| self.process.key())
    }
}

impl Entry for Item {
    const COLUMNS: &'static [Column] = &[
        Column::text("NAME", Max(26)),
        Column::number("PID", 8).ascending().from(100),
        Column::text("USER", Max(12)).from(100),
        Column::number("CPU%", 6),
        Column::number("MEMORY", 7),
        Column::number("DISK/s", 7).from(52),
        Column::number("NETWORK/s", 9).from(62),
        Column::text("RUNS AS", Fill(2)).from(74),
        Column::text("COMMAND", Fill(3)).from(160),
    ];
    const BRANCHES: Option<&'static str> = Some("NAME");

    fn key(&self) -> u64 {
        match self.place {
            Place::Program(key) => key,
            _ => self.process.key(),
        }
    }

    fn tie(&self, other: &Self) -> Ordering {
        let memory = other.process.memory.cmp(&self.process.memory);
        memory.then(self.process.pid.cmp(&other.process.pid))
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        let process = &self.process;
        let network = process.down_rate.zip(process.up_rate);
        match column {
            "NAME" => Value::Text(&self.name),
            "PID" if self.count > 1 => Value::Missing,
            "PID" => Value::Id(process.pid.into()),
            "USER" => Value::Aside(&process.user),
            // As it is shown, or lines would change places without a reason that anyone can see.
            "CPU%" => Value::Cpu((f64::from(process.cpu) * 10.0).round() / 10.0),
            "MEMORY" => Value::Bytes(process.memory),
            "DISK/s" => Value::Rate(process.read_rate + process.write_rate),
            "NETWORK/s" => network.map_or(Value::Missing, |(down, up)| Value::Rate(down + up)),
            "RUNS AS" => Value::Aside(&self.runs_as),
            _ => Value::Aside(&process.command),
        }
    }

    fn text(&self) -> String {
        format!(
            "{} {} {} {}",
            self.process.text(),
            self.name,
            self.runs_as,
            self.process.pid
        )
    }

    fn short(&self) -> &str {
        &self.process.name
    }

    fn is_unused(column: &str, items: &[Self]) -> bool {
        let mut processes = items.iter().map(|item| &item.process);
        match column {
            "NETWORK/s" => processes.all(|process| process.down_rate.is_none()),
            _ => false,
        }
    }

    fn tree(items: &[Self], order: &[usize], matching: HashSet<usize>) -> Vec<(usize, String)> {
        if items.iter().any(|item| item.place == Place::Process) {
            return processes::tree(items, |item| &item.process, order, matching);
        }
        let mut below: HashMap<u64, Vec<usize>> = HashMap::new();
        for &index in order {
            if let Place::Below(program) = items[index].place {
                below.entry(program).or_default().push(index);
            }
        }
        let mut rows = Vec::with_capacity(items.len());
        for &index in order {
            let Place::Program(key) = items[index].place else {
                continue;
            };
            let mut own = below.remove(&key).unwrap_or_default();
            // A program that matches shows all it has, and otherwise only what matches.
            if !matching.contains(&index) {
                own.retain(|process| matching.contains(process));
                if own.is_empty() {
                    continue;
                }
            }
            rows.push((index, String::new()));
            let last = own.len().saturating_sub(1);
            for (place, process) in own.into_iter().enumerate() {
                let branch = if place == last {
                    "  └─ "
                } else {
                    "  ├─ "
                };
                rows.push((process, branch.to_owned()));
            }
        }
        rows
    }
}

/// The list with its state.
pub struct Programs {
    pub kind: Kind,
    pub table: Table,
    pub items: Vec<Item>,
    open: HashSet<u64>,
}

impl Programs {
    pub fn new() -> Self {
        let mut table = Table::new::<Item>("CPU%");
        table.tree = true;
        Self {
            kind: Kind::Programs,
            table,
            items: Vec::new(),
            open: HashSet::new(),
        }
    }

    pub fn show(&mut self, kind: Kind) {
        self.kind = kind;
        // Programs are above their processes like in a tree.
        self.table.tree = kind != Kind::Processes;
        self.table.selected = None;
        self.table.offset = 0;
    }

    pub fn selected(&self) -> Option<&Item> {
        self.items.get(self.table.selected_item()?)
    }

    /// Opens or closes the selected program. False if it has only one process.
    pub fn toggle(&mut self) -> bool {
        let Some(item) = self.selected() else {
            return false;
        };
        let Place::Program(key) = item.place else {
            return false;
        };
        if item.count == 1 {
            return false;
        }
        if !self.open.remove(&key) {
            self.open.insert(key);
        }
        true
    }

    pub fn update(&mut self, processes: &[Process], cores: usize, now: i64) {
        let cores = cores.max(1) as f32;
        self.items = match self.kind {
            Kind::Programs => group(processes, cores, &self.open),
            _ => {
                let one = |process| {
                    let mut item = Item::new(process, Place::Process, cores);
                    item.describe(false);
                    item
                };
                processes.iter().map(one).collect()
            }
        };
        self.table.update(&self.items, now);
    }
}

/// Threads of the Linux kernel look like processes, but there are a hundred of them that mostly do
/// nothing.
fn is_kernel(process: &Process) -> bool {
    cfg!(target_os = "linux")
        && process.memory == 0
        && (process.pid == 2 || process.parent == Some(2))
}

fn group(processes: &[Process], cores: f32, open: &HashSet<u64>) -> Vec<Item> {
    let key_of = |process: &Process| match is_kernel(process) {
        true => hash("kernel"),
        false => hash((
            &*process.name,
            &*process.user,
            process.service.as_deref(),
            process.container.as_deref(),
        )),
    };
    let mut places: HashMap<u64, usize> = HashMap::new();
    let mut items: Vec<Item> = Vec::new();
    let mut below = Vec::new();
    for process in processes {
        let key = key_of(process);
        if open.contains(&key) {
            let mut item = Item::new(process, Place::Below(key), cores);
            item.describe(false);
            below.push(item);
        }
        let own = Item::new(process, Place::Program(key), cores);
        let Some(&place) = places.get(&key) else {
            places.insert(key, items.len());
            items.push(own);
            if is_kernel(process) {
                items[places[&key]].name = "Linux kernel".into();
            }
            continue;
        };
        let item = &mut items[place];
        item.count += 1;
        let (sum, one) = (&mut item.process, own.process);
        if (one.started, one.pid) < (sum.started, sum.pid) {
            (sum.started, sum.pid, sum.command) = (one.started, one.pid, one.command);
        }
        sum.cpu += one.cpu;
        sum.memory += one.memory;
        sum.read_rate += one.read_rate;
        sum.write_rate += one.write_rate;
        for (sum, rate) in [
            (&mut sum.down_rate, one.down_rate),
            (&mut sum.up_rate, one.up_rate),
        ] {
            if let Some(rate) = rate {
                *sum.get_or_insert(0.0) += rate;
            }
        }
    }
    for item in &mut items {
        let Place::Program(key) = item.place else {
            continue;
        };
        item.describe(open.contains(&key));
    }
    // Those that have only one process left are not open any more.
    below.retain(|item: &Item| match item.place {
        Place::Below(key) => items[places[&key]].count > 1,
        _ => true,
    });
    items.extend(below);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn processes() -> Vec<Process> {
        let process = |pid, parent, name: &str, service: Option<&str>, cpu| Process {
            pid,
            parent: Some(parent),
            name: name.into(),
            command: format!("/bin/{name} {pid}").into(),
            service: service.map(Into::into),
            cpu,
            memory: if parent == 2 { 0 } else { 100 },
            started: pid.into(),
            ..Process::default()
        };
        vec![
            process(10, 1, "web", Some("a.service"), 40.0),
            process(11, 10, "web", Some("a.service"), 80.0),
            process(12, 1, "web", Some("b.service"), 200.0),
            process(13, 11, "tool", None, 4.0),
            process(50, 2, "kworker/0:1", None, 0.0),
            process(51, 2, "ksoftirqd/0", None, 0.0),
        ]
    }

    /// Name, CPU and what it runs as, line by line.
    fn lines(programs: &Programs) -> Vec<String> {
        let rows = programs.table.rows.iter();
        rows.map(|row| {
            let item = &programs.items[row.index];
            let line = format!(
                "{}{} {} {}",
                row.branch, item.name, item.process.cpu, item.runs_as
            );
            line.trim_end().to_owned()
        })
        .collect()
    }

    #[test]
    fn a_program_adds_up_its_processes_and_opens() {
        let mut programs = Programs::new();
        programs.update(&processes(), 4, 0);
        let mut expected = vec![
            "  web 50 service b",
            "▸ web 30 service a, 2 processes",
            "  tool 1",
        ];
        if cfg!(target_os = "linux") {
            expected.push("▸ Linux kernel 0 2 processes");
            assert_eq!(lines(&programs), expected);
        }
        programs.table.select(0);
        assert!(!programs.toggle(), "there is only one");
        assert!(programs.selected().unwrap().process_key().is_some());
        programs.table.select(1);
        assert_eq!(programs.selected().unwrap().process_key(), None);
        assert!(programs.toggle());
        programs.update(&processes(), 4, 0);
        assert_eq!(
            lines(&programs)[1..4],
            [
                "▾ web 30 service a, 2 processes",
                "  ├─ web 20 service a",
                "  └─ web 10 service a",
            ]
        );
        assert_eq!(programs.table.cursor, 1, "the selection stays");
        programs.table.filter = "11".into();
        programs.update(&processes(), 4, 0);
        let found = lines(&programs);
        assert_eq!(found.len(), 2, "only what matches: {found:?}");
        programs.table.filter.clear();
        programs.update(&processes(), 4, 0);
        programs.table.select(1);
        assert!(programs.toggle());
        programs.update(&processes(), 4, 0);
        assert!(!lines(&programs)[2].contains('─'));
    }

    #[test]
    fn the_same_as_a_list_and_as_a_tree() {
        let mut programs = Programs::new();
        programs.show(Kind::Processes);
        programs.update(&processes(), 4, 0);
        assert_eq!(
            lines(&programs)[..2],
            ["web 50 service b", "web 20 service a"]
        );
        assert_eq!(programs.table.rows.len(), 6);
        programs.show(Kind::Tree);
        programs.update(&processes(), 4, 0);
        let tree = lines(&programs);
        assert!(tree.contains(&"└─ web 20 service a".into()), "{tree:?}");
        assert!(tree.contains(&"   └─ tool 1".into()), "{tree:?}");
    }
}
