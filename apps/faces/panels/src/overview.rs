//! The live page. On a full screen the processor, the memory and the programs lead in the wide column,
//! and the parts of the machine stand beside them. In a narrow window all panels are below each other.

use kit::rows::{Key, Row, Sort};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::App;
use crate::cores::{self, Shape};
use crate::devices;
use crate::grid::{Air, Grid, Stack, Want, columns};
use crate::layers::What;
use crate::model::{Program, Use};
use crate::paint::*;
use crate::processes;
use crate::resource;
use crate::scene::Scene;
use crate::table::{self, Line, Places, Table};
use crate::words::width;

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    app.shown = programs(app);
    match columns(body) {
        Some([wide, narrow]) => {
            let air = Air::new(body);
            // The cores belong to the processor, so both panels end together.
            let inner = narrow.width - 4;
            let shape = Shape::about(app.model.cores, inner + 1, body.height * 23 / 100);
            let cpu = (1 + shape.rows(app.model.cores)).max(5);
            leading(app, buf, wide, air, cpu);
            parts(app, buf, narrow, air, cpu);
        }
        None => stacked(app, buf, body),
    }
}

fn fixed(rows: u16, rank: u8) -> Want {
    Want {
        least: rows,
        most: rows,
        share: 0,
        rank,
    }
}

const REST: Want = Want {
    least: 3,
    most: u16::MAX,
    share: 1,
    rank: 0,
};

fn leading(app: &mut App, buf: &mut Buffer, area: Rect, air: Air, cpu: u16) {
    let memory = (area.height * 16 / 100).max(4);
    let wants = [fixed(cpu, 0), fixed(memory, 0), REST];
    let mut stack = Stack::new(area, air, &wants);
    let grid = Grid::new(area);
    let scene = Scene::live(&app.model, grid.width);
    for what in [What::Cpu, What::Memory] {
        if let Some(panel) = stack.next(buf) {
            resource::draw(app, buf, panel, grid, &scene, what, true);
            // One graph says it for all.
            if what == What::Cpu {
                beginning(app, buf, panel, grid, &scene);
            }
        }
    }
    if let Some(panel) = stack.next(buf) {
        list(app, buf, panel);
    }
}

/// The parts of the machine: cores, drives, adapters, cards and batteries.
fn parts(app: &mut App, buf: &mut Buffer, area: Rect, air: Air, cpu: u16) {
    let drives = app.model.drives.len() as u16 + 1;
    let adapters = devices::adapters(app).len() as u16 + 1;
    let cards = app.model.now.gpus.len() as u16;
    let flow = |rows: u16, share: u16| Want {
        least: 6 + rows.min(4),
        most: 9 + rows,
        share,
        rank: 0,
    };
    let mut wants = vec![fixed(cpu, 0), flow(drives, 2), flow(adapters, 1)];
    if cards > 0 {
        wants.push(Want {
            least: cards + 1,
            most: cards * 2 + 1,
            share: 1,
            rank: 2,
        });
    }
    if !app.model.now.batteries.is_empty() {
        wants.push(fixed(app.model.now.batteries.len() as u16 * 4, 1));
    }
    let mut stack = Stack::new(area, air, &wants);
    let grid = Grid::new(area);
    let scene = Scene::live(&app.model, grid.width);
    if let Some(panel) = stack.next(buf) {
        cores::below_title(app, buf, panel, grid, &scene);
    }
    for (what, rows) in [(What::Disk, drives), (What::Network, adapters)] {
        let Some(panel) = stack.next(buf) else { return };
        let rows = rows.min(panel.height.saturating_sub(6));
        let gap = u16::from(panel.height > rows + 6);
        let upper = Rect {
            height: panel.height - rows - gap,
            ..panel
        };
        let lower = Rect {
            y: panel.bottom() - rows,
            height: rows,
            ..panel
        };
        resource::draw(app, buf, upper, grid, &scene, what, true);
        match what {
            What::Disk => devices::drives(app, buf, lower, grid, &scene),
            _ => devices::networks(app, buf, lower, grid, &scene),
        }
    }
    if cards > 0
        && let Some(panel) = stack.next(buf)
    {
        devices::cards(app, buf, panel, grid, &scene);
    }
    if let Some(panel) = stack.next(buf) {
        devices::batteries(app, buf, panel, grid);
    }
}

fn stacked(app: &mut App, buf: &mut Buffer, body: Rect) {
    let room = body.height;
    let (air, grid) = (Air::new(body), Grid::new(body));
    let is_high = room >= 54;
    let scene = Scene::live(&app.model, grid.width);
    let inner = grid.end - grid.x;
    let shape = |rows: u16| Shape::new(app.model.cores, inner.saturating_sub(grid.left), rows);
    // In a low window one row has to do, or there would be no room for them at all.
    let mut cores = shape(if room < 30 { 1 } else { room * 14 / 100 });
    if cores == Shape::Line && room >= 40 {
        // A few rows more, and very many cores have their numbers too.
        cores = shape(room * 18 / 100);
    }
    // From four rows on the number is large.
    let small = (room / 11).max(2);
    let chips = |what: What| {
        if room >= 34 {
            devices::chip_rows(app, inner, what).min(3)
        } else {
            0
        }
    };
    let (drives, adapters) = (chips(What::Disk), chips(What::Network));
    let cards = app.model.now.gpus.len() as u16;
    let mut wants = vec![
        fixed((room * 18 / 100).max(4), 0),
        fixed(cores.rows(app.model.cores), 1),
        fixed(small, 0),
        fixed(small + drives, 0),
        fixed(small + adapters, 0),
    ];
    if cards > 0 {
        wants.push(fixed(if is_high { cards } else { 1 }, 2));
    }
    let least = if room < 26 { 5 } else { 6 };
    wants.push(Want { least, ..REST });
    let mut stack = Stack::new(body, air, &wants);
    if let Some(panel) = stack.next(buf) {
        resource::draw(app, buf, panel, grid, &scene, What::Cpu, true);
        beginning(app, buf, panel, grid, &scene);
    }
    if let Some(panel) = stack.next(buf) {
        cores::beside_title(app, buf, panel, grid, &scene);
    }
    let rest = [
        (What::Memory, 0),
        (What::Disk, drives),
        (What::Network, adapters),
    ];
    for (what, chips) in rest {
        let Some(panel) = stack.next(buf) else { return };
        let upper = Rect {
            height: panel.height.saturating_sub(chips),
            ..panel
        };
        resource::draw(app, buf, upper, grid, &scene, what, is_high);
        let lower = Rect {
            x: grid.x,
            y: upper.bottom(),
            width: inner,
            height: chips,
        };
        devices::chips(app, buf, lower, &scene, what);
    }
    if cards > 0
        && let Some(panel) = stack.next(buf)
    {
        devices::cards(app, buf, panel, grid, &scene);
    }
    if let Some(panel) = stack.next(buf) {
        list(app, buf, panel);
    }
}

/// Why the left side of the graphs is empty.
fn beginning(app: &App, buf: &mut Buffer, panel: Rect, grid: Grid, scene: &Scene) {
    let empty = scene.columns.iter().take_while(|column| !column.is_there);
    let room = (empty.count() as u16).saturating_sub(4);
    let text = if app.has_agent() {
        "Nothing was recorded here."
    } else {
        "Without the agent, the graphs start now."
    };
    if width(text) <= room {
        let y = panel.y + 1 + (panel.height - 1) / 2;
        put(buf, grid.chart + 2, y, room, text, DIM);
    }
}

/// The programs in the order of the page. Those that are open have their processes below them.
fn programs(app: &App) -> Vec<Row> {
    let model = &app.model;
    let mut all: Vec<&Program> = model.programs.iter().collect();
    let sort = app.rows.sort;
    let size = |used: &Use| match sort {
        Sort::Cpu | Sort::Name => What::Cpu.of(used),
        Sort::Memory => What::Memory.of(used),
        Sort::Disk => What::Disk.of(used),
        Sort::Network => What::Network.of(used),
    };
    let name = |id: usize| model.groups[id].name.to_string();
    if sort == Sort::Name {
        all.sort_by_key(|one| name(one.id).to_lowercase());
    } else {
        all.sort_by(|a, b| size(&b.long).total_cmp(&size(&a.long)));
    }
    let mut rows = Vec::new();
    for program in all {
        let name = name(program.id);
        let row = |key: Key, name: String, pids: Vec<u32>, used: &Use| Row {
            key,
            name,
            group: model.groups[program.id].name.to_string(),
            branch: String::new(),
            depth: 0,
            fold: None,
            pids,
            load: processes::load(used),
            fits: true,
        };
        let is_open = app.opened.contains(&name);
        let has_more = program.pids.len() > 1;
        rows.push(Row {
            fold: has_more.then_some(!is_open),
            ..row(
                Key::Group(name.clone()),
                name.clone(),
                program.pids.clone(),
                &program.long,
            )
        });
        if !is_open || !has_more {
            continue;
        }
        let mut below: Vec<(u32, Use)> = program
            .pids
            .iter()
            .map(|pid| (*pid, model.long_of(*pid)))
            .collect();
        below.sort_by(|a, b| size(&b.1).total_cmp(&size(&a.1)).then(a.0.cmp(&b.0)));
        rows.extend(below.iter().filter_map(|(pid, used)| {
            let process = model.process(*pid)?;
            Some(Row {
                depth: 1,
                ..row(Key::Process(*pid), process.name.clone(), vec![*pid], used)
            })
        }));
    }
    rows
}

/// A program or one of its processes as a row.
pub fn line(app: &App, row: &Row, each: u16) -> Line {
    let model = &app.model;
    let mut line = processes::line(app, row);
    if row.depth > 0 {
        // The views of the other page mean nothing here.
        (line.before, line.is_head) = ("     ".into(), false);
    }
    match &row.key {
        Key::Group(_) => {
            // All names start at the same place, also where nothing folds.
            line.before = if row.fold.is_some() { " " } else { "   " }.into();
            let number = row.pids.len();
            line.note = match line.group {
                Some(id) if each > 1 => processes::kind_of(app, id),
                _ if number == 0 => "ended".into(),
                _ if number > 1 => format!("×{number}"),
                _ => String::new(),
            };
            if number == 0 {
                (line.used, line.is_faint) = (None, true);
            }
        }
        Key::Process(pid) if each > 1 => {
            let process = model.known(*pid);
            line.note = process.map_or(String::new(), |one| format!("process {}", one.pid));
        }
        Key::Process(_) => line.note.clear(),
    }
    line
}

fn list(app: &mut App, buf: &mut Buffer, panel: Rect) {
    // Higher rows are only good as long as enough of them have room.
    let each = if panel.height >= 20 { 2 } else { 1 };
    let lines: Vec<Line> = app.shown.iter().map(|row| line(app, row, each)).collect();
    let table = Table {
        title: "PROGRAMS",
        heads: &[],
        lines: &lines,
        least: 0,
        each,
        is_stacked: true,
    };
    let scene = Scene::live(&app.model, Places::new(panel, 0).graph());
    table::list(app, buf, panel, &table, &scene);
}
