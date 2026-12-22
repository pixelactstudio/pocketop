//! Turns the process list into table rows: filter, sort and tree.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use pocketop_core::Process;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Pid,
    User,
    Cpu,
    Memory,
    Read,
    Write,
    Time,
    Command,
}

impl Column {
    pub const ALL: [Self; 8] = [
        Self::Pid,
        Self::User,
        Self::Cpu,
        Self::Memory,
        Self::Read,
        Self::Write,
        Self::Time,
        Self::Command,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Pid => "PID",
            Self::User => "USER",
            Self::Cpu => "CPU%",
            Self::Memory => "MEM",
            Self::Read => "READ/s",
            Self::Write => "WRITE/s",
            Self::Time => "TIME",
            Self::Command => "COMMAND",
        }
    }

    /// Numbers are most useful with the largest first, text from A to Z.
    pub fn starts_descending(self) -> bool {
        !matches!(self, Self::Pid | Self::User | Self::Command)
    }

    fn compare(self, a: &Process, b: &Process) -> Ordering {
        match self {
            Self::Pid => a.pid.cmp(&b.pid),
            Self::User => a.user.cmp(&b.user),
            Self::Cpu => a.cpu.total_cmp(&b.cpu),
            Self::Memory => a.memory.cmp(&b.memory),
            Self::Read => a.read_rate.total_cmp(&b.read_rate),
            Self::Write => a.write_rate.total_cmp(&b.write_rate),
            // The longest running one started first.
            Self::Time => b.started.cmp(&a.started),
            Self::Command => a.command.to_lowercase().cmp(&b.command.to_lowercase()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub sort: Column,
    pub descending: bool,
    pub tree: bool,
    pub filter: String,
}

impl Default for View {
    fn default() -> Self {
        Self {
            sort: Column::Cpu,
            descending: true,
            tree: false,
            filter: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Position in the process list.
    pub index: usize,
    /// Tree lines drawn before the command.
    pub branch: String,
}

pub fn rows(processes: &[Process], view: &View) -> Vec<Row> {
    let filter = view.filter.to_lowercase();
    let mut order: Vec<usize> = (0..processes.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&processes[a], &processes[b]);
        let order = view.sort.compare(a, b);
        let order = if view.descending {
            order.reverse()
        } else {
            order
        };
        // Equal rows would otherwise swap places on every update.
        order.then(a.pid.cmp(&b.pid))
    });
    let matching = order
        .iter()
        .copied()
        .filter(|&index| matches(&processes[index], &filter));

    if view.tree {
        tree(processes, &order, matching.collect())
    } else {
        matching
            .map(|index| Row {
                index,
                branch: String::new(),
            })
            .collect()
    }
}

fn matches(process: &Process, filter: &str) -> bool {
    filter.is_empty()
        || process.command.to_lowercase().contains(filter)
        || process.name.to_lowercase().contains(filter)
        || process.user.to_lowercase().contains(filter)
        || process.pid.to_string().contains(filter)
}

/// Lists children under their parents. Ancestors of a match stay visible.
fn tree(processes: &[Process], order: &[usize], matching: HashSet<usize>) -> Vec<Row> {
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
            rows.push(Row { index, branch });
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
        let listed: HashSet<usize> = rows.iter().map(|row| row.index).collect();
        let missing = order
            .iter()
            .filter(|index| visible.contains(index) && !listed.contains(index));
        rows.extend(missing.map(|&index| Row {
            index,
            branch: String::new(),
        }));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn show(processes: &[Process], view: &View) -> Vec<String> {
        rows(processes, view)
            .iter()
            .map(|row| format!("{}{}", row.branch, processes[row.index].command))
            .collect()
    }

    #[test]
    fn sorts_by_any_column_and_breaks_ties_by_pid() {
        let mut view = View::default();
        let processes = sample();
        assert_eq!(
            show(&processes, &view),
            ["browser", "cargo", "Vim", "shell", "init"]
        );
        (view.sort, view.descending) = (Column::Command, false);
        assert_eq!(
            show(&processes, &view),
            ["browser", "cargo", "init", "shell", "Vim"]
        );
        (view.sort, view.descending) = (Column::User, true);
        assert_eq!(
            show(&processes, &view),
            ["init", "shell", "Vim", "cargo", "browser"]
        );
    }

    #[test]
    fn filters_by_command_user_and_pid() {
        let processes = sample();
        let filter = |text: &str| {
            let view = View {
                filter: text.into(),
                ..View::default()
            };
            show(&processes, &view)
        };
        assert_eq!(filter("VIM"), ["Vim"]);
        assert_eq!(filter("30"), ["browser"]);
        assert_eq!(filter("dev").len(), 5);
        assert!(filter("nothing").is_empty());
    }

    #[test]
    fn tree_nests_children_and_sorts_siblings() {
        let view = View {
            tree: true,
            ..View::default()
        };
        assert_eq!(
            show(&sample(), &view),
            ["init", "├─ browser", "└─ shell", "   ├─ cargo", "   └─ Vim",]
        );
    }

    #[test]
    fn filtered_tree_keeps_ancestors() {
        let view = View {
            tree: true,
            filter: "vim".into(),
            ..View::default()
        };
        assert_eq!(show(&sample(), &view), ["init", "└─ shell", "   └─ Vim"]);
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
        let view = View {
            tree: true,
            ..View::default()
        };
        let mut shown = show(&processes, &view);
        shown.sort();
        assert_eq!(
            shown,
            ["itself", "newer", "orphan", "ping", "pong", "reused"]
        );
    }
}
