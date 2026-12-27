//! The first page: the machine in its columns, and the programs that make it so.

use kit::rows::{Key, Row, Rows, View};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page};
use crate::graph;
use crate::grid::{Grid, What};
use crate::head::{self, Corner, Plan};
use crate::model::{CPU, add};
use crate::paint::*;
use crate::parts;
use crate::processes;
use crate::scene::Scene;
use crate::shell::INSTALL;
use crate::table::{Full, Lanes, Line, Measure, Table, Words};
use crate::words::{count, short, to_minutes, width, wrap};

/// How the height is divided. Zero for what has no room.
struct Heights {
    head: Plan,
    parts: u16,
    /// The cores in a part of their own, when there are too many for their column.
    cores: u16,
    cards: u16,
}

fn heights(app: &App, grid: &Grid, scene: &Scene, height: u16, wanted: u16) -> Heights {
    let is_small = height < 32;
    let cores = app.model.now.cpu.as_ref().map_or(0, |cpu| cpu.cores.len());
    let most = (height / 5).max(4);
    let cpu = &grid.columns[0];
    let inside = if is_small {
        None
    } else {
        parts::core_rows(cores, cpu.width, most)
    };
    let mut parts = 0;
    if !is_small {
        for column in grid.columns.iter().filter(|one| one.is_wide()) {
            let wants = match column.what {
                What::Cpu => inside.unwrap_or(0),
                What::Memory => parts::memory_rows(app, scene),
                What::Disk => app.model.drives.len() as u16,
                What::Network => parts::adapters(app).len() as u16 + 1,
            };
            parts = wants.min(most).max(parts);
        }
    }
    let is_outside = cpu.is_wide() && inside.is_none() && cores > 0;
    let wide = grid.right() - grid.x;
    let cores = if is_outside {
        let least = if is_small { height / 5 } else { height / 4 };
        // The fewest rows that show all, so that the programs keep their place.
        (1..=least)
            .find_map(|rows| parts::core_rows(cores, wide, rows))
            .map_or(0, |rows| rows + 1)
    } else {
        0
    };
    let cards = parts::card_rows(app, height < 40);
    let is_large = height >= 32;
    let figures = if is_large { 3 } else { 1 };
    let titles = u16::from(parts > 0);
    let fixed = 1 + figures + 1 + titles + parts + cores + cards + 1;
    let left = height.saturating_sub(fixed);
    // The programs get their rows, but the graphs keep enough to be read.
    let least = if is_small { 5 } else { (left * 2 / 5).max(9) };
    let graph = left
        .saturating_sub(wanted)
        .max(least)
        .min(left.saturating_sub(3));
    Heights {
        head: Plan {
            is_large,
            graph: graph.max(1),
        },
        parts,
        cores,
        cards,
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let grid = Grid::new(area, app.is_turned);
    let scene = Scene::live(&app.model, app.cursor, grid.lane());
    app.column = scene.step as i64;
    app.shown = rows(app);
    let wanted = app.shown.len() as u16 + 1;
    let plan = heights(app, &grid, &scene, area.height, wanted);

    let top = area.y + 1;
    let titles = top + plan.head.rows();
    let after = titles + if plan.parts > 0 { plan.parts + 1 } else { 0 };
    if app.has_cores {
        app.scroll(Vec::new(), 1);
        let rows = area.bottom() - after - 1;
        if parts::core_rows(app.model.cores, grid.right() - grid.x, rows).is_none() {
            // Very many cores need the place of the graphs too.
            cores(app, buf, &grid, area.y, area.height, &scene);
            return;
        }
    }
    let table = after + plan.cores + plan.cards;
    grid.rules(buf, area.y, after);
    let host = app.extra().status.host_name.clone();
    head::top(app, buf, &grid, area.y, &host);
    head::draw(app, buf, &grid, top, plan.head, &scene);
    machine(app, buf, &grid, &scene, &plan, (top, titles, after));

    if plan.cores > 0 {
        cores(app, buf, &grid, after, plan.cores, &scene);
    }
    let y = after + plan.cores;
    grid.rules(buf, y, y + plan.cards);
    parts::cards(app, buf, &grid, y, plan.cards, &scene);

    if app.has_cores {
        cores(app, buf, &grid, after, area.bottom() - after, &scene);
        return;
    }
    grid.rules(buf, table, area.bottom());
    programs(
        app,
        buf,
        &grid,
        &scene,
        Rect {
            y: table,
            height: area.bottom() - table,
            ..area
        },
    );
    for column in grid.columns.iter().filter(|one| one.is_wide()) {
        let top = top + plan.head.figures();
        graph::glow(buf, &scene, column.x, top, top + plan.head.graph);
        if column.what.has_lanes() {
            graph::glow(buf, &scene, column.x, table + 1, area.bottom());
        }
    }
}

/// All cores over the whole width of the table.
fn cores(app: &mut App, buf: &mut Buffer, grid: &Grid, y: u16, rows: u16, scene: &Scene) {
    let line = Rect::new(grid.area.x, y, grid.area.width, rows);
    fill(buf, line, GROUND);
    fill(buf, Rect { height: 1, ..line }, HEAD);
    let mut title = count(app.model.cores, "CORE", "CORES");
    let inner = Rect::new(grid.x, y + 1, grid.right() - grid.x, rows - 1);
    if app.has_cores {
        title += ", and the last minutes of each";
        bold(buf, grid.x, y, inner.width, &title, HIGH);
        let spot = button(buf, grid.right() - 14, y, "c  programs", true);
        app.hit(spot, Hit::Key(KeyCode::Char('c')));
        parts::large_cores(buf, inner, scene);
        return;
    }
    let after = bold(buf, grid.x, y, inner.width, &title, HIGH);
    put(buf, after + 2, y, 40, "from quiet to busy", DIM);
    for n in 0..10 {
        let spot = Rect::new(after + 21 + n, y, 1, 1);
        fill(buf, spot, ice(f64::from(n) / 9.0));
    }
    right(buf, grid.right(), y, "c", KEY);
    app.hit(Rect { height: 1, ..line }, Hit::Key(KeyCode::Char('c')));
    parts::cores(buf, inner, scene);
}

/// The parts under the graphs, and the corner. A column without a graph has one list from the top on.
fn machine(
    app: &mut App,
    buf: &mut Buffer,
    grid: &Grid,
    scene: &Scene,
    plan: &Heights,
    (top, titles, after): (u16, u16, u16),
) {
    if plan.parts > 0 {
        let line = Rect::new(grid.area.x, titles, grid.names + 2, 1);
        fill(buf, line, HEAD);
        bold(buf, grid.x, titles, grid.names, "HARDWARE", HIGH);
        let area = Rect::new(grid.x, titles + 1, grid.names, plan.parts);
        let mut corner = Corner::new(area);
        corner.say(buf, &app.model.processor(), TEXT, false);
        let area = Rect {
            y: corner.y(),
            height: corner.left(),
            ..area
        };
        let mut all: Vec<_> = app.model.now.batteries.iter().map(parts::battery).collect();
        all.extend(parts::heat(app));
        parts::list(buf, area, &all);
    }
    for column in &grid.columns {
        let figures = if plan.head.is_large { 3 } else { 1 };
        let title = if column.is_wide() {
            if plan.parts == 0 {
                continue;
            }
            titles
        } else {
            top + figures
        };
        // A low window has no titles, except where nothing else would stand.
        let is_bare = !column.is_wide() && matches!(column.what, What::Cpu | What::Memory);
        let is_titled = plan.parts > 0 || is_bare;
        let y = title + u16::from(is_titled);
        if is_titled && (column.is_wide() || column.what != What::Memory) {
            grid.head_of(buf, column, title, HEAD);
            parts::titles(app, buf, column, title, after.saturating_sub(y));
        }
        let mut rows = after.saturating_sub(y);
        let last = match column.what {
            What::Cpu => {
                if parts::core_rows(app.model.cores, column.width, rows).is_none() {
                    // Not all fit, so there is no need to fill the column with them.
                    rows = rows.min(8);
                }
                parts::cores(buf, column.area(y, rows), scene)
            }
            What::Memory if column.is_wide() => {
                parts::memory(app, buf, column, y, rows, scene);
                after
            }
            What::Memory => y - u16::from(is_titled),
            What::Disk => parts::drives(app, buf, column, y, rows, scene),
            What::Network => parts::network(app, buf, column, y, rows, scene),
        };
        // What is left of a column without a graph says who uses the most.
        if !column.is_wide() && is_titled {
            let from = if column.what == What::Memory {
                last
            } else {
                last + 1
            };
            parts::most_from(app, buf, grid, column, (from, after), scene);
        }
    }
    if plan.parts > 0 {
        grid.rules(buf, titles, titles + 1);
    }
    corner(
        app,
        buf,
        Rect::new(grid.x, top, grid.names, titles - top),
        scene,
    );
}

/// How the machine is, in words, and what happened to it.
fn corner(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene) {
    let mut corner = Corner::new(area);
    let is_roomy = area.height >= 12;
    if is_roomy {
        let system = app.extra().status.system.clone();
        if !system.is_empty() {
            corner.say(buf, &system, TEXT, false);
        }
        let up = short(app.model.now.uptime_secs as i64);
        corner.say(buf, &format!("up {up}"), TEXT, false);
        corner.air();
    }
    if scene.cursor.is_some() {
        head::cursor_note(app, buf, &mut corner, scene);
        return;
    }
    let (mood, color) = head::mood(app);
    corner.say(buf, mood, color, true);
    busiest(app, buf, &mut corner);
    if is_roomy {
        corner.air();
    }
    if let Some(why) = app.extra().source.problem.clone() {
        corner.say(buf, "The agent does not work.", WARN, true);
        corner.say(buf, &why, TEXT, false);
        return;
    }
    if !app.has_agent() {
        // In place of the alerts, because it is the agent that finds them.
        corner.say(buf, "No agent, so no alerts and no history.", TEXT, false);
        corner.say(buf, INSTALL, KEY, false);
        return;
    }
    if let Some((text, color)) = head::alarm(app) {
        let from = corner.y();
        let alerts = app.extra().alerts.len();
        let text = if is_roomy || width(&text) <= area.width {
            text
        } else {
            count(alerts, "problem", "problems")
        };
        corner.say(buf, &text, color, true);
        for (text, color) in head::needs_a_look(app) {
            if corner.left() < 1 {
                break;
            }
            corner.say(buf, &text, color, false);
        }
        let area = Rect::new(area.x, from, area.width, corner.y() - from);
        app.hit(area, Hit::Page(Page::Alerts));
    } else {
        corner.say(buf, "Nothing needs a look.", TEXT, false);
    }
    happened(app, buf, &mut corner);
}

/// The last events, when there is room for some.
fn happened(app: &mut App, buf: &mut Buffer, corner: &mut Corner) {
    if corner.left() < 6 || app.extra().events.is_empty() {
        return;
    }
    corner.air();
    corner.say(buf, "WHAT HAPPENED", HIGH, true);
    let events = app.extra().events.clone();
    let now = app.model.now.time;
    for event in events.iter().filter(|event| event.kind != "alertResolved") {
        let lines = wrap(&event.sentence(), corner.area.width.saturating_sub(6));
        if usize::from(corner.left()) < lines.len() {
            return;
        }
        let from = corner.y();
        let is_old = now - event.time > 20 * kit::clock::HOUR;
        let time = if is_old {
            String::new()
        } else {
            to_minutes(event.time)
        };
        put(buf, corner.area.x, from, 5, &time, DIM);
        let color = trouble(event.trouble());
        for line in lines {
            if let Some(y) = corner.row() {
                put(
                    buf,
                    corner.area.x + 6,
                    y,
                    corner.area.width - 6,
                    &line,
                    color,
                );
            }
        }
        let area = Rect::new(corner.area.x, from, corner.area.width, corner.y() - from);
        app.hit(area, Hit::Time(event.time));
    }
}

/// Who keeps the processor busy. When nobody does, who did in the time of the graphs.
fn busiest(app: &App, buf: &mut Buffer, corner: &mut Corner) {
    let model = &app.model;
    let total = crate::model::totals(&model.now)[CPU];
    let named = model.programs.iter();
    let named = named.filter(|one| &*model.groups[one.id].name != crate::model::KERNEL);
    let most = named.max_by(|a, b| a.now[CPU].total_cmp(&b.now[CPU]));
    let (word, id) = match most.filter(|one| total >= 8.0 && one.now[CPU] >= total * 0.1) {
        Some(most) => ("Most work:".to_owned(), most.id),
        None => {
            let Some((time, id)) = model.last_busy() else {
                return;
            };
            match (model.now.time - time) / 1000 {
                0..10 => ("Busy just now:".into(), id),
                seconds => (format!("Busy {} ago:", short(seconds)), id),
            }
        }
    };
    let group = &model.groups[id];
    if let Some(y) = corner.row() {
        let area = corner.area;
        let x = put(buf, area.x, y, area.width, &word, TEXT) + 1;
        let room = area.right().saturating_sub(x);
        if width(&group.name) <= room {
            put(buf, x, y, room, &group.name, name(group.hue));
        } else if corner.left() > 0 {
            corner.say(buf, &group.name, name(group.hue), false);
        }
    }
}

/// The programs, all closed except those that somebody opened.
fn rows(app: &App) -> Vec<Row> {
    let mut rows = Rows::default();
    (rows.view, rows.sort) = (View::Groups, app.rows.sort);
    rows.filter.clone_from(&app.rows.filter);
    let mut is_open = true;
    let mut all = processes::list(app, &rows, |_| true);
    all.retain_mut(|row| {
        if row.depth == 0 {
            is_open = !app.rows.filter.is_empty() || app.opened.contains(&row.name);
            row.fold = row.fold.map(|_| !is_open);
            return true;
        }
        is_open
    });
    processes::add_branches(&mut all);
    all
}

/// The rows of the programs, and at the end what is left of the whole.
fn programs(app: &mut App, buf: &mut Buffer, grid: &Grid, scene: &Scene, area: Rect) {
    if area.height < 2 {
        app.scroll(Vec::new(), 1);
        return;
    }
    let words = Words::new(grid, grid.names, &[]);
    let table = Table {
        grid,
        words: &words,
        scene,
        full: Full::new(scene),
        measure: Measure::Rate,
        has_peaks: false,
    };
    let shown = std::mem::take(&mut app.shown);
    let lines: Vec<Line> = shown
        .iter()
        .map(|row| {
            let mut line = processes::line(app, row, &scene.here);
            line.cells.clear();
            if let (Key::Process(pid), true) = (&row.key, row.depth > 0) {
                line.note = pid.to_string();
            }
            line
        })
        .collect();
    app.shown = shown;
    let groups = app.shown.iter().filter(|row| row.depth == 0).count();
    let title = count(groups, "PROGRAM", "PROGRAMS");
    table.head(app, buf, area.y, &title);
    let y = area.y + 1;
    let height = area.height - 1;
    // The last row says who has the rest: everything out of sight, and the system itself.
    let has_rest = height >= 5;
    let fits = height - u16::from(has_rest);
    table.rows(app, buf, y, fits, &lines);
    if app.shown.is_empty() {
        let text = format!("No program is called “{}”.", app.rows.filter);
        put(buf, grid.x, y, grid.area.width - 2, &text, TEXT);
    }
    if has_rest {
        rest(app, buf, &table, y + fits.min(lines.len() as u16));
    }
}

/// What the rows in sight do not show, so that all rows together are the number at the top.
fn rest(app: &mut App, buf: &mut Buffer, table: &Table, y: u16) {
    if !app.rows.filter.is_empty() {
        return;
    }
    let seen = app.top..app.top + app.fits;
    let mut used = table.scene.here.total;
    for (at, row) in app.shown.iter().enumerate() {
        if row.depth == 0 && seen.contains(&at) {
            let own = match &row.key {
                Key::Group(name) => app.model.id(name),
                Key::Process(_) => app.model.id(&row.group),
            };
            if let Some(id) = own {
                add(&mut used, &table.scene.here.group(id), -1.0);
            }
        }
    }
    let hidden = app.shown.iter().enumerate();
    let hidden = hidden
        .filter(|(at, row)| row.depth == 0 && !seen.contains(at))
        .count();
    let name = match hidden {
        0 => "the system itself".to_owned(),
        _ => {
            let long = format!("{hidden} more and the system");
            match table.grid.names {
                names if names >= width(&long) + 2 => long,
                names if names >= 18 => format!("{hidden} more, system"),
                _ => format!("{hidden} more"),
            }
        }
    };
    let mut line = Line::new(None, &name);
    line.used = Some(used.map(|value| value.max(0.0)));
    line.lanes = Lanes::None;
    table.row(app, buf, y, &line);
    let grid = table.grid;
    for x in grid.area.x..grid.right() {
        if let Some(cell) = buf.cell_mut((x, y))
            && cell.symbol() == " "
            && grid.columns.iter().any(|one| {
                one.is_wide() && one.what.has_lanes() && (one.x..one.x + one.lane).contains(&x)
            })
        {
            cell.set_symbol("╌").set_fg(EMPTY.into());
        }
    }
    if hidden > 0 {
        app.hit(
            Rect::new(grid.area.x, y, grid.names, 1),
            Hit::Key(KeyCode::PageDown),
        );
    }
}
