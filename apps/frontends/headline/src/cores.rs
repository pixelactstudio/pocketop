//! Every core by itself: its number, how busy it is, and a small graph.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::App;
use crate::graph::{bars, track};
use crate::live::Live;
use crate::model::Column;
use crate::paint::{
    DIM, GROUND, HIGH, TEXT, TRACK, WORK, ground, mix, put, ramp, right, right_bold,
};

/// Cells for each core, and how many stand beside each other.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    columns: usize,
    rows: usize,
    wide: u16,
    /// Rows for one core. With one row, its number stands left of the graph.
    high: u16,
}

const GAP: u16 = 2;
/// Cells for the number of the first core in a row of tiles.
const LABEL: u16 = 5;

fn digits(count: usize) -> u16 {
    count.to_string().len() as u16
}

/// Cells for number and percent around a flat graph.
fn around(count: usize) -> u16 {
    digits(count) + 6
}

/// The largest graphs that fit for this many cores. Nothing when there is no room for graphs.
fn shape(count: usize, area: Rect) -> Option<Shape> {
    let score = |shape: &Shape| {
        let graph = match shape.high {
            // One flat row says less than two, however wide it is.
            1 => u32::from(shape.wide - around(count)).min(20),
            high => u32::from(shape.wide) * u32::from(high - 1).min(2),
        };
        // All in one line are read best, and a last row that is not full looks torn.
        graph
            * match shape {
                Shape { rows: 1, .. } => 8,
                shape if count.is_multiple_of(shape.columns) => 4,
                _ if count > 48 => 2,
                _ => 1,
            }
    };
    let one = |columns: usize| {
        let rows = count.div_ceil(columns);
        let wide = (area.width + GAP) / columns as u16;
        // The free row below the last ones is not needed.
        let high = ((area.height + 1) / rows as u16).max(1);
        let high = if high > 3 && rows > 1 {
            high
        } else {
            area.height / rows as u16
        };
        // Number and percent, and beside them two cells of graph when it has no row of its own.
        let least = around(count) + if high > 1 { 0 } else { 2 };
        (wide >= least.max(8) + GAP && high >= 1).then(|| Shape {
            columns,
            rows,
            wide: wide - GAP,
            high,
        })
    };
    (1..=count.min(24)).filter_map(one).max_by_key(score)
}

/// The height closest to this one in which every row of cores is equally high.
pub fn snap(count: usize, width: u16, height: u16) -> u16 {
    let is_full = |height: &u16| {
        shape(count, Rect::new(0, 0, width, *height)).is_some_and(|shape| {
            let last = u16::from(shape.high > 3 && shape.rows > 1);
            height + last == shape.high * shape.rows as u16
        })
    };
    (0..=4)
        .flat_map(|by| [height + by, height.saturating_sub(by)])
        .find(is_full)
        .unwrap_or(height)
}

/// Rows that so many cores need when there is little room.
pub fn flat(count: usize, width: u16) -> u16 {
    let row = Rect::new(0, 0, width, 1);
    if shape(count, row).is_some() {
        1
    } else {
        count.div_ceil(each(count, width)) as u16
    }
}

/// Rows below a graph of this width, where there is more room for them.
pub fn below(count: usize, width: u16) -> u16 {
    match count {
        0..=8 => 4,
        n if n > 48 => n.div_ceil(each(count, width)) as u16,
        n => {
            // Rows that are all full, when that does not leave half of the width empty.
            let most = usize::from((width + 2) / 13).max(1);
            let is_even = |columns: &usize| n.is_multiple_of(*columns);
            let even = (most.div_ceil(2)..=most).rev().find(is_even);
            n.div_ceil(even.unwrap_or(most)) as u16
        }
    }
}

pub fn draw(app: &App, buf: &mut Buffer, area: Rect) {
    let Some(cpu) = &app.model.now.cpu else {
        return;
    };
    let count = cpu.cores.len();
    let Some(shape) = shape(count, area) else {
        return tiles(buf, area, &cpu.cores);
    };
    let graph = if shape.high == 1 {
        shape.wide - around(count)
    } else {
        shape.wide
    };
    let live = Live::new(&app.model, graph);
    for (n, busy) in cpu.cores.iter().enumerate() {
        // Cells that are left over go to the gaps, so that the last one ends at the edge.
        let gaps = shape.columns.max(2) as u32 - 1;
        let column = (n % shape.columns) as u32;
        let x = area.x + (column * u32::from(area.width - shape.wide) / gaps) as u16;
        let y = area.y + (n / shape.columns) as u16 * shape.high;
        let end = x + shape.wide;
        let part = |column: &Column| {
            let busy = column.cores.get(n).copied().unwrap_or(0.0);
            f64::from(busy / 100.0).sqrt()
        };
        let mut all: Vec<f64> = live.columns.iter().map(part).collect();
        let text = format!("{busy:.0}%");
        let color = ramp(&WORK, 0.45 + f64::from(*busy) / 180.0);
        if shape.high == 1 {
            let digits = digits(count);
            right(buf, x + digits, y, &(n + 1).to_string(), DIM);
            let spot = Rect::new(x + digits + 1, y, graph, 1);
            track(buf, spot);
            // Two rows of them must not touch.
            all.iter_mut().for_each(|part| *part *= 0.9);
            bars(buf, spot, &all, &WORK);
            right(buf, end, y, &text, color);
        } else {
            let name = if shape.wide > 12 {
                format!("core {}", n + 1)
            } else {
                (n + 1).to_string()
            };
            put(buf, x, y, shape.wide, &name, TEXT);
            right_bold(buf, end, y, &text, color);
            // A free row below each one, when there are more than two for the graph.
            let is_airy = shape.high > 3 && shape.rows > 1;
            let rows = shape.high - 1 - u16::from(is_airy);
            let spot = Rect::new(x, y + 1, graph, rows);
            track(buf, spot);
            bars(buf, spot, &all, &WORK);
        }
    }
}

/// How many tiles stand in a row.
fn each(count: usize, width: u16) -> usize {
    let is_wide = width >= LABEL + 32 * 3;
    // Then two figures have to do, without a space between two tiles.
    let is_dense = count > 64 && width >= LABEL + 32 * 2;
    if is_wide || is_dense { 32 } else { 16 }
}

/// Very many cores: a tile with the percentage each. The rows say where one counts from.
fn tiles(buf: &mut Buffer, area: Rect, cores: &[f32]) {
    let each = each(cores.len(), area.width);
    let wide = (area.width.saturating_sub(LABEL) / each as u16).clamp(2, 6);
    let gap = u16::from(wide > 2);
    for (row, some) in cores.chunks(each).enumerate() {
        let y = area.y + row as u16;
        if y >= area.bottom() {
            return;
        }
        let first = (row * each + 1).to_string();
        right(buf, area.x + LABEL - 1, y, &first, DIM);
        for (n, busy) in some.iter().enumerate() {
            let spot = Rect::new(area.x + LABEL + n as u16 * wide, y, wide - gap, 1);
            let part = f64::from(*busy) / 100.0;
            let mut color = mix(TRACK, ramp(&WORK, part), 0.25 + part * 0.75);
            // Without a space, every other one is darker.
            if gap == 0 && n % 2 == 1 {
                color = mix(color, GROUND, 0.3);
            }
            ground(buf, spot, color);
            let text = format!("{:.0}", busy.min(99.0));
            let is_light = part > if gap == 0 && n % 2 == 1 { 0.8 } else { 0.6 };
            right(
                buf,
                spot.right(),
                y,
                &text,
                if is_light { GROUND } else { HIGH },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_core_has_its_place() {
        let of = |count, wide, high| {
            let shape = shape(count, Rect::new(0, 0, wide, high));
            shape.map(|shape| (shape.columns, shape.high))
        };
        assert_eq!(of(6, 105, 3), Some((6, 3)));
        assert_eq!(of(32, 105, 4), Some((8, 1)));
        assert_eq!(of(6, 66, 24), Some((1, 4)));
        assert_eq!(of(32, 48, 24), Some((4, 3)));
        assert_eq!(of(128, 102, 28), Some((5, 1)));
        assert_eq!(of(128, 102, 20), Some((8, 1)));
        assert_eq!(of(128, 105, 4), None);
        assert_eq!(of(0, 105, 4), None);
        // Never higher than its place, with the free rows between them and not at the end.
        for height in 6..40 {
            let shape = shape(6, Rect::new(0, 0, 66, height)).unwrap();
            let last = u16::from(shape.high > 3 && shape.rows > 1);
            assert!(shape.high * shape.rows as u16 <= height + last, "{shape:?}");
        }
        assert_eq!(snap(6, 66, 23), 23);
        assert_eq!(snap(6, 66, 27), 29);
    }

    #[test]
    fn there_is_a_row_for_all_of_them_in_a_small_window() {
        for (count, rows) in [(1, 1), (6, 1), (8, 1), (16, 1), (32, 2), (64, 4), (128, 4)] {
            assert_eq!(flat(count, 69), rows, "{count} cores");
        }
    }
}
