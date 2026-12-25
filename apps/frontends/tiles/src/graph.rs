//! Graphs over time. All scales are straight and say how far they go.

use std::rc::Rc;

use kit::clock::MINUTE;
use kit::rows::Sort;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::draft;
use crate::model::{Column, Gid, Model, Use, What};
use crate::paint::{
    HIGH, HUES, REST, Rgb, SYSTEM, bold, center, fill, fit, ground_of, hue, ink_on, mix, put,
    right, width,
};
use crate::tile::Tone;
use crate::words::{self, bytes, percent};

const MB: f64 = 1024.0 * 1024.0;

/// Colors from the floor up, each with its part of the height.
pub type Pile = Vec<(Rgb, f64)>;

/// The last minutes at one width.
pub struct Live {
    pub columns: Rc<Vec<Column>>,
    /// Milliseconds per column, and the time where the graph starts.
    pub step: i64,
    pub from: i64,
}

impl Live {
    pub fn new(model: &Model, width: u16) -> Self {
        let step = model.step(usize::from(width));
        let last = model.frames.back().map_or(0, |frame| frame.time);
        Self {
            columns: model.columns(usize::from(width)),
            step,
            from: (last.div_euclid(step) - i64::from(width) + 1) * step,
        }
    }

    /// How much time it shows, in words.
    pub fn long(&self) -> String {
        words::long(self.step * self.columns.len() as i64)
    }
}

/// What the top of a graph means.
pub fn full(model: &Model, what: What, highest: f64) -> f64 {
    match what {
        What::Cpu => 100.0,
        What::Memory => model
            .now
            .memory
            .as_ref()
            .map_or(1.0, |memory| memory.total as f64),
        // A quiet disk or network never looks like a busy one.
        What::Disk => round_up(highest.max(8.0 * MB)),
        What::Network => round_up(highest.max(MB / 2.0)),
    }
}

/// Without `.0`, to fit beside a graph.
pub fn short(text: &str) -> String {
    text.replace(".0", "")
}

/// A round number of percent, so that the scale does not move all the time.
pub fn step(highest: f64) -> f64 {
    let steps = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
    let step = steps.into_iter().find(|step| *step >= highest);
    step.unwrap_or(100.0)
}

/// The same for bytes.
pub fn round_up(n: f64) -> f64 {
    let mut unit = 1024.0;
    while unit * 1000.0 < n {
        unit *= 1024.0;
    }
    let steps = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0];
    let step = steps.into_iter().find(|step| step * unit >= n);
    step.unwrap_or(1000.0) * unit
}

pub fn amount(what: What, n: f64) -> String {
    match what {
        What::Cpu => percent(n),
        What::Memory => bytes(n),
        _ if n < 1.0 => "–".into(),
        _ => words::rate(n),
    }
}

/// For each column, the programs that are large enough around it to have a shape there. The others
/// would only be specks of color, so they count as other programs.
pub fn heavy(model: &Model, what: What, live: &Live, full: f64, rows: u16) -> Vec<Vec<Gid>> {
    const AROUND: usize = 5;
    // In eighths of a row: a layer that is always there can be thin, and one that is there for a
    // moment has to be seen.
    const LEAST: f64 = 1.6;
    const ONCE: f64 = 6.0;
    let steps = f64::from(rows) * 8.0;
    let mean = |part: &[f64]| part.iter().sum::<f64>() / part.len().max(1) as f64;
    let mut heavy = vec![Vec::new(); live.columns.len()];
    for id in (0..model.groups.len()).filter(|id| model.groups[*id].hue.is_some()) {
        let size = |column: &Column| {
            let own = column.groups.iter().find(|group| group.0 == id);
            own.map_or(0.0, |group| what.of(&group.1)) / full.max(1e-9) * steps
        };
        let sizes: Vec<f64> = live.columns.iter().map(size).collect();
        let is_always = mean(&sizes) >= LEAST;
        for (at, heavy) in heavy.iter_mut().enumerate() {
            let near = &sizes[at.saturating_sub(AROUND)..(at + AROUND + 1).min(sizes.len())];
            if is_always || sizes[at] >= ONCE || mean(near) >= LEAST {
                heavy.push(id);
            }
        }
    }
    heavy
}

/// The programs of one column, from the floor up.
pub fn pile(model: &Model, what: What, full: f64, column: &Column, heavy: &[Gid]) -> Pile {
    let whole = what.of(&column.total);
    let mut parts: Vec<(usize, f64)> = Vec::new();
    let mut other = 0.0;
    for (id, used) in &column.groups {
        let size = what.of(used);
        match model.groups[*id].hue.filter(|_| heavy.contains(id)) {
            Some(hue) => parts.push((hue, size)),
            None => other += size,
        }
    }
    parts.sort_unstable_by_key(|part| part.0);
    let sum = parts.iter().map(|part| part.1).sum::<f64>() + other;
    // Programs and the whole are not measured at the same instant.
    let scale = if sum > whole { whole / sum } else { 1.0 } / full.max(1e-9);
    let own = parts.iter().map(|(hue, size)| (HUES[*hue], size * scale));
    let mut pile: Pile = own.collect();
    let rest = if column.is_known { SYSTEM } else { REST };
    pile.push((REST, other * scale));
    pile.push((rest, (whole / full.max(1e-9) - sum * scale).max(0.0)));
    pile
}

/// The programs of the last minutes, on top of each other.
pub fn stacked(model: &Model, what: What, live: &Live, rows: u16) -> Vec<Pile> {
    let full = full(model, what, 0.0);
    let heavy = heavy(model, what, live, full, rows);
    let columns = live.columns.iter().zip(&heavy);
    columns
        .map(|(column, heavy)| pile(model, what, full, column, heavy))
        .collect()
}

/// One value per column in a single color, which is darker near the floor. It is the same for a whole row,
/// so that no cell needs more than two colors.
pub fn hill(tone: Tone, rows: u16, parts: impl Iterator<Item = Option<f64>>) -> Vec<Pile> {
    let each = 1.0 / f64::from(rows.max(1));
    let pile = |part: Option<f64>| {
        let part = part.filter(|part| *part > 0.0)?.clamp(each / 8.0, 1.0);
        // The rows that are full, from the floor up, and then the part of one at the top.
        let full = ((part * f64::from(rows) - 0.01).ceil() as u16).max(1) - 1;
        let color = |row: u16| {
            let low = 1.0 - f64::from(row + 1) / f64::from(rows.max(1));
            mix(tone.main, tone.bottom, low * 0.28)
        };
        let mut pile: Pile = (0..full).map(|row| (color(row), each)).collect();
        pile.push((color(full), part - f64::from(full) * each));
        Some(pile)
    };
    parts.map(|part| pile(part).unwrap_or_default()).collect()
}

/// Draws columns on a dark ground, with a line in the middle of the scale.
pub fn draw(buf: &mut Buffer, area: Rect, tone: Tone, piles: &[Pile]) {
    fill(buf, area, tone.well());
    let steps = f64::from(area.height) * 8.0;
    let middle = area.height / 2 * 8;
    let line = (area.height >= 4).then(|| tone.line());
    // The upper edge of each layer, in eighths from the floor.
    let edges = |pile: &Pile| {
        let mut sum = 0.0;
        let edge = |(color, part): &(Rgb, f64)| {
            sum += part;
            (*color, (sum.min(1.0) * steps).round() as u16)
        };
        pile.iter().map(edge).collect::<Vec<_>>()
    };
    let all: Vec<Vec<(Rgb, u16)>> = piles.iter().map(edges).collect();
    let whole = area.height * 8;
    draft::columns(buf, area, |x, y| {
        let high = whole - 1 - y;
        let own = all.get(usize::from(x)).and_then(|edges| {
            let layer = edges.iter().find(|layer| high < layer.1);
            layer.map(|layer| layer.0)
        });
        own.or_else(|| line.filter(|_| y + 1 == middle))
    });
}

/// Two kinds of flow on both sides of a line in the middle, such as read above and written below.
/// The values are parts of the height of one side. The area has to be `even`.
pub fn mirror(buf: &mut Buffer, area: Rect, tone: Tone, all: &[(f64, f64)]) {
    fill(buf, area, tone.well());
    let half = area.height * 4;
    let high = |part: f64| {
        let least = if part > 0.0 { 1 } else { 0 };
        ((part.clamp(0.0, 1.0) * f64::from(half)).round() as u16).max(least)
    };
    let all: Vec<(u16, u16)> = all.iter().map(|(a, b)| (high(*a), high(*b))).collect();
    let (upper, lower) = (tone.main, tone.second());
    draft::columns(buf, area, |x, y| {
        let (up, down) = all.get(usize::from(x)).copied().unwrap_or_default();
        if y < half {
            (y + up >= half).then_some(upper)
        } else {
            (y - half < down).then_some(lower)
        }
    });
}

/// The area without its last row when it has an odd number of them. Its middle then lies between two rows,
/// because a cell has no room for three colors.
pub fn even(area: Rect) -> Rect {
    Rect {
        height: (area.height & !1).max(1),
        ..area
    }
}

/// How a graph is read: its times and its scale.
pub struct Axis<'a> {
    pub tone: Tone,
    pub from: i64,
    /// Milliseconds per column.
    pub step: i64,
    /// The word at the right edge.
    pub last: &'a str,
    pub top: String,
    pub middle: String,
}

/// Columns for the words of the scale, left of a graph.
pub const SCALE: u16 = 5;

/// The part of an area for the graph itself, with a row for times above it and the scale on its left.
pub fn room(area: Rect) -> Rect {
    Rect {
        x: area.x + SCALE.min(area.width),
        y: area.y + 1,
        width: area.width.saturating_sub(SCALE),
        height: area.height.saturating_sub(1),
    }
}

impl<'a> Axis<'a> {
    pub fn live(tone: Tone, live: &Live, top: String, middle: String) -> Self {
        Self {
            tone,
            from: live.from,
            step: live.step,
            last: "now",
            top,
            middle,
        }
    }

    /// Words around a graph that is drawn already.
    pub fn draw(&self, buf: &mut Buffer, graph: Rect) {
        let dim = self.tone.dim();
        if graph.x >= SCALE && graph.height > 0 {
            right(buf, graph.x - 1, graph.y, &self.top, dim);
            if graph.height >= 4 {
                let y = graph.y + graph.height / 2 - 1;
                right(buf, graph.x - 1, y, &self.middle, dim);
            }
        }
        self.times(buf, graph, true);
    }

    /// Only the times above a graph, and lines at them.
    pub fn times(&self, buf: &mut Buffer, graph: Rect, has_words: bool) {
        let to = self.from + self.step * i64::from(graph.width);
        let room = (self.step * 12).max(MINUTE.min(self.step * 60));
        let end = graph.right().saturating_sub(width(self.last) + 1);
        for (time, text) in words::ticks(self.from, to, room) {
            let x = graph.x + ((time - self.from) / self.step.max(1)) as u16;
            if x >= graph.right() {
                continue;
            }
            let well = self.tone.well();
            for y in graph.y..graph.bottom() {
                if buf[(x, y)].symbol() == " " && ground_of(buf, x, y) == well {
                    buf[(x, y)]
                        .set_symbol("▏")
                        .set_fg(mix(self.tone.line(), self.tone.light, 0.12).into());
                }
            }
            if has_words && graph.y > 0 && x + width(&text) < end {
                put(buf, x, graph.y - 1, 16, &text, self.tone.dim());
            }
        }
        if has_words && graph.y > 0 {
            right(buf, graph.right(), graph.y - 1, self.last, self.tone.light);
        }
    }
}

/// What a program is: its first letter on its color, like the icon of an app.
pub fn icon(buf: &mut Buffer, x: u16, y: u16, model: &Model, id: Gid) {
    let area = Rect::new(x, y, 3, 1);
    let color = shade(model, id);
    fill(buf, area, color);
    letter(buf, area, model, id, color);
}

/// The same as a square, two rows high in the middle of three.
pub fn large_icon(buf: &mut Buffer, x: u16, y: u16, model: &Model, id: Gid) {
    let color = shade(model, id);
    let area = Rect::new(x, y, 5, 3);
    draft::columns(buf, area, |_, y| (4..20).contains(&y).then_some(color));
    letter(buf, Rect::new(x, y + 1, 5, 1), model, id, color);
}

/// The color of a program. Those without one are gray.
pub fn shade(model: &Model, id: Gid) -> Rgb {
    match model.groups[id].hue {
        None => mix(REST, Rgb(20, 22, 34), 0.45),
        own => hue(own),
    }
}

fn letter(buf: &mut Buffer, area: Rect, model: &Model, id: Gid, color: Rgb) {
    let name = &model.groups[id].name;
    let first = name.chars().find(|letter| letter.is_alphanumeric());
    let first: String = first.into_iter().flat_map(char::to_uppercase).collect();
    let text = fit(&first, area.width).into_owned();
    center(buf, area.x, area.y, area.width, &text, ink_on(color));
}

/// The top of the scale for small graphs that stand beside each other, so that one can compare them.
pub fn most(what: What, all: impl Iterator<Item = f64>) -> f64 {
    all.fold(0.0, f64::max).max(match what {
        What::Cpu => 1.0,
        _ => 64.0 * MB,
    })
}

/// A small graph of one program, in its color.
pub fn small(buf: &mut Buffer, area: Rect, tone: Tone, color: Rgb, values: &[f64], full: f64) {
    // It never fills its row, so that two of them below each other do not touch.
    let high = 1.0 - 1.0 / (f64::from(area.height.max(1)) * 8.0);
    let part = |value: &f64| {
        if *value <= 0.0 {
            return Pile::new();
        }
        // What is there is seen, also when it is much less than the others.
        let least = 0.13 / f64::from(area.height.max(1));
        vec![(color, (value / full * high).max(least))]
    };
    let piles: Vec<Pile> = values.iter().map(part).collect();
    draw(buf, area, tone, &piles);
}

/// Of a group, one kind of use over the columns of a graph.
pub fn of_group(columns: &[Column], what: What, id: Gid) -> Vec<f64> {
    let own = |column: &Column| {
        let own = column.groups.iter().find(|group| group.0 == id);
        own.map_or(0.0, |group| what.of(&group.1))
    };
    columns.iter().map(own).collect()
}

/// The groups that use most of something now, heaviest first.
pub fn heaviest(model: &Model, what: What) -> Vec<(Gid, f64)> {
    let least = match what {
        What::Cpu => 0.05,
        What::Memory => 1.0,
        _ => 1024.0,
    };
    let all = model.rows.iter().map(|row| (row.id, what.of(&row.now)));
    let mut all: Vec<(Gid, f64)> = all.filter(|one| one.1 >= least).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    all
}

/// Who uses it now: icon, name and amount, one in each row. Returns the areas for clicks.
pub fn who(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    what: What,
    tone: Tone,
) -> Vec<(Rect, Gid)> {
    let all = heaviest(model, what);
    let fits = usize::from(area.height);
    let mut spots = Vec::new();
    for (y, (id, used)) in (area.y..area.bottom()).zip(&all).take(fits) {
        icon(buf, area.x, y, model, *id);
        let text = amount(what, *used);
        let room = area.width.saturating_sub(5 + width(&text));
        put(buf, area.x + 4, y, room, &model.groups[*id].name, HIGH);
        right(buf, area.right(), y, &text, tone.light);
        spots.push((Rect::new(area.x, y, area.width, 1), *id));
    }
    if all.is_empty() && area.height > 0 {
        put(buf, area.x, area.y, area.width, "nobody now", tone.dim());
    }
    spots
}

/// A bar that is filled this far, out of a thin line.
pub fn bar(buf: &mut Buffer, x: u16, y: u16, wide: u16, part: f64, color: Rgb, empty: Rgb) {
    let filled = (part.clamp(0.0, 1.0) * f64::from(wide)).round() as u16;
    for at in 0..wide {
        let color = if at < filled { color } else { empty };
        bold(buf, x + at, y, 1, "━", color);
    }
}

/// What a list of programs is sorted by, as the groups know it.
pub fn sort_of(what: What) -> Sort {
    match what {
        What::Cpu => Sort::Cpu,
        What::Memory => Sort::Memory,
        What::Disk => Sort::Disk,
        What::Network => Sort::Network,
    }
}

/// Adds up what the frames of a column say about some processes.
pub fn lane(model: &Model, pids: &[u32], columns: &[Column], what: What) -> Vec<f64> {
    let lane: Vec<Use> = model.lane(pids, columns);
    lane.iter().map(|used| what.of(used)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_are_round() {
        assert_eq!(round_up(1.0), 1024.0);
        assert_eq!(round_up(33.0 * MB), 64.0 * MB);
        assert_eq!(round_up(600.0 * MB), 1000.0 * MB);
        assert_eq!(round_up(1000.5 * MB), 1024.0 * MB);
    }

    #[test]
    fn a_graph_is_as_high_as_its_value() {
        let area = Rect::new(0, 0, 2, 4);
        let mut buf = Buffer::empty(area);
        let tone = Tone::NEUTRAL;
        draw(&mut buf, area, tone, &[vec![(HIGH, 0.5)], Pile::new()]);
        let is_filled = |y| ground_of(&buf, 0, y) == HIGH;
        assert_eq!([0, 1, 2, 3].map(is_filled), [false, false, true, true]);
        assert_eq!(ground_of(&buf, 1, 3), tone.well());
    }
}
