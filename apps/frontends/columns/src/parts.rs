//! What each resource is made of: cores, kinds of memory, drives and adapters, and the graphics cards.

use kit::{Battery, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::graph;
use crate::grid::{Column, Grid, What};
use crate::paint::*;
use crate::scene::Scene;
use crate::table::{amount, short_amount};
use crate::words::{bytes, count, fit, short, width};

/// Cores that stand in one row, so that one can count them.
const ROWS: [usize; 15] = [1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 24, 32, 40, 48];
/// With this many cells, a core also shows its last minutes.
const WITH_LANE: u16 = 15;

fn digits(count: usize) -> u16 {
    count.to_string().len() as u16
}

/// How many cores stand in one row, so that all fit. None when there is no room for all.
fn per_row(count: usize, wide: u16, rows: u16) -> Option<usize> {
    let cell = digits(count) + 5;
    let fits = usize::from((wide + 1) / cell);
    ROWS.into_iter()
        .chain([fits])
        .find(|per| *per <= fits && *per > 0 && count.div_ceil(*per) <= rows.into())
}

/// The rows that all cores need at most this wide. None when that is more than `most`.
pub fn core_rows(count: usize, wide: u16, most: u16) -> Option<u16> {
    let per = per_row(count, wide, most)?;
    Some(count.div_ceil(per) as u16)
}

/// Every core with its number and its percent, on a ground as bright as it is busy. Without room for all,
/// the busiest ones. Returns the row after them, as all parts of a column do.
pub fn cores(buf: &mut Buffer, area: Rect, scene: &Scene) -> u16 {
    let all = &scene.here.cores;
    let mut order: Vec<usize> = (0..all.len()).collect();
    let per = per_row(all.len(), area.width, area.height).unwrap_or_else(|| {
        // On average over the graph, so that the order is calm.
        let sum = |n: usize| -> f32 {
            let columns = scene.columns.iter();
            columns.filter_map(|column| column.cores.get(n)).sum()
        };
        let sums: Vec<f32> = (0..all.len()).map(sum).collect();
        order.sort_by(|a, b| sums[*b].total_cmp(&sums[*a]));
        let per = usize::from((area.width / 27).max(1));
        order.truncate(per * usize::from(area.height));
        per
    });
    let digits = digits(all.len());
    let edge = |n: usize| area.x + ((usize::from(area.width) + 1) * n / per) as u16;
    for (at, n) in order.iter().copied().enumerate() {
        let load = f64::from(all[n]);
        let (x, y) = (edge(at % per), area.y + (at / per) as u16);
        let end = edge(at % per + 1) - 1;
        let number = format!("{:>1$}", n + 1, usize::from(digits));
        let text = if load >= 99.5 {
            "100".into()
        } else {
            format!("{load:.0}%")
        };
        let color = ice(load / 100.0);
        if end - x >= WITH_LANE {
            put(buf, x, y, digits, &number, DIM);
            let from = x + digits + 1;
            let gap = if per > 1 { 5 } else { 4 };
            let wide = (end - gap).saturating_sub(from).min(scene.width());
            // Several in a row: each number stands beside its graph.
            let end = if per > 1 { from + wide + 5 } else { end };
            let last = &scene.columns[usize::from(scene.width() - wide)..];
            let parts = last.iter().map(|column| {
                let load = column.cores.get(n);
                load.map(|load| graph::height(What::Cpu, f64::from(*load), 100.0))
            });
            let spot = Rect::new(from, y, wide, 1);
            graph::lane(buf, spot, mix(color, ice(0.75), 0.6), parts);
            right_bold(buf, end, y, &text, mix(color, HIGH, 0.5));
        } else {
            fill(buf, Rect::new(x, y, end - x, 1), color);
            put(buf, x, y, digits, &number, on(color));
            right_bold(buf, end, y, &text, on(color));
        }
    }
    area.y + order.len().div_ceil(per) as u16
}

/// Every core with a graph of its own, as large as there is room for.
pub fn large_cores(buf: &mut Buffer, area: Rect, scene: &Scene) {
    let all = &scene.here.cores;
    let beside = digits(all.len()) + 6;
    let shapes = ROWS.into_iter().map(|per| {
        let rows = all.len().div_ceil(per).max(1) as u16;
        let cell = (area.width + 1) / per as u16;
        let wide = cell.saturating_sub(beside + 2).min(scene.width());
        (wide * (area.height / rows).min(8), wide, per, rows)
    });
    let best = shapes
        .filter(|shape| shape.1 >= 8)
        .max_by_key(|shape| (shape.0, all.len().is_multiple_of(shape.2), shape.2));
    let Some((_, wide, per, rows)) = best.filter(|shape| shape.0 >= shape.1 * 2) else {
        cores(buf, area, scene);
        return;
    };
    let each = (area.height / rows).min(8);
    let last = &scene.columns[usize::from(scene.width() - wide)..];
    for (n, load) in all.iter().enumerate() {
        let load = f64::from(*load);
        let x = area.x + (usize::from(area.width + 1) * (n % per) / per) as u16;
        let y = area.y + (n / per) as u16 * each;
        let color = ice(load / 100.0);
        let parts = last.iter().map(|column| {
            let load = column.cores.get(n).filter(|_| column.is_there)?;
            Some(graph::height(What::Cpu, f64::from(*load), 100.0).max(0.01))
        });
        right(buf, x + beside - 6, y, &(n + 1).to_string(), TEXT);
        let spot = Rect::new(x + beside - 5, y, wide, each);
        graph::lane(buf, spot, mix(color, ice(0.75), 0.6), parts);
        let text = format!("{load:.0}%");
        let end = spot.right() + 5;
        right_bold(buf, end, y, &text, mix(color, HIGH, 0.5));
    }
}

/// The kinds of memory with their parts of the whole.
fn kinds(app: &App, scene: &Scene) -> Vec<(&'static str, f64, f64, Rgb)> {
    let total = app.model.memory_total();
    let used = scene.here.total[What::Memory.fields()[0]];
    let vitals = &scene.here.vitals;
    let mut all = vec![("used", used, total, FULL)];
    if let Some(cached) = vitals.cached {
        all.push(("files", cached, total, OTHER));
    }
    all.push(("free", vitals.free.unwrap_or(total - used), total, OTHER));
    let swap = app.model.now.memory.as_ref();
    let swap = swap.map_or(0.0, |memory| memory.swap_total as f64);
    if let Some(used) = vitals.swap {
        let color = if used > swap * 0.8 { WARN } else { FULL };
        all.push(("swap", used, swap, color));
    }
    all
}

pub fn memory_rows(app: &App, scene: &Scene) -> u16 {
    kinds(app, scene).len() as u16
}

pub fn memory(app: &App, buf: &mut Buffer, column: &Column, y: u16, rows: u16, scene: &Scene) {
    let all = kinds(app, scene);
    // With room, the bars have rows of their own, and each kind stands by itself.
    let each = (usize::from(rows) / all.len()).clamp(1, 3) as u16;
    for (n, (word, value, total, color)) in (0..).zip(all) {
        let y = y + n * each;
        let part = value / total.max(1.0);
        put(buf, column.x, y, 5, word, TEXT);
        right(buf, column.right(), y, &bytes(value), HIGH);
        if each == 1 {
            let wide = column.lane.saturating_sub(6);
            bar(buf, column.x + 6, y, wide, part, color);
        } else {
            let text = format!("{:.0}% of {}", part * 100.0, bytes(total));
            put(buf, column.x + 6, y, column.lane - 6, &text, DIM);
            bar(buf, column.x, y + 1, column.width, part, color);
        }
    }
}

/// Orange or red when a rule says so, or when it is nearly full.
fn fullness(app: &App, mount: &str, full: f64) -> Rgb {
    let alerts = app.extra().alerts.iter();
    let own = alerts.filter(|alert| alert.subject == mount);
    let worst = own.map(|alert| Trouble::of(&alert.severity)).max();
    match worst {
        Some(how) if how != Trouble::None => trouble(how),
        _ if full > 0.97 => BAD,
        _ if full > 0.9 => WARN,
        _ => FULL,
    }
}

/// How full each drive is, and what it does. A click shows only this one in the graph.
pub fn drives(
    app: &mut App,
    buf: &mut Buffer,
    column: &Column,
    y: u16,
    rows: u16,
    scene: &Scene,
) -> u16 {
    let chosen = app.chosen(What::Disk);
    let mut all: Vec<(usize, f64, [f64; 2])> = Vec::new();
    for (at, part) in scene.here.drives.iter().enumerate() {
        if let Some(full) = part.full {
            all.push((at, full, part.flow));
        }
    }
    let fits = usize::from(rows);
    let more = all.len().saturating_sub(fits);
    if more > 0 {
        // The fullest first, and the last row says how many are not shown.
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all.truncate(fits.saturating_sub(1));
    }
    let mut names = all.iter().map(|one| width(&app.model.drives[one.0]));
    let long = names.by_ref().max().unwrap_or(0);
    let end = column.right();
    let mut row = y;
    for (at, full, [read, write]) in all {
        let name = app.model.drives[at].clone();
        let color = fullness(app, &name, full);
        let is_on = chosen == Some(at);
        let line = Rect::new(column.x - 1, row, column.width + 1, 1);
        if is_on {
            fill(buf, line, PICKED);
        }
        let tone = match color {
            FULL if is_on => HIGH,
            FULL => TEXT,
            color => color,
        };
        let text = format!("{:.0}%", full * 100.0);
        if column.width >= 20 {
            // Name, how full, free space, and what it does if there is room.
            let label = long.min(column.width / 3);
            put(buf, column.x, row, label, &name, tone);
            let busy = if column.width >= 36 { 12 } else { 0 };
            let from = column.x + label + 1;
            let wide = (end - 5).saturating_sub(from + busy);
            bar(buf, from, row, wide, full, color);
            if busy > 0 {
                flows(buf, end - 5, row, [read, write], ["↑", "↓"]);
            }
            right(
                buf,
                end,
                row,
                &text,
                if color == FULL { HIGH } else { color },
            );
        } else {
            let room = column.width.saturating_sub(width(&text) + 1);
            put(buf, column.x, row, room, &name, tone);
            right(
                buf,
                end,
                row,
                &text,
                if color == FULL { HIGH } else { color },
            );
        }
        app.hit(line, Hit::DriveAt(at));
        row += 1;
    }
    if more > 0 && rows > 1 {
        let text = format!("{} more", more + 1);
        put(buf, column.x, row, column.width, &text, TEXT);
        right(buf, end, row, "d", KEY);
        app.hit(column.area(row, 1), Hit::Drive(1));
        row += 1;
    }
    row
}

/// `↓1.1M ↑6.4M`, or dots where nothing happens.
fn flows(buf: &mut Buffer, end: u16, y: u16, flow: [f64; 2], signs: [&str; 2]) {
    for (n, (value, sign)) in flow.into_iter().zip(signs).enumerate() {
        let end = end - if n == 0 { 6 } else { 0 };
        if value < 1024.0 {
            right(buf, end, y, "·", RULE);
        } else {
            let text = bytes(value);
            put(buf, end - width(&text) - 1, y, 1, sign, DIM);
            right(buf, end, y, &text, TEXT);
        }
    }
}

/// The adapters in sight. The virtual ones only when they are asked for, or when there are no others.
pub fn adapters(app: &App) -> Vec<usize> {
    let all = &app.model.adapters;
    let has_real = all.iter().any(|one| one.1);
    let of = |is_real: bool| {
        let all = all.iter().enumerate();
        all.filter(move |one| one.1.1 == is_real)
            .map(|(at, _)| at)
            .collect::<Vec<_>>()
    };
    let mut shown = of(true);
    if app.has_virtuals || !has_real {
        shown.extend(of(false));
    }
    shown
}

/// The adapters with what goes through them. One line says how many virtual ones there are.
pub fn network(
    app: &mut App,
    buf: &mut Buffer,
    column: &Column,
    y: u16,
    rows: u16,
    scene: &Scene,
) -> u16 {
    let chosen = app.chosen(What::Network);
    let shown = adapters(app);
    let is_line = column.width >= 20;
    let virtuals = app.model.adapters.iter().filter(|one| !one.1).count();
    let rest = u16::from(virtuals > 0 && virtuals < app.model.adapters.len());
    let end = column.right();
    let mut row = y;
    let bottom = y + rows;
    // With room, a second line says what went through since the start.
    let has_totals = is_line && usize::from(rows) >= shown.len() * 3 + usize::from(rest);
    let each = if is_line && !has_totals { 1 } else { 2 };
    for at in shown {
        if row + each + rest > bottom {
            break;
        }
        let (name, is_real) = app.model.adapters[at].clone();
        let part = scene.here.adapters.get(at).copied().unwrap_or_default();
        let is_on = chosen == Some(at);
        let line = Rect::new(column.x - 1, row, column.width + 1, each);
        if is_on {
            fill(buf, line, PICKED);
        }
        let color = match is_real {
            _ if is_on => HIGH,
            true => TEXT,
            false => DIM,
        };
        let room = if is_line {
            column.width - 13
        } else {
            column.width
        };
        put(buf, column.x, row, room, &name, color);
        let last = row + u16::from(!is_line);
        if column.width >= 12 {
            flows(buf, end, last, part.flow, ["↓", "↑"]);
        } else {
            let text = bytes(part.flow[0] + part.flow[1]);
            right(buf, end, last, &format!("{text}/s"), TEXT);
        }
        if has_totals {
            let mut all = app.model.now.networks.iter();
            if let Some(one) = all.find(|one| one.name == name) {
                put(buf, column.x, row + 1, room, "since boot", DIM);
                let totals = [one.down_total as f64, one.up_total as f64];
                flows(buf, end, row + 1, totals, ["↓", "↑"]);
            }
        }
        app.hit(line, Hit::AdapterAt(at));
        row += each + u16::from(has_totals);
    }
    if rest > 0 && row < bottom {
        // With room, some air above it.
        row += u16::from(row + 1 < bottom && !is_line);
        let word = if app.has_virtuals { "▼" } else { "▶" };
        let text = if is_line {
            format!("{word} {virtuals} virtual ones")
        } else if column.width >= 13 {
            format!("{word} {virtuals} virtual")
        } else {
            format!("{virtuals} more")
        };
        put(buf, column.x, row, column.width, &text, TEXT);
        right(buf, end, row, "v", KEY);
        app.hit(column.area(row, 1), Hit::Virtuals);
        row += 1;
    }
    row
}

/// Plain words for the names that sensors have.
fn place(label: &str) -> &str {
    let first = label.split_whitespace().next().unwrap_or("");
    match first {
        "k10temp" | "coretemp" | "zenpower" | "cpu_thermal" => "processor",
        "nouveau" | "amdgpu" | "radeon" | "i915" | "nvidia" => "graphics",
        "nvme" | "drivetemp" => "drive",
        "acpitz" => "board",
        _ if first.starts_with("nct") || first.starts_with("it8") => "board",
        _ if first.starts_with("r8") || first.starts_with("iwl") || first.starts_with("mt7") => {
            "network"
        }
        _ => label,
    }
}

/// A name, a value and its color.
type Said = (String, String, Rgb);

/// The warmest sensor of each part of the machine, the warmest first.
pub fn heat(app: &App) -> Vec<Said> {
    let mut all: Vec<(&str, f32, Rgb)> = Vec::new();
    for sensor in &app.model.now.temperatures {
        let limit = sensor
            .critical
            .filter(|limit| (60.0..130.0).contains(limit));
        let color = match limit.unwrap_or(95.0) - sensor.celsius {
            ..=0.0 => BAD,
            ..=8.0 => WARN,
            _ => HIGH,
        };
        let name = place(&sensor.label);
        match all.iter_mut().find(|one| one.0 == name) {
            Some(one) if one.1 < sensor.celsius => (one.1, one.2) = (sensor.celsius, color),
            Some(_) => {}
            None => all.push((name, sensor.celsius, color)),
        }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.into_iter()
        .map(|(name, heat, color)| (name.into(), format!("{heat:.0}°C"), color))
        .collect()
}

pub fn battery(battery: &Battery) -> Said {
    let left = battery.seconds_left.map(|left| short(left as i64));
    let state = match (battery.state.as_str(), left) {
        ("charging", Some(left)) => format!("full in {left}"),
        ("discharging", Some(left)) => format!("{left} left"),
        ("discharging", None) => "battery in use".into(),
        ("idle", _) => "plugged in".into(),
        (state, _) => format!("battery {state}"),
    };
    let is_low = battery.percent < 10.0 && battery.state == "discharging";
    let color = if is_low { WARN } else { HIGH };
    (state, format!("{:.0}%", battery.percent), color)
}

/// Names at the left and values at the right.
pub fn list(buf: &mut Buffer, area: Rect, all: &[Said]) {
    for (y, (name, value, color)) in (area.top()..area.bottom()).zip(all) {
        let room = area.width.saturating_sub(width(value) + 1);
        put(buf, area.x, y, room, name, TEXT);
        right(buf, area.right(), y, value, *color);
    }
}

/// The rows of the graphics cards, with their title. Without room for all, one row speaks for them.
pub fn card_rows(app: &App, is_short: bool) -> u16 {
    match app.model.now.gpus.len() as u16 {
        0 => 0,
        _ if is_short => 1,
        count => count + 1,
    }
}

/// The graphics cards as rows of the same table: how busy they are, their memory, heat and power.
pub fn cards(app: &App, buf: &mut Buffer, grid: &Grid, y: u16, rows: u16, scene: &Scene) {
    let cards = &app.model.now.gpus;
    if rows == 0 || cards.is_empty() {
        return;
    }
    let used = |n: usize, side: usize| {
        let own = scene.here.cards.get(n);
        own.map_or(0.0, |card| card[side])
    };
    let mut y = y;
    if rows == 1 {
        let mean = |side: usize| {
            let all = (0..cards.len()).map(|n| used(n, side));
            all.sum::<f64>() / cards.len() as f64
        };
        grid.head(buf, y, HEAD);
        let title = if grid.names >= 18 {
            count(cards.len(), "GRAPHICS CARD", "GRAPHICS CARDS")
        } else {
            count(cards.len(), "GRAPHICS", "GRAPHICS")
        };
        bold(buf, grid.x, y, grid.names, &title, HIGH);
        for (column, side) in grid.columns.iter().zip(0..2) {
            right(buf, column.right(), y, &format!("{:.0}%", mean(side)), HIGH);
            if column.is_wide() {
                let word = ["busy", "of their memory"][side];
                put(buf, column.x, y, column.lane, word, DIM);
            }
        }
        return;
    }
    grid.head(buf, y, HEAD);
    let title = count(cards.len(), "GRAPHICS CARD", "GRAPHICS CARDS");
    bold(buf, grid.x, y, grid.names, &title, HIGH);
    for (column, word) in grid.columns.iter().zip(["busy", "memory", "heat", "power"]) {
        right(buf, column.right(), y, word, DIM);
        if column.is_wide() && column.what.has_lanes() {
            put(buf, column.x, y, column.lane, "graphs go up to 100%", DIM);
        }
    }
    for (n, card) in cards.iter().enumerate().take(usize::from(rows) - 1) {
        y += 1;
        let name = card.name.trim_start_matches("NVIDIA ");
        let name = name
            .trim_start_matches("GeForce ")
            .trim_start_matches("AMD ");
        put(buf, grid.x, y, grid.names, name, TEXT);
        let memory = card.memory_total.map(|all| all as f64 * used(n, 1) / 100.0);
        let values = [
            card.usage.map(|_| format!("{:.0}%", used(n, 0))),
            memory.map(bytes),
            card.celsius.map(|heat| format!("{heat:.0}°C")),
            card.watts.map(|watts| format!("{watts:.0} W")),
        ];
        for (side, (column, value)) in grid.columns.iter().zip(values).enumerate() {
            let Some(value) = value else { continue };
            let is_hot = side == 2 && card.celsius.is_some_and(|heat| heat >= 88.0);
            right(
                buf,
                column.right(),
                y,
                &value,
                if is_hot { WARN } else { HIGH },
            );
            if side < 2 && column.is_wide() {
                let parts = scene.columns.iter().map(|one| {
                    let own = one.cards.get(n).map(|card| card[side] / 100.0);
                    own.filter(|_| one.is_there)
                });
                graph::lane(buf, Rect::new(column.x, y, column.lane, 1), PLAIN, parts);
            }
        }
        if card.asleep {
            let column = &grid.columns[0];
            fill(buf, column.area(y, 1), GROUND);
            right(buf, column.right(), y, "asleep", DIM);
        }
    }
}

/// The title of each column over its parts, and the button that shows the cores large.
pub fn titles(app: &mut App, buf: &mut Buffer, column: &Column, y: u16, rows: u16) {
    let model = &app.model;
    let text = match column.what {
        What::Cpu if core_rows(model.cores, column.width, rows).is_none() => {
            let is_short = column.width < 13;
            if is_short { "BUSIEST" } else { "BUSIEST CORES" }.into()
        }
        What::Cpu => count(model.cores, "CORE", "CORES"),
        What::Memory => "KINDS".into(),
        What::Disk => count(model.drives.len(), "DRIVE", "DRIVES"),
        What::Network => {
            let real = adapters(app).len();
            count(real, "ADAPTER", "ADAPTERS")
        }
    };
    let text = if column.what == What::Memory {
        format!("OF {}", bytes(model.memory_total()))
    } else {
        text
    };
    let after = bold(buf, column.x, y, column.width, &text, HIGH);
    match column.what {
        What::Cpu => {
            if column.right() >= after + 4 {
                right(buf, column.right(), y, "c", KEY);
            }
            app.hit(column.area(y, 1), Hit::Key(KeyCode::Char('c')));
        }
        What::Disk if column.right() >= after + 2 => right(buf, column.right(), y, "d", KEY),
        What::Network if column.right() >= after + 2 => right(buf, column.right(), y, "n", KEY),
        _ => {}
    }
    match column.what {
        What::Disk => app.hit(column.area(y, 1), Hit::Drive(1)),
        What::Network => app.hit(column.area(y, 1), Hit::Adapter(1)),
        _ => {}
    }
}

/// The programs that use the most of a column that has only numbers, with their colors.
pub fn most_from(
    app: &App,
    buf: &mut Buffer,
    grid: &Grid,
    column: &Column,
    (y, bottom): (u16, u16),
    scene: &Scene,
) {
    if y + 2 > bottom
        || (column.what == What::Network && !app.model.knows_network() && !scene.is_past)
    {
        return;
    }
    grid.head_of(buf, column, y, HEAD);
    bold(buf, column.x, y, column.width, "MOST FROM", HIGH);
    most(app, buf, column, y + 1, bottom - y - 1, scene);
}

fn most(app: &App, buf: &mut Buffer, column: &Column, y: u16, rows: u16, scene: &Scene) {
    let least = match column.what {
        What::Cpu => 0.05,
        _ => 512.0,
    };
    let mut all: Vec<(f64, usize)> = scene
        .here
        .groups
        .iter()
        .map(|one| (column.what.sum(&one.1), one.0))
        .filter(|one| one.0 >= least)
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (y, (value, id)) in (y..y + rows).zip(all) {
        let group = &app.model.groups[id];
        let text = if column.width < 16 {
            short_amount(column.what, value)
        } else {
            amount(column.what, value)
        };
        let room = column.width.saturating_sub(width(&text) + 1);
        let color = if group.hue.is_some() {
            name(group.hue)
        } else {
            TEXT
        };
        put(buf, column.x, y, room, &fit(&group.name, room), color);
        right(buf, column.right(), y, &text, HIGH);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_cores_fit_or_none() {
        assert_eq!(core_rows(32, 27, 8), Some(8));
        assert_eq!(core_rows(4, 27, 8), Some(4));
        assert_eq!(core_rows(1, 13, 1), Some(1));
        assert_eq!(core_rows(128, 27, 20), None);
        assert!(core_rows(128, 111, 12).is_some());
        for count in 1..=256 {
            for wide in 6..120 {
                if let Some(per) = per_row(count, wide, 12) {
                    assert!(per * usize::from(digits(count) + 5) <= usize::from(wide) + 1);
                }
            }
        }
    }
}
