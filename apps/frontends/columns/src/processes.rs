//! The processes as groups, as a tree or as a list, and what all pages with lists have in common.

use std::borrow::Cow;

use kit::Process;
use kit::rows::{Key, Load, Row, Rows, View};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::about;
use crate::app::{App, Hit, Pick, VIEWS};
use crate::graph;
use crate::grid::{Grid, TALL};
use crate::head::{self, Corner, Plan};
use crate::model::{self, CPU, Column, DOWN, Gid, Kind, MEMORY, Model, READ, UP, Use, WRITE, add};
use crate::paint::*;
use crate::parts;
use crate::scene::Scene;
use crate::table::{Full, Head, Lanes, Line, Measure, Table, Words};
use crate::words::{count, short, width};

/// The head of a page with a list: small graphs, and beside them words about the row that is picked.
pub struct Frame {
    pub grid: Grid,
    pub scene: Scene,
    /// The rows below the head.
    pub body: Rect,
    /// The corner over the names.
    pub corner: Rect,
    pub is_tall: bool,
    graphs: (u16, u16),
}

impl Frame {
    /// Where the list has only `rows`, the graphs take what it leaves.
    pub fn new(app: &mut App, buf: &mut Buffer, area: Rect, rows: usize) -> Self {
        let grid = Grid::words(area);
        let scene = Scene::live(&app.model, app.cursor, grid.lane());
        app.column = scene.step as i64;
        let least = match area.height {
            0..30 => 0,
            30..44 => 3,
            44..60 => 5,
            _ => 8,
        };
        // Lower pages leave a little room below a short list, which can grow.
        let others = if area.height >= TALL { 5 } else { 8 };
        let left = area.height.saturating_sub(rows.min(500) as u16 + others);
        let plan = Plan {
            is_large: area.height >= 44 && grid.lane() >= 20,
            graph: if least == 0 {
                0
            } else {
                left.min(area.height * 2 / 5).max(least)
            },
        };
        let top = area.y + 1;
        let rows = if plan.graph == 0 {
            plan.figures()
        } else {
            plan.rows()
        };
        grid.rules(buf, area.y, area.bottom());
        let host = app.extra().status.host_name.clone();
        head::top(app, buf, &grid, area.y, &host);
        head::draw(app, buf, &grid, top, plan, &scene);
        let mut corner = Rect::new(grid.x, top, grid.names, rows);
        // The corner has room for all cores too: below the words, or at their side.
        let cores = app.model.cores;
        let below = Rect::new(grid.x, top + 8, grid.names, rows.saturating_sub(9));
        let beside = Rect::new(grid.end().saturating_sub(44), top + 1, 44, rows - 1);
        let fits = |area: Rect| parts::core_rows(cores, area.width, area.height).is_some();
        let spot = if below.height >= 3 && fits(below) {
            corner.height = 6;
            Some(below)
        } else if grid.names >= 90 && beside.height >= 3 && fits(beside) {
            corner.width -= 48;
            Some(beside)
        } else {
            None
        };
        if let Some(area) = spot {
            let line = Rect::new(area.x - 1, area.y - 1, area.width + 2, 1);
            fill(buf, line, HEAD);
            let text = count(cores, "CORE", "CORES");
            bold(buf, area.x, line.y, area.width, &text, HIGH);
            parts::large_cores(buf, area, &scene);
        }
        let y = top + rows;
        // The row of time does not fit into the lowest window.
        let from = top + plan.figures();
        Self {
            body: Rect {
                y,
                height: area.bottom().saturating_sub(y),
                ..area
            },
            corner,
            is_tall: area.height >= TALL,
            graphs: (from, from + plan.graph),
            grid,
            scene,
        }
    }

    pub fn table<'a>(&'a self, words: &'a Words, has_peaks: bool) -> Table<'a> {
        Table {
            grid: &self.grid,
            words,
            scene: &self.scene,
            full: Full::new(&self.scene),
            measure: Measure::Rate,
            has_peaks,
        }
    }

    /// The cursor lies over the graphs of the head and over those of all rows.
    pub fn glow(&self, buf: &mut Buffer, bottom: u16) {
        for column in self.grid.columns.iter().filter(|one| one.is_wide()) {
            graph::glow(buf, &self.scene, column.x, self.graphs.0, self.graphs.1);
            graph::glow(buf, &self.scene, column.x, self.body.y + 1, bottom);
        }
    }
}

/// What tells processes apart, as far as there is room.
pub fn heads(grid: &Grid) -> Vec<Head> {
    let head = |text, width, is_right| Head {
        text,
        width,
        is_right,
    };
    let mut all = vec![head("pid", 7, true)];
    if grid.names >= 44 {
        all.push(head("user", 8, false));
    }
    if grid.names >= 60 {
        all.push(head("runs for", 8, true));
        all.push(head("command", 0, false));
    }
    all
}

/// Cells for the names, when words follow them: as many as they need, up to a limit.
pub fn names<'a>(grid: &Grid, lines: impl Iterator<Item = &'a Line>) -> u16 {
    let long = |line: &Line| {
        let number = if line.number.is_some() { 7 } else { 0 };
        width(&line.before) + number + width(&line.name) + 3
    };
    let long = lines.map(long).max().unwrap_or(0);
    long.clamp(16, most_for_names(grid))
}

fn most_for_names(grid: &Grid) -> u16 {
    if grid.names >= 90 { 38 } else { 30 }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.shown = list(app, &app.rows, |_| true);
    if app.rows.view == View::Groups {
        add_branches(&mut app.shown);
    }
    let frame = Frame::new(app, buf, area, usize::MAX);
    let mut corner = Corner::new(frame.corner);
    if let Some(y) = corner.row() {
        views(app, buf, corner.area, y);
    }
    if corner.left() > 2 {
        corner.air();
    }
    about::draw(app, buf, &mut corner);

    // Their names change all the time, so this column does not follow them.
    let words = Words::new(
        &frame.grid,
        most_for_names(&frame.grid),
        &heads(&frame.grid),
    );
    let table = frame.table(&words, false);
    let shown = std::mem::take(&mut app.shown);
    let here = &frame.scene.here;
    let lines: Vec<Line> = shown.iter().map(|row| line(app, row, here)).collect();
    app.shown = shown;
    let title = count(app.model.now.processes.len(), "PROCESS", "PROCESSES");
    table.head(app, buf, frame.body.y, &title);
    let rows = frame.body.height.saturating_sub(1);
    table.rows(app, buf, frame.body.y + 1, rows, &lines);
    if lines.is_empty() {
        nothing(app, buf, &frame);
    }
    frame.glow(buf, area.bottom());
}

/// Says why a list is empty.
pub fn nothing(app: &App, buf: &mut Buffer, frame: &Frame) {
    let text = if app.rows.filter.is_empty() {
        "There is nothing here.".into()
    } else {
        format!("Nothing here has “{}” in it.", app.rows.filter)
    };
    let grid = &frame.grid;
    put(buf, grid.x, frame.body.y + 1, grid.names, &text, TEXT);
}

/// The three ways to see the processes, and the button that folds all.
fn views(app: &mut App, buf: &mut Buffer, area: Rect, y: u16) {
    let is_short = area.width < 44;
    let mut x = area.x;
    for (view, key, name) in VIEWS {
        let text = if is_short {
            name.into()
        } else {
            format!("{key}  {name}")
        };
        let spot = button(buf, x, y, &text, view == app.rows.view);
        app.hit(spot, Hit::View(view));
        x = spot.right();
    }
    if app.rows.view != View::List {
        fold_button(app, buf, x + 1, y, area.right());
    }
}

pub fn fold_button(app: &mut App, buf: &mut Buffer, x: u16, y: u16, end: u16) {
    let text = if app.is_all_folded() {
        "a  open all"
    } else {
        "a  close all"
    };
    if x + 14 <= end {
        let spot = button(buf, x, y, text, false);
        app.hit(spot, Hit::Key(KeyCode::Char('a')));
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

/// In a group, the branches show what belongs to it. A tree has its own.
pub fn add_branches(rows: &mut [Row]) {
    for at in 0..rows.len() {
        if rows[at].depth > 0 {
            let is_last = rows.get(at + 1).is_none_or(|next| next.depth == 0);
            rows[at].branch = if is_last { "└─" } else { "├─" }.into();
        }
    }
}

/// A group or a process as a row of the table. `here` has its numbers.
pub fn line(app: &App, row: &Row, here: &Column) -> Line {
    let model = &app.model;
    let group = model.id(&row.group);
    let mut line = Line::new(Some(Pick::Row(row.key.clone())), &row.name);
    (line.group, line.arrow) = (group, row.fold);
    line.is_faint = !row.fits;
    line.before = row.branch.trim_end().into();
    let Key::Process(pid) = row.key else {
        line.note = format!("×{}", row.pids.len());
        if let Some(id) = group {
            line.used = Some(here.group(id));
            line.lanes = Lanes::Group(id);
            line.cells = vec![String::new(), String::new(), String::new()];
            line.cells.push(kind_of(app, id, row.pids.len()));
        }
        return line;
    };
    let mut used = Use::default();
    for pid in &row.pids {
        add(&mut used, &here.process(*pid), 1.0);
    }
    line.used = Some(used);
    line.lanes = Lanes::Processes(row.pids.clone());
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
    let age = model.now.time / 1000 - process.started as i64;
    line.cells = vec![
        process.pid.to_string(),
        process.user.clone(),
        short(age),
        process.command.clone(),
    ];
    line
}

/// What a group is.
pub fn kind_of(app: &App, id: Gid, number: usize) -> String {
    let group: &model::Group = &app.model.groups[id];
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
    match group.kind {
        Kind::Program => number,
        kind => format!("{}, {number}", kind.word()),
    }
}
