//! The processes as groups, as a tree or as a list.

use std::borrow::Cow;

use kit::Process;
use kit::rows::{Key, Load, Row, Rows, View};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick, VIEWS};
use crate::home;
use crate::model::{CPU, DOWN, MEMORY, Model, READ, UP, Use, WRITE, Who, add};
use crate::paint::*;
use crate::parts::age;
use crate::table::{Head, Line, Source, Table};
use crate::words::{count, width};

const HEADS: [Head; 4] = [
    Head {
        text: "pid",
        width: 7,
        is_right: true,
    },
    Head {
        text: "user",
        width: 10,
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

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.shown = list(app, &app.rows, |_| true);
    let top = Rect { height: 1, ..area };
    fill(buf, top, HEAD);
    let x = views(app, buf, top);
    let number = count(app.model.now.processes.len(), "process", "processes");
    let legend = home::scale_width(area.width >= 100);
    if x + 3 + width(&number) + 3 + legend <= area.right() {
        put(buf, x + 2, area.y, width(&number), &number, TEXT);
    }
    if x + 2 + legend <= area.right() {
        home::scale(buf, area.right() - legend, area.y, area.width >= 100);
    }
    let shown = std::mem::take(&mut app.shown);
    let lines: Vec<Line> = shown.iter().map(|row| line(app, row)).collect();
    app.shown = shown;
    let lens = if area.height >= 30 { 4 } else { 0 };
    let body = Rect {
        y: area.y + 1,
        height: area.height - 1 - lens,
        ..area
    };
    let title = match app.rows.view {
        View::Groups => "programs",
        View::Tree => "who started whom",
        View::List => "all processes",
    };
    table(app, buf, body, title, &lines, &HEADS);
    if lens > 0 {
        let place = Rect {
            y: body.bottom() + 1,
            height: lens - 1,
            ..area
        };
        home::closer(app, buf, place);
    }
}

/// A list that has the page for itself. A short one has higher rows.
fn table(app: &mut App, buf: &mut Buffer, area: Rect, title: &str, lines: &[Line], heads: &[Head]) {
    fill(buf, area, LAND);
    Table::new(area, lines, heads, None).draw(app, buf, title, lines, 3);
    if lines.is_empty() {
        nothing(app, buf, area);
    }
}

/// Says why a list is empty.
pub fn nothing(app: &App, buf: &mut Buffer, area: Rect) {
    let text = if app.rows.filter.is_empty() {
        "There is nothing here.".into()
    } else {
        format!("Nothing here has “{}” in it.", app.rows.filter)
    };
    put(buf, area.x + 2, area.y + 2, area.width - 2, &text, TEXT);
}

/// The three ways to see the processes, and the button that folds all. Returns where they end.
fn views(app: &mut App, buf: &mut Buffer, area: Rect) -> u16 {
    let is_short = area.width < 100;
    let mut x = area.x + 1;
    for (view, key, name) in VIEWS {
        let text = if is_short {
            name.into()
        } else {
            format!("{key}  {name}")
        };
        let spot = button(buf, x, area.y, &text, view == app.rows.view);
        app.hit(spot, Hit::View(view));
        x = spot.right();
    }
    if app.rows.view == View::List {
        return x;
    }
    let text = if app.is_all_folded() {
        "a  open all"
    } else {
        "a  fold all"
    };
    let spot = button(buf, x + 1, area.y, text, false);
    app.hit(spot, Hit::Key(KeyCode::Char('a')));
    spot.right()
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

/// A group or a process as a row of the table.
pub fn line(app: &App, row: &Row) -> Line {
    let model = &app.model;
    let mut line = Line::new(Some(Pick::Row(row.key.clone())), &row.name);
    line.fold = row.fold;
    line.branch = row.branch.trim_end().into();
    if row.branch.is_empty() {
        line.depth = row.depth as u16;
    }
    let Key::Process(pid) = row.key else {
        // Those that ended are still in the list for a while, but no longer in the number.
        line.note = match row
            .pids
            .iter()
            .filter(|pid| model.process(**pid).is_some())
            .count()
        {
            0 => "ended".into(),
            number => format!("×{number}"),
        };
        if let Some(id) = model.id(&row.group) {
            line = line.using(&model.here.group(id));
            line.source = Source::Live(Who::Group(id));
            line.below = home::about(app, id);
            line.cells = vec![String::new(), String::new(), String::new()];
            line.cells.push(line.below.clone());
        }
        return line;
    };
    let mut used = Use::default();
    for pid in &row.pids {
        add(&mut used, &model.here.process(*pid), 1.0);
    }
    line = line.using(&used);
    line.source = if row.pids.len() > 1 {
        Source::Several(row.pids.clone())
    } else {
        Source::Live(Who::Process(pid))
    };
    let Some(process) = model.known(pid) else {
        return line;
    };
    if row.pids.len() > 1 {
        line.note = format!("+{}", row.pids.len() - 1);
    } else if process.name != row.name {
        line.note.clone_from(&process.name);
    } else if app.rows.view == View::List && row.group != row.name {
        line.note.clone_from(&row.group);
    }
    line.cells = vec![
        process.pid.to_string(),
        process.user.clone(),
        age(app, process.started),
        process.command.clone(),
    ];
    line.below = format!("process {pid}, as {}", process.user);
    if model.process(pid).is_none() {
        line.note = "ended".into();
        line.numbers = std::array::from_fn(|_| "·".into());
        line.work = 0.0;
    }
    line
}
