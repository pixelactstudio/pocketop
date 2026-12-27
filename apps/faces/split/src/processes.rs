//! All processes, as groups, as a tree or as a list, with the picked one seen closely beside them.

use std::collections::HashSet;

use kit::Process;
use kit::rows::{self, Key, Load, Rows, View};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Sort};
use crate::close;
use crate::model::{Gid, Use, add};
use crate::overview::kind;
use crate::paint::*;
use crate::parts::*;
use crate::table::{Entry, More, Of};
use crate::time::ago;

/// How far processes stand below the name of their group.
const INSIDE: &str = "      ";

pub const VIEWS: [(View, char, &str); 3] = [
    (View::Groups, 'g', "groups"),
    (View::Tree, 't', "tree"),
    (View::List, 'l', "list"),
];

pub const COLUMNS: [More; 2] = [
    More {
        head: "pid",
        width: 9,
        is_left: false,
    },
    More {
        head: "runs for",
        width: 10,
        is_left: false,
    },
];

/// The line under the pages: what one can choose here.
pub fn tools(app: &mut App, buf: &mut Buffer, row: Rect) {
    let views = VIEWS.map(|(view, key, name)| {
        let text = format!("{key} {name}");
        (text, view == app.rows.view, Hit::View(view))
    });
    let mut x = choice(app, buf, row.x, row.y, views.into()) + 2;
    if app.rows.view != View::List {
        let text = if app.rows.is_all_folded(&app.list) {
            "unfold all"
        } else {
            "fold all"
        };
        x = button(app, buf, x, row.y, "a", text, Hit::FoldAll) + 2;
    }
    x = sort_button(app, buf, x, row.y) + 2;
    let count = format!("{} processes", app.model.now.processes.len());
    if x + width(&count) <= row.right() {
        x = bold(buf, x, row.y, 20, &count, HIGH);
    }
    filter_text(app, buf, x + 1, row);
}

/// How the list is sorted. A click takes the next way.
pub fn sort_button(app: &mut App, buf: &mut Buffer, x: u16, y: u16) -> u16 {
    let text = match app.sort {
        Sort::Weight => "heaviest first".into(),
        Sort::Name => "by name".into(),
        Sort::By(what) => format!("most {}", what.word()),
    };
    button(app, buf, x, y, "s", &text, Hit::NextSort)
}

/// What the lists are filtered by.
pub fn filter_text(app: &App, buf: &mut Buffer, x: u16, row: Rect) {
    if !app.rows.filter.is_empty() && !app.is_typing && x < row.right() {
        let next = put(buf, x, row.y, row.right() - x, "with ", DIM);
        let room = row.right().saturating_sub(next);
        bold(buf, next, row.y, room, &app.rows.filter, HIGH);
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let view = app.rows.view;
    let rows = list(app, view, |_| true);
    let list = rows.iter().map(|row| entry(app, row, view)).collect();
    app.show(rows);
    let count = match body.width {
        0..100 => 0,
        100..120 => 1,
        _ => 2,
    };
    let page = close::List {
        title: ["GROUPS", "TREE", "LIST"][view as usize],
        more: &COLUMNS[..count],
        list,
        // High rows would tear the branches of the tree apart.
        can_grow: view != View::Tree,
        rest: 0,
    };
    page.draw(app, buf, body, |_, _, _| {});
}

/// The rows of a view, in the order that the person has chosen.
pub fn list(app: &App, view: View, is_wanted: impl Fn(&Process) -> bool) -> Vec<rows::Row> {
    let model = &app.model;
    let running = model.now.processes.iter();
    let gone = ended(app);
    let all: Vec<Process> = running
        .chain(gone.iter().map(|pid| &model.seen[pid].process))
        .filter(|process| is_wanted(process))
        .cloned()
        .collect();
    let mut rows: Rows = app.rows.clone();
    rows.view = view;
    rows.sort = if app.sort == Sort::Name {
        rows::Sort::Name
    } else {
        rows::Sort::Cpu
    };
    // Its order is that of one number, so it gets the one that the person wants to sort by.
    rows.list(&all, |process| {
        let long = model.used(process.pid).1;
        let cpu = match app.sort {
            Sort::By(what) => what.of(&long),
            _ => model.weight(&long) * 1000.0,
        };
        Load {
            cpu,
            ..Load::default()
        }
    })
}

/// Processes that ended, but had so much work that they still stand out in the graphs.
fn ended(app: &App) -> Vec<u32> {
    let running: HashSet<u32> = app.model.now.processes.iter().map(|p| p.pid).collect();
    let gone = app.model.seen.keys().filter(|pid| !running.contains(pid));
    let work = |pid: &u32| (*pid, app.model.used(*pid).1[0]);
    let mut all: Vec<(u32, f64)> = gone.map(work).filter(|one| one.1 > 0.12).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.into_iter().take(8).map(|one| one.0).collect()
}

/// How a row looks in the table.
pub fn entry(app: &App, row: &rows::Row, view: View) -> Entry {
    let model = &app.model;
    let group = model.by_name(&row.group);
    let running = row.pids.iter().filter(|pid| model.process(**pid).is_some());
    let running = running.count();
    let base = Entry {
        group,
        fold: row.fold,
        ..Entry::new(row.key.clone(), &row.name)
    };
    let Key::Process(pid) = row.key else {
        let id = group.unwrap_or_default();
        return Entry {
            note: format!("×{running}"),
            about: vec![kind(app, id).into()],
            now: model.row(id).map(|row| row.now),
            of: Of::Program(id),
            is_strong: true,
            more: vec![String::new(); 2],
            ..base
        };
    };
    let process = model.seen.get(&pid).map(|seen| &seen.process);
    let own_name = process.map_or("", |process| &process.name);
    let hidden = row.pids.len() - 1;
    let note = match view {
        // A group of one is its process, and has the name of the group.
        _ if hidden > 0 => format!("+{hidden}"),
        View::Groups if row.name != own_name => own_name.into(),
        View::List if row.group != row.name => row.group.clone(),
        _ => String::new(),
    };
    Entry {
        before: match view {
            View::Groups if row.depth > 0 => INSIDE.into(),
            View::Tree => narrow(&row.branch),
            _ => String::new(),
        },
        note,
        about: process
            .map(|process| process.command.clone())
            .into_iter()
            .collect(),
        now: (running > 0).then(|| now_of(app, &row.pids)),
        of: Of::Processes(row.pids.clone()),
        is_strong: view == View::Groups && row.depth == 0,
        is_faint: running == 0 || !row.fits,
        more: more_of(app, pid),
        ..base
    }
}

/// A process below others that it belongs with.
pub fn single(app: &App, pid: u32, group: Gid) -> Entry {
    let process = app.model.seen.get(&pid).map(|seen| &seen.process);
    let name = process.map_or("", |process| &process.name);
    Entry {
        group: Some(group),
        now: Some(now_of(app, &[pid])),
        of: Of::Processes(vec![pid]),
        about: process
            .map(|process| process.command.clone())
            .into_iter()
            .collect(),
        more: more_of(app, pid),
        ..Entry::new(Key::Process(pid), name)
    }
}

fn now_of(app: &App, pids: &[u32]) -> Use {
    let mut sum = Use::default();
    for pid in pids {
        add(&mut sum, &app.model.used(*pid).0, 1.0);
    }
    sum
}

/// The columns of a process that are not graphs.
fn more_of(app: &App, pid: u32) -> Vec<String> {
    let since = app.model.process(pid).map(|process| {
        let seconds = app.model.now.time / 1000 - process.started as i64;
        ago(seconds)
    });
    vec![pid.to_string(), since.unwrap_or_default()]
}

/// Branches of the tree with two cells for each step. Of a very deep one, only the end is shown.
fn narrow(branch: &str) -> String {
    const MOST: usize = 12;
    let letters: Vec<char> = branch.chars().collect();
    let steps: Vec<&[char]> = letters.chunks(3).collect();
    let cut = steps.len().saturating_sub(MOST / 2);
    let shown = steps[cut..].iter().flat_map(|step| step.iter().take(2));
    let start = if cut > 0 { "…" } else { "" };
    let end = if branch.is_empty() { "" } else { " " };
    format!("{start}{}{end}", shown.collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branches_are_narrow() {
        assert_eq!(narrow(""), "");
        assert_eq!(narrow("├─ "), "├─ ");
        assert_eq!(narrow("│     └─ "), "│   └─ ");
        assert_eq!(narrow(&format!("{}└─ ", "   ".repeat(9))), "…          └─ ");
    }
}
