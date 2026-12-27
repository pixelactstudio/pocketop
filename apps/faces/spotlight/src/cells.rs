//! Every core of the processor by itself: a column that fills up like on an equalizer. Few cores get a
//! graph of their last minutes instead, and very many a small cell each.

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Part};
use crate::land;
use crate::paint::*;
use crate::scene::Scene;
use crate::stage::{self, heading, shelf};
use crate::words::width;

/// From this width on, a core has a graph of its last minutes.
const GRAPH: u16 = 13;
/// More than this helps no graph of a single core.
const WIDEST: u16 = 60;
const PARTS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

/// How the cores are laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Grid {
    /// Cores beside each other, and the cells of each.
    across: u16,
    wide: u16,
    rows: u16,
    /// Rows of a core: of its column or graph, without the numbers.
    high: u16,
    is_small: bool,
}

impl Grid {
    fn new(number: u16, width: u16, room: u16) -> Self {
        let number = number.max(1);
        // Columns of the same length: all cores in one row, in two, in three and so on.
        let columns = |least: u16| {
            let fits = (width / least).max(1);
            let rows = (1..=number).find(|rows| number.div_ceil(*rows) <= fits);
            let rows = rows.unwrap_or(1);
            (number.div_ceil(rows), rows)
        };
        let (across, rows) = columns(5);
        let each = (room / rows).min(12);
        if each >= 4 {
            // Rows of numbers, and one of air between the rows of cores.
            let high =
                (each - 2 - u16::from(rows > 1 && each > 4)).min(if rows == 1 { 7 } else { 5 });
            return Self {
                across,
                wide: (width / across).min(WIDEST),
                rows,
                high,
                is_small: false,
            };
        }
        // As many as fit, in as few rows as the room asks for.
        let fits = (width / 9).max(1);
        let across = [fits, 16, 12, 10, 8]
            .into_iter()
            .filter(|across| *across <= fits);
        let across = across
            .filter(|across| number.is_multiple_of(*across))
            .max()
            .unwrap_or(fits);
        Self {
            across,
            wide: width / across,
            rows: number.div_ceil(across),
            high: 0,
            is_small: true,
        }
    }

    fn each(&self) -> u16 {
        if self.is_small {
            1
        } else {
            self.high + 2 + u16::from(self.rows > 1 && self.high > 2)
        }
    }

    fn height(&self) -> u16 {
        self.rows * self.each()
    }

    /// Where a core begins. What the division leaves over stands between small groups of the same size,
    /// which also makes them easier to count.
    fn x(&self, n: u16, width: u16) -> u16 {
        let left = width.saturating_sub(self.across * self.wide);
        let gaps = |group: &u16| (self.across / group).saturating_sub(1);
        let fits =
            |group: &u16| self.across.is_multiple_of(*group) && (1..=left).contains(&gaps(group));
        match [2, 4, 8].into_iter().find(fits) {
            Some(group) if self.wide < GRAPH => {
                n * self.wide + n / group * (left / gaps(&group)).min(3)
            }
            _ => n * self.wide,
        }
    }
}

/// The cores that there are, but not more than a page can count.
fn number(app: &App) -> u16 {
    let cpu = app.model.now.cpu.as_ref();
    cpu.map_or(0, |cpu| cpu.cores.len().min(1024) as u16)
}

/// The rows that the cores want, with their title.
pub fn cores_rows(app: &App, width: u16, room: u16) -> u16 {
    let most = if room < 24 { room * 2 / 5 } else { room / 3 };
    match number(app) {
        0 => 0,
        number => {
            let grid = Grid::new(number, width - 3, most.saturating_sub(1).max(1));
            let air = u16::from(!grid.is_small && room > 30) * 2;
            (1 + air + grid.height()).min(most.max(3))
        }
    }
}

pub fn cores(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, mood: Rgb) {
    let all = number(app);
    if all == 0 || area.height < 2 {
        return;
    }
    // Many cores in a small window need every row.
    let is_tight = Grid::new(all, area.width - 3, area.height - 1).is_small;
    let area = if is_tight {
        area
    } else {
        stage::aired(area, 10)
    };
    let inner = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width - 3,
        height: area.height - 1,
    };
    let grid = Grid::new(all, inner.width, inner.height);
    // Not all of them have a place in a small window. Then the busiest ones are worth it.
    let fits = (inner.height / grid.each()).max(1) * grid.across;
    let mut shown: Vec<u16> = (0..all).collect();
    let is_cut = fits < all;
    if is_cut {
        let load = |core: &u16| {
            scene
                .here
                .cores
                .get(usize::from(*core))
                .copied()
                .unwrap_or(0.0)
        };
        shown.sort_by(|a, b| load(b).total_cmp(&load(a)));
        shown.truncate(fits.into());
        shown.sort_unstable();
    }
    let title = format!("{all} CORES");
    let note = match () {
        () if is_cut => format!("the {fits} busiest, c shows all"),
        () if grid.is_small => "how busy each one is".into(),
        () if grid.wide >= GRAPH => "each one in the last 4 minutes, up to 100%".into(),
        () => "how busy each one is, with the highest of 4 minutes as a line".into(),
    };
    let next = heading(buf, area, area.y, &title, &note, mood);
    button_at_end(app, buf, area, next, "c all cores", mood);
    let highest = peaks(scene, all);
    draw_cores(buf, inner, grid, &shown, scene, &highest, mood);
}

fn button_at_end(app: &mut App, buf: &mut Buffer, area: Rect, next: u16, text: &str, mood: Rgb) {
    let x = area.right().saturating_sub(width(text) + 4);
    if x > next {
        let spot = button(buf, x, area.y, text, false, mood);
        app.hit(spot, Hit::Key(KeyCode::Char('c')));
    }
}

/// The highest value of each core in the time of the graphs.
fn peaks(scene: &Scene, number: u16) -> Vec<f32> {
    let mut all = vec![0.0_f32; number.into()];
    for column in &scene.columns {
        for (most, core) in all.iter_mut().zip(&column.cores) {
            *most = most.max(*core);
        }
    }
    all
}

fn draw_cores(
    buf: &mut Buffer,
    area: Rect,
    grid: Grid,
    shown: &[u16],
    scene: &Scene,
    highest: &[f32],
    mood: Rgb,
) {
    let surface = shelf(mood);
    for (n, core) in (0..).zip(shown) {
        let at = usize::from(*core);
        let busy = scene.here.cores.get(at).copied().map_or(0.0, f64::from) / 100.0;
        let spot = Rect {
            x: area.x + grid.x(n % grid.across, area.width),
            y: area.y + n / grid.across * grid.each(),
            width: grid.wide,
            height: grid.each(),
        };
        if spot.bottom() > area.bottom() + 1 {
            return;
        }
        let percent = format!("{:.0}%", busy * 100.0);
        let tone = mix(ramp(mood, busy), HIGH, 0.25);
        if grid.is_small {
            right(buf, spot.x + 3, spot.y, &(core + 1).to_string(), DIM);
            let step = ((busy * 8.0).round() as usize).clamp(1, 8);
            sign(buf, spot.x + 4, spot.y, PARTS[step], ramp(mood, busy));
            ground(
                buf,
                Rect::new(spot.x + 4, spot.y, 1, 1),
                mix(surface, mood, 0.22),
            );
            right_bold(buf, spot.x + 9.min(grid.wide), spot.y, &percent, tone);
            continue;
        }
        let well = Rect {
            y: spot.y + 1,
            width: grid.wide - 1,
            height: grid.high,
            ..spot
        };
        fill(buf, well, mix(surface, mood, 0.1));
        if grid.wide >= GRAPH {
            let name = format!("core {}", core + 1);
            // Only the number, where a word would touch the percent.
            let name = if width(&name) + 5 > well.width {
                (core + 1).to_string()
            } else {
                name
            };
            bold(buf, spot.x, spot.y, well.width, &name, TEXT);
            right_bold(buf, well.right(), spot.y, &percent, tone);
            let columns = scene.columns.len();
            let wide = usize::from(well.width);
            let values = (0..wide).map(|x| {
                // The newest one is always among them.
                let column = scene
                    .columns
                    .get(((x + 1) * columns / wide).checked_sub(1)?)?;
                let core = column.cores.get(at).filter(|_| column.is_there)?;
                Some(f64::from(*core) / 100.0)
            });
            land::plain(buf, well, values, mood);
            continue;
        }
        // The number of the core stands below its column, and how busy it is above.
        let middle = |text: &str| spot.x + (well.width.saturating_sub(width(text))) / 2;
        bold(buf, middle(&percent), spot.y, 4, &percent, tone);
        column(
            buf,
            well,
            busy,
            highest.get(at).copied().map_or(0.0, f64::from) / 100.0,
            mood,
        );
        let name = (core + 1).to_string();
        put(buf, middle(&name), well.bottom(), 4, &name, DIM);
    }
}

/// A column that is lighter the higher it gets, and a line at its highest value.
fn column(buf: &mut Buffer, area: Rect, busy: f64, highest: f64, mood: Rgb) {
    let all = f64::from(area.height) * 8.0;
    let level = ((busy * all).round() as u16).max(1);
    let mark = (highest * f64::from(area.height) - 0.01).max(0.0) as u16;
    for row in 0..area.height {
        let y = area.bottom() - 1 - row;
        let color = ramp(mood, (f64::from(row) + 0.7) / f64::from(area.height));
        let part = level.saturating_sub(row * 8).min(8);
        for x in area.left()..area.right() {
            if part == 8 {
                ground(buf, Rect::new(x, y, 1, 1), color);
            } else if part > 0 {
                sign(buf, x, y, PARTS[usize::from(part)], color);
            } else if row == mark.min(area.height - 1) {
                sign(buf, x, y, "▔", mix(mood, GROUND, 0.25));
            }
        }
    }
}

/// The whole stage for the cores: each with its number and its last minutes.
pub fn all_cores(app: &mut App, buf: &mut Buffer, area: Rect) {
    let mood = stage::mood(app, Page::Now(Part::Cpu));
    let all = number(app).max(1);
    let inner = Rect {
        x: area.x + 2,
        y: area.y + 3,
        width: area.width - 3,
        height: area.height - 3,
    };
    // Cells that are about as wide as they look high, with all cores in sight.
    let fits = |across: u16| {
        let rows = all.div_ceil(across);
        (inner.height / rows, inner.width / across)
    };
    let least = |across: &u16| fits(*across).0 >= 2 && fits(*across).1 > GRAPH;
    let score = |across: &u16| {
        let (high, wide) = fits(*across);
        let shape = (f64::from(wide) / f64::from(high.min(12)) - 4.0).abs();
        // A last row that is not full looks like something is missing.
        shape + f64::from(all.div_ceil(*across) * across - all) * 0.5
    };
    let choices = (1..=all.min(inner.width / GRAPH).max(1)).filter(least);
    let across = choices.min_by(|a, b| score(a).total_cmp(&score(b)));
    sky(
        buf,
        Rect { height: 3, ..area },
        stage::lit(mood),
        shelf(mood),
    );
    fill(
        buf,
        Rect {
            y: area.y + 3,
            height: area.height - 3,
            ..area
        },
        shelf(mood),
    );
    let Some(across) = across else {
        // Too many for graphs.
        let scene = Scene::live(&app.model, app.cursor, area.width);
        let grid = Grid::new(all, inner.width, 0);
        let row = Rect {
            y: area.y + 1,
            ..area
        };
        let next = heading(
            buf,
            row,
            row.y,
            &format!("{all} CORES"),
            "how busy each one is",
            mood,
        );
        button_at_end(app, buf, row, next, "c back", mood);
        let shown: Vec<u16> = (0..all).collect();
        draw_cores(buf, inner, grid, &shown, &scene, &[], mood);
        app.scroll(Vec::new(), 1);
        return;
    };
    let (high, wide) = fits(across);
    let scene = Scene::live(&app.model, app.cursor, wide - 2);
    app.column = scene.axis.step as i64;
    let row = Rect {
        y: area.y + 1,
        ..area
    };
    let title = format!("{all} CORES");
    let note = "each one in the last 4 minutes, up to 100%";
    let next = heading(buf, row, row.y, &title, note, mood);
    button_at_end(app, buf, row, next, "c back", mood);
    let grid = Grid {
        across,
        wide: wide - 1,
        rows: all.div_ceil(across),
        high: high
            .saturating_sub(if high > 3 { 2 } else { 1 })
            .clamp(1, 12),
        is_small: false,
    };
    for core in 0..all {
        let spot = Rect {
            x: inner.x + core % across * wide,
            y: inner.y + core / across * high.min(14),
            width: wide,
            height: grid.high + 1,
        };
        let one = Grid {
            across: 1,
            rows: 1,
            ..grid
        };
        draw_cores(buf, spot, one, &[core], &scene, &[], mood);
    }
    app.scroll(Vec::new(), 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_core_has_a_place() {
        for number in [1, 2, 4, 6, 8, 12, 16, 24, 32, 64, 96, 128] {
            for width in [57, 83, 177, 257] {
                for room in [4, 10, 16, 24] {
                    let grid = Grid::new(number, width, room);
                    assert!(grid.across * grid.rows >= number, "{number} {width} {room}");
                    assert!(grid.across * grid.wide <= width, "{number} {width} {room}");
                    assert!(grid.is_small || grid.height() <= room.max(4) + 1);
                }
            }
        }
        assert_eq!(Grid::new(32, 177, 10).across, 32);
        assert_eq!(Grid::new(32, 83, 12).across, 16);
    }
}
