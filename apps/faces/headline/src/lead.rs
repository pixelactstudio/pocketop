//! The lead of the overview: the processor. How the machine is in words, the programs as one large
//! graph, and every core.

use kit::{Alert, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::cores;
use crate::graph::{figures, large_figures};
use crate::grid::{inside, split};
use crate::live::{Live, axis, stacked};
use crate::model::{Frame, Gid, What, totals, unit};
use crate::paint::{
    BAD, DIM, HIGH, PANEL, REST, Rgb, SYSTEM, TEXT, WARN, bold, hue, mix, name, put, right, width,
};
use crate::shell::{INSTALL, color_of, no_agent};
use crate::words::{ago, percent};

/// Cells for the scale, left of a graph.
pub const SCALE: u16 = 5;
/// Where words start, right of the large figure.
const WORDS: u16 = 13;

/// The graph on the left, and the cores over the last companion. Many cores take the place of two.
fn sides(app: &App, area: Rect, cards: u16) -> [Rect; 2] {
    let all = split(area, cards);
    let first = all.len() - if app.model.cores > 48 { 2 } else { 1 };
    let left = Rect {
        width: all[first - 1].right() - area.x,
        ..area
    };
    let right = Rect {
        x: all[first].x,
        width: area.right() - all[first].x,
        ..area
    };
    [left, right].map(inside)
}

/// The height of the lead in which the cores beside it have no torn row.
pub fn snap(app: &App, area: Rect, rows: u16, cards: u16) -> u16 {
    let [_, right] = sides(app, area, cards);
    cores::snap(app.model.cores, right.width, rows.saturating_sub(2)) + 2
}

/// Rows of the smallest lead: title, figure, times, a graph of three rows, and all cores.
pub fn smallest(app: &App, width: u16) -> u16 {
    8 + cores::flat(app.model.cores, width - 4 - SCALE)
}

/// `cards` is how many companions stand below, so that the cores stand over the last of them.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, cards: u16) {
    if area.width >= 170 {
        let [left, right] = sides(app, area, cards);
        graph(app, buf, left);
        head_of_cores(app, buf, right);
        let below = Rect {
            y: right.y + 2,
            height: right.height - 2,
            ..right
        };
        return cores::draw(app, buf, below);
    }
    let area = inside(area);
    if area.height < 14 {
        // Then the cores stand below the graph, where its scale is.
        let rows = cores::flat(app.model.cores, area.width - SCALE);
        let y = area.bottom() - rows;
        graph(
            app,
            buf,
            Rect {
                height: area.height - rows,
                ..area
            },
        );
        let spot = Rect {
            x: area.x + SCALE,
            y,
            width: area.width - SCALE,
            height: rows,
        };
        cores::draw(app, buf, spot);
        put(buf, area.x, y, SCALE, "cores", DIM);
        return;
    }
    let rows = cores::below(app.model.cores, area.width) + 1;
    graph(
        app,
        buf,
        Rect {
            height: area.height - rows,
            ..area
        },
    );
    let row = Rect {
        y: area.bottom() - rows,
        height: rows,
        ..area
    };
    head_of_cores(app, buf, row);
    let below = Rect {
        y: row.y + 1,
        height: rows - 1,
        ..row
    };
    cores::draw(app, buf, below);
}

fn head_of_cores(app: &App, buf: &mut Buffer, area: Rect) {
    let title = match app.model.cores {
        1 => "ONE CORE".into(),
        n => format!("{n} CORES"),
    };
    let x = bold(buf, area.x, area.y, 12, &title, HIGH);
    put(buf, x + 2, area.y, 40, "how busy each one is", DIM);
}

fn graph(app: &mut App, buf: &mut Buffer, area: Rect) {
    let total = totals(&app.model.now);
    head(app, buf, area);
    let (words, spot) = headline(buf, area, &format!("{:.0}", total[0]), "%");
    mood(app, buf, words);
    // Mood, trouble and legend stand evenly beside the figure.
    let y = u16::midpoint(words.y, spot.y - 2);
    trouble(app, buf, Rect { y, ..words });
    let live = Live::new(&app.model, spot.width);
    axis(buf, spot.y - 1, spot, &live);
    scale(buf, spot, "100%", "25%");
    let seen = stacked(app, buf, spot, What::Cpu, &live);
    let row = Rect {
        y: spot.y - 2,
        ..words
    };
    legend(app, buf, row, What::Cpu, &seen);
    app.hit(spot, Hit::Live(live.from, live.step));
}

/// The number of a lead, larger where there is room. Returns the first row for words beside it, and the
/// place for its graph, which has a free row above it for the time.
pub fn headline(buf: &mut Buffer, area: Rect, number: &str, unit: &str) -> (Rect, Rect) {
    let is_large = area.height >= 24;
    let (x, y, rows) = if is_large {
        let x = large_figures(buf, area.x, area.y + 2, number, HIGH);
        (x, area.y + 6, 9)
    } else {
        let x = figures(buf, area.x, area.y + 1, number, HIGH);
        (x, area.y + 3, 5)
    };
    put(buf, x, y, 1, unit, TEXT);
    // Only a full house needs more than two figures.
    let least = if is_large { WORDS + 7 } else { WORDS };
    let words = (x + 3 - area.x).max(least);
    let words = Rect {
        x: area.x + words,
        y: area.y + if is_large { 2 } else { 1 },
        width: area.width.saturating_sub(words),
        height: 1,
    };
    let graph = Rect {
        x: area.x + SCALE,
        y: area.y + rows,
        width: area.width - SCALE,
        height: area.height.saturating_sub(rows),
    };
    (words, graph)
}

/// The top of the scale, and what stands at half of the height.
pub fn scale(buf: &mut Buffer, graph: Rect, top: &str, middle: &str) {
    right(buf, graph.x - 1, graph.y, top, DIM);
    if graph.height >= 5 {
        right(buf, graph.x - 1, graph.y + graph.height / 2, middle, DIM);
    }
}

/// Name of the processor on the left, its readings on the right. What the machine does not say is left
/// out.
fn head(app: &App, buf: &mut Buffer, area: Rect) {
    let now = &app.model.now;
    let x = bold(buf, area.x, area.y, 12, "PROCESSOR", HIGH) + 3;
    let mut parts: Vec<(&str, String, Rgb)> = Vec::new();
    if let Some(heat) = app.model.heat() {
        let color = if heat >= 90.0 { BAD } else { HIGH };
        parts.push(("temperature", format!("{heat:.0}°"), color));
    }
    for battery in now.batteries.iter().take(1) {
        let is_draining = battery.state == "discharging";
        let color = match battery.percent {
            0.0..10.0 if is_draining => WARN,
            _ => HIGH,
        };
        let left = battery.seconds_left.filter(|_| is_draining);
        let left = left.map_or(String::new(), |left| format!(", {} left", ago(left as i64)));
        parts.push(("battery", format!("{:.0}%{left}", battery.percent), color));
    }
    let mut model = String::new();
    if let Some(cpu) = &now.cpu {
        if let Some(watts) = cpu.watts {
            parts.push(("power", format!("{watts:.0} W"), HIGH));
        }
        if let Some(mhz) = cpu.mhz.as_ref().filter(|mhz| !mhz.is_empty()) {
            let mean = mhz.iter().map(|mhz| f64::from(*mhz)).sum::<f64>() / mhz.len() as f64;
            parts.push(("clock", format!("{:.1} GHz", mean / 1000.0), HIGH));
        }
        if let Some(load) = cpu.load {
            parts.push(("load", format!("{:.1}", load[0]), HIGH));
        }
        model = short(&cpu.model);
    }
    let end = facts(buf, area, x, &parts);
    if x + width(&model) + 3 < end {
        put(buf, x, area.y, 60, &model, DIM);
    }
}

/// `AMD Ryzen 9 7950X 16-Core Processor` without what the title says. The cores are counted below.
fn short(model: &str) -> String {
    let is_said = |word: &&str| {
        !matches!(*word, "Processor" | "CPU")
            && !word.ends_with("-Core")
            && !word.ends_with("-Cores")
    };
    let words: Vec<&str> = model.split_whitespace().filter(is_said).collect();
    words.join(" ")
}

/// Words with their values at the right end of a row. Drops the last ones when there is no room.
/// Returns where they start.
pub fn facts(buf: &mut Buffer, row: Rect, from: u16, parts: &[(&str, String, Rgb)]) -> u16 {
    const GAP: u16 = 3;
    let long = |count: usize| -> u16 {
        let parts = parts[..count].iter();
        parts
            .map(|(word, value, _)| width(word) + 1 + width(value) + GAP)
            .sum()
    };
    let has_room = |count: &usize| from + long(*count) <= row.right() + GAP;
    let count = (0..=parts.len()).rev().find(has_room).unwrap_or(0);
    let start = (row.right() + GAP).saturating_sub(long(count));
    let mut x = start;
    for (word, value, color) in &parts[..count] {
        x = put(buf, x, row.y, 20, word, DIM) + 1;
        x = bold(buf, x, row.y, 20, value, *color) + GAP;
    }
    start
}

/// How the machine is, and who keeps it busy.
fn mood(app: &App, buf: &mut Buffer, row: Rect) {
    let [cpu, used, ..] = totals(&app.model.now);
    let memory = app.model.now.memory.as_ref();
    let full = memory.map_or(0.0, |memory| used / memory.total.max(1) as f64);
    let mood = match cpu {
        _ if full > 0.92 => "Memory is nearly full.",
        90.0.. => "Working at its limit.",
        40.0.. => "Busy.",
        12.0.. => "Working.",
        _ => "Quiet.",
    };
    let x = bold(buf, row.x, row.y, row.width, mood, HIGH) + 1;
    work(app, buf, x, row, cpu);
}

/// Who keeps the processor busy now. When nobody does, who did in the time of the graphs.
fn work(app: &App, buf: &mut Buffer, x: u16, row: Rect, total: f64) {
    let model = &app.model;
    let room = |x: u16| row.right().saturating_sub(x);
    let mut say = |before: &str, id: Gid, after: &str| {
        let group = &model.groups[id];
        let x = put(buf, x, row.y, room(x), before, TEXT);
        let x = bold(buf, x, row.y, room(x).min(26), &group.name, name(group.hue));
        put(buf, x, row.y, room(x), after, TEXT);
    };
    let rows = model.rows.iter().filter(|row| !model.is_kernel(row.id));
    let top = rows.max_by(|a, b| a.now[0].total_cmp(&b.now[0]));
    if let Some(top) = top.filter(|top| total >= 8.0 && top.now[0] >= total * 0.1) {
        return say("Most of the work comes from ", top.id, ".");
    }
    // The last seconds in which one program had a quarter of the machine or more.
    let busy = |frame: &Frame| {
        let groups = frame.groups.iter();
        let own = groups.filter(|group| !model.is_kernel(group.0) && group.1[0] >= 25.0);
        let most = own.max_by(|a, b| a.1[0].total_cmp(&b.1[0]))?;
        Some((frame.time, most.0))
    };
    if let Some((time, id)) = model.frames.iter().rev().find_map(busy) {
        match (model.now.time - time) / 1000 {
            0..10 => say("", id, " was busy just now."),
            seconds => say("", id, &format!(" was busy {} ago.", ago(seconds))),
        }
    }
}

/// What needs a look, in one line. A click leads to it.
fn trouble(app: &mut App, buf: &mut Buffer, row: Rect) {
    app.hit(row, Hit::Page(Page::Alerts));
    if !app.has_agent() {
        let mut text = no_agent(app, "there are no alerts");
        if width(&text) > row.width && app.model.extra.source.problem.is_none() {
            text = format!("No alerts without the agent: {INSTALL}");
        }
        put(buf, row.x, row.y, row.width, &text, TEXT);
        return;
    }
    let alerts = app.alerts();
    let Some(worst) = alerts.first() else {
        put(buf, row.x, row.y, row.width, "Nothing needs a look.", TEXT);
        return;
    };
    let color = |alert: &Alert| color_of(Trouble::of(&alert.severity));
    let text = match alerts.len() {
        1 => "● 1 thing needs a look".into(),
        n => format!("● {n} things need a look"),
    };
    let mut x = bold(buf, row.x, row.y, row.width, &text, color(worst)) + 2;
    // The same trouble twice is one thing to read.
    let mut said: Vec<(String, Rgb, usize)> = Vec::new();
    for alert in &alerts {
        let text = plain(alert);
        match said.iter_mut().find(|one| one.0 == text) {
            Some(one) => one.2 += 1,
            None => said.push((text, color(alert), 1)),
        }
    }
    for (text, color, times) in said {
        let text = match times {
            1 => text,
            n => format!("{text} {n} times"),
        };
        // Half a sentence helps nobody, except when it is the first.
        if x + width(&text) > row.right() && x > row.x + row.width * 2 / 3 {
            break;
        }
        x = put(buf, x, row.y, row.right().saturating_sub(x), &text, color) + 3;
    }
}

/// An alert in few words: the unit first, without its long endings.
fn plain(alert: &Alert) -> String {
    if alert.rule != "service failed" {
        return alert.message.clone();
    }
    let unit = unit(&alert.subject);
    format!("{} failed", unit.split('@').next().unwrap_or(unit))
}

/// One layer of a graph.
pub struct Share {
    pub name: String,
    pub color: Rgb,
    pub value: f64,
    pub group: Option<Gid>,
}

/// How much each layer of a graph is now: programs, the other programs, and the system.
pub fn shares(app: &App, what: What, seen: &[Gid]) -> Vec<Share> {
    let total = what.of(&totals(&app.model.now));
    let lit = app.lit();
    let is_drawn = |id: Gid| seen.contains(&id) || lit == Some(id);
    let mut shares: Vec<Share> = Vec::new();
    let (mut others, mut count, mut all) = (0.0, 0, 0.0);
    for row in &app.model.rows {
        let value = what.of(&row.now);
        if row.pids.is_empty() && !is_drawn(row.id) {
            continue;
        }
        all += value;
        let group = &app.model.groups[row.id];
        if is_drawn(row.id) {
            shares.push(Share {
                name: group.name.to_string(),
                color: match group.hue {
                    None if lit == Some(row.id) => HIGH,
                    own => hue(own),
                },
                value,
                group: Some(row.id),
            });
        } else {
            others += value;
            count += 1;
        }
    }
    shares.sort_by(|a, b| b.value.total_cmp(&a.value));
    let mut rest = |name: String, color, value| {
        shares.push(Share {
            name,
            color,
            value,
            group: None,
        });
    };
    if count > 0 {
        rest(format!("{count} others"), REST, others);
    }
    rest("system".into(), SYSTEM, (total - all).max(0.0));
    shares
}

/// Which color is whom, with what it uses now.
fn legend(app: &mut App, buf: &mut Buffer, row: Rect, what: What, seen: &[Gid]) {
    const NAME: u16 = 26;
    let all = shares(app, what, seen);
    let long = |share: &Share| width(&share.name).min(NAME) + 9;
    // The last ones, which are the others and the system, always have a place.
    let end: u16 = all.iter().rev().take(2).map(long).sum();
    let mut x = row.x;
    for (n, share) in all.iter().enumerate() {
        let is_last = n + 2 >= all.len();
        if x + long(share) + if is_last { 0 } else { end } > row.right() + 2 {
            continue;
        }
        let from = x;
        let color = match app.lit() {
            Some(lit) if share.group != Some(lit) => mix(share.color, PANEL, 0.6),
            _ => share.color,
        };
        put(buf, x, row.y, 1, "█", color);
        x = put(buf, x + 2, row.y, NAME, &share.name, TEXT) + 1;
        x = put(buf, x, row.y, 5, &percent(share.value), HIGH) + 2;
        if let Some(id) = share.group {
            let spot = Rect::new(from, row.y, x - from - 2, 1);
            app.hit(spot, Hit::Pick(Pick::Group(id)));
        }
    }
}
