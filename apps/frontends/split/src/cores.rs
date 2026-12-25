//! Every core by itself. Few have large graphs, more stand in a grid, and in the smallest window each one
//! is a bar.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::graph::{self, Look};
use crate::model::{Column, Model};
use crate::paint::*;
use crate::parts::*;

pub struct Cores {
    count: usize,
    across: u16,
    tall: u16,
    pub rows: u16,
}

impl Cores {
    /// `is_roomy` lets each of them have a larger graph.
    pub fn new(count: usize, width: u16, is_roomy: bool) -> Self {
        let n = count.clamp(1, 4096) as u16;
        let across = match n {
            1..=4 => n,
            5..=6 => 3,
            7..=12 => 4,
            13..=48 if is_roomy => 4,
            13..=48 => 8,
            49..=160 => 16,
            _ => 32,
        };
        let across = if width < 70 && n <= 48 {
            across.min(4).max(n.div_ceil(8))
        } else {
            across
        };
        let tall = match n {
            1..=6 => 2 + u16::from(is_roomy),
            7..=12 if is_roomy => 2,
            _ => 1,
        };
        Self {
            count,
            across,
            tall,
            rows: n.div_ceil(across) * tall,
        }
    }

    /// The layout with the largest graphs for so many rows.
    pub fn fitting(count: usize, width: u16, rows: u16) -> Self {
        let large = Self::new(count, width, true);
        if large.rows <= rows {
            large
        } else {
            Self::new(count, width, false)
        }
    }

    /// Words beside the rows are needed when the cells have no room for the number of their core.
    pub fn is_dense(&self) -> bool {
        self.across >= 16
    }

    /// Which cores stand in a row, for the words beside it.
    pub fn names(&self) -> impl Iterator<Item = (u16, String)> {
        let across = usize::from(self.across);
        (0..self.count)
            .step_by(across)
            .enumerate()
            .map(move |(row, first)| {
                let last = (first + across).min(self.count);
                (row as u16, format!("{} to {last}", first + 1))
            })
    }

    pub fn draw(&self, model: &Model, buf: &mut Buffer, strip: Rect) {
        let gap = if self.across > 4 { 1 } else { 3 };
        let cell = (strip.width + gap) / self.across;
        let digits = self.count.to_string().len() as u16;
        // With few cores there is room to say what the number is.
        let word = if self.count <= 12 && cell > 24 {
            "core "
        } else {
            ""
        };
        let before = width(word) + digits + 1;
        let graph = cell.saturating_sub(gap + before + 5);
        let live = (graph >= 6).then(|| Live::new(model, graph));
        for (i, load) in loads(model).into_iter().enumerate() {
            let (column, row) = (i as u16 % self.across, i as u16 / self.across);
            // The rest of the width is spread over the gaps, so that the grid is as wide as its graph.
            let all = u32::from(strip.width + gap);
            let place =
                |column: u16| strip.x + (u32::from(column) * all / u32::from(self.across)) as u16;
            let (x, end) = (place(column), place(column + 1) - gap);
            let y = strip.y + row * self.tall;
            if y + self.tall > strip.bottom() {
                break;
            }
            let foot = y + self.tall - 1;
            let name = format!("{:>1$}", i + 1, usize::from(digits));
            let Some(live) = &live else {
                // The cell itself is the meter, with its number and percentage on it.
                let spot = Rect::new(x, y, end - x, 1);
                meter(buf, spot, load / 100.0, ground_for(load / 100.0), WELL);
                if spot.width >= digits + 5 {
                    over(buf, x, y, &name, false);
                }
                let sign = if spot.width < 4 { "" } else { "%" };
                let text = format!("{load:.0}{sign}");
                over(buf, end.saturating_sub(width(&text)).max(x), y, &text, true);
                continue;
            };
            let next = put(buf, x, foot, 5, word, DIM);
            put(buf, next, foot, digits, &name, TEXT);
            let spot = Rect {
                x: x + before,
                y,
                width: graph,
                height: self.tall,
            };
            fill(buf, spot, WELL);
            if self.tall > 1 {
                // Half a row of air, so that one core ends where the next one begins.
                for x in spot.x..spot.right() {
                    put(buf, x, y, 1, "▀", PANEL);
                }
            }
            let rows = f64::from(self.tall);
            let room = if self.tall == 1 {
                0.9
            } else {
                1.0 - 0.5 / rows
            };
            let one = |column: &Column| {
                let part = column.cores.get(i).copied().unwrap_or(0.0);
                let part = f64::from(part) / 100.0;
                vec![(glow(part), part.powf(0.7) * room)]
            };
            let piles: Vec<_> = live.columns.iter().map(one).collect();
            graph::layers(buf, spot, &piles, Look::default());
            for x in spot.x..spot.right() {
                // The air also stays above a high bar.
                if let Some(cell) = buf.cell_mut((x, y)).filter(|_| self.tall > 1)
                    && cell.symbol() != "▀"
                {
                    cell.set_bg(PANEL.into());
                }
            }
            right_bold(buf, end, foot, &format!("{load:.0}%"), HIGH);
        }
    }
}

/// The core with the most to do, by its number.
pub fn busiest(model: &Model) -> Option<(usize, f64)> {
    let all = (1..).zip(loads(model));
    all.max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Averages of the last two seconds are calmer than one, and still true.
fn loads(model: &Model) -> Vec<f64> {
    let mut last = model.seconds.iter().rev();
    let Some(now) = last.next() else {
        return Vec::new();
    };
    let before = last.next().map_or(&[][..], |second| &second.cores);
    let one =
        |(i, load): (usize, &f32)| f64::from(load + before.get(i).copied().unwrap_or(*load)) / 2.0;
    now.cores.iter().enumerate().map(one).collect()
}

/// Like [`glow`], but white words can be read on it.
fn ground_for(part: f64) -> Rgb {
    mix(Rgb(28, 80, 96), Rgb(28, 120, 132), part)
}

/// Rows that bars need for all cores.
pub fn bar_rows(count: usize, width: u16) -> u16 {
    let rows = count.div_ceil(usize::from(width.max(1)));
    rows.clamp(1, 3) as u16
}

/// One bar for each core, for a window without room for more. Returns where the last row ends.
pub fn bars(model: &Model, buf: &mut Buffer, strip: Rect) -> u16 {
    let loads = loads(model);
    if loads.is_empty() || strip.is_empty() {
        return strip.x;
    }
    // Up to eight cores have room for their number and percentage.
    if loads.len() <= 8 {
        let layout = Cores {
            count: loads.len(),
            across: loads.len() as u16,
            tall: 1,
            rows: 1,
        };
        layout.draw(model, buf, strip);
        return strip.right();
    }
    let mut end = strip.x;
    let across = loads.len().div_ceil(usize::from(strip.height));
    let wide = (strip.width / across as u16).max(1);
    for (i, load) in loads.into_iter().enumerate() {
        let spot = Rect {
            x: strip.x + (i % across) as u16 * wide,
            y: strip.y + (i / across) as u16,
            width: wide.saturating_sub(1).max(1),
            height: 1,
        };
        if spot.right() > strip.right() {
            continue;
        }
        // Neighbors without a gap have different grounds.
        let is_odd = wide == 1 && i % 2 == 1;
        fill(buf, spot, if is_odd { mix(WELL, PANEL, 0.6) } else { WELL });
        let part = load / 100.0;
        let bar = vec![vec![(glow(part), part)]; usize::from(spot.width)];
        graph::layers(buf, spot, &bar, Look::default());
        end = spot.right();
    }
    end
}
