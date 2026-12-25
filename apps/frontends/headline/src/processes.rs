//! The processes as groups, as a tree or as a list.

use kit::Process;
use kit::rows::{self, Key, Load, View};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick, Sort};
use crate::grid::{Stack, inside};
use crate::look::{companions, rows_of_companions};
use crate::model::{Gid, Use, What, add};
use crate::paint::{HIGH, TEXT, bold, put};
use crate::shell;
use crate::table::{self, Line, Look, OF_PROCESSES, Table, Time};
use crate::words::{ago, count};

pub const VIEWS: [(View, char, &str); 3] = [
    (View::Groups, 'g', "groups"),
    (View::Tree, 't', "tree"),
    (View::List, 'l', "list"),
];

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool) {
    let mut processes = app.model.now.processes.clone();
    if app.processes.view != View::Tree {
        let ended = app.model.ended().into_iter();
        processes.extend(ended.filter_map(|pid| app.model.known(pid).cloned()));
    }
    let lines = lines(app, &processes);
    let mut stack = Stack::new(body, airy);
    let below = rows_of_companions(body);
    // One free row between what one can choose and the words over the columns.
    let gap = 1 + u16::from(airy);
    let mut height = stack.left() - below;
    if below > 0 {
        // What a short list does not need goes to the cards.
        height = height.min((lines.len() as u16).max(8) + gap + 1);
    }
    let area = stack.panel(buf, height);
    tools(
        app,
        buf,
        Rect {
            height: 1,
            ..inside(area)
        },
    );
    let rows = Rect {
        y: area.y + gap,
        height: area.height.saturating_sub(gap),
        ..area
    };
    let table = Table {
        names: 38,
        word: match app.processes.view {
            View::Groups => "group and process",
            View::Tree => "process and what it started",
            View::List => "process and its group",
        },
        columns: &OF_PROCESSES,
        time: Time::Live,
        lines: &lines,
        empty: "No process is known.",
    };
    table::draw(app, buf, rows, table);
    if below > 0 {
        companions(app, buf, &mut stack);
    }
}

/// What one can choose here, and how many there are.
fn tools(app: &mut App, buf: &mut Buffer, row: Rect) {
    let x = bold(buf, row.x, row.y, 12, "PROCESSES", HIGH) + 3;
    let views = VIEWS.map(|(view, key, name)| {
        let is_on = view == app.processes.view;
        (key, name, is_on, Hit::View(view))
    });
    let mut x = shell::choice(app, buf, x, row.y, &views) + 2;
    if app.processes.view != View::List {
        x = fold_all(app, buf, x, row.y) + 3;
    }
    if x + 40 < row.right() {
        let text = format!("{} run now", app.model.now.processes.len());
        let x = put(buf, x, row.y, 16, &text, TEXT);
        shell::found(app, buf, x + 2, row);
    }
}

/// The button that folds everything, or unfolds it. Returns where it ends.
pub fn fold_all(app: &mut App, buf: &mut Buffer, x: u16, y: u16) -> u16 {
    let text = if app.is_all_folded() {
        "unfold all"
    } else {
        "fold all"
    };
    shell::button(app, buf, x, y, "a", text, Hit::FoldAll)
}

/// The rows of these processes, with folding, in the order that the person wants. They stay known, so
/// that keys can fold them.
pub fn lines(app: &mut App, processes: &[Process]) -> Vec<Line> {
    let (sort, filter) = (app.sort, app.filter.clone());
    let folding = app.folding();
    folding.filter = filter;
    folding.sort = match sort {
        Sort::Weight | Sort::By(What::Cpu) => rows::Sort::Cpu,
        Sort::By(What::Memory) => rows::Sort::Memory,
        Sort::By(What::Disk) => rows::Sort::Disk,
        Sort::By(What::Network) => rows::Sort::Network,
        Sort::Name => rows::Sort::Name,
    };
    let folding = std::mem::take(folding);
    let model = &app.model;
    app.branches = folding.list(processes, |process| {
        let used = model.used_long(process.pid);
        Load {
            // What matters most takes the place of the processor. Only the order comes from here.
            cpu: match sort {
                Sort::Weight => model.weight(&used, &model.usual) * 1000.0,
                _ => used[0],
            },
            memory: used[1],
            disk: What::Disk.of(&used),
            network: What::Network.of(&used),
        }
    });
    let view = folding.view;
    let lines = app.branches.iter();
    let lines = lines.filter_map(|row| line(app, row, view)).collect();
    *app.folding() = folding;
    lines
}

fn line(app: &App, row: &rows::Row, view: View) -> Option<Line> {
    let model = &app.model;
    let id = model.by_name(&row.group)?;
    let mut now = Use::default();
    for pid in &row.pids {
        add(&mut now, &model.used(*pid), 1.0);
    }
    let pid = match row.key {
        Key::Process(pid) => pid,
        Key::Group(_) => {
            let running = row.pids.iter().filter(|pid| model.process(**pid).is_some());
            return Some(Line {
                fold: row.fold,
                note: count(running.count(), "process", "processes"),
                now: Some(now),
                look: Look::Head,
                ..Line::new(Pick::Group(id), Some(id), &row.name)
            });
        }
    };
    let mut line = single(app, pid, id);
    match view {
        View::Groups if row.depth == 0 => {
            // A group of one is its process.
            if line.name != row.name && line.look != Look::Faint {
                line.note = std::mem::take(&mut line.name);
            }
            if line.look != Look::Faint {
                line.look = Look::Head;
            }
            line.name.clone_from(&row.name);
            line.before = "  ".into();
        }
        View::Groups => {
            line.before = "    ".into();
            if line.look != Look::Faint {
                // Below the name of their group they need no color of their own.
                line.look = Look::Plain;
            }
        }
        View::List => {
            if line.note.is_empty() && line.name != row.group {
                line.note.clone_from(&row.group);
            }
        }
        View::Tree => {
            line.fold = row.fold;
            // A name without an arrow stands below the names, and not below the arrows.
            line.before = match row.fold {
                Some(_) => row.branch.clone(),
                None if row.branch.is_empty() => "  ".into(),
                None => format!("{}── ", row.branch.trim_end()),
            };
            if !row.fits {
                line.look = Look::Faint;
            }
            if row.fold == Some(true) {
                line.note = format!("and {} more", row.pids.len().saturating_sub(1));
                line.now = Some(now);
                line.pids.clone_from(&row.pids);
            }
        }
    }
    Some(line)
}

/// One process, with what tells it apart.
pub fn single(app: &App, pid: u32, group: Gid) -> Line {
    let model = &app.model;
    let mut line = Line {
        pids: vec![pid],
        ..Line::new(Pick::Process(pid), Some(group), "")
    };
    let is_running = model.process(pid).is_some();
    if let Some(process) = model.known(pid) {
        line.name.clone_from(&process.name);
        let age = if is_running {
            ago(model.now.time / 1000 - process.started as i64)
        } else {
            "ended".into()
        };
        let (user, command) = (process.user.clone(), process.command.clone());
        line.cells = vec![pid.to_string(), user, age, command];
    }
    if is_running {
        line.now = Some(model.used(pid));
    } else {
        line.look = Look::Faint;
        line.note = "ended".into();
    }
    line
}

/// The other processes of a group, in the order that the person wants.
pub fn beside(app: &App, group: Gid, own: Option<u32>) -> Vec<Line> {
    let model = &app.model;
    let mut pids = model.row(group).map_or(Vec::new(), |row| row.pids.clone());
    pids.retain(|pid| Some(*pid) != own);
    let size = |pid: &u32| {
        let used = model.used_long(*pid);
        match app.sort {
            Sort::By(what) => what.of(&used),
            Sort::Weight => model.weight(&used, &model.usual),
            Sort::Name => 0.0,
        }
    };
    let name = |pid: &u32| model.known(*pid).map(|process| process.name.to_lowercase());
    pids.sort_by(|a, b| {
        size(b)
            .total_cmp(&size(a))
            .then_with(|| name(a).cmp(&name(b)))
            .then(a.cmp(b))
    });
    pids.into_iter()
        .map(|pid| single(app, pid, group))
        .collect()
}
