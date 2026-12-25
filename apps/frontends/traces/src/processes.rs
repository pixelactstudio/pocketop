//! The processes as groups, as a tree or as a list. Every row has its own graphs.

use std::borrow::Cow;

use kit::Process;
use kit::rows::{Key, Load, Row, Rows, Sort, View};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick, VIEWS};
use crate::model::{CPU, DOWN, Gid, Kind, MEMORY, Model, READ, UP, Use, WRITE, add};
use crate::paint::*;
use crate::pair;
use crate::table::{self, Head, Item, Of, Table};
use crate::words::{count, short};

/// What tells processes apart, as far as there is room.
pub const HEADS: [Head; 4] = [
    Head {
        text: "pid",
        width: 7,
        is_right: true,
    },
    Head {
        text: "user",
        width: 9,
        is_right: false,
    },
    Head {
        text: "runs for",
        width: 8,
        is_right: true,
    },
    Head {
        text: "command",
        width: 0,
        is_right: false,
    },
];

/// The line under the pages: what one can choose here.
pub fn tools(app: &mut App, buf: &mut Buffer, line: Rect) {
    let mut x = line.x;
    for (view, key, name) in VIEWS {
        let spot = button(
            buf,
            x,
            line.y,
            &format!("{key} {name}"),
            view == app.rows.view,
        );
        app.hit(spot, Hit::View(view));
        x = spot.right() + 1;
    }
    if app.rows.view != View::List {
        x = fold_button(app, buf, x + 1, line.y);
    }
    let number = count(app.model.now.processes.len(), "process", "processes");
    let room = |x: u16| line.right().saturating_sub(x);
    x = bold(buf, x + 2, line.y, room(x + 2), &number, HIGH);
    let order = format!(", {}", order_words(app.rows.sort));
    x = put(buf, x, line.y, room(x), &order, TEXT);
    filter_words(app, buf, x + 3, line);
}

pub fn fold_button(app: &mut App, buf: &mut Buffer, x: u16, y: u16) -> u16 {
    let text = if app.is_all_folded() {
        "a unfold all"
    } else {
        "a fold all"
    };
    let spot = button(buf, x, y, text, false);
    app.hit(spot, Hit::FoldAll);
    spot.right()
}

/// What the list is limited to.
pub fn filter_words(app: &App, buf: &mut Buffer, x: u16, line: Rect) {
    if !app.rows.filter.is_empty() && !app.is_typing {
        let room = |x: u16| line.right().saturating_sub(x);
        let next = put(buf, x, line.y, room(x), "with ", DIM);
        bold(buf, next, line.y, room(next), &app.rows.filter, HIGH);
    }
}

pub fn order_words(sort: Sort) -> &'static str {
    match sort {
        Sort::Cpu => "most cpu in 4 min",
        Sort::Memory => "most memory",
        Sort::Disk => "most disk in 4 min",
        Sort::Network => "most net in 4 min",
        Sort::Name => "by name",
    }
}

/// How a process compares to others: on average over the graphs, so that the order is calm.
fn load(model: &Model, pid: u32) -> Load {
    let used = model.long_of(pid);
    Load {
        cpu: used[CPU],
        memory: used[MEMORY],
        disk: used[READ] + used[WRITE],
        network: used[DOWN] + used[UP],
    }
}

/// The rows of a page. The filter and the order are the same on all pages.
pub fn list(app: &App, rows: &Rows, of: impl Fn(&Process) -> bool) -> Vec<Row> {
    let model = &app.model;
    let mut all: Cow<[Process]> = Cow::Borrowed(&model.now.processes);
    let ended = model.ended();
    if !ended.is_empty() {
        all.to_mut().extend(ended);
    }
    if !all.iter().all(&of) {
        all.to_mut().retain(of);
    }
    rows.list(&all, |process| load(model, process.pid))
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    app.shown = list(app, &app.rows, |_| true);
    let items: Vec<Item> = app.shown.iter().map(|row| item(app, row)).collect();
    let title = match app.rows.view {
        View::Groups => "GROUPS",
        View::Tree => "TREE",
        View::List => "LIST",
    };
    // In a middle window the number of the process has room too.
    let least = match body.width {
        160.. => 70,
        125.. => 10,
        96.. => 8,
        _ => 0,
    };
    let table = Table {
        title,
        heads: &HEADS,
        items: &items,
        least,
    };
    // Who searches wants to see the lines of what was found.
    let mut all: Vec<Gid> = if app.rows.filter.trim().is_empty() {
        app.model.programs.iter().map(|one| one.id).collect()
    } else {
        items
            .iter()
            .filter(|item| !item.is_faint)
            .filter_map(|item| item.group)
            .collect()
    };
    all.sort_unstable();
    all.dedup();
    let least = pair::least(body);
    let rows = if least == 0 {
        0
    } else {
        // A short list leaves more of the page to them. In steps, so that it does not move with every
        // process that comes or goes.
        let left = body.height.saturating_sub(items.len() as u16 + 1);
        (left / 4 * 4).clamp(least, body.height - 6)
    };
    under_pair(app, buf, body, rows, all, &table, 1);
}

/// A list, and over it so many rows with the graphs of its programs.
pub fn under_pair(
    app: &mut App,
    buf: &mut Buffer,
    body: Rect,
    rows: u16,
    all: Vec<Gid>,
    table: &Table,
    each: u16,
) {
    let top = Rect {
        height: rows,
        ..body
    };
    let whose = pair::whose(app, all);
    pair::draw(app, buf, top, &whose);
    let list = Rect {
        y: top.bottom(),
        height: body.height - rows,
        ..body
    };
    table::live(app, buf, list, table, each);
}

/// What several processes used in the last seconds.
pub fn recent(model: &Model, pids: &[u32]) -> Use {
    let mut sum = Use::default();
    for pid in pids {
        add(&mut sum, &model.recent_of(*pid), 1.0);
    }
    sum
}

/// A group or a process as a row of the table.
pub fn item(app: &App, row: &Row) -> Item {
    let model = &app.model;
    let group = model.id(&row.group);
    let mut item = Item::new(Pick::Row(row.key.clone()), &row.name);
    (item.group, item.arrow) = (group, row.fold);
    item.used = Some(recent(model, &row.pids));
    item.is_faint = !row.fits;
    item.of = Of::Processes(row.pids.clone());
    let Key::Process(pid) = row.key else {
        item.note = format!("×{}", row.pids.len());
        if let Some(id) = group {
            item.of = Of::Group(id);
            let empty = [String::new(), String::new(), String::new()];
            item.cells = empty
                .into_iter()
                .chain([about(app, id, row.pids.len())])
                .collect();
        }
        return item;
    };
    let is_tree = app.rows.view == View::Tree;
    item.before = if is_tree {
        format!(" {}", row.branch)
    } else {
        let is_list = app.rows.view == View::List;
        " ".repeat(row.depth * 2 + if is_list { 1 } else { 2 })
    };
    item.is_head = row.depth == 0 || is_tree;
    let Some(process) = model.known(pid) else {
        return item;
    };
    if row.pids.len() > 1 {
        item.note = format!("+{}", row.pids.len() - 1);
    } else if process.name != row.name {
        item.note.clone_from(&process.name);
    } else if app.rows.view == View::List && row.group != row.name {
        // The color says who a process belongs to, so it is on its name here.
        item.note.clone_from(&row.group);
    }
    if model.process(pid).is_none() {
        item.note = "ended".into();
        (item.used, item.is_faint) = (None, true);
    }
    item.cells = cells(app, process);
    item.about = format!("process {pid}, {}", process.user);
    item
}

/// The words of the last columns for a process.
pub fn cells(app: &App, process: &Process) -> Vec<String> {
    let age = app.model.now.time / 1000 - process.started as i64;
    vec![
        process.pid.to_string(),
        process.user.clone(),
        short(age),
        process.command.clone(),
    ]
}

/// What a group is.
pub fn about(app: &App, id: Gid, number: usize) -> String {
    let group = &app.model.groups[id];
    let service = app.service_of(id);
    if let Some(service) = service.filter(|service| !service.description.is_empty()) {
        return format!("service: {}", service.description);
    }
    let mut containers = app.model.now.containers.iter();
    if group.kind == Kind::Container
        && let Some(container) = containers.find(|one| *one.name == *group.name)
    {
        return format!("container: {}", container.image);
    }
    let number = count(number, "process", "processes");
    format!("{}, {number}", group.kind.word())
}
