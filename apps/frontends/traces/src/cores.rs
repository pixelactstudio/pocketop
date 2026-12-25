//! Every core with its own number, its own line and what it does now.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Part, Pick};
use crate::paint::*;
use crate::parts::{self, End, Place, ends, rule, say};
use crate::plot::{Ink, height};
use crate::scene::{Cols, Scene};
use crate::words::percent;

/// How the cores share their room.
#[derive(Clone, Copy)]
struct Grid {
    across: u16,
    /// Rows of cores, and how high each of them is.
    down: u16,
    high: u16,
    /// Cells of a line. None when there is only room for the numbers.
    line: u16,
    /// Without it, more numbers fit into a narrow window.
    has_sign: bool,
    /// Cells from one core to the next.
    each: u16,
}

/// Air between two columns of cores with lines, and the shortest line that says something.
const GAP: u16 = 3;
const LEAST: u16 = 5;
/// Cells of a percentage with the air before it.
const NUMBER: u16 = 5;

impl Grid {
    /// Lines as wide as they can be in these rows.
    fn with_lines(count: u16, wide: u16, rows: u16) -> Option<Self> {
        let name = digits(count);
        let of = |across: u16| {
            let down = count.div_ceil(across);
            let each = (wide + GAP) / across;
            Self {
                across,
                down,
                high: (rows / down.max(1)).clamp(1, 3),
                line: each.saturating_sub(name + 1 + NUMBER + GAP),
                has_sign: true,
                each,
            }
        };
        (1..=count)
            .map(of)
            .take_while(|grid| grid.line >= LEAST)
            .find(|grid| grid.down <= rows)
    }

    /// Only the numbers, in as few rows as possible.
    fn of_numbers(count: u16, wide: u16, has_sign: bool) -> Self {
        let least = digits(count) + NUMBER + u16::from(has_sign);
        let across = ((wide + 1) / least).clamp(1, count.max(1));
        let down = count.div_ceil(across);
        let across = count.div_ceil(down);
        Self {
            across,
            down,
            high: 1,
            line: 0,
            has_sign,
            each: ((wide + 1) / across).min(least + 4),
        }
    }

    fn new(count: u16, wide: u16, rows: u16) -> Self {
        let with_sign = Self::of_numbers(count, wide, true);
        let numbers = || {
            if with_sign.down <= rows {
                return with_sign;
            }
            Self::of_numbers(count, wide, false)
        };
        Self::with_lines(count, wide, rows).unwrap_or_else(numbers)
    }
}

fn digits(count: u16) -> u16 {
    count.max(1).ilog10() as u16 + 1
}

/// The rows that the cores use of these. Many cores may take some more, so that all are seen.
pub fn rows(count: usize, wide: u16, most: u16) -> u16 {
    let count = count as u16;
    if count == 0 || most == 0 {
        return 0;
    }
    if is_aligned(count, most) {
        return count * (most / count).min(3);
    }
    let more = most + most.div_ceil(2);
    let with_lines = |rows| Grid::with_lines(count, wide, rows);
    let grid = with_lines(most)
        .or_else(|| with_lines(more))
        .unwrap_or_else(|| Grid::new(count, wide, more));
    (grid.down * grid.high).min(more)
}

/// A few cores stand below each other, on the time of all other lines.
fn is_aligned(count: u16, rows: u16) -> bool {
    count <= 16 && count <= rows
}

/// Returns where the ruled line is free.
pub fn draw(
    app: &mut App,
    buf: &mut Buffer,
    cols: Cols,
    y: u16,
    place: Place,
    scene: &Scene,
) -> u16 {
    let is_on = app.picked == Some(Pick::Part(Part::Cores));
    let count = scene.here.cores.len().max(app.model.cores);
    let title = format!("{count} CORES");
    let is_wide = is_aligned(count as u16, place.rows);
    let x = rule(buf, cols, y, &title, is_wide.then_some(&scene.axis), is_on);
    let cores = &scene.here.cores;
    let busiest = (1..).zip(cores).max_by(|a, b| a.1.total_cmp(b.1));
    let area = Rect::new(cols.x, y + 1, cols.end - cols.x, place.rows);
    let grid = Grid::new(count as u16, area.width, area.height);
    let words = match grid {
        _ if is_wide => "each one over the last 4 minutes",
        Grid { down, .. } if down > place.rows => "the busiest, enter shows all",
        Grid { line: 1.., .. } => "each one over the last 4 minutes",
        Grid { has_sign: true, .. } => "how busy each one is",
        _ => "how busy each one is, in %",
    };
    let x = say(buf, x, y, cols.end, words, DIM);
    if let Some((number, used)) = busiest {
        let text = format!(
            "busiest is core {number} with {}",
            percent(f64::from(*used))
        );
        let long = crate::words::width(&text) + 1;
        if x + long + 2 < cols.end {
            say(buf, cols.end - long, y, cols.end + 1, &text, DIM);
            sign(buf, cols.end - long - 1, y, " ", DIM);
        }
    }
    if is_wide {
        below_each_other(app, buf, cols, area, scene);
    } else {
        side_by_side(app, buf, area, scene);
        // The times of the page do not stand over these lines.
        return cols.end;
    }
    x
}

fn ink() -> Ink {
    // The height is stretched, the color is not.
    Ink::Height(|height| ramp(height * height))
}

fn below_each_other(app: &mut App, buf: &mut Buffer, cols: Cols, area: Rect, scene: &Scene) {
    let count = scene.here.cores.len() as u16;
    let high = area.height / count.max(1);
    let mhz = app.model.now.cpu.as_ref().and_then(|cpu| cpu.mhz.clone());
    for (n, used) in (0..count).zip(&scene.here.cores) {
        let graph = cols.chart(area.y + n * high, high);
        // Lines that touch would look like one.
        scene.axis.plate(buf, graph);
        let core = usize::from(n);
        let trace = scene.trace(|column| Some(height(f64::from(*column.cores.get(core)?) / 100.0)));
        parts::small(buf, graph, trace, ink());
        scene.axis.light(buf, graph);
        let used = f64::from(*used);
        let clock = mhz.as_ref().and_then(|all| all.get(core));
        let end = End {
            at: 0.0,
            color: Some(ramp(used / 100.0)),
            number: percent(used),
            name: format!("core {}", n + 1),
            tone: TEXT,
            note: clock.map_or(String::new(), |mhz| {
                format!("{:.1} GHz", f64::from(*mhz) / 1000.0)
            }),
        };
        ends(buf, cols.ends(graph.y, high), vec![end], 5);
        app.live_graph(graph, &scene.axis);
    }
}

fn side_by_side(app: &App, buf: &mut Buffer, area: Rect, scene: &Scene) {
    let count = scene.here.cores.len() as u16;
    if count == 0 || area.height == 0 {
        return;
    }
    let grid = Grid::new(count, area.width, area.height);
    let own = scene_of(app, scene, grid.line);
    let own = own.as_ref().unwrap_or(scene);
    let name = digits(count);
    let mut all: Vec<(u16, &f32)> = (0..count).zip(&scene.here.cores).collect();
    let down = grid.down.min(area.height / grid.high).max(1);
    if down < grid.down {
        all.sort_by(|a, b| b.1.total_cmp(a.1));
        all.truncate(usize::from(down * grid.across));
    }
    for (place, (n, used)) in (0..).zip(all) {
        let x = area.x + place / down * grid.each;
        let y = area.y + place % down * grid.high;
        let row = y + grid.high - 1;
        right(buf, x + name, row, &(n + 1).to_string(), DIM);
        let used = f64::from(*used);
        let graph = Rect::new(x + name + 1, y, grid.line, grid.high);
        if grid.line > 0 {
            fill(buf, graph, PLATE);
            let core = usize::from(n);
            let trace =
                own.trace(|column| Some(height(f64::from(*column.cores.get(core)?) / 100.0)));
            parts::small(buf, graph, trace, ink());
        }
        let color = mix(ramp(used / 100.0), HIGH, 0.3);
        let number = percent(used);
        if grid.has_sign {
            let end = graph.right() + NUMBER - u16::from(grid.line == 0);
            right_bold(buf, end.min(area.right()), row, &number, color);
        } else {
            // So near to its core that it cannot belong to the next one.
            bold(buf, graph.x, row, 3, number.trim_end_matches('%'), color);
        }
    }
}

/// The same minutes in so few cells.
fn scene_of(app: &App, scene: &Scene, width: u16) -> Option<Scene> {
    (width > 0 && !scene.is_past).then(|| Scene::live(&app.model, app.cursor, width))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_core_has_a_place_in_every_window() {
        for count in 1..=128 {
            for (wide, most) in [(218, 8), (111, 8), (298, 16)] {
                let rows = rows(count, wide, most);
                let count = count as u16;
                if is_aligned(count, rows) {
                    continue;
                }
                let grid = Grid::new(count, wide, rows);
                let fits = grid.down * grid.high <= rows && grid.across * grid.down >= count;
                assert!(fits, "{count} cores in {wide} cells and {rows} rows");
                assert!(grid.each * grid.across <= wide + GAP);
            }
        }
        assert_eq!(rows(32, 78, 2), 3, "also in the smallest window");
    }
}
