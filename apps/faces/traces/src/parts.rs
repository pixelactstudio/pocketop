//! The parts of the machine: processor, cores, memory, disk, network, graphics cards and temperatures.
//! Each begins with a ruled line, and every line in it ends in its number and its name. The live page
//! and History draw the same ones.

use kit::Snapshot;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Part, Pick};
use crate::cores;
use crate::devices;
use crate::model::{CPU, Column, DOWN, Field, Gid, KERNEL, MEMORY, Model, READ, UP, WRITE};
use crate::paint::*;
use crate::plot::{self, Ink, Line, height};
use crate::scene::{Axis, Cols, Scene};
use crate::words::{bytes, count, per_second, percent, width};

const MEGA: f64 = 1024.0 * 1024.0;
/// Less than this is nothing.
const LEAST: [f64; 6] = [0.04, 64.0, 64.0, 64.0, 64.0, 64.0];

/// The room of one part.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub part: Part,
    /// Rows of its lines.
    pub rows: u16,
    /// Rows below them, for single drives or adapters.
    pub shelf: u16,
}

impl Place {
    pub fn height(&self) -> u16 {
        1 + self.rows + self.shelf
    }
}

/// The ruled line that a part of a page begins with. Returns where its free room begins.
pub fn rule(
    buf: &mut Buffer,
    cols: Cols,
    y: u16,
    title: &str,
    axis: Option<&Axis>,
    is_on: bool,
) -> u16 {
    let color = if is_on { KEY } else { RULE };
    for x in cols.x..cols.end {
        sign(buf, x, y, "─", color);
    }
    if let Some(axis) = axis {
        axis.marks(buf, cols.chart, y, color);
    }
    let end = bold(
        buf,
        cols.x,
        y,
        cols.end - cols.x,
        title,
        if is_on { KEY } else { HIGH },
    );
    sign(buf, end, y, " ", TEXT);
    end + 1
}

/// Words on a ruled line, with air around them. Returns where the next ones can start.
pub fn say(buf: &mut Buffer, x: u16, y: u16, end: u16, text: &str, color: Rgb) -> u16 {
    if text.is_empty() || x + width(text) + 1 > end {
        return x;
    }
    let next = put(buf, x, y, end - x, text, color);
    sign(buf, next, y, " ", TEXT);
    next + 1
}

/// The amount at the top of a graph.
pub fn full(model: &Model, field: Field, highest: f64) -> f64 {
    match field {
        CPU => 100.0,
        MEMORY => total_memory(&model.now),
        // A quiet disk or network never looks like a busy one.
        READ | WRITE => round_up(highest.max(8.0 * MEGA)),
        _ => round_up(highest.max(MEGA / 4.0)),
    }
}

fn total_memory(now: &Snapshot) -> f64 {
    now.memory
        .as_ref()
        .map_or(1.0, |memory| memory.total as f64)
}

/// A round number of bytes, so that the scale stays for a while.
pub fn round_up(amount: f64) -> f64 {
    let mut unit = 1024.0;
    while unit * 1000.0 < amount {
        unit *= 1024.0;
    }
    let steps = (0..10).map(|n| f64::from(1 << n)).chain([1000.0]);
    let mut steps = steps.map(|step| step * unit);
    steps.find(|step| *step >= amount).unwrap_or(amount)
}

/// An amount of a field in short.
pub fn amount(field: Field, value: f64) -> String {
    match field {
        CPU => percent(value),
        MEMORY => bytes(value),
        _ => per_second(value),
    }
}

/// The amounts at the top of a graph and at half its height, and zero.
pub fn scale(buf: &mut Buffer, cols: Cols, graph: Rect, field: Field, full: f64) {
    let end = cols.chart - 1;
    let text = |value: f64| match field {
        CPU => format!("{value:.0}%"),
        _ => bytes(value),
    };
    right(buf, end, graph.y, &text(full), DIM);
    let middle = graph.y + graph.height / 2;
    if graph.height >= 5 {
        right(buf, end, middle, &text(full / 4.0), DIM);
        right(buf, end, graph.bottom() - 1, "0", DIM);
        dashes(buf, graph, middle);
    }
}

/// A faint line through what is empty.
fn dashes(buf: &mut Buffer, graph: Rect, y: u16) {
    for x in graph.left()..graph.right() {
        if buf.cell((x, y)).is_some_and(|cell| cell.symbol() == " ") {
            sign(buf, x, y, "╌", FAINT);
        }
    }
}

/// What stands at the end of a line.
pub struct End {
    /// Where the line ends, as a part of the height.
    pub at: f64,
    /// Nothing for something without a line.
    pub color: Option<Rgb>,
    pub number: String,
    pub name: String,
    pub tone: Rgb,
    pub note: String,
}

/// The ends of all lines of a graph, each as near to its line as the others let it.
pub fn ends(buf: &mut Buffer, area: Rect, mut all: Vec<End>, wide: u16) {
    if area.height == 0 || area.width < 8 {
        return;
    }
    all.truncate(area.height.into());
    all.sort_by(|a, b| b.at.total_cmp(&a.at));
    let last = f64::from(area.height - 1);
    let mut rows: Vec<u16> = all
        .iter()
        .map(|end| ((1.0 - end.at) * last).round() as u16)
        .collect();
    for n in 1..rows.len() {
        rows[n] = rows[n].max(rows[n - 1] + 1);
    }
    let mut most = area.height;
    for row in rows.iter_mut().rev() {
        most = (*row).min(most - 1);
        *row = most;
    }
    for (row, end) in rows.into_iter().zip(all) {
        let y = area.y + row;
        if let Some(color) = end.color {
            sign(buf, area.x, y, "●", color);
        }
        let x = area.x + 2 + wide;
        right_bold(buf, x, y, &end.number, HIGH);
        let next = put(
            buf,
            x + 1,
            y,
            area.right().saturating_sub(x + 1),
            &end.name,
            end.tone,
        );
        // Half a note helps nobody.
        if next + 2 + width(&end.note) <= area.right() {
            put(buf, next + 2, y, width(&end.note), &end.note, DIM);
        }
    }
}

/// A word and its value at both ends of a row.
pub fn said(buf: &mut Buffer, x: u16, end: u16, y: u16, word: &str, value: &str, color: Rgb) {
    let from = end.saturating_sub(width(value));
    put(buf, x, y, from.saturating_sub(x + 1), word, DIM);
    put(buf, from, y, width(value), value, color);
}

/// Draws one part. On the ruled line of the first one stand the times of all.
pub fn draw(
    app: &mut App,
    buf: &mut Buffer,
    cols: Cols,
    y: u16,
    place: Place,
    scene: &Scene,
    times: Option<Option<&str>>,
) {
    let area = Rect::new(cols.x, y, cols.end - cols.x, place.height());
    app.hit(area, Hit::Pick(Pick::Part(place.part)));
    let free = match place.part {
        Part::Cpu | Part::Memory => stacked(app, buf, cols, y, place, scene),
        Part::Cores => cores::draw(app, buf, cols, y, place, scene),
        Part::Disk | Part::Network => flow(app, buf, cols, y, place, scene),
        Part::Cards => devices::cards(app, buf, cols, y, place, scene),
        Part::Heat => devices::heat(app, buf, cols, y, place, scene),
    };
    if let Some(cursor) = times {
        scene.axis.times(buf, cols.chart, y, free + 1, cursor);
    }
}

/// The programs that use most of something in the time of a graph, heaviest first, and how many others
/// there are.
fn heaviest(model: &Model, scene: &Scene, field: Field, most: usize) -> (Vec<Gid>, usize) {
    let mut sums: Vec<(Gid, f64)> = Vec::new();
    // The newest numbers count more, so that who works now is there soon.
    let count = scene.columns.len().max(1) as f64;
    let here = scene
        .here
        .groups
        .iter()
        .map(|one| (one.0, one.1[field] * count));
    let columns = scene.columns.iter().flat_map(|column| &column.groups);
    for (id, used) in columns.map(|one| (one.0, one.1[field])).chain(here) {
        match sums.iter_mut().find(|one| one.0 == id) {
            Some(sum) => sum.1 += used,
            None => sums.push((id, used)),
        }
    }
    if scene.is_past {
        // A short peak is as important as long work: one sees it, and wants to know who it was.
        for (id, sum) in &mut sums {
            *sum += scene.highest(|column| column.group(*id)[field]) * count;
        }
    }
    sums.retain(|one| one.1 / count > LEAST[field] * 2.0);
    sums.sort_by(|a, b| b.1.total_cmp(&a.1));
    let is_named = |one: &(Gid, f64)| &*model.groups[one.0].name != KERNEL;
    let named: Vec<Gid> = sums
        .iter()
        .filter(|one| is_named(one))
        .map(|one| one.0)
        .collect();
    // A few of them do not need a sum of their own.
    let shown = if named.len() <= most {
        most
    } else {
        most.saturating_sub(1)
    };
    let rest = named.len().saturating_sub(shown);
    (named.into_iter().take(shown).collect(), rest)
}

/// Processor or memory: the whole machine as a white line, and the programs that use most of it.
fn stacked(
    app: &mut App,
    buf: &mut Buffer,
    cols: Cols,
    y: u16,
    place: Place,
    scene: &Scene,
) -> u16 {
    let is_on = app.picked == Some(Pick::Part(place.part));
    let field = if place.part == Part::Cpu { CPU } else { MEMORY };
    let title = if field == CPU { "CPU" } else { "MEMORY" };
    let mut x = rule(buf, cols, y, title, Some(&scene.axis), is_on);
    if field == CPU && cols.width >= 60 {
        x = say(buf, x, y, cols.end, &app.model.processor(), DIM);
    }
    if scene.is_past {
        let word = if scene.axis.cursor.is_some() {
            "here"
        } else {
            "average"
        };
        let x = say(buf, cols.ends, y, cols.end, &format!("● {word}"), HIGH);
        say(buf, x + 1, y, cols.end, "⠒⠒ highest", DIM);
    } else {
        say(buf, cols.ends, y, cols.end, "● all together", HIGH);
    }
    let graph = cols.chart(y + 1, place.rows);
    let side = cols.ends(y + 1, place.rows);
    scene.axis.plate(buf, graph);
    let top = full(&app.model, field, 0.0);
    let part = |value: f64| height(value / top);

    // The figure of the whole machine, then the programs below it.
    let has_figure = place.rows >= 5 || (field == MEMORY && place.rows >= 3);
    let head = if has_figure { 3 } else { 1 };
    let fits = usize::from(place.rows - head.min(place.rows));
    // One name alone would look like the only one.
    let fits = if fits < 2 { 0 } else { fits };
    let (ids, rest) = heaviest(&app.model, scene, field, fits);
    let lit = app.lit();
    let trace = |of: &dyn Fn(&Column) -> f64| scene.trace(|column| Some(part(of(column))));
    if scene.is_past {
        let mut line = Line::new(trace(&|column| column.peak[field]), DIM);
        line.is_dotted = true;
        plot::line(buf, graph, &line);
    }
    let mut list = Vec::new();
    for id in ids.iter().rev() {
        let group = &app.model.groups[*id];
        let color = match lit {
            Some(lit) if lit != *id => mix(hue(group.hue), PLATE, 0.55),
            _ => hue(group.hue),
        };
        let line = Line::new(
            scene.trace(|column| column.is_known.then(|| part(column.group(*id)[field]))),
            color,
        );
        plot::line(buf, graph, &line);
        let here = scene.here.group(*id)[field];
        list.push(End {
            at: part(here),
            color: Some(color),
            number: amount(field, here),
            name: group.name.to_string(),
            tone: name(group.hue),
            note: match app.model.program(*id).map_or(0, |one| one.pids.len()) {
                0 => String::new(),
                number => count(number, "process", "processes"),
            },
        });
    }
    plot::line(
        buf,
        graph,
        &Line::new(trace(&|column| column.total[field]), HIGH),
    );
    scale(buf, cols, graph, field, top);
    scene.axis.light(buf, graph);
    // Memory goes up and down slowly, so there the names at the end are enough.
    if scene.is_past && field == CPU {
        name_peaks(app, buf, graph, scene, field, &ids);
    }
    if rest > 0 && fits > 0 {
        let named: f64 = ids.iter().map(|id| scene.here.group(*id)[field]).sum();
        let all: f64 = scene.here.groups.iter().map(|one| one.1[field]).sum();
        list.push(End {
            at: 0.0,
            color: None,
            number: amount(field, (all - named).max(0.0)),
            name: count(rest, "other", "others"),
            tone: DIM,
            note: String::new(),
        });
    }
    let below = Rect {
        y: side.y + head,
        height: side.height.saturating_sub(head),
        ..side
    };
    ends(buf, below, list, 5);
    let facts = facts(app, scene, field);
    let share = scene.here.total[field] / top * 100.0;
    if has_figure {
        let next = figures(buf, side.x, side.y, &format!("{share:.0}"), HIGH);
        put(buf, next, side.y + 2, 1, "%", TEXT);
        // One column of facts, or two on a wide screen.
        let left = side.width - 13;
        let (from, each) = (side.x + 13, if left >= 27 { (left - 3) / 2 } else { left });
        let fits = |fact: &(String, String, Rgb)| width(&fact.0) + 1 + width(&fact.1) <= each;
        for (n, (word, value, color)) in (0..).zip(facts.into_iter().filter(fits)) {
            let (x, y) = (from + n / 3 * (each + 3), side.y + n % 3);
            if x + each <= side.right() {
                said(buf, x, x + each, y, &word, &value, color);
            }
        }
    } else if side.height > 0 {
        sign(buf, side.x, side.y, "●", HIGH);
        right_bold(buf, side.x + 7, side.y, &percent(share), HIGH);
        let text: Vec<String> = facts
            .iter()
            .take(2)
            .map(|(_, value, _)| value.clone())
            .collect();
        let between = if field == MEMORY { " of " } else { "  " };
        put(
            buf,
            side.x + 8,
            side.y,
            side.width - 8,
            &text.join(between),
            TEXT,
        );
    }
    app.live_graph(graph, &scene.axis);
    x
}

/// Names over the peaks of the programs, where there is room for them.
fn name_peaks(app: &App, buf: &mut Buffer, graph: Rect, scene: &Scene, field: Field, ids: &[Gid]) {
    let top = full(&app.model, field, 0.0);
    for id in ids {
        let of = |at: usize| scene.columns[at].group(*id)[field];
        let Some(at) = (0..scene.columns.len()).max_by(|a, b| of(*a).total_cmp(&of(*b))) else {
            return;
        };
        let part = height(of(at) / top);
        let group = &app.model.groups[*id];
        let long = width(&group.name);
        // Low ones are not peaks.
        if part < 0.25 || long + 2 > graph.width {
            continue;
        }
        let row = ((1.0 - part) * f64::from(graph.height)) as u16;
        let middle = (at as u16 * graph.width) / scene.columns.len() as u16;
        let x = graph.x + middle.saturating_sub(long / 2).min(graph.width - long);
        let is_free = |y: &u16| {
            let is_empty = |sign: &str| matches!(sign, " " | "╌");
            (x.saturating_sub(1)..=x + long).all(|x| {
                buf.cell((x, *y))
                    .is_some_and(|cell| is_empty(cell.symbol()))
            })
        };
        // Farther away it would seem to belong to another line.
        let near = [row.checked_sub(1), row.checked_sub(2), Some(row + 1)];
        let near = near.into_iter().flatten().filter(|row| *row < graph.height);
        if let Some(y) = near.map(|row| graph.y + row).find(is_free) {
            bold(buf, x, y, long, &group.name, name(group.hue));
        }
    }
}

/// Numbers beside a figure, as far as this system has them.
fn facts(app: &App, scene: &Scene, field: Field) -> Vec<(String, String, Rgb)> {
    let vitals = &scene.here.vitals;
    let fact = |word: &str, value: Option<String>| Some((word.to_owned(), value?, HIGH));
    let now = &app.model.now;
    let all = if field == CPU {
        let hot = vitals.heat.filter(|heat| *heat >= devices::HOT);
        let peak = scene.columns.iter().map(|column| column.peak[CPU]);
        vec![
            vitals.heat.map(|heat| {
                (
                    "heat".into(),
                    format!("{heat:.0}°C"),
                    if hot.is_some() { WARN } else { HIGH },
                )
            }),
            fact("load", vitals.load.map(|load| format!("{load:.1}"))),
            fact("power", vitals.watts.map(|watts| format!("{watts:.0}W"))),
            fact("clock", vitals.ghz.map(|ghz| format!("{ghz:.1} GHz"))),
            fact("peak", Some(percent(peak.fold(0.0, f64::max)))),
            fact(
                "processes",
                (!scene.is_past).then(|| now.processes.len().to_string()),
            ),
        ]
    } else {
        let has_swap = now
            .memory
            .as_ref()
            .is_some_and(|memory| memory.swap_total > 0);
        vec![
            fact("used", Some(bytes(scene.here.total[MEMORY]))),
            fact("of", Some(bytes(total_memory(now)))),
            fact("swap", vitals.swap.filter(|_| has_swap).map(bytes)),
            fact("free", vitals.free.map(bytes)),
            fact("files", vitals.cached.map(bytes)),
        ]
    };
    all.into_iter().flatten().collect()
}

/// Disk or network: what comes in and what goes out, of all together or of the chosen one.
fn flow(app: &mut App, buf: &mut Buffer, cols: Cols, y: u16, place: Place, scene: &Scene) -> u16 {
    let is_disk = place.part == Part::Disk;
    let is_on = app.picked == Some(Pick::Part(place.part));
    let title = if is_disk { "DISK" } else { "NETWORK" };
    let x = rule(buf, cols, y, title, Some(&scene.axis), is_on);
    let mut x = switch(app, buf, x, y, place.part);
    if !is_disk && !app.model.knows_network() && !scene.is_past {
        x = say(buf, x, y, cols.end, "only the agent knows who uses it", DIM);
    }
    let graph = cols.chart(y + 1, place.rows);
    scene.axis.plate(buf, graph);
    let chosen = app.chosen(place.part);
    // Reading and down come in, writing and up go out.
    let (fields, words): ([Field; 2], [&str; 2]) = if is_disk {
        ([READ, WRITE], ["read", "written"])
    } else {
        ([DOWN, UP], ["down", "up"])
    };
    let of = |column: &Column, side: usize, is_peak: bool| match chosen {
        None if is_peak => column.peak[fields[side]],
        None => column.total[fields[side]],
        Some(at) => {
            let all = if is_disk {
                &column.drives
            } else {
                &column.adapters
            };
            // The model has an adapter as up and down.
            let way = if is_disk { side } else { 1 - side };
            let one = all.get(at).copied().unwrap_or_default();
            if is_peak {
                one.peak[way]
            } else {
                one.flow[way]
            }
        }
    };
    let highest = scene.highest(|column| of(column, 0, true).max(of(column, 1, true)));
    let top = full(&app.model, fields[0], highest);
    // Both ways have a half of their own, so that no line hides the other one.
    let half = (place.rows / 2).max(1);
    let text = devices::total(app, scene, place.part, chosen, highest);
    for (n, color) in (0..).zip([IN, OUT]) {
        let side = usize::from(n);
        let lane = Rect::new(graph.x, graph.y + n * half, graph.width, half);
        let trace =
            |is_peak: bool| scene.trace(|column| Some(height(of(column, side, is_peak) / top)));
        if scene.is_past {
            let mut line = Line::new(trace(true), mix(color, PLATE, 0.45));
            line.is_dotted = true;
            plot::line(buf, lane, &line);
        }
        plot::line(buf, lane, &Line::new(trace(false), color));
        scale(buf, cols, lane, fields[0], top);
        let most = most_of(app, scene, fields[side]).filter(|_| chosen.is_none());
        let most = most.map_or(String::new(), |id| {
            format!("most by {}", app.model.groups[id].name)
        });
        let spot = cols.ends(lane.y, half);
        let end = End {
            at: 1.0,
            color: Some(color),
            number: per_second(of(&scene.here, side, false)),
            name: words[side].into(),
            tone: color,
            note: if half > 1 {
                String::new()
            } else {
                most.clone()
            },
        };
        ends(buf, Rect { height: 1, ..spot }, vec![end], 6);
        let x = spot.x + 9;
        let room = spot.right().saturating_sub(x);
        if half > 1 {
            put(buf, x, spot.y + 1, room, &most, DIM);
        }
        if half > 2 {
            put(buf, x, spot.y + 2, room, &text[side], DIM);
        }
    }
    scene.axis.light(buf, graph);
    app.live_graph(graph, &scene.axis);
    let shelf = Rect::new(cols.x, graph.bottom(), cols.end - cols.x, place.shelf);
    if app.open == Some(place.part) {
        devices::rows(app, buf, cols, shelf, place.part, scene);
    } else {
        devices::shelf(app, buf, cols, shelf, place.part, scene);
    }
    x
}

/// The program behind most of something.
fn most_of(app: &App, scene: &Scene, field: Field) -> Option<Gid> {
    let all = scene.here.groups.iter();
    let most = all.max_by(|a, b| a.1[field].total_cmp(&b.1[field]))?;
    (most.1[field] > 1024.0 && &*app.model.groups[most.0].name != KERNEL).then_some(most.0)
}

/// Which drive or adapter the lines are of. A click on its ends goes to the one before or the next.
fn switch(app: &mut App, buf: &mut Buffer, x: u16, y: u16, part: Part) -> u16 {
    let (key, number) = if part == Part::Disk {
        ("d", app.model.drives.len())
    } else {
        ("n", app.adapters().count())
    };
    let text = app.chosen_name(part);
    if number < 2 {
        let next = say(buf, x, y, x + 40, &text, TEXT);
        return devices::virtuals(app, buf, next, y, part);
    }
    let turn = |by| {
        if part == Part::Disk {
            Hit::Drive(by)
        } else {
            Hit::Adapter(by)
        }
    };
    let spot = button(
        buf,
        x,
        y,
        &format!("{key} ‹ {} ›", crate::words::fit(&text, 24)),
        false,
    );
    app.hit(spot, turn(1));
    app.hit(Rect { width: 4, ..spot }, turn(-1));
    sign(buf, spot.right(), y, " ", TEXT);
    devices::virtuals(app, buf, spot.right() + 1, y, part)
}

/// The line of one program, one card or one core in a row of its own.
pub fn small(buf: &mut Buffer, area: Rect, trace: plot::Trace, ink: Ink) {
    let line = Line {
        trace,
        ink,
        is_dotted: false,
    };
    plot::line(buf, area, &line);
}
