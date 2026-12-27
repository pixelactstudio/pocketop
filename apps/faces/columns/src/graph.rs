//! Graphs: the large ones at the head of a column, which are made of the programs, and the small ones in
//! the rows.

use std::collections::BTreeMap;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::app::Lit;
use crate::grid::{Column, What};
use crate::model::{self, Gid, Model, Use, add};
use crate::paint::*;
use crate::scene::Scene;
use crate::words::{bytes, ticks, width};

const MEGA: f64 = 1024.0 * 1024.0;
const PARTS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

/// How high a value stands, from 0 to 1. Memory is a plain part of the whole. The others are drawn by
/// their square root, so that a quiet machine still has a shape and a peak still stands out.
pub fn height(what: What, value: f64, full: f64) -> f64 {
    let part = (value / full.max(1e-9)).max(0.0);
    if what == What::Memory {
        part
    } else {
        part.sqrt()
    }
}

/// One column of a graph: layers from the line of zero up, and from there down. The sizes are parts of the
/// height above the line.
#[derive(Default, Clone)]
pub struct Pile {
    pub up: Vec<(Rgb, f64)>,
    pub down: Vec<(Rgb, f64)>,
}

/// Draws piles with eight steps in each row. `below` rows lie under the line of zero.
pub fn stream(buf: &mut Buffer, area: Rect, below: u16, piles: &[Pile]) {
    let steps = usize::from(area.height) * 8;
    let axis = usize::from(below) * 8;
    let per = f64::from(area.height.saturating_sub(below).max(1) * 8);
    let mut dots = vec![GROUND; steps];
    for (pile, x) in piles.iter().zip(area.left()..area.right()) {
        dots.fill(GROUND);
        let mut sum = 0.0;
        let mut at = axis;
        for (color, size) in &pile.up {
            sum += size;
            let to = (axis + (sum * per).round() as usize).min(steps);
            dots[at..to.max(at)].fill(*color);
            at = to.max(at);
        }
        (sum, at) = (0.0, axis);
        for (color, size) in &pile.down {
            sum += size;
            let to = axis.saturating_sub((sum * per).round() as usize);
            dots[to.min(at)..at].fill(*color);
            at = to.min(at);
        }
        for (row, dots) in (0..).zip(dots.chunks(8)) {
            let Some(cell) = buf.cell_mut((x, area.bottom() - 1 - row)) else {
                continue;
            };
            let (low, high, cut) = two(dots);
            if low == high {
                if low != GROUND {
                    cell.set_symbol(" ").set_bg(low.into());
                }
            } else {
                cell.set_symbol(PARTS[cut - 1])
                    .set_fg(low.into())
                    .set_bg(high.into());
            }
        }
    }
}

/// The two colors, and the cut between them, that are closest to eight dots. A cell cannot show more.
fn two(dots: &[Rgb]) -> (Rgb, Rgb, usize) {
    let first = dots[0];
    if dots.iter().all(|dot| *dot == first) {
        return (first, first, 8);
    }
    let most = |part: &[Rgb]| {
        let count = |color: &Rgb| part.iter().filter(|other| *other == color).count();
        let colors = part.iter().map(|color| (count(color), *color));
        colors.max_by_key(|one| one.0).unwrap_or((0, GROUND))
    };
    let cuts = (1..8).map(|cut| {
        let (low, high) = (most(&dots[..cut]), most(&dots[cut..]));
        (low.0 + high.0, (low.1, high.1, cut))
    });
    cuts.max_by_key(|one| one.0)
        .map_or((first, first, 8), |one| one.1)
}

/// How much darker something is because it is old.
fn age(at: usize, of: usize) -> f64 {
    0.4 * (1.0 - at as f64 / of.saturating_sub(1).max(1) as f64)
}

/// Everything that the rows use, on top of each other, with what is picked in front.
struct Layers {
    /// For each column: colors with what they used. The last one is all without a color.
    columns: Vec<Vec<(Rgb, Use)>>,
    has_lit: bool,
}

fn layers(model: &Model, scene: &Scene, lit: Option<Lit>) -> Layers {
    let quiet = |color: Rgb| {
        if lit.is_some() {
            mix(color, GROUND, 0.68)
        } else {
            color
        }
    };
    // The colors keep their order, whoever is the heaviest.
    let mut hues: BTreeMap<usize, Gid> = BTreeMap::new();
    for (id, _) in scene.columns.iter().flat_map(|column| &column.groups) {
        if let Some(hue) = model.groups[*id].hue {
            hues.insert(hue, *id);
        }
    }
    let group = lit.and_then(Lit::group);
    let is_process = matches!(lit, Some(Lit::Process(..)));
    let color = hue(group.and_then(|id| model.groups[id].hue));
    let lit_color = if color == OTHER { TEXT } else { color };
    let columns = scene.columns.iter().map(|column| {
        let mut all = Vec::with_capacity(hues.len() + 2);
        let mut rest = Use::default();
        for (_, used) in &column.groups {
            add(&mut rest, used, 1.0);
        }
        let mut own = Use::default();
        if let Some(lit) = lit {
            own = lit.used(column);
            all.push((lit_color, own));
            add(&mut rest, &own, -1.0);
        }
        for (hue, id) in &hues {
            let is_lit = Some(*id) == group;
            if is_lit && !is_process {
                continue;
            }
            let mut used = column.group(*id);
            let mut shade = quiet(HUES[*hue]);
            if is_lit {
                // The rest of the program that a process belongs to stays half lit.
                add(&mut used, &own, -1.0);
                shade = mix(HUES[*hue], GROUND, 0.45);
            }
            add(&mut rest, &used, -1.0);
            all.push((shade, used));
        }
        all.push((quiet(OTHER), rest.map(|value| value.max(0.0))));
        all
    });
    Layers {
        columns: columns.collect(),
        has_lit: lit.is_some(),
    }
}

/// What a graph shows, apart from who did it.
#[derive(Clone, Copy)]
pub struct View {
    pub what: What,
    /// One drive or adapter by its place. Nobody knows which program used it, so it has no colors of
    /// programs.
    pub part: Option<usize>,
    pub lit: Option<Lit>,
}

/// Up and down in one column of time, and the highest of both.
type Sides = ([f64; 2], [f64; 2]);

fn sides(view: View, column: &model::Column) -> Sides {
    let parts = match view.what {
        What::Disk => &column.drives,
        _ => &column.adapters,
    };
    if let Some(at) = view.part {
        return parts
            .get(at)
            .map_or(Sides::default(), |part| (part.flow, part.peak));
    }
    let of = |used: &Use| {
        let mut sides = [0.0; 2];
        for (side, field) in sides.iter_mut().zip(view.what.fields()) {
            *side = used[*field];
        }
        sides
    };
    (of(&column.total), of(&column.peak))
}

/// Less than this does not fill a graph, so that a quiet machine looks quiet.
fn least(what: What) -> f64 {
    if what == What::Disk {
        16.0 * MEGA
    } else {
        MEGA
    }
}

/// The heights of a graph: how many rows lie under zero, and what the ends stand for.
struct Scale {
    full: f64,
    ends: [f64; 2],
    below: u16,
    /// What makes the higher end fill its rows.
    times: f64,
}

impl Scale {
    fn new(model: &Model, scene: &Scene, view: View, rows: u16) -> Self {
        let mut ends = [0.0_f64; 2];
        for column in &scene.columns {
            let (flow, peak) = sides(view, column);
            for side in 0..2 {
                let most = if scene.is_past {
                    peak[side]
                } else {
                    flow[side]
                };
                ends[side] = ends[side].max(most);
            }
        }
        let full = match view.what {
            What::Cpu => 100.0,
            What::Memory => model.memory_total(),
            what => ends[0].max(ends[1]).max(least(what)),
        };
        if view.what.fields().len() < 2 {
            return Self {
                full,
                ends: [full, 0.0],
                below: 0,
                times: 1.0,
            };
        }
        Self::two(view.what, full, ends, least(view.what), rows)
    }

    /// For a graph with two sides.
    fn two(what: What, full: f64, mut ends: [f64; 2], least: f64, rows: u16) -> Self {
        // What goes the other way gets less room as long as it is small.
        let floor = least * 0.25;
        ends[0] = ends[0].max(if ends[1] <= least { least } else { floor });
        ends[1] = ends[1].max(floor);
        let [above, under] = ends.map(|end| height(what, end, full));
        let below = (f64::from(rows) * under / (above + under)).round() as u16;
        let below = below.clamp(1, rows.saturating_sub(1).max(1));
        let rest = f64::from(rows.saturating_sub(below).max(1));
        Self {
            full,
            ends,
            below,
            times: 1.0 / above.max(under * rest / f64::from(below)),
        }
    }
}

/// The graph at the head of a column, with its scale.
pub fn head(
    buf: &mut Buffer,
    model: &Model,
    scene: &Scene,
    column: &Column,
    (y, rows): (u16, u16),
    view: View,
) {
    let area = Rect::new(column.x, y, column.lane, rows);
    let scale = Scale::new(model, scene, view, rows);
    let mut all = if view.part.is_none() {
        layers(model, scene, view.lit)
    } else {
        Layers {
            columns: vec![Vec::new(); scene.columns.len()],
            has_lit: false,
        }
    };
    join_thin(&mut all, scene, view, &scale, rows);
    let is_dimmed = view.lit.is_some() && view.part.is_none();
    let tone = |color: Rgb| {
        if is_dimmed {
            mix(color, GROUND, 0.68)
        } else {
            color
        }
    };
    let count = scene.columns.len();
    let mut piles = Vec::with_capacity(count);
    for (n, (column, layers)) in scene.columns.iter().zip(&all.columns).enumerate() {
        let (flow, peak) = sides(view, column);
        let is_known = column.is_known && view.part.is_none();
        let old = age(n, count);
        let pile =
            |side: usize, old: f64| {
                let tall = height(view.what, flow[side], scale.full) * scale.times;
                let field = view.what.fields().get(side).copied().unwrap_or_default();
                let sum: f64 = layers.iter().map(|layer| layer.1[field].max(0.0)).sum();
                let mut parts = Vec::with_capacity(layers.len() + 2);
                if is_known {
                    // Programs can share memory, so together they can have more than there is.
                    let one = tall / flow[side].max(sum).max(1e-9);
                    parts.extend(layers.iter().map(|(color, used)| {
                        (mix(*color, GROUND, old), used[field].max(0.0) * one)
                    }));
                    let left = (flow[side] - sum).max(0.0) * one;
                    parts.push((mix(tone(SYSTEM), GROUND, old), left));
                } else {
                    parts.push((mix(tone(FLOWS[side]), GROUND, old), tall));
                }
                if scene.is_past {
                    let most = height(view.what, peak[side], scale.full) * scale.times;
                    parts.push((PEAK, (most - tall).max(0.0)));
                }
                parts
            };
        let mut up = pile(0, old);
        if let (What::Memory, Some(cached)) = (view.what, column.vitals.cached) {
            let left = (scale.full - flow[0]).max(0.0);
            up.push((CACHE, cached.min(left) / scale.full));
        }
        let down = if scale.below > 0 {
            // The other way is a little deeper, so that both sides stay apart.
            pile(1, 0.26 + old * 0.7)
        } else {
            Vec::new()
        };
        piles.push(Pile { up, down });
    }
    stream(buf, area, scale.below, &piles);
    marks(buf, column, (y, rows), view.what, &scale);
}

/// The graph of one program alone, on a scale of its own.
pub fn own(
    buf: &mut Buffer,
    scene: &Scene,
    column: &Column,
    (y, rows): (u16, u16),
    of: impl Fn(&model::Column) -> Use,
    color: Rgb,
) {
    let what = column.what;
    let used: Vec<Use> = scene.columns.iter().map(|one| of(one)).collect();
    let fields = what.fields();
    let highest = |field: usize| used.iter().map(|used| used[field]).fold(0.0, f64::max);
    let scale = if let [first, second] = fields {
        let ends = [highest(*first), highest(*second)];
        let least = 64.0 * 1024.0;
        let full = ends[0].max(ends[1]).max(least);
        Scale::two(what, full, ends, least, rows)
    } else {
        let highest = highest(fields[0]);
        let full = match what {
            What::Cpu => [1.0, 2.0, 5.0, 10.0, 25.0, 50.0]
                .into_iter()
                .find(|full| *full >= highest)
                .unwrap_or(100.0),
            _ => highest.max(16.0 * MEGA) * 1.15,
        };
        Scale {
            full,
            ends: [full, 0.0],
            below: 0,
            times: 1.0,
        }
    };
    let count = used.len();
    let piles: Vec<Pile> = used
        .iter()
        .enumerate()
        .map(|(n, used)| {
            let side = |side: usize, old: f64| {
                let value = fields.get(side).map_or(0.0, |field| used[*field]);
                let tall = height(what, value, scale.full) * scale.times;
                vec![(mix(color, GROUND, old), tall)]
            };
            let old = age(n, count);
            Pile {
                up: side(0, old),
                down: side(1, 0.26 + old * 0.7),
            }
        })
        .collect();
    let area = Rect::new(column.x, y, column.lane, rows);
    stream(buf, area, scale.below, &piles);
    marks(buf, column, (y, rows), what, &scale);
}

/// A layer that is too thin to be seen well joins the others, so that no color flickers.
fn join_thin(all: &mut Layers, scene: &Scene, view: View, scale: &Scale, rows: u16) {
    let count = all.columns.first().map_or(0, Vec::len);
    let steps = f64::from(rows - scale.below) * 8.0 * scale.times;
    let least = match rows {
        0..8 => 1.5,
        8..14 => 2.5,
        _ if view.what == What::Memory => 2.5,
        _ => 4.0,
    };
    for at in usize::from(all.has_lit)..count.saturating_sub(1) {
        let thick = |(layers, column): (&Vec<(Rgb, Use)>, &std::rc::Rc<model::Column>)| {
            let (flow, _) = sides(view, column);
            let fields = view.what.fields().iter().zip(flow);
            let of = |(field, whole): (&usize, f64)| {
                height(view.what, whole, scale.full) * layers[at].1[*field] / whole.max(1e-9)
            };
            fields.map(of).fold(0.0, f64::max)
        };
        let most = all.columns.iter().zip(&scene.columns).map(thick);
        if most.fold(0.0, f64::max) * steps < least {
            for layers in &mut all.columns {
                let thin = std::mem::take(&mut layers[at].1);
                add(&mut layers[count - 1].1, &thin, 1.0);
            }
        }
    }
}

/// What the heights of a graph mean, at its right side.
fn marks(buf: &mut Buffer, column: &Column, (y, rows): (u16, u16), what: What, scale: &Scale) {
    let end = column.right();
    let mut mark = |row: u16, text: &str| right(buf, end, y + row, text, DIM);
    match what {
        What::Cpu => {
            let mut free = 0;
            for part in [1.0_f64, 0.5, 0.25, 0.05] {
                let row = ((1.0 - part.sqrt()) * f64::from(rows)) as u16;
                if row >= free && row < rows {
                    let value = scale.full * part;
                    let digits = usize::from(value < 9.95 && value.fract() > 0.01);
                    mark(row, &format!("{value:.digits$}%"));
                    free = row + 2;
                }
            }
        }
        What::Memory => {
            mark(0, &bytes(scale.full));
            if rows > 3 {
                mark(rows / 2, &bytes(scale.full / 2.0));
            }
        }
        _ => {
            let below = scale.below;
            mark(0, &bytes(scale.ends[0]));
            if rows - below > 1 {
                mark(rows - below - 1, what.words()[0]);
            }
            if below > 1 {
                mark(rows - 1, &bytes(scale.ends[1]));
            }
            mark(rows - below, what.words()[1]);
        }
    }
}

/// The time under a graph, with the time of the cursor on top.
pub fn times(buf: &mut Buffer, x: u16, y: u16, scene: &Scene, cursor: Option<&str>) {
    let wide = scene.width();
    let end = x + wide;
    for n in 0..wide {
        dot(buf, x + n, y, "─", EMPTY);
    }
    let last = if scene.is_now { 4 } else { 0 };
    let flag = cursor.zip(scene.cursor).map(|(text, at)| {
        let long = width(text) + 2;
        let most = end.saturating_sub(long).max(x);
        let left = (x + at).saturating_sub(long / 2).clamp(x, most);
        (Rect::new(left, y, long, 1), text)
    });
    let is_free = |x: u16, long: u16| {
        flag.as_ref()
            .is_none_or(|(flag, _)| x + long < flag.x || x > flag.right())
    };
    let mut next = x;
    for (time, text) in ticks(scene.from, scene.to(), (scene.step * 9.0) as i64) {
        let Some(at) = scene.place(time) else {
            continue;
        };
        let (at, long) = (x + at, width(&text));
        if at >= next && at + long + last < end && is_free(at, long) {
            next = put(buf, at, y, long, &text, DIM) + 1;
        }
    }
    if scene.is_now && is_free(end.saturating_sub(3), 3) {
        right(buf, end, y, "now", TEXT);
    }
    if let Some((spot, text)) = flag {
        fill(buf, spot, HIGH);
        bold(buf, spot.x + 1, y, spot.width, text, GROUND);
    }
}

/// Makes the column of the cursor lighter, over everything that was drawn.
pub fn glow(buf: &mut Buffer, scene: &Scene, x: u16, top: u16, bottom: u16) {
    let Some(at) = scene.cursor else { return };
    let light = |color: Color| match color {
        Color::Rgb(r, g, b) if Rgb(r, g, b) == GROUND => EMPTY.into(),
        Color::Rgb(r, g, b) => mix(Rgb(r, g, b), HIGH, 0.36).into(),
        other => other,
    };
    for y in top..bottom {
        if let Some(cell) = buf.cell_mut((x + at, y)) {
            (cell.fg, cell.bg) = (light(cell.fg), light(cell.bg));
        }
    }
}

/// A graph of one color. `parts` are from 0 to 1, and nothing where nothing is known.
pub fn lane(
    buf: &mut Buffer,
    area: Rect,
    color: Rgb,
    parts: impl ExactSizeIterator<Item = Option<f64>>,
) {
    let count = parts.len();
    // Never quite to the top, so that each row stays apart from the one above.
    let most = usize::from(area.height) * 8 - 1;
    let scale = if area.height == 1 { most } else { most + 1 } as f64;
    for ((n, part), x) in parts.enumerate().zip(area.x..) {
        let Some(part) = part.filter(|part| *part > 0.0) else {
            continue;
        };
        let mut steps = ((part * scale).round() as usize).clamp(1, most);
        let color = mix(color, GROUND, age(n, count));
        for y in (area.top()..area.bottom()).rev() {
            if steps < 8 {
                if steps > 0 {
                    dot(buf, x, y, PARTS[steps - 1], color);
                }
                break;
            }
            fill(buf, Rect::new(x, y, 1, 1), color);
            steps -= 8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_shows_the_two_largest_colors() {
        let (a, b, c) = (HUES[0], HUES[1], HUES[2]);
        assert_eq!(two(&[a; 8]), (a, a, 8));
        assert_eq!(two(&[a, a, a, b, b, b, b, b]), (a, b, 3));
        let (low, high, _) = two(&[a, a, a, c, b, b, b, b]);
        assert_eq!((low, high), (a, b));
    }

    #[test]
    fn piles_stay_in_their_place() {
        let area = Rect::new(2, 1, 3, 4);
        let mut buf = Buffer::empty(Rect::new(0, 0, 7, 6));
        fill(&mut buf, Rect::new(0, 0, 7, 6), GROUND);
        let pile = Pile {
            up: vec![(HUES[0], 0.7), (HUES[1], 9.0)],
            down: vec![(HUES[2], 9.0)],
        };
        stream(
            &mut buf,
            area,
            1,
            &[pile.clone(), pile.clone(), pile.clone(), pile],
        );
        for spot in buf.area.positions() {
            let is_drawn = buf[spot].bg != Color::from(GROUND) || buf[spot].symbol() != " ";
            assert_eq!(is_drawn, area.contains(spot), "{spot:?}");
        }
        assert_eq!(buf[(2, 4)].bg, Color::from(HUES[2]));
    }
}
