//! The page of the past: the same columns over any time that was recorded, the programs of that time in
//! the same colors, and what happened.

use kit::clock::{DAY, HOUR};
use kit::rows::{Key, Sort};
use kit::{Entry, RANGES, ServiceState, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::calendar;
use crate::graph::{self, Pile};
use crate::grid::{Column, Grid, Shape, TALL, What, least, rule, share};
use crate::head::{self, Corner, Plan};
use crate::model::{CPU, MEMORY};
use crate::paint::*;
use crate::processes::kind_of;
use crate::records::{Ran, slots};
use crate::scene::Scene;
use crate::shell;
use crate::table::{Full, Lanes, Line, Measure, Table, Words, growth, spread};
use crate::words::{bytes, count, long, moment, short, width, wrap};

/// Rows of a program, when there is much room.
const HIGHEST: u16 = 3;

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let grid = Grid::new(area, app.is_turned);
    let points = usize::from(grid.lane());
    app.past.need(points);
    if !app.has_agent() {
        without_agent(app, buf, area);
        return;
    }
    let (scene, ran) = app.records.scene(&mut app.model, &app.past, grid.lane());
    let height = area.height;
    let is_large = height >= 32;
    let extra = if height >= 60 { 7 } else { 0 };
    let strip = u16::from(height >= 28);
    let graph = match height {
        0..32 => 6,
        32..60 => height / 4,
        _ => height * 22 / 100,
    };
    let plan = Plan { is_large, graph };
    let top = area.y + 1;
    let end = top + plan.rows() + strip;
    let table = end + extra;
    grid.rules(buf, area.y, table);
    head::top(app, buf, &grid, area.y, "HISTORY");
    head::draw(app, buf, &grid, top, plan, &scene);
    if strip > 0 {
        all_records(app, buf, &grid, end - 1);
    }
    narrow(app, buf, &grid, (top + plan.figures(), end), &scene);
    let corner = Rect::new(grid.x, top, grid.names, end - top);
    ranges(app, buf, corner, strip);
    if extra > 0 {
        also(app, buf, &grid, end, extra, &scene);
    }
    silence(app, buf, &grid, (top + plan.figures(), plan.graph), &scene);
    for column in grid.columns.iter().filter(|one| one.is_wide()) {
        let from = top + plan.figures();
        graph::glow(buf, &scene, column.x, from, from + plan.graph);
    }

    // The programs, and what happened. Both get about half of what is left.
    let left = area.bottom() - table;
    let lines = app.past.trail().take(200).count().max(1) as u16 + 1;
    let wants = ran.len().max(1) as u16 + 1;
    let half = left * 3 / 5;
    let mut programs = half.max(left.saturating_sub(lines)).min(wants);
    if height >= TALL {
        // What the lists do not need makes the graphs of the programs higher.
        let spare = left.saturating_sub(programs + lines.min(16));
        programs += growth(spare.into(), ran.len(), HIGHEST) as u16;
    }
    let place = Rect {
        y: table,
        height: programs,
        ..area
    };
    grid.rules(buf, table, table + programs);
    list(app, buf, &grid, place, &scene, &ran);
    let place = Rect {
        y: table + programs,
        height: left - programs,
        ..area
    };
    trail(app, buf, &grid, place, "WHAT HAPPENED");
    if app.past.calendar.is_open {
        calendar::draw(app, buf, area, end);
    }
}

/// The corner: how much time one sees, which exactly, and the ways to another one.
fn ranges(app: &mut App, buf: &mut Buffer, area: Rect, strip: u16) {
    let bottom = area.bottom() - strip;
    let (mut x, mut y) = (area.x, area.y);
    for (n, (name, _)) in RANGES.iter().enumerate() {
        if x + width(name) + 2 > area.right() + 1 {
            (x, y) = (area.x, y + 1);
        }
        let spot = button(buf, x, y, name, app.past.range == Some(n));
        if app.past.fits(n) {
            app.hit(spot, Hit::Range(n));
        } else {
            // The archive is shorter than this.
            fill(buf, spot, HEAD);
            put(buf, x + 1, y, 4, name, mix(DIM, GROUND, 0.45));
        }
        x = spot.right();
    }
    let is_roomy = area.height >= 12;
    let mut corner = Corner::new(Rect {
        y: y + 1 + u16::from(is_roomy),
        height: bottom.saturating_sub(y + 1 + u16::from(is_roomy)),
        ..area
    });
    corner.say(buf, &app.past.title(), HIGH, true);
    let past = &app.past;
    corner.say(buf, &long(past.to - past.from), TEXT, false);
    if let Some(at) = past.cursor {
        let ago = short((past.now - at) / 1000);
        let time = moment(at, past.to - past.from);
        if is_roomy {
            corner.air();
        }
        let text = format!("The numbers are from {time}, {ago} ago.");
        corner.say(buf, &text, TEXT, false);
    }
    if is_roomy {
        corner.air();
    }
    let is_away = !app.past.follows() || app.past.cursor.is_some();
    let mut all = vec![("c  choose dates", 'c', app.past.range.is_none())];
    if is_away {
        all.push(("0  back to now", '0', false));
    }
    for (text, key, is_on) in all {
        if let Some(y) = corner.row() {
            let spot = button(buf, area.x, y, text, is_on);
            app.hit(spot, Hit::Key(KeyCode::Char(key)));
        }
    }
    if corner.left() >= 4 && app.past.window.series.len() > 1 {
        corner.air();
        for (color, text) in [
            (HUES[0], "a program"),
            (OTHER, "all the others"),
            (PEAK, "highest value"),
        ] {
            if let Some(y) = corner.row() {
                fill(buf, Rect::new(area.x, y, 2, 1), color);
                put(buf, area.x + 3, y, area.width - 3, text, DIM);
            }
        }
    }
}

/// Under each graph: the whole archive in one row, with the time of the page in it.
fn all_records(app: &mut App, buf: &mut Buffer, grid: &Grid, y: u16) {
    let whole = long(app.past.now - app.past.oldest);
    let text = format!("all {whole}");
    put(buf, grid.x, y, grid.names, &text, DIM);
    let metrics: [&[&str]; 4] = [
        &["cpu.used_percent"],
        &["memory.used_percent"],
        &["disk.read_rate", "disk.write_rate"],
        &["network.down_rate", "network.up_rate"],
    ];
    for (column, metrics) in grid.columns.iter().zip(metrics) {
        if !column.is_wide() {
            continue;
        }
        let past = &app.past;
        let area = Rect::new(column.x, y, column.lane, 1);
        let span = (past.now - past.oldest).max(1) as f64;
        let wide = f64::from(area.width);
        let place = |time: i64| ((time - past.oldest) as f64 / span * wide).clamp(0.0, wide);
        let mut values = vec![0.0_f64; area.width.into()];
        for series in &past.whole.series {
            if metrics.contains(&series.metric.as_str()) {
                let slots = slots(&series.points, past.oldest, past.now, area.width);
                for (value, slot) in values.iter_mut().zip(slots) {
                    *value += slot.map_or(0.0, |slot| slot.0);
                }
            }
        }
        let full = values.iter().copied().fold(1.0, f64::max);
        let first = (place(past.from) as u16).min(area.width - 1);
        let last = (place(past.to).ceil() as u16).clamp(first + 1, area.width);
        fill(buf, area, HEAD);
        for (n, value) in (0..).zip(&values) {
            let is_shown = (first..last).contains(&n);
            let color = if is_shown { HIGH } else { FLOWS[1] };
            let part = graph::height(column.what, *value, full);
            if is_shown {
                fill(buf, Rect::new(area.x + n, y, 1, 1), BUTTON);
            }
            let one = [(*value > 0.0).then_some(part)];
            graph::lane(buf, Rect::new(area.x + n, y, 1, 1), color, one.into_iter());
        }
        app.hit(area, Hit::Strip);
    }
}

/// A column without a graph says who used the most of it.
fn narrow(app: &App, buf: &mut Buffer, grid: &Grid, (top, bottom): (u16, u16), scene: &Scene) {
    for column in grid.columns.iter().filter(|one| !one.is_wide()) {
        if column.width >= 9 {
            crate::parts::most_from(app, buf, grid, column, (top, bottom), scene);
        }
    }
}

/// More that was recorded, one small graph for each column: load, swap, how full the drives were, and
/// the heat.
fn also(app: &App, buf: &mut Buffer, grid: &Grid, y: u16, rows: u16, scene: &Scene) {
    grid.head(buf, y, HEAD);
    bold(buf, grid.x, y, grid.names, "IN THIS TIME", HIGH);
    counts(app, buf, Rect::new(grid.x, y + 1, grid.names, rows - 1));
    let inner = (y + 1, rows - 1);
    let [cpu, memory, disk, network] = &grid.columns;
    let load = |column: &crate::model::Column| column.vitals.load;
    let swap = |column: &crate::model::Column| column.vitals.swap;
    let heat = |column: &crate::model::Column| column.vitals.heat;
    small(buf, cpu, inner, scene, "LOAD", &load, |value| {
        format!("{value:.1}")
    });
    small(buf, memory, inner, scene, "SWAP", &swap, bytes);
    small(buf, network, inner, scene, "HEAT", &heat, |value| {
        format!("{value:.0}°C")
    });
    if !disk.is_wide() {
        return;
    }
    bold(buf, disk.x, y, disk.width, "HOW FULL", HIGH);
    right(buf, disk.right(), y, "then", DIM);
    let first = scene.columns.iter().find(|column| column.is_there);
    let last = scene.columns.iter().rfind(|column| column.is_there);
    let (Some(first), Some(last)) = (first, last) else {
        return;
    };
    let last = if scene.cursor.is_some() {
        &scene.here
    } else {
        last
    };
    let mut all: Vec<(usize, f64, f64)> = Vec::new();
    for (at, (one, before)) in last.drives.iter().zip(&first.drives).enumerate() {
        if let Some(full) = one.full {
            all.push((at, full, full - before.full.unwrap_or(full)));
        }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (y, (at, full, grown)) in (y + 1..y + rows).zip(all) {
        let color = match full {
            full if full > 0.97 => BAD,
            full if full > 0.9 => WARN,
            _ => FULL,
        };
        let label = disk.width / 3;
        put(buf, disk.x, y, label, &app.model.drives[at], TEXT);
        let from = disk.x + label + 1;
        let wide = (disk.right() - 13).saturating_sub(from);
        bar(buf, from, y, wide, full, color);
        if grown.abs() >= 0.001 {
            let text = format!("{:+.1}", grown * 100.0);
            right(buf, disk.right() - 6, y, &text, DIM);
        }
        let color = if color == FULL { HIGH } else { color };
        right(
            buf,
            disk.right(),
            y,
            &format!("{:.0}%", full * 100.0),
            color,
        );
    }
}

/// How much happened, by its kind.
fn counts(app: &App, buf: &mut Buffer, area: Rect) {
    let mut kinds: Vec<(&str, usize, Trouble)> = Vec::new();
    for event in &app.past.window.events {
        let kind = match event.kind.as_str() {
            "alertFiring" => "alerts",
            "alertResolved" => continue,
            "service" => "changes of services",
            "container" => "changes of containers",
            "port" => "changes of ports",
            "crash" | "outOfMemory" => "crashes",
            _ => "other events",
        };
        match kinds.iter_mut().find(|one| one.0 == kind) {
            Some(one) => (one.1, one.2) = (one.1 + 1, one.2.max(event.trouble())),
            None => kinds.push((kind, 1, event.trouble())),
        }
    }
    kinds.sort_by_key(|one| std::cmp::Reverse((one.2, one.1)));
    if kinds.is_empty() {
        put(buf, area.x, area.y, area.width, "nothing happened", DIM);
    }
    for (y, (kind, number, how)) in (area.top()..area.bottom()).zip(kinds) {
        put(buf, area.x, y, area.width, kind, TEXT);
        let color = if how == Trouble::None {
            HIGH
        } else {
            trouble(how)
        };
        right(buf, area.right(), y, &number.to_string(), color);
    }
}

/// A graph with its name, its highest value and its average.
fn small(
    buf: &mut Buffer,
    column: &Column,
    (y, rows): (u16, u16),
    scene: &Scene,
    title: &str,
    of: &dyn Fn(&crate::model::Column) -> Option<f64>,
    say: impl Fn(f64) -> String,
) {
    if !column.is_wide() {
        return;
    }
    bold(buf, column.x, y - 1, column.width, title, HIGH);
    let highest = scene.highest(|column| of(column).unwrap_or(0.0));
    let Some(here) = of(&scene.here) else {
        put(buf, column.x, y, column.width, "not recorded", DIM);
        return;
    };
    let full = highest.max(1e-9);
    let piles: Vec<Pile> = scene
        .columns
        .iter()
        .map(|column| Pile {
            up: vec![(FLOWS[1], of(column).unwrap_or(0.0) / full)],
            down: Vec::new(),
        })
        .collect();
    graph::stream(buf, Rect::new(column.x, y, column.lane, rows), 0, &piles);
    graph::glow(buf, scene, column.x, y, y + rows);
    right(buf, column.right(), y, &say(highest), DIM);
    let word = if scene.cursor.is_some() {
        "then"
    } else {
        "mean"
    };
    right(buf, column.right(), y + rows - 2, word, DIM);
    right(buf, column.right(), y + rows - 1, &say(here), HIGH);
}

/// A graph without any records says why.
fn silence(app: &App, buf: &mut Buffer, grid: &Grid, (y, rows): (u16, u16), scene: &Scene) {
    if scene.columns.iter().any(|column| column.is_there) && app.past.failure.is_none() {
        return;
    }
    let (text, color) = if let Some(why) = &app.past.failure {
        (format!("The archive cannot be read: {why}"), WARN)
    } else if app.past.window.series.is_empty() {
        ("One moment, the archive is reading.".into(), TEXT)
    } else {
        ("Nothing was recorded in this time.".into(), TEXT)
    };
    for column in grid.columns.iter().filter(|one| one.is_wide()) {
        let area = Rect::new(column.x, y, column.lane, rows);
        fill(buf, area, GROUND);
        for (y, line) in (y + 1..y + rows).zip(wrap(&text, column.lane)) {
            put(buf, column.x, y, column.lane, &line, color);
        }
    }
}

/// The programs of this time and what they used in all of it, or at the cursor.
fn list(app: &mut App, buf: &mut Buffer, grid: &Grid, area: Rect, scene: &Scene, ran: &[Ran]) {
    if area.height < 2 {
        app.scroll(Vec::new(), 1);
        return;
    }
    let mut all: Vec<&Ran> = ran.iter().collect();
    let size = |one: &Ran| match app.rows.sort {
        Sort::Cpu | Sort::Name => one.used[CPU],
        Sort::Memory => one.used[MEMORY],
        Sort::Disk => What::Disk.sum(&one.used),
        Sort::Network => What::Network.sum(&one.used),
    };
    if app.rows.sort == Sort::Name {
        all.sort_by_key(|one| app.model.groups[one.id].name.to_lowercase());
    } else {
        all.sort_by(|a, b| size(b).total_cmp(&size(a)));
    }
    let mut lines: Vec<Line> = all
        .iter()
        .map(|one| {
            let group = &app.model.groups[one.id];
            let key = Key::Group(group.name.to_string());
            let mut line = Line::new(Some(Pick::Row(key)), &group.name);
            line.group = Some(one.id);
            line.used = Some(one.used);
            line.lanes = Lanes::Group(one.id);
            let number = app.model.program(one.id).map_or(0, |one| one.pids.len());
            let service = app.service_of(one.id);
            let runs = number > 0 || service.is_some_and(|one| one.state == ServiceState::Running);
            line.below = if runs {
                kind_of(app, one.id, number)
            } else {
                "no longer runs".into()
            };
            line
        })
        .collect();
    spread(&mut lines, area.height - 1, HIGHEST);
    let words = Words::new(grid, grid.names, &[]);
    let table = Table {
        grid,
        words: &words,
        scene,
        full: Full::new(scene),
        measure: if scene.cursor.is_some() {
            Measure::Rate
        } else {
            Measure::Sum
        },
        has_peaks: lines.iter().any(|line| line.rows > 1),
    };
    let title = match lines.len() {
        0 => "PROGRAMS".into(),
        number => count(number, "PROGRAM", "PROGRAMS"),
    };
    table.head(app, buf, area.y, &title);
    table.rows(app, buf, area.y + 1, area.height - 1, &lines);
    if lines.is_empty() {
        let text = if app.past.window.series.is_empty() {
            "reading".into()
        } else {
            app.past.missing.or(kit::Topic::Usage, "none are known")
        };
        put(buf, grid.x, area.y + 1, area.width, &text, DIM);
    }
    for column in grid.columns.iter().filter(|one| one.is_wide()) {
        if column.what.has_lanes() {
            graph::glow(buf, scene, column.x, area.y + 1, area.bottom());
        }
    }
}

/// Events and lines of the log, newest first. With a cursor, those around it. On a wide screen they are
/// two lists, so that the log does not bury what happened.
fn trail(app: &mut App, buf: &mut Buffer, grid: &Grid, area: Rect, title: &str) {
    if area.height < 2 {
        return;
    }
    fill(buf, area, GROUND);
    fill(buf, Rect { height: 1, ..area }, HEAD);
    app.hit(area, Hit::Trail);
    let all: Vec<(usize, Entry)> = app.past.trail().cloned().enumerate().collect();
    if grid.shape != Shape::Full || !app.has_agent() {
        let x = bold(buf, grid.x, area.y, 20, title, HIGH) + 2;
        filters(app, buf, x, area.y, grid.right());
        entries(app, buf, grid, area, &all, 1);
        return;
    }
    let (events, log): (Vec<_>, Vec<_>) = all.into_iter().partition(|one| one.1.is_event);
    let rows = share(
        area.height,
        &[events.len().max(1) + 1, log.len().max(1) + 1],
    );
    let (above, below) = (
        Rect {
            height: rows[0],
            ..area
        },
        Rect {
            y: area.y + rows[0],
            height: area.height - rows[0],
            ..area
        },
    );
    let x = bold(buf, grid.x, area.y, 20, title, HIGH) + 2;
    filters(app, buf, x, area.y, grid.right());
    // The wheel moves the longer list.
    let moved = app.scrolled;
    let per = if events.len() < above.height.into() {
        1
    } else {
        // The time and the name before each sentence.
        let sentences = events.iter().map(|one| one.1.text.as_str());
        (area.width / least(sentences, 34)).max(1)
    };
    entries(app, buf, grid, above, &events, per);
    let short = app.scrolled;
    app.scrolled = moved;
    if below.height > 1 {
        fill(buf, Rect { height: 1, ..below }, HEAD);
        bold(buf, grid.x, below.y, 20, "SYSTEM LOG", HIGH);
        entries(app, buf, grid, below, &log, 1);
    }
    app.scrolled = if moved < 0 {
        app.scrolled.min(short)
    } else {
        app.scrolled.max(short)
    };
}

/// The buttons that make the lists shorter.
fn filters(app: &mut App, buf: &mut Buffer, mut x: u16, y: u16, end: u16) {
    for (text, key, is_on) in [
        ("o  only problems", 'o', app.past.only_problems),
        ("/  find", '/', !app.past.filter.is_empty()),
    ] {
        if x + width(text) + 2 < end {
            let spot = button(buf, x, y, text, is_on);
            app.hit(spot, Hit::Key(KeyCode::Char(key)));
            x = spot.right() + 1;
        }
    }
    if !app.past.filter.is_empty() && !app.is_typing {
        let text = format!("with “{}”", app.past.filter);
        put(buf, x, y, end.saturating_sub(x), &text, TEXT);
    }
}

/// One list in so many columns, below its title. Each entry comes with its place in the trail.
fn entries(
    app: &mut App,
    buf: &mut Buffer,
    grid: &Grid,
    area: Rect,
    all: &[(usize, Entry)],
    per: u16,
) {
    let high = usize::from(area.height - 1);
    if high == 0 {
        return;
    }
    let rows = high * usize::from(per);
    let wide = (grid.right() - grid.x + 3) / per;
    // The rows around the cursor, with what came later above it.
    let middle = app.past.cursor.map_or(0, |at| {
        let place = all.partition_point(|entry| entry.1.time > at);
        place.saturating_sub(rows / 2)
    });
    let most = all.len().saturating_sub(rows);
    let first = middle.saturating_add_signed(app.scrolled).min(most);
    app.scrolled = first as isize - middle as isize;
    if all.is_empty() {
        let text = if app.past.only_problems || !app.past.filter.is_empty() {
            "Nothing like that in this time."
        } else {
            "Nothing was written down in this time."
        };
        put(buf, grid.x, area.y + 1, wide - 3, text, DIM);
        return;
    }
    let range = app.past.to - app.past.from;
    let is_long = range > DAY * 3 / 2;
    let stamp = match range {
        _ if is_long => 13,
        _ if range <= 6 * HOUR => 9,
        _ => 6,
    };
    let near = app.past.cursor.and_then(|at| {
        let gap = |entry: &&(usize, Entry)| (entry.1.time - at).abs();
        all.iter().min_by_key(gap).map(|entry| entry.0)
    });
    let source = if wide > 93 { 18 } else { 14 };
    for column in 1..per {
        let x = grid.x + column * wide;
        rule(buf, x - 2, area.y + 1, area.bottom());
    }
    for (at, (n, entry)) in all.iter().skip(first).take(rows).enumerate() {
        let left = grid.x + (at / high) as u16 * wide;
        let y = area.y + 1 + (at % high) as u16;
        let end = left + wide - 3;
        let row = Rect::new(left - 1, y, end - left + 1, 1);
        if near == Some(*n) {
            fill(buf, row, PICKED);
        }
        // Dates only when the time has more than one.
        let time = moment(entry.time, if is_long { 200 * DAY } else { range.min(DAY) });
        put(buf, left, y, stamp, &time, DIM);
        let x = left + stamp + 1;
        let color = match entry.trouble {
            Trouble::None if entry.is_event => HIGH,
            Trouble::None => TEXT,
            how => trouble(how),
        };
        let kind = if entry.is_event { KEY } else { DIM };
        put(buf, x, y, source, &entry.source, kind);
        let x = x + source + 1;
        let times = if entry.times > 1 {
            format!(" ×{}", entry.times)
        } else {
            String::new()
        };
        let room = end.saturating_sub(x + width(&times));
        let x = put(buf, x, y, room, &entry.text, color);
        put(buf, x, y, width(&times), &times, DIM);
        app.hit(row, Hit::Pick(Pick::Event(*n)));
    }
}

/// Without the agent there is only the log of the system.
fn without_agent(app: &mut App, buf: &mut Buffer, area: Rect) {
    let y = shell::no_agent(app, buf, area, "There is no history without the agent.");
    let grid = Grid::new(area, false);
    let mut x = grid.x;
    let mut row = y;
    let x_end = area.right() - 1;
    for (n, (name, _)) in RANGES.iter().enumerate() {
        if !app.past.fits(n) {
            continue;
        }
        let spot = button(buf, x, row, name, app.past.range == Some(n));
        x = spot.right();
        app.hit(spot, Hit::Range(n));
    }
    let title = app.past.title();
    if x + 2 + width(&title) > x_end {
        (x, row) = (grid.x - 2, row + 1);
    }
    bold(buf, x + 2, row, x_end.saturating_sub(x + 2), &title, HIGH);
    let from = row + 2;
    let place = Rect {
        y: from,
        height: area.bottom().saturating_sub(from),
        ..area
    };
    app.scroll(Vec::new(), 1);
    trail(app, buf, &grid, place, "SYSTEM LOG");
}
