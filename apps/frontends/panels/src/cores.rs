//! Every core by itself: its number, what it did, and how busy it is now.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::App;
use crate::grid::Grid;
use crate::model::Column;
use crate::paint::*;
use crate::piles::{Pile, Stand, piles};
use crate::scene::Scene;
use crate::words::{count, width};

/// Cells that a core needs for its number and its percentage, with one of air after it.
const LEAST: u16 = 9;
/// From here on there is room for a graph between them.
const WITH_GRAPH: u16 = 15;

/// How the cores stand in a room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// So many beside each other, each this many rows high.
    Cells { per: u16, each: u16 },
    /// Only percentages. Each row says which core is its first.
    Numbers { per: u16 },
    /// A mark for each.
    Line,
}

impl Shape {
    pub fn new(count: usize, width: u16, rows: u16) -> Self {
        let count = count.clamp(1, 4096) as u16;
        let shapes = (1..=count)
            .take_while(|per| width / per >= LEAST)
            .filter_map(|per| {
                let lines = count.div_ceil(per);
                // Without a graph, more than one row would only be a hole.
                let most = if width / per >= WITH_GRAPH { 4 } else { 1 };
                let each = (rows / lines).min(most);
                let empty = u32::from(per * lines - count);
                let left = u32::from(rows.saturating_sub(lines * each));
                // Two rows are the best height for a graph, and a hole is worse than another height.
                let score = left * 4 + empty * 3 + u32::from(each.abs_diff(2)) * 2;
                (each > 0).then_some((score, Self::Cells { per, each }))
            });
        if let Some(best) = shapes.min_by_key(|shape| shape.0) {
            return best.1;
        }
        let fits = |per: &u16| (width.saturating_sub(5)) / per >= 4 && count.div_ceil(*per) <= rows;
        let per = [32, 20, 16, 10, 8].into_iter().find(fits);
        per.map_or(Self::Line, |per| Self::Numbers { per })
    }

    /// The best one for about this many rows. A panel can give or take a few of them.
    pub fn about(count: usize, width: u16, rows: u16) -> Self {
        let all = rows.saturating_sub(2).max(1)..rows + 4;
        let all = all.map(|rows| Self::new(count, width, rows));
        let is_with_graph = |shape: &Self| match shape {
            Self::Cells { per, .. } => width / per >= WITH_GRAPH,
            _ => false,
        };
        let score = |shape: &Self| {
            let away = shape.rows(count).abs_diff(rows);
            let each = match shape {
                Self::Cells { each, .. } => each.abs_diff(2),
                _ => 2,
            };
            (!is_with_graph(shape), away + each * 2)
        };
        all.min_by_key(score).unwrap_or(Self::Line)
    }

    pub fn rows(self, count: usize) -> u16 {
        let count = count.max(1) as u16;
        match self {
            Self::Cells { per, each } => count.div_ceil(per) * each,
            Self::Numbers { per } => count.div_ceil(per),
            Self::Line => 1,
        }
    }
}

/// How busy a core is, from 0 to 1.
fn level(here: &Column, core: usize) -> f64 {
    f64::from(here.cores.get(core).copied().unwrap_or(0.0)) / 100.0
}

fn say(part: f64) -> String {
    format!("{:.0}%", part * 100.0)
}

fn busiest(here: &Column) -> usize {
    let all = 0..here.cores.len();
    all.max_by(|a, b| level(here, *a).total_cmp(&level(here, *b)).then(b.cmp(a)))
        .unwrap_or(0)
}

/// The title stands above the cores, for a panel that is one of the narrow ones.
pub fn below_title(app: &App, buf: &mut Buffer, area: Rect, grid: Grid, scene: &Scene) {
    let here = &scene.here;
    let title = count(here.cores.len(), "CORE", "CORES");
    let after = bold(buf, grid.x, area.y, 10, &title, HIGH);
    let top = busiest(here);
    let text = format!("busiest: core {} with {}", top + 1, say(level(here, top)));
    let from = grid.end.saturating_sub(width(&text));
    put(buf, from, area.y, width(&text), &text, DIM);
    let room = from.saturating_sub(after + 4);
    put(buf, after + 2, area.y, room, &app.model.processor(), DIM);
    let cells = Rect {
        x: grid.x,
        y: area.y + 1,
        width: grid.end - grid.x,
        height: area.height.saturating_sub(1),
    };
    all(buf, cells, grid, scene);
}

/// The title stands left of the cores, like in the other wide panels.
pub fn beside_title(app: &App, buf: &mut Buffer, area: Rect, grid: Grid, scene: &Scene) {
    let here = &scene.here;
    let title = count(here.cores.len(), "CORE", "CORES");
    bold(buf, grid.x, area.y, grid.left, &title, HIGH);
    let top = busiest(here);
    let (x, end) = (grid.x, grid.x + grid.left);
    let word = format!("core {} is at", top + 1);
    if area.height > 1 {
        said(buf, x, end, area.y + 1, &word, &say(level(here, top)), HIGH);
    }
    if area.height > 2 {
        let y = area.bottom() - 1;
        put(buf, x, y, grid.left, &app.model.processor(), DIM);
    }
    let cells = Rect {
        x: end + 1,
        width: grid.end.saturating_sub(end + 1),
        ..area
    };
    all(buf, cells, grid, scene);
}

fn all(buf: &mut Buffer, area: Rect, grid: Grid, scene: &Scene) {
    let here = &*scene.here;
    let number = here.cores.len();
    if number == 0 || area.height == 0 {
        return;
    }
    match Shape::new(number, area.width + 1, area.height) {
        Shape::Cells { per: 1, each } if area.x == grid.x => rows(buf, area, grid, scene, each),
        Shape::Cells { per, each } => cells(buf, area, scene, per, each),
        Shape::Numbers { per } => numbers(buf, area, here, per),
        Shape::Line => line(buf, area, grid, here),
    }
}

/// The percentages of a core in fewer columns than the scene has.
fn over_time(scene: &Scene, core: usize, width: u16) -> Vec<Pile> {
    let of = usize::from(width.max(1));
    let all = scene.columns.len();
    let pile = |n: usize| {
        let (from, to) = (n * all / of, ((n + 1) * all / of).max(n * all / of + 1));
        let columns = scene.columns.get(from..to).unwrap_or_default();
        let known = columns.iter().filter_map(|column| column.cores.get(core));
        let (sum, number) = known.fold((0.0, 0_u16), |(sum, n), one| (sum + one, n + 1));
        if number == 0 {
            return Pile::new();
        }
        let part = f64::from(sum) / f64::from(number) / 100.0;
        // As in the graph of the processor, a quarter is half of the height.
        vec![(glow(part), (part.sqrt() * 0.92).max(2e-5))]
    };
    (0..of).map(pile).collect()
}

const LIVE: Stand = Stand {
    fades: true,
    glows: false,
    is_picked: false,
};

/// A few cores: each has the three parts of a panel for itself.
fn rows(buf: &mut Buffer, area: Rect, grid: Grid, scene: &Scene, each: u16) {
    for core in 0..scene.here.cores.len() {
        let part = level(&scene.here, core);
        let graph = grid.graph(Rect {
            y: area.y + core as u16 * each,
            height: each,
            ..area
        });
        scene.axis.lines(buf, graph);
        piles(buf, graph, &over_time(scene, core, grid.width), LIVE);
        let name = format!("core {}", core + 1);
        // The words stand on the line of zero, where the graph is.
        let y = graph.bottom() - 1;
        put(buf, grid.x, y, 9, &name, TEXT);
        right_bold(buf, grid.end, y, &say(part), HIGH);
        let long = (grid.end - grid.right).saturating_sub(6);
        bar(buf, grid.right, y, long, part, glow(part));
    }
}

fn cells(buf: &mut Buffer, area: Rect, scene: &Scene, per: u16, each: u16) {
    let here = &scene.here;
    let digits = here.cores.len().to_string().len() as u16;
    let is_wide = (area.width + 1) / per >= WITH_GRAPH;
    for core in 0..here.cores.len() {
        let (at, line) = (core as u16 % per, core as u16 / per);
        // What does not divide evenly is spread over the columns.
        let from = area.x + at * (area.width + 1) / per;
        let to = area.x + (at + 1) * (area.width + 1) / per;
        let spot = Rect {
            x: from,
            y: area.y + line * each,
            // Cells without a graph all have the same width, so that their numbers are aligned.
            width: if is_wide {
                to - from - 2
            } else {
                ((area.width + 1) / per).saturating_sub(1)
            },
            height: each,
        };
        if spot.bottom() > area.bottom() {
            return;
        }
        let part = level(here, core);
        let (name, value) = ((core + 1).to_string(), say(part));
        if !is_wide {
            // Every other line is a little darker, so that they do not run into each other.
            let color = mix(glow(part), PANEL, if line % 2 == 1 { 0.18 } else { 0.0 });
            let name = format!("{name:>0$}", usize::from(digits));
            gauge(
                buf,
                Rect { height: 1, ..spot },
                part,
                color,
                [&name, &value],
            );
            continue;
        }
        // The last column ends where the panel does.
        let end = if at + 1 == per {
            area.right()
        } else {
            spot.right()
        };
        let y = spot.bottom() - 1;
        right(buf, spot.x + digits, y, &name, DIM);
        right_bold(buf, end, y, &value, HIGH);
        let graph = Rect {
            x: spot.x + digits + 1,
            width: (end - 5).saturating_sub(spot.x + digits + 1),
            ..spot
        };
        piles(buf, graph, &over_time(scene, core, graph.width), LIVE);
    }
}

fn numbers(buf: &mut Buffer, area: Rect, here: &Column, per: u16) {
    let from = area.x + 5;
    for core in 0..here.cores.len() {
        let (at, line) = (core as u16 % per, core as u16 / per);
        let y = area.y + line;
        if y >= area.bottom() {
            return;
        }
        if at == 0 {
            right(buf, area.x + 4, y, &(core + 1).to_string(), DIM);
        }
        let room = area.width + 1 - 5;
        let (x, to) = (from + at * room / per, from + (at + 1) * room / per);
        let part = level(here, core);
        let color = mix(glow(part), PANEL, if line % 2 == 1 { 0.18 } else { 0.0 });
        let value = say(part);
        let value = value.trim_end_matches('%');
        gauge(buf, Rect::new(x, y, to - x - 1, 1), 1.0, color, ["", value]);
    }
}

/// No room for words: a mark for each core, as high as it is busy, over the same width as the graphs. Very
/// many of them start at the title, and share cells: then only the color says how busy they are.
fn line(buf: &mut Buffer, area: Rect, grid: Grid, here: &Column) {
    let number = here.cores.len() as u16;
    let title = number.to_string().len() as u16 + 7;
    let (from, room) = if number <= grid.width {
        (grid.chart, grid.width)
    } else {
        (grid.x + title, (grid.end - grid.x).saturating_sub(title))
    };
    let color = |core: u16| match core < number {
        true => glow(level(here, core.into())),
        false => PANEL,
    };
    if number > room {
        for (x, core) in (from..area.right()).zip((0..number).step_by(2)) {
            fill(buf, Rect::new(x, area.y, 1, 1), color(core + 1));
            dot(buf, x, area.y, "▌", color(core));
        }
        return;
    }
    let each = room / number.max(1);
    for core in 0..number {
        let spot = Rect {
            x: from + core * each,
            y: area.y,
            width: each - u16::from(each > 2),
            height: 1,
        };
        fill(buf, spot, EMPTY);
        let pile = vec![(color(core), level(here, core.into()).sqrt().max(0.02))];
        piles(buf, spot, &vec![pile; spot.width.into()], Stand::default());
    }
    if number <= grid.width && grid.right < grid.end {
        let top = busiest(here);
        let (word, value) = (format!("core {}", top + 1), say(level(here, top)));
        said(buf, grid.right, grid.end, area.y, &word, &value, HIGH);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cores_fill_their_panel() {
        let shape = |count, width, rows| Shape::new(count, width, rows);
        assert_eq!(shape(4, 83, 16), Shape::Cells { per: 1, each: 4 });
        assert_eq!(shape(32, 83, 16), Shape::Cells { per: 4, each: 2 });
        assert_eq!(shape(128, 83, 16), Shape::Cells { per: 8, each: 1 });
        assert_eq!(shape(128, 60, 1), Shape::Line);
        for count in 1..=256 {
            for (width, rows) in [(83, 16), (110, 20), (88, 4), (58, 1), (1, 1)] {
                let shape = shape(count, width, rows);
                assert!(
                    shape.rows(count) <= rows,
                    "{count} in {width}x{rows}: {shape:?}"
                );
            }
        }
    }
}
