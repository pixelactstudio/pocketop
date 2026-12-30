//! The process list as a table and as a tree.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use pocketop_core::{Process, ProcessUsage, ProcessesAt};
use ratatui::layout::Constraint::{Fill, Length};

use crate::table::{Column, Entry, Value};

impl Entry for Process {
    const COLUMNS: &'static [Column] = &[
        Column::number("PID", 7).ascending(),
        Column::text("USER", Length(12)).from(60),
        Column::text("SERVICE", Length(20)).from(160),
        Column::text("CONTAINER", Length(16)).from(180),
        Column::number("CPU%", 6),
        Column::number("MEM", 6),
        Column::number("READ/s", 8).from(90),
        Column::number("WRITE/s", 8).from(90),
        Column::number("DOWN/s", 8).from(110),
        Column::number("UP/s", 8).from(110),
        Column::number("TIME", 8).from(60),
        Column::text("COMMAND", Fill(1)),
    ];

    fn key(&self) -> u64 {
        key(self.pid, self.started)
    }

    fn tie(&self, other: &Self) -> Ordering {
        self.pid.cmp(&other.pid)
    }

    fn value(&self, column: &str, now: i64) -> Value<'_> {
        let rate = |rate: Option<f64>| rate.map(Value::Rate);
        match column {
            "PID" => Some(Value::Id(self.pid.into())),
            "USER" => Some(Value::Aside(&self.user)),
            "SERVICE" => self.service.as_deref().map(Value::Aside),
            "CONTAINER" => self.container.as_deref().map(Value::Aside),
            "CPU%" => Some(Value::Cpu(self.cpu.into())),
            "MEM" => Some(Value::Bytes(self.memory)),
            "READ/s" => Some(Value::Rate(self.read_rate)),
            "WRITE/s" => Some(Value::Rate(self.write_rate)),
            "DOWN/s" => rate(self.down_rate),
            "UP/s" => rate(self.up_rate),
            "TIME" => {
                let running = (now / 1000).saturating_sub_unsigned(self.started);
                Some(Value::Seconds(running.max(0) as u64))
            }
            _ => Some(Value::Text(&self.command)),
        }
        .unwrap_or(Value::Missing)
    }

    fn text(&self) -> String {
        let service = self.service.as_deref().unwrap_or_default();
        let container = self.container.as_deref().unwrap_or_default();
        format!(
            "{} {} {} {} {service} {container}",
            self.pid, self.name, self.command, self.user
        )
    }

    fn short(&self) -> &str {
        &self.name
    }

    fn is_unused(column: &str, items: &[Self]) -> bool {
        match column {
            "SERVICE" => items.iter().all(|process| process.service.is_none()),
            "CONTAINER" => items.iter().all(|process| process.container.is_none()),
            "DOWN/s" | "UP/s" => items
                .iter()
                .all(|process| process.down_rate.is_none() && process.up_rate.is_none()),
            _ => false,
        }
    }

    fn tree(items: &[Self], order: &[usize], matching: HashSet<usize>) -> Vec<(usize, String)> {
        tree(items, |process| process, order, matching)
    }
}

/// A PID can be used again, so the start time is part of it.
pub fn key(pid: u32, started: u64) -> u64 {
    u64::from(pid) << 32 | (started & 0xffff_ffff)
}

/// The processes at one moment in the past, with rates instead of amounts.
pub fn past(at: ProcessesAt) -> Vec<Process> {
    let seconds = ((at.range.to - at.range.from) as f64 / 1000.0).max(1.0);
    let rate = |amount: u64| amount as f64 / seconds;
    // It is recorded as zero when the agent may not measure it.
    let network = |usage: &ProcessUsage| usage.down_bytes + usage.up_bytes > 0;
    let measured = at.processes.iter().any(network);
    let process = |usage: ProcessUsage| Process {
        pid: usage.pid,
        parent: usage.parent,
        name: usage.name,
        command: usage.command,
        user: usage.user,
        service: usage.service,
        container: usage.container,
        cpu: (rate(usage.cpu_ms) / 10.0) as f32,
        memory: usage.memory,
        read_rate: rate(usage.read_bytes),
        write_rate: rate(usage.written_bytes),
        down_rate: measured.then(|| rate(usage.down_bytes)),
        up_rate: measured.then(|| rate(usage.up_bytes)),
        started: usage.started,
    };
    at.processes.into_iter().map(process).collect()
}

/// Lists children under their parents. Ancestors of a match stay visible.
pub fn tree<T>(
    items: &[T],
    process: impl Fn(&T) -> &Process,
    order: &[usize],
    matching: HashSet<usize>,
) -> Vec<(usize, String)> {
    let processes: Vec<&Process> = items.iter().map(process).collect();
    let by_pid: HashMap<u32, usize> = processes
        .iter()
        .enumerate()
        .map(|(index, process)| (process.pid, index))
        .collect();
    // Windows keeps the PID of a parent that has ended, and may give it to a newer process.
    let parent = |index: usize| {
        let process = &processes[index];
        let parent = *by_pid.get(&process.parent?)?;
        (parent != index && processes[parent].started <= process.started).then_some(parent)
    };

    let mut visible = matching;
    for index in visible.clone() {
        let mut next = parent(index);
        while let Some(ancestor) = next {
            if !visible.insert(ancestor) {
                break;
            }
            next = parent(ancestor);
        }
    }

    let mut children: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    for &index in order.iter().filter(|index| visible.contains(index)) {
        children.entry(parent(index)).or_default().push(index);
    }

    let mut rows = Vec::with_capacity(visible.len());
    // Index, lines before the row, lines before its children.
    let mut stack: Vec<(usize, String, String)> = Vec::new();
    for &root in children.get(&None).into_iter().flatten() {
        stack.push((root, String::new(), String::new()));
        while let Some((index, branch, indent)) = stack.pop() {
            rows.push((index, branch));
            let below = children.get(&Some(index)).map_or(&[][..], Vec::as_slice);
            for (position, &child) in below.iter().enumerate().rev() {
                let (own, inner) = if position + 1 == below.len() {
                    ("└─ ", "   ")
                } else {
                    ("├─ ", "│  ")
                };
                stack.push((child, format!("{indent}{own}"), format!("{indent}{inner}")));
            }
        }
    }
    // Two processes started in the same second can claim each other as parent. Keep them listed.
    if rows.len() < visible.len() {
        let listed: HashSet<usize> = rows.iter().map(|(index, _)| *index).collect();
        let missing = order
            .iter()
            .filter(|index| visible.contains(index) && !listed.contains(index));
        rows.extend(missing.map(|&index| (index, String::new())));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::Table;
    use pocketop_core::TimeRange;

    fn process(pid: u32, parent: u32, command: &str, cpu: f32) -> Process {
        Process {
            pid,
            parent: (parent != 0).then_some(parent),
            name: command.into(),
            command: command.into(),
            user: "dev".into(),
            cpu,
            started: pid.into(),
            ..Process::default()
        }
    }

    fn sample() -> Vec<Process> {
        vec![
            process(1, 0, "init", 0.0),
            process(20, 10, "Vim", 5.0),
            process(10, 1, "shell", 1.0),
            process(30, 1, "browser", 90.0),
            process(21, 10, "cargo", 60.0),
        ]
    }

    fn show(processes: &[Process], change: impl FnOnce(&mut Table)) -> Vec<String> {
        let mut table = Table::new::<Process>("CPU%");
        change(&mut table);
        table.update(processes, 0);
        let rows = table.rows.iter();
        rows.map(|row| format!("{}{}", row.branch, processes[row.index].command))
            .collect()
    }

    #[test]
    fn sorts_by_any_column_and_breaks_ties_by_pid() {
        let processes = sample();
        assert_eq!(
            show(&processes, |_| {}),
            ["browser", "cargo", "Vim", "shell", "init"]
        );
        assert_eq!(
            show(&processes, |table| table.sort_by_name("command")),
            ["browser", "cargo", "init", "shell", "Vim"]
        );
        assert_eq!(
            show(&processes, |table| table.sort_by_name("user")),
            ["init", "shell", "Vim", "cargo", "browser"]
        );
    }

    #[test]
    fn filters_by_command_user_and_pid() {
        let processes = sample();
        let filter = |text: &str| show(&processes, |table| table.filter = text.into());
        assert_eq!(filter("VIM"), ["Vim"]);
        assert_eq!(filter("30"), ["browser"]);
        assert_eq!(filter("dev").len(), 5);
        assert_eq!(filter("brwsr"), ["browser"]);
        assert!(filter("nothing").is_empty());
    }

    #[test]
    fn tree_nests_children_and_sorts_siblings() {
        assert_eq!(
            show(&sample(), |table| table.tree = true),
            ["init", "├─ browser", "└─ shell", "   ├─ cargo", "   └─ Vim",]
        );
    }

    #[test]
    fn filtered_tree_keeps_ancestors() {
        let shown = show(&sample(), |table| {
            table.tree = true;
            table.filter = "vim".into();
        });
        assert_eq!(shown, ["init", "└─ shell", "   └─ Vim"]);
    }

    #[test]
    fn tree_survives_missing_reused_and_circular_parents() {
        let mut processes = vec![
            process(5, 99, "orphan", 0.0),
            // Parent PID 50 now belongs to a process that started later.
            process(6, 50, "reused", 0.0),
            process(50, 0, "newer", 0.0),
            process(7, 7, "itself", 0.0),
            process(8, 9, "ping", 0.0),
            process(9, 8, "pong", 0.0),
        ];
        processes[5].started = processes[4].started;
        let mut shown = show(&processes, |table| table.tree = true);
        shown.sort();
        assert_eq!(
            shown,
            ["itself", "newer", "orphan", "ping", "pong", "reused"]
        );
    }

    #[test]
    fn amounts_from_the_past_become_rates() {
        let usage = ProcessUsage {
            cpu_ms: 45_000,
            down_bytes: 3_000,
            ..ProcessUsage::default()
        };
        let processes = past(ProcessesAt {
            range: TimeRange {
                from: 0,
                to: 30_000,
            },
            exact: true,
            processes: vec![usage],
        });
        assert_eq!(processes[0].cpu, 150.0, "one and a half cores");
        assert_eq!(processes[0].down_rate, Some(100.0));
    }
}
