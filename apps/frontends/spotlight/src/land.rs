//! Graphs: land under a sky. The surface is what the machine did, and the layers are the programs that
//! did it, each with its color and, where there is room, its name.

use kit::Trouble;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Part};
use crate::model::{CPU, Column, DOWN, Field, Gid, MEMORY, Model, READ, UP, WRITE};
use crate::paint::*;
use crate::scene::{Axis, Scene};
use crate::words::{bytes, per_second, percent, width};

const MEGA: f64 = 1024.0 * 1024.0;
const PARTS: [&str; 8] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇"];

/// Heights from 0 to 1 that stand on each other, from the ground up.
pub type Pile = Vec<(f64, Rgb)>;

/// Draws one column. With `is_down` the ground is above it, for what goes the other way.
pub fn pile(buf: &mut Buffer, x: u16, area: Rect, pile: &[(f64, Rgb)], is_down: bool) {
    let all = u32::from(area.height) * 8;
    // Where each layer ends, in eighths of a cell.
    let mut ends = Vec::with_capacity(pile.len());
    let mut sum = 0.0;
    for (height, color) in pile {
        sum += height.max(0.0);
        ends.push((
            (sum * f64::from(all)).round().min(f64::from(all)) as u32,
            *color,
        ));
    }
    let top = ends.last().map_or(0, |end| end.0);
    // Something is never nothing.
    let top = if sum > 0.0 { top.max(1) } else { top };
    if let Some(last) = ends.last_mut() {
        last.0 = top;
    }
    for row in 0..area.height {
        let (from, to) = (u32::from(row) * 8, u32::from(row) * 8 + 8);
        if from >= top {
            return;
        }
        let y = if is_down {
            area.y + row
        } else {
            area.bottom() - 1 - row
        };
        let Some(cell) = buf.cell_mut((x, y)) else {
            continue;
        };
        let air = match cell.bg {
            ratatui::style::Color::Rgb(r, g, b) => Rgb(r, g, b),
            _ => GROUND,
        };
        // The two layers that take most of this cell, the lower one first. Air counts too.
        let mut found: [(u32, Rgb); 2] = [(0, air); 2];
        let mut below = from;
        let layers = ends.iter().copied().chain([(to.max(top), air)]);
        for (end, color) in layers {
            let own = end.min(to).saturating_sub(below);
            below = below.max(end.min(to));
            if own == 0 {
                continue;
            }
            // Light comes from above, so the land gets darker with its depth. A low one has too few rows
            // for that.
            let color = match area.height {
                _ if color == air => color,
                0..6 => mix(color, GROUND, 0.1),
                rows => shade(color, (f64::from(row) + 0.5) / f64::from(rows)),
            };
            if found[0].0 == 0 {
                found[0] = (own, color);
            } else if found[1].0 == 0 {
                found[1] = (own, color);
            } else if own > found[1].0 {
                found = if found[0].0 < found[1].0 {
                    [found[1], (own, color)]
                } else {
                    [found[0], (own, color)]
                };
            }
        }
        let [(own, first), (other, second)] = found;
        if other == 0 {
            cell.set_symbol(" ").set_bg(first.into());
            continue;
        }
        let part = (own * 8 / (own + other)).clamp(1, 7);
        let (fg, bg, part) = if is_down {
            (second, first, 8 - part)
        } else {
            (first, second, part)
        };
        cell.set_symbol(PARTS[part as usize])
            .set_fg(fg.into())
            .set_bg(bg.into());
    }
}

/// The color of the land at a height from 0 to 1.
fn shade(color: Rgb, height: f64) -> Rgb {
    if height < 0.6 {
        mix(color, GROUND, 0.26 * (1.0 - height / 0.6))
    } else {
        mix(color, HIGH, 0.2 * (height - 0.6) / 0.4)
    }
}

/// A graph with one color, on the ground that is there. Times without a value stay empty.
pub fn plain(buf: &mut Buffer, area: Rect, values: impl Iterator<Item = Option<f64>>, color: Rgb) {
    for (x, value) in (area.left()..area.right()).zip(values) {
        if let Some(value) = value.filter(|value| *value > 0.0) {
            pile(buf, x, area, &[(value.min(1.0), color)], false);
        }
    }
}

/// Which programs have a layer of their own in a graph, the largest at the bottom.
pub fn layers(model: &Model, scene: &Scene, fields: [Field; 2]) -> Vec<Gid> {
    let size = |id: Gid| -> f64 {
        if let Some(program) = model.program(id).filter(|_| !scene.is_past) {
            return fields.iter().map(|field| program.long[*field]).sum();
        }
        let columns = scene.columns.iter();
        columns
            .map(|column| {
                let used = column.group(id);
                fields.iter().map(|field| used[*field]).sum::<f64>()
            })
            .sum()
    };
    let hued = (0..model.groups.len()).filter(|id| model.groups[*id].hue.is_some());
    let mut all: Vec<(f64, Gid)> = hued
        .map(|id| (size(id), id))
        .filter(|one| one.0 > 0.0)
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    all.into_iter().map(|one| one.1).collect()
}

/// What each part of a column used: the programs of `layers`, all others, and what belongs to none.
/// Together they are never more than the machine.
pub fn split(column: &Column, layers: &[Gid], field: Field) -> (Vec<f64>, f64, f64) {
    let total = column.total[field];
    let mut own: Vec<f64> = layers.iter().map(|id| column.group(*id)[field]).collect();
    let all: f64 = column.groups.iter().map(|one| one.1[field]).sum();
    let mut others = (all - own.iter().sum::<f64>()).max(0.0);
    // Memory that several processes share is counted for each of them.
    let scale = if all > total && all > 0.0 {
        total / all
    } else {
        1.0
    };
    own.iter_mut().for_each(|value| *value *= scale);
    others *= scale;
    (own, others, (total - all * scale).max(0.0))
}

/// What a graph shows, and up to which amount.
pub struct Land<'a> {
    pub part: Part,
    pub scene: &'a Scene,
    /// The time below it, or nothing when another graph has it.
    pub has_times: bool,
    pub has_scale: bool,
    pub mood: Rgb,
}

/// A round number of bytes, so that the scale stays for a while.
pub fn round_up(amount: f64) -> f64 {
    let mut unit = 1024.0;
    while unit * 1000.0 < amount {
        unit *= 1024.0;
    }
    let steps = [
        1.0, 2.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0,
    ]
    .into_iter()
    .chain([192.0, 256.0, 384.0, 512.0, 768.0, 1000.0]);
    let mut steps = steps.map(|step| step * unit);
    steps.find(|step| *step >= amount).unwrap_or(amount)
}

/// A quiet machine has a larger scale, which the graph says.
pub fn percent_full(most: f64) -> f64 {
    match most {
        most if most <= 23.0 => 25.0,
        most if most <= 48.0 => 50.0,
        _ => 100.0,
    }
}

/// The amount at the top of a graph.
pub fn full(app: &App, scene: &Scene, part: Part) -> f64 {
    let highest =
        |field: Field| scene.highest(|column| column.total[field].max(column.peak[field]));
    match part {
        Part::Cpu => percent_full(highest(CPU)),
        Part::Memory => {
            let memory = app.model.now.memory.as_ref();
            memory.map_or(1.0, |memory| memory.total as f64)
        }
        // A quiet disk or network never looks like a busy one.
        Part::Disk => round_up(flow_top(app, scene, part).max(8.0 * MEGA)),
        _ => round_up(flow_top(app, scene, part).max(MEGA / 4.0)),
    }
}

/// The highest amount in one of the two directions, of what is chosen.
fn flow_top(app: &App, scene: &Scene, part: Part) -> f64 {
    let fields = fields(part);
    let chosen = app.chosen(part);
    scene.highest(|column| match chosen {
        Some(at) => one_flow(column, part, at).into_iter().fold(0.0, f64::max),
        None => fields
            .map(|field| column.total[field])
            .into_iter()
            .fold(0.0, f64::max),
    })
}

/// What a single drive read and wrote, or an adapter received and sent.
pub fn one_flow(column: &Column, part: Part, at: usize) -> [f64; 2] {
    if part == Part::Disk {
        column.drives.get(at).map_or([0.0; 2], |one| one.flow)
    } else {
        // The model has what goes up first.
        column
            .adapters
            .get(at)
            .map_or([0.0; 2], |one| [one.flow[1], one.flow[0]])
    }
}

/// The two directions of a part, the one above the line first.
pub fn fields(part: Part) -> [Field; 2] {
    match part {
        Part::Memory => [MEMORY; 2],
        Part::Disk => [READ, WRITE],
        Part::Network => [DOWN, UP],
        // What keeps the machine warm is work.
        _ => [CPU; 2],
    }
}

pub fn amount(field: Field, value: f64) -> String {
    match field {
        CPU => percent(value),
        MEMORY => bytes(value),
        _ => per_second(value),
    }
}

/// Lighter columns at round times, and the cursor.
pub fn marks(buf: &mut Buffer, graph: Rect, axis: &Axis) {
    for (at, _) in &axis.ticks {
        lift(
            buf,
            Rect {
                x: graph.x + at,
                width: 1,
                ..graph
            },
            0.045,
        );
    }
    if let Some(at) = axis.cursor {
        lift(
            buf,
            Rect {
                x: graph.x + at,
                width: 1,
                ..graph
            },
            0.26,
        );
    }
}

/// Makes a surface lighter.
fn lift(buf: &mut Buffer, area: Rect, part: f64) {
    for spot in area.intersection(buf.area).positions() {
        let cell = &mut buf[spot];
        if let ratatui::style::Color::Rgb(r, g, b) = cell.bg {
            cell.set_bg(mix(Rgb(r, g, b), HIGH, part).into());
        }
    }
}

/// Makes the surface at the cursor lighter, over the land.
fn light_cursor(buf: &mut Buffer, graph: Rect, axis: &Axis) {
    let Some(at) = axis.cursor else { return };
    for y in graph.top()..graph.bottom() {
        if let Some(cell) = buf.cell_mut((graph.x + at, y)) {
            for color in [&mut cell.fg, &mut cell.bg] {
                if let ratatui::style::Color::Rgb(r, g, b) = *color {
                    *color = mix(Rgb(r, g, b), HIGH, 0.4).into();
                }
            }
        }
    }
}

/// The words of time, in the row below a graph.
pub fn times(buf: &mut Buffer, row: Rect, axis: &Axis, flag: Option<&str>, mood: Rgb) {
    fill(buf, row, mix(GROUND, mood, 0.2));
    let end = row.x + axis.width;
    let last = if axis.is_now { 6 } else { 0 };
    let flag = flag.zip(axis.cursor).map(|(text, at)| {
        let long = width(text) + 2;
        let most = end.saturating_sub(long).max(row.x);
        let left = (row.x + at).saturating_sub(long / 2).clamp(row.x, most);
        (Rect::new(left, row.y, long, 1), text)
    });
    let is_free = |x: u16, long: u16| {
        let flag = flag.as_ref();
        flag.is_none_or(|(flag, _)| x + long < flag.x || x > flag.right())
    };
    let mut next = row.x;
    for (at, text) in &axis.ticks {
        let (at, long) = (row.x + at, width(text));
        if at >= next && at + long + last < end && is_free(at, long) {
            next = put(buf, at, row.y, long, text, TEXT) + 2;
        }
    }
    if axis.is_now && is_free(end.saturating_sub(5), 4) {
        right(buf, end - 1, row.y, "now", TEXT);
    }
    if let Some((spot, text)) = flag {
        let light = mix(mood, HIGH, 0.35);
        fill(buf, spot, light);
        bold(buf, spot.x + 1, row.y, spot.width, text, ink_on(light));
    }
}

impl Land<'_> {
    /// Draws into an area that already has its sky. The last row is for the time, if it has one.
    pub fn draw(&self, app: &App, buf: &mut Buffer, area: Rect, flag: Option<&str>) {
        let Self {
            scene, part, mood, ..
        } = self;
        let graph = Rect {
            height: area.height - u16::from(self.has_times),
            ..area
        };
        if self.has_times {
            let row = Rect {
                y: graph.bottom(),
                height: 1,
                ..area
            };
            times(buf, row, &scene.axis, flag, *mood);
        }
        marks(buf, graph, &scene.axis);
        let full = full(app, scene, *part);
        let is_double = matches!(part, Part::Disk | Part::Network);
        // One direction is up and one is down, from a line in the middle.
        let halves = if is_double {
            let up = graph.height.div_ceil(2);
            vec![
                Rect {
                    height: up,
                    ..graph
                },
                Rect {
                    y: graph.y + up,
                    height: graph.height - up,
                    ..graph
                },
            ]
        } else {
            vec![graph]
        };
        for half in &halves {
            grid(buf, *half, is_double);
        }
        let fields = fields(*part);
        let chosen = app.chosen(*part);
        let is_split = chosen.is_none() && (*part != Part::Network || app.model.knows_network());
        let layers = if is_split {
            layers(&app.model, scene, fields)
        } else {
            Vec::new()
        };
        let lit = app.lit().filter(|_| is_split);
        for (side, (half, field)) in halves.iter().zip(fields).enumerate() {
            let is_down = side == 1;
            let mut names = Names::new(half.width);
            let has_peaks = scene.is_past && is_split;
            for (at, column) in scene.columns.iter().take(half.width.into()).enumerate() {
                if !column.is_there {
                    names.skip(layers.len());
                    continue;
                }
                let x = half.x + at as u16;
                if !is_split {
                    let value = match chosen {
                        Some(one) => one_flow(column, *part, one)[side],
                        None => column.total[field],
                    };
                    let color = if is_down {
                        mix(*mood, HIGH, 0.45)
                    } else {
                        *mood
                    };
                    pile(buf, x, *half, &[(value / full, color)], is_down);
                    continue;
                }
                if has_peaks {
                    haze(buf, x, *half, column.peak[field] / full, is_down, *mood);
                }
                let (own, others, rest) = split(column, &layers, field);
                let mut all: Pile = Vec::with_capacity(own.len() + 2);
                for (id, value) in layers.iter().zip(own) {
                    let color = hue(app.model.groups[*id].hue);
                    all.push((value / full, dim(color, lit, Some(*id))));
                }
                all.push((others / full, dim(OTHER, lit, None)));
                all.push((rest / full, dim(SYSTEM, lit, None)));
                names.note(&all, half.height, layers.len());
                pile(buf, x, *half, &all, is_down);
            }
            if half.height >= 3 {
                names.write(app, buf, *half, &layers, is_down, has_peaks);
            }
            if has_peaks && !is_down && half.width >= 110 {
                let text = "color: the average, haze: the highest";
                over(buf, half.right() - 2 - width(text), half.y, text, false);
            }
        }
        light_cursor(buf, graph, &scene.axis);
        if self.has_scale {
            scale(buf, graph, &halves, *part, full);
        }
    }
}

/// When one program is picked, all others step back.
fn dim(color: Rgb, lit: Option<Gid>, own: Option<Gid>) -> Rgb {
    if lit.is_none() || lit == own {
        color
    } else {
        mix(color, GROUND, 0.62)
    }
}

/// A lighter sky up to the highest value of a column that is an average. The land goes over it.
fn haze(buf: &mut Buffer, x: u16, area: Rect, height: f64, is_down: bool, mood: Rgb) {
    let rows = (height.clamp(0.0, 1.0) * f64::from(area.height)).round() as u16;
    let y = if is_down {
        area.y
    } else {
        area.bottom() - rows
    };
    ground(
        buf,
        Rect {
            x,
            y,
            width: 1,
            height: rows,
        },
        mix(GROUND, mood, 0.24),
    );
}

/// A low graph with the colors of the programs, where both directions are one. Returns the amount at its
/// top.
pub fn lane(app: &App, buf: &mut Buffer, graph: Rect, scene: &Scene, part: Part, mood: Rgb) -> f64 {
    let fields = fields(part);
    let single = if fields[0] == fields[1] {
        &fields[..1]
    } else {
        &fields[..]
    };
    let chosen = app.chosen(part);
    let value = |column: &Column| match chosen {
        Some(at) => one_flow(column, part, at).iter().sum(),
        None => single.iter().map(|field| column.total[*field]).sum::<f64>(),
    };
    let most = scene.highest(value);
    let full = if part == Part::Cpu {
        percent_full(most)
    } else {
        round_up(most.max(MEGA / 4.0))
    };
    marks(buf, graph, &scene.axis);
    let is_split = chosen.is_none() && (part != Part::Network || app.model.knows_network());
    let layers = if is_split {
        layers(&app.model, scene, fields)
    } else {
        Vec::new()
    };
    let lit = app.lit().filter(|_| is_split);
    for (x, column) in (graph.left()..graph.right()).zip(&scene.columns) {
        if !column.is_there {
            continue;
        }
        if !is_split {
            pile(buf, x, graph, &[(value(column) / full, mood)], false);
            continue;
        }
        let mut sizes = vec![0.0; layers.len()];
        let mut rest = [0.0; 2];
        for field in single {
            let (own, others, system) = split(column, &layers, *field);
            sizes.iter_mut().zip(own).for_each(|(sum, own)| *sum += own);
            rest = [rest[0] + others, rest[1] + system];
        }
        let own = layers.iter().zip(sizes);
        let own = own.map(|(id, size)| {
            (
                size / full,
                dim(hue(app.model.groups[*id].hue), lit, Some(*id)),
            )
        });
        let rest = [
            (rest[0] / full, dim(OTHER, lit, None)),
            (rest[1] / full, dim(SYSTEM, lit, None)),
        ];
        let all: Pile = own.chain(rest).collect();
        pile(buf, x, graph, &all, false);
    }
    light_cursor(buf, graph, &scene.axis);
    full
}

/// A faint line at half the height.
fn grid(buf: &mut Buffer, area: Rect, is_double: bool) {
    if is_double || area.height < 6 {
        return;
    }
    let y = area.bottom() - area.height.div_ceil(2);
    for x in area.left()..area.right() {
        sign(buf, x, y, "╌", FAINT);
    }
}

/// The amounts, on the left where the graph is oldest.
fn scale(buf: &mut Buffer, graph: Rect, halves: &[Rect], part: Part, full: f64) {
    let x = graph.x + 2;
    let text = |value: f64| match part {
        Part::Cpu => format!("{value:.0}%"),
        Part::Memory => bytes(value),
        _ => per_second(value),
    };
    if let [up, down] = halves {
        let words = if part == Part::Disk {
            ["read", "written"]
        } else {
            ["down", "up"]
        };
        over(buf, x, up.y, &format!("{} {}", text(full), words[0]), false);
        if down.height > 1 {
            let words = format!("{} {}", text(full), words[1]);
            over(buf, x, down.bottom() - 1, &words, false);
        }
        return;
    }
    over(buf, x, graph.y, &text(full), false);
    if graph.height >= 6 {
        let middle = graph.bottom() - graph.height.div_ceil(2);
        over(buf, x, middle, &text(full / 2.0), false);
    }
}

/// Finds for each layer the place where it has the most room for its name.
struct Names {
    /// For each column, where each layer begins and ends, in rows from the ground.
    spans: Vec<Vec<(f64, f64)>>,
    /// Where the whole pile ends.
    tops: Vec<f64>,
}

impl Names {
    fn new(width: u16) -> Self {
        Self {
            spans: Vec::with_capacity(width.into()),
            tops: Vec::with_capacity(width.into()),
        }
    }

    /// A column without a reading.
    fn skip(&mut self, named: usize) {
        self.spans.push(vec![(0.0, 0.0); named]);
        self.tops.push(0.0);
    }

    fn note(&mut self, pile: &[(f64, Rgb)], rows: u16, named: usize) {
        let mut below = 0.0;
        let mut spans = Vec::with_capacity(named);
        for (height, _) in &pile[..named.min(pile.len())] {
            let next = below + height * f64::from(rows);
            spans.push((below, next));
            below = next;
        }
        self.spans.push(spans);
        let top: f64 = pile.iter().map(|layer| layer.0).sum();
        self.tops.push(top * f64::from(rows));
    }

    /// A layer that is too thin for its name still made a peak when it is most of a column. Returns the
    /// column where it is largest.
    fn peak(&self, layer: usize) -> Option<usize> {
        let sizes = self
            .spans
            .iter()
            .map(|spans| spans[layer].1 - spans[layer].0);
        let own = sizes.zip(&self.tops).enumerate();
        let own = own.filter(|(_, (size, top))| *size >= 0.6 && *size > **top * 0.45);
        own.max_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|one| one.0)
    }

    fn write(
        &self,
        app: &App,
        buf: &mut Buffer,
        area: Rect,
        layers: &[Gid],
        is_down: bool,
        has_peaks: bool,
    ) {
        let mut taken: Vec<Rect> = Vec::new();
        // The words of the scale stand at the left, at the top and at half the height.
        let is_scale = |row: f64| row * 3.0 > f64::from(area.height);
        for (n, id) in layers.iter().enumerate() {
            let text = &app.model.groups[*id].name;
            let long = usize::from(width(text)) + 2;
            let mut best: Option<(f64, usize, u16)> = None;
            for (start, columns) in self.spans.windows(long).enumerate() {
                let from = columns.iter().map(|spans| spans[n].0).fold(0.0, f64::max);
                let to = columns
                    .iter()
                    .map(|spans| spans[n].1)
                    .fold(f64::MAX, f64::min);
                let row = ((from + to) / 2.0 - 0.5).round().max(0.0);
                if start < 16 && is_scale(row) {
                    continue;
                }
                // The name needs a row that is all its own.
                if row + 0.1 < from || row + 0.9 > to {
                    continue;
                }
                // Of places that are equally good, the one that is closest to the middle.
                let middle = start + long / 2;
                let away = middle.abs_diff(usize::from(area.width) / 2) as f64;
                let score = (to - from).min(6.0) - away / f64::from(area.width);
                if best.is_none_or(|best| score > best.0) {
                    best = Some((score, start, row as u16));
                }
            }
            let Some((_, start, row)) = best.filter(|best| best.2 < area.height) else {
                // Above its peak, in its color.
                let Some(peak) = self.peak(n).filter(|_| has_peaks) else {
                    continue;
                };
                let long = width(text);
                let most = usize::from(area.width.saturating_sub(long + 1));
                let left = peak
                    .saturating_sub(usize::from(long / 2))
                    .clamp(1, most.max(1));
                let tops = self
                    .tops
                    .get(left..left + usize::from(long))
                    .unwrap_or_default();
                let row = tops.iter().copied().fold(0.0, f64::max).ceil() as u16;
                let y = if is_down {
                    area.y + row
                } else {
                    (area.bottom() - 1).saturating_sub(row)
                };
                let spot = Rect::new(area.x + left as u16, y, long, 1);
                let is_free = !taken.iter().any(|one| one.intersects(spot));
                if row < area.height && (left >= 16 || !is_scale(row.into())) && is_free {
                    bold(buf, spot.x, y, long, text, name(app.model.groups[*id].hue));
                    taken.push(spot);
                }
                continue;
            };
            let x = area.x + start as u16 + 1;
            let y = if is_down {
                area.y + row
            } else {
                area.bottom() - 1 - row
            };
            over(buf, x, y, text, true);
            taken.push(Rect::new(x, y, width(text), 1));
        }
    }
}

/// A row of marks for things that happened, the worst of each column.
pub fn events(buf: &mut Buffer, row: Rect, axis: &Axis, all: &[(i64, Trouble)], mood: Rgb) {
    let mut marks: Vec<Option<Trouble>> = vec![None; row.width.into()];
    for (time, how) in all {
        if let Some(at) = axis.cell(*time)
            && let Some(mark) = marks.get_mut(usize::from(at))
        {
            *mark = (*mark).max(Some(*how));
        }
    }
    for (x, mark) in (row.x..).zip(marks) {
        match mark {
            Some(Trouble::None) => sign(buf, x, row.y, "│", mix(mood, HIGH, 0.2)),
            Some(how) => sign(buf, x, row.y, "┃", trouble(how)),
            None => {}
        }
    }
}
