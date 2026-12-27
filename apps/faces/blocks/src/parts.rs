//! The parts of the computer: processor, cores, memory, drives, adapters, graphics cards, sensors and
//! batteries. Each draws itself into any place.

use kit::clock::SECOND;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::graph;
use crate::land::{share, tiles};
use crate::model::{CPU, Column, DOWN, MEMORY, Model, READ, Trace, UP, WRITE, is_of_processor};
use crate::paint::*;
use crate::words::{bytes, count, fit, per_second, percent, short, width};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Cpu,
    Cores,
    Memory,
    Disk,
    Network,
    Graphics,
    Heat,
    Battery,
}

/// What this machine has, in the order in which it is shown.
pub fn all(app: &App) -> Vec<Part> {
    let now = &app.model.now;
    let has = |part: Part, is_there: bool| is_there.then_some(part);
    [
        has(Part::Cpu, now.cpu.is_some()),
        has(
            Part::Cores,
            now.cpu.as_ref().is_some_and(|cpu| !cpu.cores.is_empty()),
        ),
        has(Part::Memory, now.memory.is_some()),
        has(Part::Disk, !app.model.drives.is_empty()),
        has(Part::Network, !app.model.adapters.is_empty()),
        has(Part::Graphics, !now.gpus.is_empty()),
        has(Part::Heat, !now.temperatures.is_empty()),
        has(Part::Battery, !now.batteries.is_empty()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Rows that so many tiles need: at least, and when they have room for a graph.
fn tile_rows(number: usize, wide: u16, least: u16, most: u16) -> (u16, u16) {
    let per = usize::from((wide + 1) / (least + 1)).clamp(1, number.max(1));
    // Fewer beside each other look better when their number is even then.
    let per = (per / 2..=per)
        .rev()
        .find(|per| *per > 0 && number.is_multiple_of(*per))
        .unwrap_or(per);
    let rows = number.div_ceil(per) as u16;
    (rows, rows * most)
}

/// The least rows, the most, and how much it grows between them.
pub fn wants(app: &App, part: Part, wide: u16) -> (u16, u16, u16) {
    let model = &app.model;
    let of_tiles = |number: usize, least: u16, most: u16, extra: (u16, u16)| {
        let (low, high) = tile_rows(number, wide, least, most);
        (1 + extra.0 + low, 1 + extra.1 + high)
    };
    let (least, most, weight) = match part {
        Part::Cpu => (5, 22, 13),
        Part::Cores => {
            let (low, high) = of_tiles(model.cores, 7, 4, (0, 0));
            (low, high, 13)
        }
        Part::Memory => (4, 16, 6),
        Part::Disk => {
            let (low, high) = of_tiles(model.drives.len(), 16, 6, (3, 18));
            (low.min(9), high, 14)
        }
        Part::Network => {
            let (low, high) = of_tiles(adapters(app).len() + 1, 22, 6, (3, 14));
            (low, high, 8)
        }
        Part::Graphics => {
            let (low, high) = of_tiles(model.now.gpus.len(), 17, 8, (0, 0));
            (low, high, 8)
        }
        Part::Heat => {
            let (low, high) = of_tiles(model.now.temperatures.len(), 20, 7, (0, 0));
            (
                low.min(5),
                high.max(4 * model.now.temperatures.len().min(4) as u16 + 1),
                4,
            )
        }
        Part::Battery => (2, 3, 1),
    };
    (least, most.max(least), weight)
}

/// The least width of a tile, and its shape.
const DRIVE: (u16, f64) = (13, 9.0);
const CARD: (u16, f64) = (12, 5.0);
const SENSOR: (u16, f64) = (16, 10.0);

/// Equal tiles do not fill every number of rows. This is how many of them a part really takes.
pub fn taken(app: &App, part: Part, wide: u16, rows: u16) -> u16 {
    let place = Rect::new(0, 0, wide, rows.saturating_sub(1));
    let now = &app.model.now;
    let spots = match part {
        Part::Cores => core_tiles(place, app.model.cores).unwrap_or_default(),
        Part::Graphics => some_tiles(place, now.gpus.len(), CARD.0, CARD.1).0,
        Part::Heat => some_tiles(place, now.temperatures.len(), SENSOR.0, SENSOR.1).0,
        _ => return rows,
    };
    end(&spots).map_or(rows, |end| end + 1)
}

/// The row after the last tile.
fn end(spots: &[Spot]) -> Option<u16> {
    spots.iter().map(|spot| spot.bottom.div_ceil(2)).max()
}

/// Several parts below each other, with a street between them when there is room.
pub fn stack(app: &mut App, buf: &mut Buffer, area: Rect, parts: &[Part]) {
    let wants: Vec<_> = parts
        .iter()
        .map(|part| wants(app, *part, area.width))
        .collect();
    let least: u16 = wants.iter().map(|want| want.0).sum();
    let streets = parts.len().saturating_sub(1) as u16;
    let street = u16::from(least + streets <= area.height);
    let rows = share(area.height - streets * street, &wants);
    let rows: Vec<u16> = parts
        .iter()
        .zip(rows)
        .map(|(part, rows)| taken(app, *part, area.width, rows))
        .collect();
    let left = area.height - streets * street - rows.iter().sum::<u16>();
    let mut y = area.y;
    for (n, (part, rows)) in parts.iter().zip(rows).enumerate() {
        // What nobody needs goes to the first graph.
        let rows = rows + if n == 0 { left } else { 0 };
        if rows > 0 {
            let place = Rect {
                y,
                height: rows,
                ..area
            };
            draw(app, buf, place, *part);
            y += rows + street;
        }
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, part: Part) {
    if area.height == 0 || area.width < 16 {
        return;
    }
    fill(buf, area, LAND);
    match part {
        Part::Cpu => cpu(app, buf, area),
        Part::Cores => cores(app, buf, area),
        Part::Memory => memory(app, buf, area),
        Part::Disk => disk(app, buf, area),
        Part::Network => network(app, buf, area),
        Part::Graphics => graphics(app, buf, area),
        Part::Heat => heat(app, buf, area),
        Part::Battery => battery(app, buf, area),
    }
}

/// The first row of a part. Returns where its words end.
pub fn title(buf: &mut Buffer, area: Rect, name: &str, value: &str) -> u16 {
    fill(buf, Rect { height: 1, ..area }, HEAD);
    let x = bold(
        buf,
        area.x + 1,
        area.y,
        area.width - 1,
        &name.to_uppercase(),
        TEXT,
    );
    if value.is_empty() {
        x
    } else {
        bold(buf, x + 2, area.y, area.width, value, HIGH)
    }
}

/// Notes at the right end of a title, the most important first.
pub fn notes(buf: &mut Buffer, from: u16, area: Rect, notes: &[(String, Rgb)]) {
    let end = area.right() - 1;
    let mut fits = 0;
    let mut long = 0;
    for (text, _) in notes {
        let more = width(text) + if fits > 0 { 3 } else { 0 };
        if from + 3 + long + more > end {
            break;
        }
        long += more;
        fits += 1;
    }
    let mut x = end - long;
    for (text, color) in &notes[..fits] {
        x = put(buf, x, area.y, width(text), text, *color) + 3;
    }
}

/// Cells for the scale at the left of a graph.
const SCALE: u16 = 6;

/// Prepares the place of a graph: its ground, its scale, and lines of time. `is_last` leaves room for the
/// times. A click leads to that time in History.
pub fn plot(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    scale: [&str; 3],
    has_times: bool,
) -> Rect {
    let has_times = has_times && area.height >= 5;
    let area = Rect {
        height: area.height - u16::from(has_times),
        ..area
    };
    let inner = Rect {
        x: area.x + SCALE,
        width: area.width.saturating_sub(SCALE + 1),
        ..area
    };
    if inner.width == 0 || inner.height == 0 {
        return Rect::default();
    }
    let (from, step) = (app.model.start(inner.width), Model::step(inner.width));
    let to = from + step * i64::from(inner.width);
    let marks = graph::marks(from, to, inner.width, 12);
    graph::ground(buf, inner, &marks);
    let end = inner.x - 1;
    right(buf, end, inner.y, scale[0], DIM);
    if inner.height >= 5 {
        right(buf, end, inner.y + (inner.height - 1) / 2, scale[1], DIM);
    }
    if inner.height >= 3 {
        right(buf, end, inner.bottom() - 1, scale[2], DIM);
    }
    if has_times {
        graph::times(buf, inner, inner.bottom(), &marks, "now");
    }
    app.hit(inner, Hit::Live(from, step));
    inner
}

fn cpu(app: &mut App, buf: &mut Buffer, area: Rect) {
    let here = &app.model.here;
    let vitals = here.vitals;
    let next = title(buf, area, "CPU", &percent(here.total[CPU]));
    let load = app.model.now.cpu.as_ref().and_then(|cpu| cpu.load);
    let mut facts: Vec<(String, Rgb)> = Vec::new();
    facts.extend(vitals.heat.map(|heat| (format!("{heat:.0}°C"), HIGH)));
    facts.extend(load.map(|load| {
        (
            format!("load {:.1} {:.1} {:.1}", load[0], load[1], load[2]),
            TEXT,
        )
    }));
    facts.extend(vitals.ghz.map(|ghz| (format!("{ghz:.1} GHz"), TEXT)));
    facts.extend(vitals.watts.map(|watts| (format!("{watts:.0} W"), TEXT)));
    let name = app.model.processor();
    if !name.is_empty() {
        facts.push((name, DIM));
    }
    notes(buf, next, area, &facts);
    let wide = area.width.saturating_sub(SCALE + 1);
    let trace = app.model.trace(wide, |column| Some(column.total[CPU]));
    let top = graph::top_percent(graph::highest(&trace));
    let scale = [top, top / 2.0].map(|end| format!("{end:.0}%"));
    let body = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    let inner = plot(app, buf, body, [&scale[0], &scale[1], "0"], true);
    graph::bars(buf, inner, &trace, top, |_, level| work(level));
}

fn cores(app: &mut App, buf: &mut Buffer, area: Rect) {
    let number = app.model.cores;
    let place = below_title(area);
    let spots = core_tiles(place, number);
    let next = title(buf, area, &count(number, "core", "cores"), "");
    let busiest = app.model.here.cores.iter().enumerate();
    let busiest = busiest.max_by(|a, b| a.1.total_cmp(b.1));
    let mut facts = Vec::new();
    if let Some((at, most)) = busiest {
        facts.push((format!("busiest is {} with {most:.0}%", at + 1), TEXT));
    }
    let slim = spots.iter().flatten().map(|spot| spot.width()).min();
    let slim = slim.unwrap_or(0);
    let has_graphs = spots.iter().flatten().all(|spot| spot.halves() >= 3);
    // The number, a space, and up to `100%`.
    let side = u16::from(slim >= number.to_string().len() as u16 + 6);
    let has_percent = slim >= side * 2 + number.to_string().len() as u16 + 5;
    let about = match &spots {
        Some(_) if has_graphs => "each with its last 4 minutes",
        Some(_) => "each with its number and its use in %",
        None => "c shows each with its number",
    };
    facts.push((about.into(), DIM));
    notes(buf, next, area, &facts);
    fill(buf, place, GROUND);
    let here = &app.model.here.cores;
    let Some(spots) = spots else {
        core_strip(buf, place, here);
        return;
    };
    for (n, spot) in spots.into_iter().enumerate() {
        let used = here.get(n).map_or(0.0, |used| f64::from(*used));
        let color = work(used);
        block(buf, spot, color);
        let inside = spot.inside();
        let ink = on(color);
        let (x, end) = (inside.x + side, inside.right() - side);
        put(buf, x, inside.y, 3, &(n + 1).to_string(), ink);
        let text = if has_percent {
            format!("{used:.0}%")
        } else {
            format!("{used:.0}")
        };
        right_bold(buf, end, inside.y, &text, ink);
        let mut graph = Spot {
            left: x,
            right: end,
            ..spot
        };
        let trace = |wide: u16| {
            app.model.trace(wide, |column| {
                column.cores.get(n).map(|used| f64::from(*used))
            })
        };
        if spot.halves() >= 3 {
            graph.top += 2;
            graph::of_work(buf, graph, &trace(graph.width()), color);
        }
    }
}

/// Best with a graph below the numbers.
fn core_tiles(area: Rect, number: usize) -> Option<Vec<Spot>> {
    let least = [(8, 2), (6, 2), (6, 1)];
    // The number, a space, and up to 100.
    let slim = number.to_string().len() as u16 + 4;
    let mut least = least.into_iter().map(|(wide, high)| (slim.max(wide), high));
    least.find_map(|least| tiles(area, number, least, 4.0))
}

/// All cores without numbers, for a place that has no room for them.
pub fn core_strip(buf: &mut Buffer, area: Rect, cores: &[f32]) {
    let halves = usize::from(area.height) * 2;
    let room = usize::from(area.width);
    if room == 0 || halves == 0 || cores.is_empty() {
        return;
    }
    // Whole rows look calmer, so halves are only for many cores.
    let least = cores.len().div_ceil(room).max(1);
    let high = if least * 2 <= halves { 2 } else { 1 };
    // Higher when there is room, but only in full rows.
    let even = (least..=halves / high)
        .rev()
        .find(|rows| cores.len().is_multiple_of(*rows));
    let rows = even.unwrap_or(least);
    let wide = (room / cores.len().div_ceil(rows)).max(1);
    for (n, used) in cores.iter().enumerate() {
        let (column, row) = (n % (room / wide), n / (room / wide));
        let top = area.y * 2 + (row * high) as u16;
        if row * high >= halves {
            return;
        }
        let left = area.x + (column * wide) as u16;
        let spot = Spot {
            left,
            top,
            right: left + wide as u16 - u16::from(wide > 1),
            bottom: top + high as u16,
        };
        block(buf, spot, work(f64::from(*used)));
    }
}

fn memory(app: &mut App, buf: &mut Buffer, area: Rect) {
    let here = &app.model.here;
    let (used, total) = (here.total[MEMORY], app.model.memory_total());
    let next = title(buf, area, "MEMORY", &percent(100.0 * used / total));
    let vitals = here.vitals;
    let mut facts = vec![(format!("{} of {}", bytes(used), bytes(total)), HIGH)];
    facts.extend(
        vitals
            .free
            .map(|free| (format!("{} free", bytes(free)), TEXT)),
    );
    facts.extend(
        vitals
            .cached
            .map(|cached| (format!("{} of files", bytes(cached)), TEXT)),
    );
    facts.extend(
        vitals
            .swap
            .map(|swap| (format!("swap {}", bytes(swap)), TEXT)),
    );
    notes(buf, next, area, &facts);
    let wide = area.width.saturating_sub(SCALE + 1);
    let trace = app.model.trace(wide, |column| Some(column.total[MEMORY]));
    let body = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    let scale = [bytes(total), bytes(total / 2.0)];
    let has_times = area.height >= 9;
    let inner = plot(app, buf, body, [&scale[0], &scale[1], "0"], has_times);
    graph::bars(buf, inner, &trace, total, |_, _| AMOUNT);
}

/// The drive or the adapter that the graph shows, with an arrow on both sides. Returns where it ends.
pub fn choose(app: &mut App, buf: &mut Buffer, (x, y): (u16, u16), is_disk: bool) -> u16 {
    let drives = &app.model.drives;
    let adapters = &app.model.adapters;
    let (name, hits, key) = if is_disk {
        let name = match app.chosen_drive() {
            Some(at) => fit(&drives[at], 20).into_owned(),
            None if drives.len() == 1 => drives[0].clone(),
            None => format!("all {} drives", drives.len()),
        };
        (name, [Hit::Drive(-1), Hit::Drive(1)], "d")
    } else {
        let mut real = adapters.iter().filter(|one| one.1);
        let number = real.clone().count();
        let name = match (app.chosen_adapter(), real.next()) {
            (Some(at), _) => fit(&adapters[at].0, 20).into_owned(),
            (None, Some(only)) if number == 1 => fit(&only.0, 20).into_owned(),
            _ => format!("all {number} adapters"),
        };
        (name, [Hit::Adapter(-1), Hit::Adapter(1)], "n")
    };
    let spot = button(buf, x, y, &format!("‹ {name} ›"), false);
    let half = spot.width / 2;
    let [before, after] = hits;
    app.hit(
        Rect {
            width: half,
            ..spot
        },
        before,
    );
    app.hit(
        Rect {
            x: spot.x + half,
            width: spot.width - half,
            ..spot
        },
        after,
    );
    if buf.area.width >= 100 {
        put(buf, spot.right() + 1, y, 1, key, KEY)
    } else {
        spot.right()
    }
}

/// Both directions with their numbers, in the colors of the graph.
fn directions(buf: &mut Buffer, from: u16, area: Rect, words: [&str; 2], now: [f64; 2]) {
    let long = now.map(per_second);
    let short = now.map(bytes);
    let wide = |all: &[String; 2]| {
        all.iter()
            .chain(&words.map(String::from))
            .map(|text| width(text))
            .sum::<u16>()
    };
    let fits = from + 3 + wide(&long) + 5 < area.right();
    let [first, second] = if fits { long } else { short };
    let texts = [(words[0], first, AMOUNT), (words[1], second, BACK)];
    notes(
        buf,
        from,
        area,
        &texts.map(|(word, text, color)| (format!("{word} {text}"), color)),
    );
}

fn flow_graph(app: &mut App, buf: &mut Buffer, area: Rect, traces: [&Trace; 2]) {
    let most = traces.map(graph::highest);
    let top = graph::top_bytes(most[0].max(most[1]));
    let text = bytes(top);
    let inner = plot(app, buf, area, [&text, "0", &text], false);
    graph::flows(buf, inner, traces[0], traces[1], top, [AMOUNT, BACK]);
}

fn disk(app: &mut App, buf: &mut Buffer, area: Rect) {
    let chosen = app.chosen_drive();
    let number = app.model.drives.len();
    let next = title(buf, area, "DISK", "");
    let next = choose(app, buf, (next + 1, area.y), true);
    let here = &app.model.here;
    let now = match chosen {
        Some(at) => here.drives.get(at).map_or([0.0; 2], |part| part.flow),
        None => [here.total[READ], here.total[WRITE]],
    };
    directions(buf, next, area, ["read", "written"], now);
    let body = below_title(area);
    let rows = below_graph(body.height, tile_rows(number, area.width, 16, 1).0);
    let (spots, _) = some_tiles(Rect::new(0, 0, area.width, rows), number, DRIVE.0, DRIVE.1);
    let rows = end(&spots).unwrap_or(rows);
    let graph = Rect {
        height: body.height - rows,
        ..body
    };
    let wide = area.width.saturating_sub(SCALE + 1);
    let trace = |side: usize| {
        app.model.trace(wide, |column| match chosen {
            Some(at) => column.drives.get(at).map(|part| part.flow[side]),
            None => Some(column.total[READ + side]),
        })
    };
    let traces = [trace(0), trace(1)];
    flow_graph(app, buf, graph, [&traces[0], &traces[1]]);
    let place = Rect {
        y: graph.bottom(),
        height: rows,
        ..body
    };
    drives(app, buf, place, chosen);
}

fn below_title(area: Rect) -> Rect {
    Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    }
}

/// Rows for the tiles below a graph. They are higher when there is room, and then have graphs too.
fn below_graph(room: u16, rows: u16) -> u16 {
    let high = (room / 2 / rows.max(1)).clamp(1, 6);
    (rows * high).min(room.saturating_sub(3))
}

/// The last minutes of one tile, below its words.
fn tile_graph(
    app: &App,
    buf: &mut Buffer,
    spot: Spot,
    rows: u16,
    ground: Rgb,
    of: impl Fn(&Column) -> Option<f64>,
    top: impl Fn(f64) -> f64,
) {
    let graph = Spot {
        left: spot.left + 1,
        right: spot.right.saturating_sub(1),
        top: (spot.inside().y + rows) * 2,
        ..spot
    };
    if graph.halves() >= 3 && graph.top < graph.bottom {
        let trace = app.model.trace(graph.width(), of);
        let top = top(graph::highest(&trace));
        graph::soft(buf, graph, &trace, top, ground);
    }
}

/// As many tiles as fit. When some are missing, the last tile says how many.
fn some_tiles(area: Rect, number: usize, least: u16, shape: f64) -> (Vec<Spot>, usize) {
    for shown in (1..=number).rev() {
        if let Some(spots) = tiles(area, shown, (least, 1), shape) {
            let missing = if shown < number {
                number - shown + 1
            } else {
                0
            };
            return (spots, missing);
        }
    }
    (Vec::new(), number)
}

/// How full each drive is. A click chooses one.
fn drives(app: &mut App, buf: &mut Buffer, area: Rect, chosen: Option<usize>) {
    fill(buf, area, GROUND);
    let mut order: Vec<usize> = (0..app.model.drives.len()).collect();
    let (spots, missing) = some_tiles(area, order.len(), DRIVE.0, DRIVE.1);
    if missing > 0 {
        // The fullest ones must not be missing.
        let full = |at: &usize| app.model.here.drives.get(*at).and_then(|part| part.full);
        order.sort_by(|a, b| full(b).unwrap_or(0.0).total_cmp(&full(a).unwrap_or(0.0)));
    }
    let last = spots.len().saturating_sub(1);
    for (n, (at, spot)) in order.into_iter().zip(spots).enumerate() {
        if missing > 0 && n == last {
            more_tile(app, buf, spot, missing);
            return;
        }
        let part = app.model.here.drives.get(at).copied().unwrap_or_default();
        let full = part.full.unwrap_or(0.0);
        let color = match full {
            _ if full >= 0.9 => FULL_BAD,
            _ if full >= 0.8 => FULL_WARN,
            _ => FULL,
        };
        let is_chosen = chosen == Some(at);
        level(buf, spot, full, color, EMPTY);
        let inside = spot.inside();
        let end = inside.right() - 1;
        let text = format!("{:.0}%", full * 100.0);
        let room = inside.width.saturating_sub(width(&text) + 3);
        let name = &app.model.drives[at];
        put(buf, inside.x + 1, inside.y, room, name, HIGH);
        right_bold(buf, end, inside.y, &text, HIGH);
        if inside.height >= 2 {
            let disk = app.model.now.disks.iter().find(|disk| disk.mount == *name);
            let free = disk.map_or(0, |disk| disk.total.saturating_sub(disk.used));
            let free = format!("{} free", bytes(free as f64));
            let next = put(
                buf,
                inside.x + 1,
                inside.y + 1,
                inside.width - 1,
                &free,
                TEXT,
            );
            let rate = part.flow[0] + part.flow[1];
            let rate = if rate >= 1024.0 {
                per_second(rate)
            } else {
                String::new()
            };
            if next + width(&rate) + 1 < end {
                right(buf, end, inside.y + 1, &rate, HIGH);
            }
            let both = |column: &Column| {
                column
                    .drives
                    .get(at)
                    .map(|part| part.flow[0] + part.flow[1])
            };
            tile_graph(app, buf, spot, 2, EMPTY, both, graph::top_bytes);
        }
        if is_chosen {
            mark(buf, spot);
        }
        app.hit(spot.around(), Hit::DriveAt(at));
    }
}

/// The chosen tile has a bright edge.
fn mark(buf: &mut Buffer, spot: Spot) {
    let edge = Spot {
        right: spot.left + 1,
        ..spot
    };
    block(buf, edge, HIGH);
}

/// Stands for the tiles that have no room, and leads to the page that has it.
fn more_tile(app: &mut App, buf: &mut Buffer, spot: Spot, missing: usize) {
    block(buf, spot, BUTTON);
    let inside = spot.inside();
    let text = format!("+{missing} more");
    put(buf, inside.x + 1, inside.y, inside.width - 1, &text, HIGH);
    app.hit(spot.around(), Hit::Key(KeyCode::Char('c')));
}

/// The adapters to show, as their places in the model. The virtual ones are many and come only when
/// somebody wants them, or when there are no others.
pub fn adapters(app: &App) -> Vec<usize> {
    let all = &app.model.adapters;
    let has_real = all.iter().any(|one| one.1);
    let shown = (0..all.len()).filter(|at| all[*at].1 || app.has_virtuals || !has_real);
    shown.collect()
}

fn network(app: &mut App, buf: &mut Buffer, area: Rect) {
    let chosen = app.chosen_adapter();
    let shown = adapters(app);
    let real = app.model.adapters.iter().filter(|one| one.1).count();
    let next = title(buf, area, "NETWORK", "");
    let next = choose(app, buf, (next + 1, area.y), false);
    let here = &app.model.here;
    let now = match chosen {
        Some(at) => here.adapters.get(at).map_or([0.0; 2], |part| part.flow),
        None => [here.total[DOWN], here.total[UP]],
    };
    directions(buf, next, area, ["down", "up"], now);
    let body = below_title(area);
    let virtuals = app.model.adapters.len() - real;
    let number = shown.len() + usize::from(virtuals > 0 && real > 0);
    let rows = below_graph(body.height, tile_rows(number, area.width, 22, 1).0);
    let graph = Rect {
        height: body.height - rows,
        ..body
    };
    let wide = area.width.saturating_sub(SCALE + 1);
    let trace = |side: usize| {
        app.model.trace(wide, |column| match chosen {
            Some(at) => column.adapters.get(at).map(|part| part.flow[side]),
            None => Some(column.total[DOWN + side]),
        })
    };
    let traces = [trace(0), trace(1)];
    flow_graph(app, buf, graph, [&traces[0], &traces[1]]);
    let place = Rect {
        y: graph.bottom(),
        height: rows,
        ..body
    };
    fill(buf, place, GROUND);
    let (spots, missing) = some_tiles(place, number, 18, 10.0);
    let last = spots.len().saturating_sub(1);
    for (n, spot) in spots.into_iter().enumerate() {
        if missing > 0 && n == last {
            more_tile(app, buf, spot, missing);
            return;
        }
        let inside = spot.inside();
        let (x, end) = (inside.x + 1, inside.right() - 1);
        let Some(at) = shown.get(n).copied() else {
            block(buf, spot, BUTTON);
            let text = if app.has_virtuals {
                format!("v  hide {virtuals} virtual")
            } else {
                format!("v  {virtuals} virtual ones")
            };
            put(buf, x, inside.y, end - x, &text, HIGH);
            bold(buf, x, inside.y, 1, "v", KEY);
            app.hit(spot.around(), Hit::Virtuals);
            continue;
        };
        block(buf, spot, EMPTY);
        let name = app.model.adapters[at].0.clone();
        let part = app.model.here.adapters.get(at).copied().unwrap_or_default();
        let flows = part.flow.map(|rate| {
            if rate >= 1024.0 {
                bytes(rate)
            } else {
                "·".into()
            }
        });
        let text = format!("↓{} ↑{}", flows[0], flows[1]);
        let room = inside.width.saturating_sub(width(&text) + 3);
        put(buf, x, inside.y, room, &name, HIGH);
        let up = width(&flows[1]) + 1;
        right(buf, end, inside.y, &format!("↑{}", flows[1]), BACK);
        right(buf, end - up - 1, inside.y, &format!("↓{}", flows[0]), KEY);
        if inside.height >= 2 {
            let mut all = app.model.now.networks.iter();
            if let Some(one) = all.find(|one| one.name == name) {
                let (down, up) = (bytes(one.down_total as f64), bytes(one.up_total as f64));
                let texts = [
                    format!("in all ↓{down} ↑{up}"),
                    format!("↓{down} ↑{up} in all"),
                    format!("↓{down} ↑{up}"),
                ];
                let fits = texts.iter().find(|text| width(text) <= end - x);
                put(
                    buf,
                    x,
                    inside.y + 1,
                    end - x,
                    fits.unwrap_or(&texts[2]),
                    DIM,
                );
            }
            let both = |column: &Column| {
                column
                    .adapters
                    .get(at)
                    .map(|part| part.flow[0] + part.flow[1])
            };
            tile_graph(app, buf, spot, 2, EMPTY, both, graph::top_bytes);
        }
        if chosen == Some(at) {
            mark(buf, spot);
        }
        app.hit(spot.around(), Hit::AdapterAt(at));
    }
}

fn graphics(app: &mut App, buf: &mut Buffer, area: Rect) {
    let cards = &app.model.now.gpus;
    let next = title(buf, area, "GRAPHICS", "");
    let watts: f32 = cards.iter().filter_map(|card| card.watts).sum();
    let mut facts = vec![(count(cards.len(), "card", "cards"), TEXT)];
    if watts > 0.0 {
        facts.push((format!("{watts:.0} W together"), TEXT));
    }
    notes(buf, next, area, &facts);
    let place = below_title(area);
    fill(buf, place, GROUND);
    let (spots, missing) = some_tiles(place, cards.len(), CARD.0, CARD.1);
    let last = spots.len().saturating_sub(1);
    let mut left_over = None;
    for (n, (card, spot)) in cards.iter().zip(spots).enumerate() {
        if missing > 0 && n == last {
            left_over = Some(spot);
            break;
        }
        let used = app.model.here.cards.get(n).map_or(0.0, |card| card[0]);
        let color = if card.usage.is_some() && !card.asleep {
            work(used)
        } else {
            EMPTY
        };
        block(buf, spot, color);
        let (inside, ink) = (spot.inside(), on(color));
        let (x, end) = (inside.x + 1, inside.right() - 1);
        let use_of = match card.usage {
            _ if card.asleep => "asleep".into(),
            Some(_) => format!("{used:.0}%"),
            None => String::new(),
        };
        let room = (end - x).saturating_sub(width(&use_of) + 2);
        let number = format!("card {}", n + 1);
        let name = if width(&card.name) <= room {
            &card.name
        } else {
            &number
        };
        put(buf, x, inside.y, room, name, ink);
        right_bold(buf, end, inside.y, &use_of, ink);
        let mut lines: Vec<String> = Vec::new();
        if let (Some(used), Some(of)) = (card.memory_used, card.memory_total) {
            lines.push(format!("{} of {}", bytes(used as f64), bytes(of as f64)));
        }
        let mut more = Vec::new();
        more.extend(card.celsius.map(|heat| format!("{heat:.0}°C")));
        more.extend(card.watts.map(|watts| format!("{watts:.0} W")));
        let more = more.join("  ");
        let mut y = inside.y + 1;
        if y < inside.bottom()
            && let Some(memory) = lines.first()
        {
            let next = put(buf, x, y, end - x, memory, ink);
            if next + width(&more) < end {
                right(buf, end, y, &more, ink);
            } else {
                lines.push(more.clone());
            }
            y += 1;
        } else {
            lines = vec![String::new(), more];
        }
        if y < inside.bottom()
            && let Some(more) = lines.get(1)
        {
            put(buf, x, y, end - x, more, ink);
            y += 1;
        }
        let graph = Spot {
            left: x,
            right: end,
            top: y * 2,
            ..spot
        };
        if card.usage.is_some() {
            let trace = app.model.trace(graph.width(), |column| {
                column.cards.get(n).map(|card| card[0])
            });
            graph::of_work(buf, graph, &trace, color);
        }
    }
    if let Some(spot) = left_over {
        more_tile(app, buf, spot, missing);
    }
}

/// What a sensor sits in, in a word that a person knows.
fn sensor(label: &str) -> Option<&'static str> {
    let small = label.to_lowercase();
    let is = |names: &[&str]| names.iter().any(|name| small.contains(name));
    match () {
        () if is_of_processor(label) => "processor",
        () if is(&["nvme", "drivetemp", "ssd"]) => "drive",
        () if is(&["wifi", "iwl", "ath", "mt7", "r8169", "eth", "phy"]) => "network",
        () if is(&["acpi", "pch", "board", "nct", "it8"]) => "board",
        () if is(&["gpu", "nouveau", "radeon"]) => "graphics",
        () => return None,
    }
    .into()
}

fn heat(app: &mut App, buf: &mut Buffer, area: Rect) {
    let mut sensors = app.model.now.temperatures.clone();
    title(buf, area, "TEMPERATURES", "");
    let place = below_title(area);
    fill(buf, place, GROUND);
    let (spots, missing) = some_tiles(place, sensors.len(), SENSOR.0, SENSOR.1);
    if missing > 0 {
        sensors.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
    }
    let last = spots.len().saturating_sub(1);
    for (n, (sensor_of, spot)) in sensors.iter().zip(spots).enumerate() {
        if missing > 0 && n == last {
            more_tile(app, buf, spot, missing);
            return;
        }
        let heat = f64::from(sensor_of.celsius);
        // Many sensors do not say what is too much for them.
        let limit = sensor_of.critical.map_or(100.0, f64::from).max(1.0);
        let color = match heat / limit {
            part if part >= 0.98 => FULL_BAD,
            part if part >= 0.9 => FULL_WARN,
            _ => FULL,
        };
        level(buf, spot, heat / limit, color, EMPTY);
        let inside = spot.inside();
        let (x, end) = (inside.x + 1, inside.right() - 1);
        let text = format!("{heat:.0}°C");
        let room = (end - x).saturating_sub(width(&text) + 1);
        // The word for people, and the name of the sensor when it fits or when the word is not enough.
        let label = sensor_of.label.as_str();
        let word = sensor(label);
        let twins = sensors
            .iter()
            .filter(|one| sensor(&one.label) == word)
            .count();
        let both = word.map_or(label.into(), |word| format!("{word} {label}"));
        let name = match word {
            _ if width(&both) <= room => &both,
            Some(word) if twins < 2 => word,
            _ => label,
        };
        put(buf, x, inside.y, room, name, HIGH);
        right_bold(buf, end, inside.y, &text, HIGH);
        if inside.height >= 2 {
            let place = app
                .model
                .now
                .temperatures
                .iter()
                .position(|one| one == sensor_of);
            let own = |column: &Column| column.heats.get(place?).copied();
            let most = graph::highest(&app.model.trace(60, own));
            let mut text = format!("highest {most:.0}°C");
            let limit_of = sensor_of
                .critical
                .map(|limit| format!(", limit {limit:.0}°C"));
            text.push_str(
                &limit_of
                    .filter(|more| width(&text) + width(more) <= end - x)
                    .unwrap_or_default(),
            );
            put(buf, x, inside.y + 1, end - x, &text, TEXT);
            tile_graph(app, buf, spot, 2, EMPTY, own, |_| limit);
        }
    }
}

fn battery(app: &mut App, buf: &mut Buffer, area: Rect) {
    title(buf, area, "BATTERY", "");
    let place = below_title(area);
    fill(buf, place, GROUND);
    let all = app.model.now.batteries.clone();
    let (spots, _) = some_tiles(place, all.len(), 24, 10.0);
    for (one, spot) in all.iter().zip(spots) {
        let is_low = one.percent < 15.0 && one.state == "discharging";
        let color = if is_low { FULL_BAD } else { FULL };
        level(buf, spot, f64::from(one.percent) / 100.0, color, EMPTY);
        let inside = spot.inside();
        let x = bold(
            buf,
            inside.x + 1,
            inside.y,
            6,
            &format!("{:.0}%", one.percent),
            HIGH,
        );
        let mut words = vec![one.state.clone()];
        if let Some(left) = one.seconds_left {
            let left = short(left as i64);
            let is_filling = one.state == "charging";
            words.push(if is_filling {
                format!("full in {left}")
            } else {
                format!("{left} left")
            });
        }
        words.extend(one.watts.map(|watts| format!("{watts:.1} W")));
        let words: Vec<(&str, Rgb)> = words.iter().map(|word| (word.as_str(), HIGH)).collect();
        say(buf, x + 2, inside.y, inside.right() - 1, &words);
    }
}

/// One tile for each part of the machine, with its number and its last minutes, for a small window.
pub fn vitals(app: &mut App, buf: &mut Buffer, area: Rect) {
    fill(buf, area, GROUND);
    let here = &app.model.here;
    let total = app.model.memory_total();
    let mut all: Vec<(&str, String, Rgb, Trace, f64)> = Vec::new();
    let wide = 24;
    let model = &app.model;
    let flow = |name, field: usize| {
        let trace = model.trace(wide, |column| {
            Some(column.total[field] + column.total[field + 1])
        });
        let now = here.total[field] + here.total[field + 1];
        let top = graph::top_bytes(graph::highest(&trace));
        (name, per_second(now), EMPTY, trace, top)
    };
    let used = here.total[CPU];
    all.push((
        "cpu",
        percent(used),
        work(used),
        model.trace(wide, |column| Some(column.total[CPU])),
        100.0,
    ));
    all.push((
        "mem",
        percent(100.0 * here.total[MEMORY] / total),
        EMPTY,
        model.trace(wide, |column| Some(column.total[MEMORY])),
        total,
    ));
    all.push(flow("disk", READ));
    all.push(flow("net", DOWN));
    let cards = here.cards.len();
    if cards > 0 {
        let most = |cards: &[[f64; 2]]| cards.iter().map(|card| card[0]).fold(0.0, f64::max);
        let used = most(&here.cards);
        let trace = model.trace(wide, |column| Some(most(&column.cards)));
        all.push(("gpu", format!("{used:.0}%"), work(used), trace, 100.0));
    }
    if let Some(heat) = here.vitals.heat {
        let trace = model.trace(wide, |column| column.vitals.heat);
        all.push(("heat", format!("{heat:.0}°C"), EMPTY, trace, 100.0));
    }
    let Some(spots) = tiles(area, all.len(), (11, 1), 5.0) else {
        return;
    };
    for ((name, text, color, trace, top), spot) in all.into_iter().zip(spots) {
        block(buf, spot, color);
        let (inside, ink) = (spot.inside(), on(color));
        let (x, end) = (inside.x + 1, inside.right() - 1);
        put(buf, x, inside.y, end - x, name, ink);
        // Without room, an amount in a second loses its unit rather than its distance to the name.
        let fits = width(name) + width(&text) < end - x;
        let text = if fits {
            text.as_str()
        } else {
            text.trim_end_matches("/s")
        };
        right_bold(buf, end, inside.y, text, ink);
        let graph = Spot {
            left: x,
            right: end,
            top: inside.y * 2 + 2,
            ..spot
        };
        if graph.halves() >= 2 {
            let trace: Trace = trace[trace.len().saturating_sub(graph.width().into())..].to_vec();
            graph::soft(buf, graph, &trace, top, color);
        }
        app.hit(spot.around(), Hit::Key(KeyCode::Char('c')));
    }
}

/// For how long something runs, from when it started in Unix seconds.
pub fn age(app: &App, started: u64) -> String {
    short(app.model.now.time / SECOND - started as i64)
}
