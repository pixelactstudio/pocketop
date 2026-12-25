//! The processes as groups, as a tree or as a list, with folding, sorting and a filter. Knows nothing
//! about how it looks.

use std::collections::{HashMap, HashSet};

use crate::Process;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// By the service or container that they belong to.
    #[default]
    Groups,
    /// By who started whom.
    Tree,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Cpu,
    Memory,
    Disk,
    Network,
    Name,
}

impl Sort {
    pub const ALL: [Self; 5] = [
        Self::Cpu,
        Self::Memory,
        Self::Disk,
        Self::Network,
        Self::Name,
    ];

    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|one| *one == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// What one or several processes use.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Load {
    /// Percent of one core.
    pub cpu: f64,
    pub memory: f64,
    /// Read and written, and down and up, in bytes per second.
    pub disk: f64,
    pub network: f64,
}

impl Load {
    pub fn of(process: &Process) -> Self {
        Self {
            cpu: f64::from(process.cpu),
            memory: process.memory as f64,
            disk: process.read_rate + process.write_rate,
            network: process.down_rate.unwrap_or(0.0) + process.up_rate.unwrap_or(0.0),
        }
    }

    pub fn add(&mut self, other: Self) {
        self.cpu += other.cpu;
        self.memory += other.memory;
        self.disk += other.disk;
        self.network += other.network;
    }

    fn by(&self, sort: Sort) -> f64 {
        match sort {
            Sort::Cpu | Sort::Name => self.cpu,
            Sort::Memory => self.memory,
            Sort::Disk => self.disk,
            Sort::Network => self.network,
        }
    }
}

/// What a row stands for. Stays the same when the order changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Group(String),
    Process(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: Key,
    pub name: String,
    /// The group that it belongs to, also in the tree and in the list. For its color.
    pub group: String,
    /// Lines to draw before the name in the tree, such as `│  ├─ `.
    pub branch: String,
    /// How deep it is inside of others.
    pub depth: usize,
    /// Nothing when there is nothing to fold. True when it is folded.
    pub fold: Option<bool>,
    /// All that the numbers are for: the process, or everything in a group or a folded branch.
    pub pids: Vec<u32>,
    pub load: Load,
    /// False for a parent that is only there because a child fits the filter.
    pub fits: bool,
}

/// Which rows there are, and which one is picked.
#[derive(Debug, Clone, Default)]
pub struct Rows {
    pub view: View,
    pub sort: Sort,
    /// Matches names, commands, users, groups and PIDs. Opens everything that is folded.
    pub filter: String,
    pub picked: Option<Key>,
    folded: HashSet<Key>,
}

/// The group of a process, by a name that a person knows: its container, its service, or the program.
pub fn group_of(process: &Process) -> String {
    if let Some(container) = &process.container {
        let is_id = container.len() >= 12 && container.bytes().all(|byte| byte.is_ascii_hexdigit());
        return if is_id {
            format!("container {}", &container[..4])
        } else {
            container.clone()
        };
    }
    match &process.service {
        Some(service) => service_name(service, &process.name),
        None if process.pid == 2 || process.parent == Some(2) => "kernel".into(),
        None => process.name.clone(),
    }
}

/// The name that a person knows, for a unit of the system. `program` is for units that say nothing.
fn service_name(unit: &str, program: &str) -> String {
    let unit = ["service", "scope", "slice"]
        .iter()
        .find_map(|kind| unit.strip_suffix(kind)?.strip_suffix('.'))
        .unwrap_or(unit);
    if unit == "init" {
        return "system".into();
    }
    if ["user@", "session-", "run-", "app-"]
        .iter()
        .any(|start| unit.starts_with(start))
    {
        return program.into();
    }
    if unit.starts_with("tmux-spawn") {
        return "tmux".into();
    }
    // What starts anew for each event has a number that nobody knows.
    match unit.split_once('@') {
        Some((name, one)) if one.len() > 8 => name.into(),
        _ => unit.into(),
    }
}

impl Rows {
    /// The rows in their order. `load` says what a process uses. A process whose numbers are averages of
    /// some seconds does not jump around.
    pub fn list(&self, processes: &[Process], load: impl Fn(&Process) -> Load) -> Vec<Row> {
        let all: HashMap<u32, Item> = processes
            .iter()
            .map(|process| {
                let group = group_of(process);
                let item = Item {
                    fits: self.is_wanted(process, &group),
                    group,
                    load: load(process),
                    process,
                };
                (process.pid, item)
            })
            .collect();
        match self.view {
            View::Groups => self.groups(&all),
            View::Tree => Tree::new(self, &all).rows(),
            View::List => {
                let mut pids: Vec<u32> = all
                    .values()
                    .filter(|item| item.fits)
                    .map(|item| item.process.pid)
                    .collect();
                self.order(&mut pids, |pid| {
                    (all[&pid].load, all[&pid].process.name.clone())
                });
                pids.iter().map(|pid| all[pid].row()).collect()
            }
        }
    }

    fn is_wanted(&self, process: &Process, group: &str) -> bool {
        let want = self.filter.trim().to_lowercase();
        want.is_empty()
            || process.pid.to_string() == want
            || [&process.name, &process.command, &process.user]
                .into_iter()
                .any(|text| text.to_lowercase().contains(&want))
            || group.to_lowercase().contains(&want)
    }

    fn is_folded(&self, key: &Key) -> bool {
        self.filter.is_empty() && self.folded.contains(key)
    }

    /// Heaviest first, or by name. Equal ones keep an order of their own, so that nothing flickers.
    fn order<T: Clone + Ord>(&self, all: &mut [T], of: impl Fn(T) -> (Load, String)) {
        all.sort_by_cached_key(|one| {
            let (load, name) = of(one.clone());
            let size = if self.sort == Sort::Name {
                0
            } else {
                (load.by(self.sort) * 1000.0) as u64
            };
            (std::cmp::Reverse(size), name.to_lowercase(), one.clone())
        });
    }

    fn groups(&self, all: &HashMap<u32, Item>) -> Vec<Row> {
        let mut groups: HashMap<&str, (Load, Vec<u32>, bool)> = HashMap::new();
        for item in all.values() {
            let group = groups.entry(&item.group).or_default();
            group.0.add(item.load);
            group.1.push(item.process.pid);
            group.2 |= item.fits;
        }
        let mut names: Vec<&str> = groups
            .iter()
            .filter(|group| group.1.2)
            .map(|group| *group.0)
            .collect();
        self.order(&mut names, |name| (groups[name].0, name.into()));
        let mut rows = Vec::new();
        for name in names {
            let (load, pids, _) = &groups[name];
            let mut pids = pids.clone();
            self.order(&mut pids, |pid| {
                (all[&pid].load, all[&pid].process.name.clone())
            });
            if let [one] = pids[..] {
                rows.push(Row {
                    name: name.into(),
                    ..all[&one].row()
                });
                continue;
            }
            let key = Key::Group(name.into());
            let is_folded = self.is_folded(&key);
            rows.push(Row {
                key,
                name: name.into(),
                group: name.into(),
                branch: String::new(),
                depth: 0,
                fold: Some(is_folded),
                pids: pids.clone(),
                load: *load,
                fits: true,
            });
            if !is_folded {
                let fitting = pids.iter().filter(|pid| all[pid].fits);
                rows.extend(fitting.map(|pid| Row {
                    depth: 1,
                    ..all[pid].row()
                }));
            }
        }
        rows
    }

    /// The place of the picked row.
    pub fn place(&self, rows: &[Row]) -> Option<usize> {
        let picked = self.picked.as_ref()?;
        rows.iter().position(|row| row.key == *picked)
    }

    /// Picks another row, so many further down. The first time, it is the first or the last one.
    pub fn step(&mut self, rows: &[Row], by: isize) {
        let last = rows.len().saturating_sub(1);
        let next = match self.place(rows) {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => 0,
        };
        self.picked = rows.get(next).map(|row| row.key.clone());
    }

    /// The row that has to be folded for the picked one: itself, or what it is in.
    fn around(&self, rows: &[Row]) -> Option<usize> {
        let at = self.place(rows)?;
        if rows[at].fold.is_some() {
            return Some(at);
        }
        self.parent(rows, at)
    }

    fn parent(&self, rows: &[Row], at: usize) -> Option<usize> {
        (0..at)
            .rev()
            .find(|above| rows[*above].depth < rows[at].depth)
    }

    /// Folds or unfolds, from any row of a group.
    pub fn toggle(&mut self, rows: &[Row]) {
        if let Some(at) = self.around(rows) {
            let key = rows[at].key.clone();
            self.toggle_one(&key);
            self.picked = Some(key);
        }
    }

    /// For a click on its arrow.
    pub fn toggle_one(&mut self, key: &Key) {
        if !self.folded.remove(key) {
            self.folded.insert(key.clone());
        }
    }

    /// `←`: folds what is open, and goes to the parent of everything else.
    pub fn close(&mut self, rows: &[Row]) {
        let Some(at) = self.place(rows) else { return };
        if rows[at].fold == Some(false) {
            self.folded.insert(rows[at].key.clone());
        } else if let Some(parent) = self.parent(rows, at) {
            self.picked = Some(rows[parent].key.clone());
        }
    }

    /// `→`: unfolds, and goes to the first child of what is open.
    pub fn open(&mut self, rows: &[Row]) {
        let Some(at) = self.place(rows) else { return };
        match rows[at].fold {
            Some(true) => _ = self.folded.remove(&rows[at].key),
            Some(false) => self.step(rows, 1),
            None => {}
        }
    }

    pub fn is_all_folded(&self, rows: &[Row]) -> bool {
        rows.iter().all(|row| row.fold != Some(false))
    }

    /// Folds everything, or unfolds everything when nothing is open.
    pub fn toggle_all(&mut self, rows: &[Row]) {
        if self.is_all_folded(rows) {
            self.folded.clear();
        } else {
            // The outermost row stays in sight.
            if let Some(mut at) = self.place(rows) {
                while let Some(parent) = self.parent(rows, at) {
                    at = parent;
                }
                self.picked = Some(rows[at].key.clone());
            }
            let open = rows.iter().filter(|row| row.fold == Some(false));
            self.folded.extend(open.map(|row| row.key.clone()));
        }
    }
}

struct Item<'a> {
    process: &'a Process,
    group: String,
    load: Load,
    fits: bool,
}

impl Item<'_> {
    fn row(&self) -> Row {
        Row {
            key: Key::Process(self.process.pid),
            name: self.process.name.clone(),
            group: self.group.clone(),
            branch: String::new(),
            depth: 0,
            fold: None,
            pids: vec![self.process.pid],
            load: self.load,
            fits: self.fits,
        }
    }
}

struct Tree<'a> {
    rows: &'a Rows,
    all: &'a HashMap<u32, Item<'a>>,
    children: HashMap<u32, Vec<u32>>,
    roots: Vec<u32>,
    /// Sums of a process and all below it, and whether one of them fits the filter.
    sums: HashMap<u32, (Load, bool)>,
}

impl<'a> Tree<'a> {
    fn new(rows: &'a Rows, all: &'a HashMap<u32, Item<'a>>) -> Self {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut roots = Vec::new();
        for (pid, item) in all {
            match item
                .process
                .parent
                .filter(|parent| all.contains_key(parent) && !Self::is_ring(all, *pid))
            {
                Some(parent) => children.entry(parent).or_default().push(*pid),
                None => roots.push(*pid),
            }
        }
        let mut tree = Self {
            rows,
            all,
            children,
            roots,
            sums: HashMap::new(),
        };
        for pid in all.keys() {
            let mut sum = (Load::default(), false);
            for below in tree.below(*pid) {
                sum.0.add(all[&below].load);
                sum.1 |= all[&below].fits;
            }
            tree.sums.insert(*pid, sum);
        }
        tree
    }

    /// On Windows, the PID of a parent that ended can belong to a new process, even to a child.
    fn is_ring(all: &HashMap<u32, Item>, pid: u32) -> bool {
        let mut seen = HashSet::from([pid]);
        let mut at = pid;
        while let Some(parent) = all.get(&at).and_then(|item| item.process.parent) {
            if !seen.insert(parent) {
                return true;
            }
            at = parent;
        }
        false
    }

    /// The process itself first.
    fn below(&self, pid: u32) -> Vec<u32> {
        let mut all = vec![pid];
        let mut at = 0;
        while at < all.len() {
            all.extend(self.children.get(&all[at]).into_iter().flatten());
            at += 1;
        }
        all
    }

    fn sorted(&self, pids: &[u32]) -> Vec<u32> {
        let mut pids: Vec<u32> = pids
            .iter()
            .copied()
            .filter(|pid| self.sums[pid].1)
            .collect();
        self.rows.order(&mut pids, |pid| {
            (self.sums[&pid].0, self.all[&pid].process.name.clone())
        });
        pids
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for pid in self.sorted(&self.roots) {
            self.walk(pid, String::new(), "", 0, &mut rows);
        }
        rows
    }

    /// `branch` is for this row, and `next` for what stands before the branches of its children.
    fn walk(&self, pid: u32, branch: String, next: &str, depth: usize, rows: &mut Vec<Row>) {
        let children = self.sorted(self.children.get(&pid).map_or(&[], Vec::as_slice));
        let item = &self.all[&pid];
        let is_folded = !children.is_empty() && self.rows.is_folded(&Key::Process(pid));
        let mut row = Row {
            branch,
            depth,
            fold: (!children.is_empty()).then_some(is_folded),
            ..item.row()
        };
        if is_folded {
            // A closed branch speaks for all that is in it.
            row.pids = self.below(pid);
            row.load = self.sums[&pid].0;
        }
        rows.push(row);
        if is_folded {
            return;
        }
        let last = children.len().saturating_sub(1);
        for (at, child) in children.into_iter().enumerate() {
            let (own, more) = if at == last {
                ("└─ ", "   ")
            } else {
                ("├─ ", "│  ")
            };
            self.walk(
                child,
                format!("{next}{own}"),
                &format!("{next}{more}"),
                depth + 1,
                rows,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(
        pid: u32,
        parent: Option<u32>,
        name: &str,
        service: Option<&str>,
        cpu: f32,
    ) -> Process {
        let service = service.map(|name| format!("{name}.service"));
        Process {
            pid,
            parent,
            name: name.into(),
            service,
            cpu,
            ..Process::default()
        }
    }

    fn all() -> Vec<Process> {
        vec![
            process(1, None, "systemd", None, 0.0),
            process(10, Some(1), "nginx", Some("web"), 1.0),
            process(11, Some(10), "worker", Some("web"), 30.0),
            process(12, Some(10), "worker", Some("web"), 20.0),
            process(20, Some(1), "postgres", Some("data"), 40.0),
            process(30, Some(999), "lost", None, 2.0),
        ]
    }

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| format!("{}{}", row.branch, row.name))
            .collect()
    }

    fn list(rows: &Rows) -> Vec<Row> {
        rows.list(&all(), Load::of)
    }

    #[test]
    fn groups_fold_from_every_row() {
        let mut rows = Rows::default();
        let open = list(&rows);
        assert_eq!(
            names(&open),
            [
                "web", "worker", "worker", "nginx", "data", "lost", "systemd"
            ]
        );
        assert_eq!((open[0].load.cpu, open[0].pids.len()), (51.0, 3));

        rows.picked = Some(Key::Process(12));
        rows.toggle(&open);
        let folded = list(&rows);
        assert_eq!(names(&folded), ["web", "data", "lost", "systemd"]);
        assert_eq!(
            (folded[0].fold, folded[0].load.cpu),
            (Some(true), 51.0),
            "the sums stay"
        );
        assert_eq!(rows.place(&folded), Some(0), "the mark goes to the group");

        rows.filter = "worker".into();
        assert_eq!(
            names(&list(&rows)),
            ["web", "worker", "worker"],
            "a search opens it"
        );
        rows.filter.clear();
        rows.open(&folded);
        assert_eq!(list(&rows).len(), 7);
        rows.toggle_all(&list(&rows));
        assert!(rows.is_all_folded(&list(&rows)));
        rows.toggle_all(&list(&rows));
        assert_eq!(list(&rows).len(), 7);
    }

    #[test]
    fn the_tree_has_branches_and_sums() {
        let mut rows = Rows {
            view: View::Tree,
            ..Rows::default()
        };
        let open = list(&rows);
        let expected = [
            "systemd",
            "├─ nginx",
            "│  ├─ worker",
            "│  └─ worker",
            "└─ postgres",
            "lost",
        ];
        assert_eq!(names(&open), expected);
        rows.picked = Some(Key::Process(11));
        rows.toggle(&open);
        let folded = list(&rows);
        assert_eq!(
            names(&folded),
            ["systemd", "├─ nginx", "└─ postgres", "lost"]
        );
        assert_eq!((folded[1].load.cpu, folded[1].pids.len()), (51.0, 3));
        rows.close(&folded);
        assert_eq!(
            rows.picked,
            Some(Key::Process(1)),
            "a folded row goes to its parent"
        );

        rows.filter = "12".into();
        let found = list(&rows);
        assert_eq!(names(&found), ["systemd", "└─ nginx", "   └─ worker"]);
        assert_eq!(
            found.iter().map(|row| row.fits).collect::<Vec<_>>(),
            [false, false, true]
        );
    }

    #[test]
    fn a_ring_of_parents_does_not_hang() {
        let ring = [
            process(4, Some(5), "a", None, 0.0),
            process(5, Some(4), "b", None, 0.0),
            process(6, Some(6), "c", None, 0.0),
        ];
        let rows = Rows {
            view: View::Tree,
            ..Rows::default()
        };
        assert_eq!(rows.list(&ring, Load::of).len(), 3);
    }

    #[test]
    fn sorts_and_steps() {
        let mut rows = Rows {
            view: View::List,
            sort: Sort::Name,
            ..Rows::default()
        };
        let sorted = list(&rows);
        assert_eq!(
            names(&sorted),
            ["lost", "nginx", "postgres", "systemd", "worker", "worker"]
        );
        rows.step(&sorted, 1);
        rows.step(&sorted, 100);
        assert_eq!(rows.place(&sorted), Some(5));
        rows.step(&[], -1);
        assert_eq!(rows.picked, None);
    }

    #[test]
    fn groups_have_names_for_people() {
        let name = |service: &str| {
            group_of(&Process {
                service: Some(service.into()),
                name: "bash".into(),
                ..Process::default()
            })
        };
        assert_eq!(name("nginx.service"), "nginx");
        assert_eq!(name("user@1000.service"), "bash");
        assert_eq!(
            name("systemd-coredump@20-8364-1652494.service"),
            "systemd-coredump"
        );
        assert_eq!(name("getty@tty1.service"), "getty@tty1");
        let container = |id: &str| {
            group_of(&Process {
                container: Some(id.into()),
                ..Process::default()
            })
        };
        assert_eq!(
            (container("4f1c9a02be77"), container("photos")),
            ("container 4f1c".into(), "photos".into())
        );
    }
}
