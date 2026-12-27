//! The processes as groups, as a tree or as a list. Every row has its own graphs.

use std::borrow::Cow;

use kit::Process;
use kit::rows::{Key, Load, Row, Rows, Sort, View};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick, VIEWS};
use crate::model::{CPU, DOWN, Gid, Kind, MEMORY, Model, READ, UP, Use, WRITE, add};
use crate::paint::*;
use crate::stage::{Head, figure_rows, lit, mood};
use crate::table::{self, Focus, Head as Column, Item, Of, Table};
use crate::words::{count, short, width};

/// What tells processes apart, as far as there is room.
pub const HEADS: [Column; 4] = [
    Column::new("pid", 7),
    Column::left("user", 9),
    Column::new("runs for", 8),
    Column::rest("command"),
];

/// The top of a page with a list: smaller, because the list is what counts. Returns the row below it,
/// and where the buttons of the page can stand.
pub fn top(buf: &mut Buffer, area: Rect, head: &Head, color: Rgb) -> (u16, (u16, u16)) {
    let rows = figure_rows(area, true);
    // One more row for the buttons.
    let has_row = area.width < 110 && rows == 3;
    let high = Head::height(rows) + u16::from(has_row);
    sky(
        buf,
        Rect {
            height: high,
            ..area
        },
        lit(color),
        mix(GROUND, color, 0.12),
    );
    head.draw(buf, area, rows, color);
    let y = area.y + high;
    if has_row {
        return (y, (area.x + 2, y - 1));
    }
    // To the right of the figures, in the last row of them.
    let x = area.x + 2 + figure_width(head, rows) + 3;
    (y, (x, area.y + rows))
}

fn figure_width(head: &Head, rows: u16) -> u16 {
    let mut scratch = Buffer::empty(Rect::new(0, 0, 200, rows));
    figures(&mut scratch, 0, 0, rows, &head.number, HIGH) + 1
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let mood = mood(app, Page::Processes);
    let processes = &app.model.now.processes;
    let busy = processes
        .iter()
        .filter(|process| process.cpu >= 1.0)
        .count();
    let head = Head {
        number: processes.len().to_string(),
        unit: "",
        title: "Processes".into(),
        about: format!("{busy} at work, {}", order_words(app.rows.sort)),
        says: vec![(says(app), TEXT)],
        facts: Vec::new(),
    };
    let (y, (x, row)) = top(buf, area, &head, mood);
    let mut x = x;
    for (view, key, name) in VIEWS {
        let is_on = view == app.rows.view;
        let spot = button(buf, x, row, &format!("{key} {name}"), is_on, mood);
        app.hit(spot, Hit::View(view));
        x = spot.right() + 1;
    }
    app.shown = list(app, &app.rows, |_| true);
    if app.rows.view != View::List {
        x = fold_button(app, buf, x + 1, row, mood);
    }
    find_button(app, buf, x + 1, row, area, mood);

    let items: Vec<Item> = app.shown.iter().map(|row| item(app, row)).collect();
    let title = match app.rows.view {
        View::Groups => "GROUPS",
        View::Tree => "TREE",
        View::List => "LIST",
    };
    let table = Table {
        title,
        note: "",
        heads: &HEADS,
        items: &items,
        focus: Focus::Both,
        // In a middle window the number of the process has room too.
        least: match area.width {
            150.. => 60,
            100.. => 10,
            _ => 0,
        },
        mood,
    };
    let list = Rect {
        y,
        height: area.bottom() - y,
        ..area
    };
    let each = if (list.height - 1) / 2 > items.len() as u16 {
        2
    } else {
        1
    };
    table::live(app, buf, list, &table, each);
    nothing(app, buf, list, items.is_empty());
}

/// A sentence about the kinds of programs.
fn says(app: &App) -> String {
    let of = |kind: Kind| {
        let programs = app.model.programs.iter();
        let own =
            programs.filter(|one| !one.pids.is_empty() && app.model.groups[one.id].kind == kind);
        own.count()
    };
    let parts = [
        (of(Kind::Service), "service", "services"),
        (of(Kind::Container), "container", "containers"),
        (of(Kind::Program), "other program", "other programs"),
    ];
    let parts: Vec<String> = parts
        .into_iter()
        .filter(|part| part.0 > 0)
        .map(|(number, one, many)| count(number, one, many))
        .collect();
    format!("They belong to {}.", parts.join(", "))
}

/// Says that a search found nothing.
pub fn nothing(app: &App, buf: &mut Buffer, list: Rect, is_empty: bool) {
    if is_empty && list.height > 2 {
        let text = if app.rows.filter.is_empty() {
            "There is nothing here."
        } else {
            "Nothing has this name. Esc shows everything again."
        };
        put(buf, list.x + 2, list.y + 2, list.width - 4, text, TEXT);
    }
}

pub fn fold_button(app: &mut App, buf: &mut Buffer, x: u16, y: u16, mood: Rgb) -> u16 {
    let text = if app.is_all_folded() {
        "a unfold all"
    } else {
        "a fold all"
    };
    let spot = button(buf, x, y, text, false, mood);
    app.hit(spot, Hit::FoldAll);
    spot.right()
}

/// The search, or what the list is limited to. A click on that shows everything again.
pub fn find_button(app: &mut App, buf: &mut Buffer, x: u16, y: u16, area: Rect, mood: Rgb) {
    use ratatui::crossterm::event::KeyCode;
    let filter = app.rows.filter.clone();
    let is_on = !filter.is_empty() && !app.is_typing;
    let text = if is_on {
        format!("/ {filter}")
    } else {
        "/ find".into()
    };
    if x + width(&text) + 2 < area.right() {
        let spot = button(buf, x, y, &text, is_on, mood);
        app.hit(spot, Hit::Key(KeyCode::Char('/')));
    }
}

pub fn order_words(sort: Sort) -> &'static str {
    match sort {
        Sort::Cpu => "most cpu first",
        Sort::Memory => "most memory first",
        Sort::Disk => "most disk first",
        Sort::Network => "most network first",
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

/// One row for each program, for the stages of the parts.
pub fn groups(app: &App, sort: Sort) -> Vec<Row> {
    let mut rows = Rows::default();
    rows.sort = sort;
    let open = rows.list(&app.model.now.processes, |process| {
        load(&app.model, process.pid)
    });
    rows.toggle_all(&open);
    let all = rows.list(&app.model.now.processes, |process| {
        load(&app.model, process.pid)
    });
    all.into_iter()
        .map(|row| match row.key {
            // A program with one process goes by its program too.
            Key::Process(_) => Row {
                key: Key::Group(row.group.clone()),
                ..row
            },
            Key::Group(_) => row,
        })
        .collect()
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
        if row.pids.len() > 1 {
            item.note = format!("×{}", row.pids.len());
        }
        if let Some(id) = group {
            item.of = Of::Group(id);
            let what = about(app, id, row.pids.len());
            item.about.clone_from(&what);
            item.cells = vec![String::new(), String::new(), String::new(), what];
            if app.page != Page::Processes && app.look.is_none() {
                item.cells.drain(..3);
            }
        }
        return item;
    };
    let is_tree = app.rows.view == View::Tree;
    item.before = if is_tree {
        row.branch.clone()
    } else {
        "  ".repeat(row.depth)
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
    item.about = match group {
        // The number and the user stand in columns of their own there.
        Some(id)
            if app.page == Page::Processes && app.look.is_none() && row.depth == 0 && !is_tree =>
        {
            about(app, id, 1)
        }
        _ => format!("process {pid}, {}", process.user),
    };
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
