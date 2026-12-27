//! Fine lines. A cell of the terminal has two by four small dots, so a line that is one row high still
//! has four heights.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::paint::Rgb;

/// The height of a line at one sample, from 0 to 1. Nothing where nothing is known.
pub type Trace = Vec<Option<f64>>;

#[derive(Clone, Copy)]
pub enum Ink {
    Plain(Rgb),
    /// The color says how high the line is.
    Height(fn(f64) -> Rgb),
}

pub struct Line {
    pub trace: Trace,
    pub ink: Ink,
    /// Only every other dot, for something that is not measured, or less important.
    pub is_dotted: bool,
}

impl Line {
    pub fn new(trace: Trace, color: Rgb) -> Self {
        Self {
            trace,
            ink: Ink::Plain(color),
            is_dotted: false,
        }
    }
}

/// The part of the height at which a share of the full amount stands. The scale is stretched at the
/// bottom, so that a quiet machine keeps its shape: a quarter is at half the height.
pub fn height(part: f64) -> f64 {
    part.clamp(0.0, 1.0).sqrt()
}

/// How many dots one sample is wide when a graph of so many cells shows about `most` samples. It is a
/// whole number, or a line would change its shape while it moves on.
pub fn dots_per_sample(cells: u16, most: u16) -> u16 {
    (cells * 2).div_ceil(most.max(1)).max(1)
}

/// Draws a line over all that is there.
pub fn line(buf: &mut Buffer, area: Rect, line: &Line) {
    let area = area.intersection(buf.area);
    let samples = line.trace.len();
    if samples == 0 || area.is_empty() {
        return;
    }
    let (wide, high) = (usize::from(area.width) * 2, usize::from(area.height) * 4);
    let per = wide.div_ceil(samples);
    // The newest sample ends at the right.
    let before = samples * per - wide;
    let at = |dot: usize| -> Option<f64> {
        let place = (dot + before) as f64 / per as f64 - 0.5 + 0.5 / per as f64;
        let here = line.trace[((dot + before) / per).min(samples - 1)]?;
        let first = place.floor().max(0.0);
        let near = |n: f64| {
            line.trace
                .get(n as usize)
                .copied()
                .flatten()
                .unwrap_or(here)
        };
        let part = (place - first).clamp(0.0, 1.0);
        Some(near(first) * (1.0 - part) + near(first + 1.0) * part)
    };
    let row_of = |value: f64| {
        let up = (value.clamp(0.0, 1.0) * (high - 1) as f64).round() as usize;
        high - 1 - up
    };
    // Two columns of dots at a time: what they set in a cell, and the height that gives its color.
    let mut last: Option<usize> = None;
    for column in 0..usize::from(area.width) {
        let mut cells = vec![0_u8; area.height.into()];
        let mut value = 0.0_f64;
        for side in 0..2 {
            let dot = column * 2 + side;
            let Some(here) = at(dot) else {
                last = None;
                continue;
            };
            value = value.max(here);
            let to = row_of(here);
            // A steep line has no holes: this column goes to the row beside the one before.
            let from = last.map_or(to, |last| {
                if last < to {
                    last + 1
                } else {
                    last.max(to + 1) - 1
                }
            });
            last = Some(to);
            if line.is_dotted && dot % 2 == 1 {
                continue;
            }
            let (from, to) = if line.is_dotted {
                (to, to)
            } else {
                (from.min(to), from.max(to))
            };
            for row in from..=to {
                cells[row / 4] |= bit(side, row % 4);
            }
        }
        let color = match line.ink {
            Ink::Plain(color) => color,
            Ink::Height(of) => of(value),
        };
        for (y, dots) in (area.y..).zip(cells) {
            if dots != 0 {
                ink(buf, area.x + column as u16, y, dots, color);
            }
        }
    }
}

fn bit(column: usize, row: usize) -> u8 {
    const BITS: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    BITS[column][row]
}

/// A cell has one color only. So the line that comes last passes in front of the others, or their dots
/// would look like its own.
fn ink(buf: &mut Buffer, x: u16, y: u16, dots: u8, color: Rgb) {
    if let Some(cell) = buf.cell_mut((x, y)) {
        let sign = char::from_u32(0x2800 + u32::from(dots)).unwrap_or(' ');
        cell.set_char(sign).set_fg(color.into());
    }
}
