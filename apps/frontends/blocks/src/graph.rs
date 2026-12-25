//! Graphs, each in the place that it gets. Colors come from outside.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::model::Trace;
use crate::paint::*;
use crate::words::{ticks, width};

const PARTS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
/// Lines of time behind a graph.
const LINE: Rgb = Rgb(38, 38, 56);

/// The end of a scale in percent, a little above the highest value.
pub fn top_percent(highest: f64) -> f64 {
    let all = [2.0, 5.0, 10.0, 25.0, 50.0];
    all.into_iter().find(|top| highest <= *top).unwrap_or(100.0)
}

/// The same for bytes. A quiet machine does not fill its graphs.
pub fn top_bytes(highest: f64) -> f64 {
    let mut top = 1024.0 * 1024.0;
    while top < highest && top < 1e15 {
        top *= 2.0;
    }
    top
}

/// The end of a scale for one amount, somewhat above its highest value.
pub fn top_amount(highest: f64) -> f64 {
    let mut unit = 1024.0;
    while unit * 1024.0 <= highest * 1.1 && unit < 1e15 {
        unit *= 1024.0;
    }
    // 1, 1.5, 2, 3, 4, 6 and so on.
    let mut top = unit;
    let mut is_whole = true;
    while top < highest * 1.1 {
        top *= if is_whole { 1.5 } else { 4.0 / 3.0 };
        is_whole = !is_whole;
    }
    top
}

pub fn highest(trace: &Trace) -> f64 {
    trace.iter().flatten().copied().fold(0.0, f64::max)
}

/// How many steps of a height a value takes. Something is never nothing.
fn steps(value: f64, top: f64, all: u16) -> u16 {
    let part = (value / top.max(1e-9)).clamp(0.0, 1.0);
    let steps = (part * f64::from(all)).round() as u16;
    if value > top / 2000.0 {
        steps.max(1)
    } else {
        0
    }
}

/// From this height on, the inside of a graph steps back behind its upper edge. Large plain areas would
/// be all that one sees.
const LARGE: u16 = 4;

fn inside(color: Rgb) -> Rgb {
    mix(color, LAND, 0.5)
}

/// A filled graph. `color` gets the value of a column, and the value that stands at the height of a cell.
pub fn bars(
    buf: &mut Buffer,
    area: Rect,
    trace: &Trace,
    top: f64,
    color: impl Fn(f64, f64) -> Rgb,
) {
    stand(buf, area, trace, top, area.height >= LARGE, color);
}

fn stand(
    buf: &mut Buffer,
    area: Rect,
    trace: &Trace,
    top: f64,
    is_large: bool,
    color: impl Fn(f64, f64) -> Rgb,
) {
    for (value, x) in trace.iter().zip(area.left()..area.right()) {
        let Some(value) = *value else { continue };
        let high = steps(value, top, area.height * 8);
        for row in 0..area.height.min(high.div_ceil(8)) {
            let level = top * (f64::from(row) + 0.5) / f64::from(area.height.max(1));
            let color = color(value, level.min(value));
            let soft = if is_large { inside(color) } else { color };
            if let Some(cell) = buf.cell_mut((x, area.bottom() - 1 - row)) {
                match high - row * 8 {
                    part @ 0..8 => cell
                        .set_symbol(PARTS[usize::from(part.max(1)) - 1])
                        .set_fg(color.into()),
                    // The edge is one cell thick, wherever it ends.
                    part @ 9..16 if is_large => cell
                        .set_symbol(PARTS[usize::from(part - 8) - 1])
                        .set_fg(soft.into())
                        .set_bg(color.into()),
                    8 => cell.set_symbol(" ").set_bg(color.into()),
                    _ => cell.set_symbol(" ").set_bg(soft.into()),
                };
            }
        }
    }
}

/// A graph on a block: a soft ground with a line on it.
pub fn soft(buf: &mut Buffer, place: Spot, trace: &Trace, top: f64, ground: Rgb) {
    if place.halves() < 5 {
        // Too low for a line. Eighths of whole cells still show a shape.
        let color = shade(ground, 0.5);
        stand(buf, whole(place), trace, top, false, |_, _| color);
        return;
    }
    let (fill, line) = (shade(ground, 0.13), shade(ground, 0.62));
    let high = |value: Option<f64>| value.map(|value| steps(value, top, place.halves()).max(1));
    let mut before = None;
    for (value, x) in trace.iter().zip(place.left..place.right) {
        let Some(now) = high(*value).filter(|_| place.halves() > 0) else {
            before = None;
            continue;
        };
        let last: u16 = before.unwrap_or(now);
        // The line goes on from the column before.
        let (low, high) = if last < now {
            (last + 1, now)
        } else {
            (now, (last - 1).max(now))
        };
        for step in 1..=high {
            let color = if step >= low { line } else { fill };
            half(buf, x, place.bottom - step, color);
        }
        before = Some(now);
    }
}

/// The rows of a place that are whole cells.
fn whole(place: Spot) -> Rect {
    let top = place.top.div_ceil(2);
    let rows = (place.bottom / 2).saturating_sub(top);
    Rect::new(place.left, top, place.width(), rows)
}

/// The work of something on its own block. Without room for a graph, the last half of a row shows it as
/// colors, the way the map does.
pub fn of_work(buf: &mut Buffer, place: Spot, trace: &Trace, ground: Rgb) {
    if whole(place).height > 0 {
        soft(buf, place, trace, 100.0, ground);
    } else if place.halves() > 0 {
        for (value, x) in trace.iter().zip(place.left..place.right) {
            if let Some(value) = value {
                half(buf, x, place.bottom - 1, work(*value));
            }
        }
    }
}

/// Two directions: one stands on the line in the middle, the other one hangs from it.
pub fn flows(buf: &mut Buffer, area: Rect, up: &Trace, down: &Trace, top: f64, colors: [Rgb; 2]) {
    let above = area.height.div_ceil(2);
    let is_large = area.height > LARGE;
    let upper = Rect {
        height: above,
        ..area
    };
    stand(buf, upper, up, top, is_large, |_, _| colors[0]);
    let below = area.height - above;
    let color = colors[1];
    let soft = if is_large { inside(color) } else { color };
    for (value, x) in down.iter().zip(area.left()..area.right()) {
        let Some(value) = *value else { continue };
        let long = steps(value, top, below * 8);
        for row in 0..long.div_ceil(8) {
            let Some(cell) = buf.cell_mut((x, upper.bottom() + row)) else {
                continue;
            };
            // There are only signs that grow from below, so these show what is under the edge.
            match long - row * 8 {
                part @ 0..8 => {
                    let ground = cell.bg;
                    cell.set_symbol(PARTS[usize::from(8 - part.max(1)) - 1])
                        .set_fg(ground)
                        .set_bg(color.into());
                }
                part @ 9..16 => {
                    cell.set_symbol(PARTS[usize::from(16 - part) - 1])
                        .set_fg(color.into())
                        .set_bg(soft.into());
                }
                8 => _ = cell.set_symbol(" ").set_bg(color.into()),
                _ => _ = cell.set_symbol(" ").set_bg(soft.into()),
            }
        }
    }
}

/// Layers on top of each other, from the ground up. The sizes are parts of the height.
pub fn piles(buf: &mut Buffer, area: Rect, piles: &[Vec<(Rgb, f64)>]) {
    let steps = usize::from(area.height) * 8;
    let mut dots: Vec<Option<Rgb>> = vec![None; steps];
    for (pile, x) in piles.iter().zip(area.left()..area.right()) {
        dots.fill(None);
        let (mut sum, mut at) = (0.0, 0);
        for (color, size) in pile {
            sum += size;
            let to = ((sum * steps as f64).round() as usize).clamp(at, steps);
            dots[at..to].fill(Some(*color));
            at = to;
        }
        for (row, dots) in (0..).zip(dots.chunks(8)) {
            let Some(cell) = buf.cell_mut((x, area.bottom() - 1 - row)) else {
                continue;
            };
            let (low, high, cut) = two(dots);
            let ground = cell.bg;
            let color = |dot: Option<Rgb>| dot.map_or(ground, Color::from);
            if low == high {
                if low.is_some() {
                    cell.set_symbol(" ").set_bg(color(low));
                }
            } else {
                cell.set_symbol(PARTS[cut - 1])
                    .set_fg(color(low))
                    .set_bg(color(high));
            }
        }
    }
}

/// The two colors, and the cut between them, that are closest to eight dots. A cell cannot show more.
fn two(dots: &[Option<Rgb>]) -> (Option<Rgb>, Option<Rgb>, usize) {
    let first = dots[0];
    if dots.iter().all(|dot| *dot == first) {
        return (first, first, 8);
    }
    let most = |part: &[Option<Rgb>]| {
        let count = |color: &Option<Rgb>| part.iter().filter(|other| *other == color).count();
        let colors = part.iter().map(|color| (count(color), *color));
        colors.max_by_key(|one| one.0).unwrap_or((0, None))
    };
    let cuts = (1..8).map(|cut| {
        let (low, high) = (most(&dots[..cut]), most(&dots[cut..]));
        (low.0 + high.0, (low.1, high.1, cut))
    });
    cuts.max_by_key(|one| one.0)
        .map_or((first, first, 8), |one| one.1)
}

/// Where the lines of time stand, with their words, about `room` cells apart.
pub fn marks(from: i64, to: i64, width: u16, room: u16) -> Vec<(u16, String)> {
    let one = (to - from) as f64 / f64::from(width.max(1));
    ticks(from, to, (one * f64::from(room)) as i64)
        .into_iter()
        .map(|(time, text)| (((time - from) as f64 / one) as u16, text))
        .filter(|mark| mark.0 < width)
        .collect()
}

/// The ground of a graph, with lines of time.
pub fn ground(buf: &mut Buffer, area: Rect, marks: &[(u16, String)]) {
    fill(buf, area, LAND);
    for (at, _) in marks {
        fill(
            buf,
            Rect::new(area.x + at, area.y, 1, area.height).intersection(area),
            LINE,
        );
    }
}

/// The words of the lines, and `end` at the right edge.
pub fn times(buf: &mut Buffer, area: Rect, y: u16, marks: &[(u16, String)], end: &str) {
    let last = area.right() - width(end).min(area.width);
    let mut free = area.x;
    for (at, text) in marks {
        let x = (area.x + at).max(free);
        if x + width(text) + 2 <= last {
            free = put(buf, x, y, width(text), text, DIM) + 2;
        }
    }
    put(buf, last, y, width(end), end, TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(area: Rect) -> Buffer {
        let mut buf = Buffer::empty(area);
        fill(&mut buf, area, LAND);
        buf
    }

    #[test]
    fn a_small_value_is_seen_and_none_is_empty() {
        let area = Rect::new(0, 0, 4, 2);
        let mut buf = sheet(area);
        let trace = vec![Some(1.0), None, Some(100.0), Some(56.0)];
        bars(&mut buf, area, &trace, 100.0, |_, _| AMOUNT);
        let row = |buf: &Buffer, y: u16| {
            (0..4)
                .map(|x| buf[(x, y)].symbol().to_owned())
                .collect::<String>()
        };
        assert_eq!((row(&buf, 0), row(&buf, 1)), ("   ▁".into(), "▁   ".into()));
        assert_eq!(buf[(2, 0)].bg, AMOUNT.into());
        assert_eq!(buf[(1, 1)].bg, LAND.into());
    }

    #[test]
    fn both_directions_start_in_the_middle() {
        let area = Rect::new(0, 0, 1, 4);
        let mut buf = sheet(area);
        flows(
            &mut buf,
            area,
            &vec![Some(5.0)],
            &vec![Some(2.5)],
            10.0,
            [AMOUNT, BACK],
        );
        let ground = |y: u16| buf[(0, y)].bg;
        assert_eq!([ground(0), ground(1)], [LAND.into(), AMOUNT.into()]);
        assert_eq!((ground(2), buf[(0, 2)].symbol()), (BACK.into(), "▄"));
        assert_eq!(ground(3), LAND.into());
    }

    #[test]
    fn layers_keep_their_colors() {
        let area = Rect::new(0, 0, 1, 2);
        let mut buf = sheet(area);
        piles(&mut buf, area, &[vec![(AMOUNT, 0.25), (BACK, 0.25)]]);
        let cell = &buf[(0, 1)];
        assert_eq!(
            (cell.symbol(), cell.fg, cell.bg),
            ("▄", AMOUNT.into(), BACK.into())
        );
        assert_eq!(buf[(0, 0)].bg, LAND.into());
    }

    #[test]
    fn scales_end_above_the_highest_value() {
        assert_eq!(
            [0.4, 7.0, 51.0, 100.0].map(top_percent),
            [2.0, 10.0, 100.0, 100.0]
        );
        assert_eq!(
            [600.0, 1000.0, 1900.0, 2000.0].map(|k| top_amount(k * 1024.0) / 1024.0),
            [768.0, 1536.0, 3072.0, 3072.0]
        );
        assert!(top_bytes(3e6) >= 3e6 && top_bytes(0.0) > 0.0 && top_bytes(f64::MAX).is_finite());
    }
}
