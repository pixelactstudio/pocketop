//! Programs, like the icons of a phone: each one has its color and its letter.

use kit::Process;
use kit::rows::{Key, Load, Row, Sort, View};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::graph::{self, Live, amount, large_icon, shade};
use crate::model::{Gid, Use, What};
use crate::paint::{HIGH, bold, put, right, width};
use crate::shell::{INSTALL, Size, choice};
use crate::table::{self, Column, Line, Table};
use crate::tile::{Tone, below, beside, inside, surface};
use crate::words::{ago, bytes, count, percent, rate};

impl App {
    /// What the list of programs on this page is sorted by.
    pub fn sorted_by(&self) -> Sort {
        self.here
            .page
            .what()
            .map_or(self.processes.sort, graph::sort_of)
    }
}

fn load(used: &Use, cores: usize) -> Load {
    Load {
        cpu: used[0] * cores as f64,
        memory: used[1],
        disk: What::Disk.of(used),
        network: What::Network.of(used),
    }
}

/// The processes as groups, tree or list.
pub fn lines(app: &mut App) -> Vec<Line> {
    let model = &app.model;
    let mut rows = app.processes.clone();
    rows.filter.clone_from(&app.filter);
    rows.sort = app.sorted_by();
    // Averages of the last minutes, so that rows do not jump around.
    let order = |process: &Process| {
        let used = if rows.sort == Sort::Memory {
            model.used(process.pid)
        } else {
            let (now, long) = (model.used(process.pid), model.used_long(process.pid));
            std::array::from_fn(|at| now[at] * 0.4 + long[at] * 0.6)
        };
        load(&used, model.cores)
    };
    let branches = rows.list(&model.now.processes, order);
    let lines = branches.iter().filter_map(|row| line(app, row)).collect();
    app.branches = branches;
    lines
}

fn line(app: &App, row: &Row) -> Option<Line> {
    let model = &app.model;
    let group = model.by_name(&row.group);
    let pick = match &row.key {
        Key::Group(name) => Pick::Group(model.by_name(name)?),
        Key::Process(pid) => Pick::Process(*pid),
    };
    let mut line = Line::new(pick, group, &row.name);
    let first = row.pids.first().and_then(|pid| model.process(*pid));
    if row.pids.len() > 1 {
        line.note = format!("×{}", row.pids.len());
    }
    let is_grouped = app.processes.view == View::Groups;
    line.is_inner = row.depth > 0 && is_grouped || !row.fits;
    line.fold = row.fold;
    line.branch.clone_from(&row.branch);
    let mut used = Use::default();
    for pid in &row.pids {
        crate::model::add(&mut used, &model.used(*pid), 1.0);
    }
    line.used = Some(used);
    line.pids.clone_from(&row.pids);
    let now = model.now.time / 1000;
    line.cells = match (&row.key, first) {
        (Key::Process(pid), Some(process)) => vec![
            (pid.to_string(), None),
            (process.user.clone(), None),
            (ago(now - process.started as i64), None),
            (process.command.clone(), None),
        ],
        (Key::Group(_), _) => {
            let kind = group.map_or("", |id| model.groups[id].kind.word());
            let text = format!("{kind}, {}", count(row.pids.len(), "process", "processes"));
            let empty = || (String::new(), None);
            vec![empty(), empty(), empty(), (text, None)]
        }
        _ => Vec::new(),
    };
    Some(line)
}

const COLUMNS: [Column; 4] = [
    Column {
        head: "pid",
        width: 7,
        is_right: true,
        from: 150,
    },
    Column {
        head: "user",
        width: 10,
        is_right: false,
        from: 165,
    },
    Column {
        head: "runs for",
        width: 8,
        is_right: true,
        from: 178,
    },
    Column {
        head: "command",
        width: 0,
        is_right: false,
        from: 178,
    },
];

/// The programs on a page about something else, sorted by it.
pub fn list(app: &mut App, buf: &mut Buffer, place: Rect, tone: Tone) {
    surface(buf, place, tone);
    let area = inside(place);
    let mut lines = lines(app);
    let what = app.here.page.what();
    let (title, least) = match what {
        Some(What::Memory) => ("Who has it", 0.0),
        Some(What::Disk) => ("Who reads and writes", 1.0),
        Some(What::Network) => ("Who uses it", 1.0),
        _ => ("Who keeps it busy", 0.0),
    };
    // Those that do nothing here say nothing.
    if let Some(what) = what {
        lines.retain(|line| line.used.is_some_and(|used| what.of(&used) >= least));
    }
    let is_unknown = what == Some(What::Network) && !app.has_agent();
    let empty = if is_unknown {
        lines.clear();
        &format!(
            "Which program uses the network is not known without the agent. {INSTALL} sets it up."
        )
    } else {
        "Nobody now."
    };
    let table = Table {
        word: title,
        names: 34,
        lines,
        columns: &COLUMNS,
        more: Vec::new(),
        empty,
    };
    table::draw(app, buf, area, tone, table);
    bold(buf, area.x, area.y, 30, title, tone.light);
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Programs);
    surface(buf, body, tone);
    let area = inside(body);
    let lines = lines(app);
    let view = app.processes.view;
    let views = [
        ("g groups", view == View::Groups, Hit::View(View::Groups)),
        ("t tree", view == View::Tree, Hit::View(View::Tree)),
        ("l list", view == View::List, Hit::View(View::List)),
    ];
    let x = choice(app, buf, area.x, area.y, tone, &views) + 2;
    let mut x = x;
    if view != View::List {
        let text = if app.is_all_folded() {
            "a unfold all"
        } else {
            "a fold all"
        };
        x = choice(app, buf, x, area.y, tone, &[(text, false, Hit::FoldAll)]) + 2;
    }
    let by = app.processes.sort;
    let sorts = [
        ("cpu", by == Sort::Cpu, Hit::Sort(Sort::Cpu)),
        ("memory", by == Sort::Memory, Hit::Sort(Sort::Memory)),
        ("disk", by == Sort::Disk, Hit::Sort(Sort::Disk)),
        ("network", by == Sort::Network, Hit::Sort(Sort::Network)),
        ("name", by == Sort::Name, Hit::Sort(Sort::Name)),
    ];
    if size != Size::Tiny {
        x = put(buf, x, area.y, 8, "s sort", tone.dim()) + 1;
        x = choice(app, buf, x, area.y, tone, &sorts) + 2;
    }

    let programs = app
        .model
        .rows
        .iter()
        .filter(|row| !row.pids.is_empty())
        .count();
    let text = format!(
        "{}, {}",
        count(programs, "program", "programs"),
        count(app.model.now.processes.len(), "process", "processes")
    );
    if x + width(&text) + 2 < area.right() {
        right(buf, area.right(), area.y, &text, tone.dim());
    }
    let table = Table {
        word: "name",
        names: 38,
        lines,
        columns: &COLUMNS,
        more: Vec::new(),
        empty: "Nothing runs with this name.",
    };
    let gap = if size == Size::Tiny { 1 } else { 2 };
    table::draw(app, buf, below(area, gap), tone, table);
}

/// The groups that matter most to the machine now.
fn first(app: &App, most: usize) -> Vec<Gid> {
    let rows = app.model.rows.iter().filter(|row| !row.pids.is_empty());
    rows.take(most).map(|row| row.id).collect()
}

/// Rows and columns of a program in the grid.
const APP: (u16, u16) = (4, 31);

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Programs);
    let is_grid = area.height >= 15 && area.width >= 2 * APP.1;
    let all = app
        .model
        .rows
        .iter()
        .filter(|row| !row.pids.is_empty())
        .count();
    let rows = if is_grid {
        below(area, 2)
    } else {
        below(area, 1)
    };
    let (each, fits) = if is_grid {
        let across = (area.width + 3) / (APP.1 + 3);
        (across, across * ((rows.height + 1) / APP.0))
    } else {
        (1, rows.height)
    };
    let shown = first(app, usize::from(fits));
    let spots = place(rows, each, shown.len());
    let wide = spots.first().map_or(8, |spot| spot.width - 15);
    if !is_grid {
        return slim(app, buf, rows, tone, &shown);
    }
    let (live, lanes, most) = lanes(app, &shown, wide);
    let note = format!(
        "{} of {all}, heaviest first. Graphs: last {}, cpu up to {}, memory up to {}",
        shown.len(),
        live.long(),
        percent(most[0]),
        bytes(most[1])
    );
    put(
        buf,
        area.x + 10,
        area.y,
        area.width.saturating_sub(14),
        &note,
        tone.dim(),
    );
    for ((spot, id), lane) in spots.into_iter().zip(shown).zip(&lanes) {
        one(app, buf, spot, tone, id, lane, most);
        app.hit(spot, Hit::Look(Pick::Group(id)));
    }
}

/// Processor and memory of each program over the last minutes, and the top of both scales.
fn lanes(app: &App, shown: &[Gid], wide: u16) -> (Live, Vec<[Vec<f64>; 2]>, [f64; 2]) {
    let live = Live::new(&app.model, wide);
    let both = [What::Cpu, What::Memory];
    let own = |id: &Gid| both.map(|what| graph::of_group(&live.columns, what, *id));
    let lanes: Vec<_> = shown.iter().map(own).collect();
    let most = both.map(|what| {
        let at = usize::from(what == What::Memory);
        let past = lanes.iter().flat_map(|lane| lane[at].iter().copied());
        // The number beside a graph is never above its scale.
        let now = shown.iter().filter_map(|id| app.model.row(*id));
        graph::most(what, past.chain(now.map(|row| what.of(&row.now))))
    });
    (live, lanes, most)
}

/// The places in the grid, row by row.
fn place(area: Rect, across: u16, count: usize) -> Vec<Rect> {
    let columns = crate::tile::across(area, 3, &vec![1; usize::from(across)]);
    let spot = |at: usize| {
        let (row, column) = (at / columns.len(), at % columns.len());
        Rect {
            y: area.y + row as u16 * APP.0,
            height: APP.0 - 1,
            ..columns[column]
        }
    };
    (0..count).map(spot).collect()
}

/// One program: its icon, its name, and what it uses.
fn one(
    app: &App,
    buf: &mut Buffer,
    area: Rect,
    tone: Tone,
    id: Gid,
    lanes: &[Vec<f64>; 2],
    most: [f64; 2],
) {
    let model = &app.model;
    let Some(row) = model.row(id) else { return };
    large_icon(buf, area.x, area.y, model, id);
    let (_, side) = beside(area, 5, 1);
    let (disk, network) = (What::Disk.of(&row.now), What::Network.of(&row.now));
    let flow = match (disk, network) {
        (_, network) if network >= 1024.0 => format!("net {}", rate(network)),
        (disk, _) if disk >= 1024.0 => format!("disk {}", rate(disk)),
        _ => String::new(),
    };
    right(buf, side.right(), side.y, &flow, tone.dim());
    let room = side.width.saturating_sub(width(&flow) + 1);
    let end = bold(buf, side.x, side.y, room, &model.groups[id].name, HIGH);
    let left = (side.x + room).saturating_sub(end + 1);
    if row.pids.len() > 1 && left >= 3 {
        put(
            buf,
            end + 1,
            side.y,
            left,
            &format!("×{}", row.pids.len()),
            tone.dim(),
        );
    }
    let color = shade(model, id);
    for (at, (what, word)) in [(What::Cpu, "cpu"), (What::Memory, "mem")]
        .into_iter()
        .enumerate()
    {
        let y = side.y + 1 + at as u16;
        put(buf, side.x, y, 3, word, tone.dim());
        let place = Rect::new(side.x + 4, y, side.width.saturating_sub(9), 1);
        graph::small(buf, place, tone, color, &lanes[at], most[at]);
        let used = what.of(&row.now);
        let text = if used < 0.05 {
            "0%".into()
        } else {
            amount(what, used)
        };
        right(buf, side.right(), y, &text, HIGH);
    }
}

/// One row for each program, where there is no room for a grid.
fn slim(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, shown: &[Gid]) {
    let (names, numbers) = (20.min(area.width / 3), 6);
    let has_flow = area.width >= 50;
    let left = area
        .width
        .saturating_sub(names + 2 * numbers + if has_flow { 14 } else { 0 });
    let each = (left / 2).saturating_sub(1);
    let head = area.y - 1;
    let (_, lanes, most) = lanes(app, shown, each.max(1));
    let start = area.x + names;
    let columns = [start, start + each + 1 + numbers];
    for (at, (what, word)) in [(What::Cpu, "cpu"), (What::Memory, "mem")]
        .into_iter()
        .enumerate()
    {
        let long = format!("{word} up to {}", amount(what, most[at]));
        let text = if width(&long) < each + numbers {
            long
        } else {
            format!("{word} ≤ {}", amount(what, most[at]))
        };
        put(buf, columns[at], head, each + numbers, &text, tone.dim());
    }
    if has_flow {
        right(buf, area.right() - 7, head, "disk", tone.dim());
        // The key of the tile is at its edge.
        right(buf, area.right() - 2, head, "net", tone.dim());
    }
    for ((y, id), lanes) in (area.y..area.bottom()).zip(shown).zip(&lanes) {
        let Some(row) = app.model.row(*id) else {
            continue;
        };
        let used = row.now;
        graph::icon(buf, area.x, y, &app.model, *id);
        let color = shade(&app.model, *id);
        let name = app.model.groups[*id].name.to_string();
        put(buf, area.x + 4, y, names - 5, &name, HIGH);
        for (at, what) in [What::Cpu, What::Memory].into_iter().enumerate() {
            let place = Rect::new(columns[at], y, each, 1);
            graph::small(buf, place, tone, color, &lanes[at], most[at]);
            let n = what.of(&used);
            let text = if n < 0.05 {
                "0%".into()
            } else {
                amount(what, n)
            };
            right(buf, columns[at] + each + numbers - 1, y, &text, HIGH);
        }
        if has_flow {
            let flow = |n: f64| if n < 1024.0 { "–".into() } else { bytes(n) };
            right(
                buf,
                area.right() - 7,
                y,
                &flow(What::Disk.of(&used)),
                tone.light,
            );
            let network = if app.has_agent() {
                flow(What::Network.of(&used))
            } else {
                "?".into()
            };
            right(buf, area.right(), y, &network, tone.light);
        }
        let spot = Rect::new(area.x, y, area.width, 1);
        app.hit(spot, Hit::Look(Pick::Group(*id)));
    }
}
