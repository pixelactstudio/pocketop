//! The processes as groups, as a tree or as a list, and the words about what is picked on any page.

use std::borrow::Cow;

use kit::Process;
use kit::rows::{Key, Load, Row, Rows, Sort, View};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick, VIEWS};
use crate::layers::What;
use crate::lists;
use crate::model::{Gid, Kind, Model, Use, add};
use crate::paint::*;
use crate::table::{self, Head, Lanes, Line, Table};
use crate::words::{bytes, count, percent, short};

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

/// Cells for [`HEADS`]. In a middle window at least the number of the process has room.
pub fn room_for_heads(width: u16) -> u16 {
    match width {
        160.. => 66,
        125.. => 10,
        _ => 0,
    }
}

/// The line under the pages: what one can choose here.
pub fn tools(app: &mut App, buf: &mut Buffer, line: Rect) {
    let mut x = line.x;
    for (view, key, name) in VIEWS {
        let is_on = view == app.rows.view;
        let spot = button(buf, x, line.y, &format!("{key}  {name}"), is_on);
        app.hit(spot, Hit::View(view));
        x = spot.right();
    }
    if app.rows.view != View::List {
        x = fold_button(app, buf, x + 2, line.y);
    }
    let number = count(app.model.now.processes.len(), "process", "processes");
    let room = |x: u16| line.right().saturating_sub(x);
    x = bold(buf, x + 3, line.y, room(x + 3), &number, HIGH);
    let order = format!(", {}", order_words(app.rows.sort));
    x = put(buf, x, line.y, room(x), &order, TEXT);
    filter_words(app, buf, x + 3, line);
}

pub fn fold_button(app: &mut App, buf: &mut Buffer, x: u16, y: u16) -> u16 {
    let text = if app.is_all_folded() {
        "a  unfold all"
    } else {
        "a  fold all"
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
        Sort::Cpu => "most CPU first",
        Sort::Memory => "most memory first",
        Sort::Disk => "most disk first",
        Sort::Network => "most network first",
        Sort::Name => "by name",
    }
}

/// How a process compares to others: on average over the graphs, so that the order is calm.
pub fn load(used: &Use) -> Load {
    Load {
        cpu: What::Cpu.of(used),
        memory: What::Memory.of(used),
        disk: What::Disk.of(used),
        network: What::Network.of(used),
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
    rows.list(&all, |process| load(&model.long_of(process.pid)))
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    app.shown = list(app, &app.rows, |_| true);
    let lines: Vec<Line> = app.shown.iter().map(|row| line(app, row)).collect();
    let title = match app.rows.view {
        View::Groups => "GROUPS",
        View::Tree => "TREE",
        View::List => "LIST",
    };
    let table = Table {
        title,
        heads: &HEADS,
        lines: &lines,
        least: room_for_heads(body.width),
        each: 1,
        is_stacked: false,
    };
    // Groups open and close all the time, so this list always has the whole page.
    table::page(app, buf, body, &table, usize::MAX);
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
pub fn line(app: &App, row: &Row) -> Line {
    let model = &app.model;
    let group = model.id(&row.group);
    let mut line = Line::new(Pick::Row(row.key.clone()), &row.name);
    (line.group, line.arrow) = (group, row.fold);
    line.used = Some(recent(model, &row.pids));
    line.is_faint = !row.fits;
    line.lanes = Lanes::Processes(row.pids.clone());
    let Key::Process(pid) = row.key else {
        line.note = format!("×{}", row.pids.len());
        if let Some(id) = group {
            line.lanes = Lanes::Group(id);
            let empty = [String::new(), String::new(), String::new()];
            line.cells = empty.into_iter().chain([what_it_is(app, id)]).collect();
        }
        return line;
    };
    let is_tree = app.rows.view == View::Tree;
    line.before = if is_tree {
        format!(" {}", row.branch)
    } else {
        let is_list = app.rows.view == View::List;
        // All names start at the same place, also where nothing folds.
        " ".repeat(row.depth * 2 + if is_list { 1 } else { 3 })
    };
    line.is_head = row.depth == 0 || is_tree;
    let Some(process) = model.known(pid) else {
        return line;
    };
    if row.pids.len() > 1 {
        line.note = format!("+{}", row.pids.len() - 1);
    } else if process.name != row.name {
        line.note.clone_from(&process.name);
    } else if app.rows.view == View::List && row.group != row.name {
        // The color says who a process belongs to, so it is on its name here.
        line.note.clone_from(&row.group);
    }
    if model.process(pid).is_none() {
        line.note = "ended".into();
        (line.used, line.is_faint) = (None, true);
    }
    line.cells = cells(app, process);
    line
}

/// The words of the last columns for a process.
fn cells(app: &App, process: &Process) -> Vec<String> {
    let age = app.model.now.time / 1000 - process.started as i64;
    vec![
        process.pid.to_string(),
        process.user.clone(),
        short(age),
        process.command.clone(),
    ]
}

/// Such as `service, 3 processes`.
pub fn kind_of(app: &App, id: Gid) -> String {
    let kind = app.model.groups[id].kind.word();
    let program = app.model.program(id);
    match program.map_or(0, |program| program.pids.len()) {
        0 => format!("{kind}, ended"),
        1 => kind.into(),
        number => format!("{kind}, {number} processes"),
    }
}

/// What a group is, as well as the system knows it.
fn what_it_is(app: &App, id: Gid) -> String {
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
    kind_of(app, id)
}

/// What is picked: its name with its color, and all that is known about it in one line.
pub fn more(app: &App) -> Option<(String, Rgb, String)> {
    let model = &app.model;
    let now = model.now.time / 1000;
    let of_process = |process: &Process| {
        let group = model.id_of(process).map(|id| &model.groups[id]);
        let color = group.map_or(HIGH, |group| name(group.hue));
        let age = short(now - process.started as i64);
        let state = if model.process(process.pid).is_some() {
            format!("runs for {age}")
        } else {
            "ended".into()
        };
        let part = group.filter(|group| *group.name != *process.name);
        let part = part.map_or(String::new(), |group| format!(" of {}", group.name));
        let (pid, user, command) = (process.pid, &process.user, &process.command);
        let text = format!("process {pid}{part}, {user}, {state}: {command}");
        (process.name.clone(), color, text)
    };
    match app.picked.as_ref()? {
        Pick::Row(Key::Process(pid)) => model.known(*pid).map(of_process),
        Pick::Row(Key::Group(group)) => {
            let id = model.id(group)?;
            let mut text = what_it_is(app, id);
            if let Some(program) = model.program(id) {
                let (cpu, memory) = (What::Cpu.of(&program.long), What::Memory.of(&program.long));
                let (cpu, memory) = (percent(cpu), bytes(memory));
                text = format!("{text}, on average {cpu} of the CPU and {memory}");
            }
            Some((group.clone(), name(model.groups[id].hue), text))
        }
        Pick::Service(full) => {
            let service = model.now.services.iter().find(|one| one.name == *full)?;
            let state = lists::state_since(service, now).unwrap_or_default();
            let restarts = service.restarts.filter(|times| *times > 0);
            let restarts = restarts.map_or(String::new(), |times| {
                let times = count(times as usize, "time", "times");
                format!(", started again {times}")
            });
            let color = app.lit().map_or(HIGH, |id| name(model.groups[id].hue));
            let text = format!("{state}{restarts}: {}", service.description);
            Some((lists::unit(full).into(), color, text))
        }
        Pick::Container(name) => {
            let container = model.now.containers.iter().find(|one| one.name == *name)?;
            let text = format!("{}, {}", container.status.to_lowercase(), container.image);
            Some((name.clone(), HIGH, text))
        }
        Pick::Port(port) => {
            let title = format!("{} {}", port.protocol, port.port);
            let process = port.pid.and_then(|pid| model.known(pid));
            let text = match process.map(of_process) {
                Some((name, _, text)) => format!("{name}, {text}"),
                None => "Only an administrator can see whose it is.".into(),
            };
            Some((title, HIGH, text))
        }
        _ => None,
    }
}
