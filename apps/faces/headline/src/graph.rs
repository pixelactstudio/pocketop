//! Graphs out of eighths of a cell. Values are parts of the height, from 0 to 1.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::paint::{
    GROUND, IN, OUT, PANEL, Ramp, Rgb, TICK, TRACK, bold, ground, ground_of, mix, put, ramp,
};

/// One column of a graph, from the floor up.
pub type Pile = Vec<(Rgb, f64)>;

const PARTS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
/// So many columns on each side say what the usual size of a layer is.
pub const AROUND: usize = 12;

/// Draws piles with eight steps per row. What lies above a pile keeps the ground it has.
pub fn piles(buf: &mut Buffer, area: Rect, piles: &[Pile]) {
    layers(buf, area, piles, |_| 0.0);
}

/// Like `piles`, for the live minutes: the color steps back toward the past, so the eye goes to now.
pub fn fading(buf: &mut Buffer, area: Rect, piles: &[Pile]) {
    layers(buf, area, piles, |column| faded(column, piles.len()));
}

/// How much of the color is gone in a column.
fn faded(column: usize, of: usize) -> f64 {
    let age = 1.0 - (column + 1) as f64 / of.max(1) as f64;
    age.max(0.0).powf(1.2) * 0.4
}

fn layers(buf: &mut Buffer, area: Rect, piles: &[Pile], gone: impl Fn(usize) -> f64) {
    let area = area.intersection(buf.area);
    let steps = usize::from(area.height) * 8;
    let whole = usual(piles, steps);
    let mut dots: Vec<Option<Rgb>> = vec![None; steps];
    for (at, pile) in piles.iter().enumerate().take(usize::from(area.width)) {
        let x = area.x + at as u16;
        let tall: f64 = pile.iter().map(|layer| layer.1).sum();
        let end = eighths(tall, area.height);
        // The usual size of the whole graph counts first, so that a steady layer has no steps.
        let near = || {
            let near = &piles[at.saturating_sub(AROUND)..(at + AROUND + 1).min(piles.len())];
            [&whole[..], &usual(near, steps)].concat()
        };
        dots.fill(None);
        let mut from = 0;
        for (color, to) in borders(pile, steps, end, near) {
            dots[from..to].fill(Some(color));
            from = to;
        }
        let gone = gone(at);
        for (row, cell) in dots.chunks(8).enumerate() {
            if cell.iter().all(Option::is_none) {
                break;
            }
            let y = area.bottom() - 1 - row as u16;
            let ground = ground_of(buf, x, y);
            let (low, high, cut) = halves(&std::array::from_fn(|dot| cell[dot].unwrap_or(ground)));
            let shade = |color: Rgb| match color {
                _ if color == ground => color,
                _ => mix(color, PANEL, gone),
            };
            let (low, high) = (shade(low), shade(high));
            if low == high {
                buf[(x, y)].set_symbol(" ").set_bg(low.into());
            } else {
                let mark = PARTS[cut - 1];
                buf[(x, y)]
                    .set_symbol(mark)
                    .set_fg(low.into())
                    .set_bg(high.into());
            }
        }
    }
}

/// The middle size of every color in these columns, in eighths of a row.
fn usual(piles: &[Pile], steps: usize) -> Vec<(Rgb, f64)> {
    let mut all: Vec<(Rgb, Vec<f64>)> = Vec::new();
    for (color, size) in piles.iter().flatten() {
        let size = size * steps as f64;
        match all.iter_mut().find(|one| one.0 == *color) {
            Some(one) => one.1.push(size),
            None => all.push((*color, vec![size])),
        }
    }
    let middle = |mut sizes: Vec<f64>| {
        // Columns without this color count as nothing.
        sizes.resize(piles.len().max(sizes.len()), 0.0);
        let half = sizes.len() / 2;
        *sizes.select_nth_unstable_by(half, f64::total_cmp).1
    };
    all.into_iter()
        .map(|(color, sizes)| (color, middle(sizes)))
        .collect()
}

/// Where each color of a pile ends. A cell of the terminal can show two colors. So the borders are
/// exact when there is at most one in each row, and stand at halves of a row otherwise. Then a layer
/// also keeps its usual size as long as it is close to it, so that rounding makes no pattern.
fn borders(
    pile: &Pile,
    steps: usize,
    end: usize,
    usual: impl Fn() -> Vec<(Rgb, f64)>,
) -> Vec<(Rgb, usize)> {
    let sizes: Vec<f64> = pile.iter().map(|layer| layer.1 * steps as f64).collect();
    let last = sizes.iter().rposition(|size| *size > 0.5).unwrap_or(0);
    let mut sum = 0.0;
    let mut exact: Vec<(Rgb, usize)> = Vec::new();
    for (n, size) in sizes.iter().enumerate().take(last + 1) {
        sum += size;
        let to = if n == last {
            end
        } else {
            (sum.round() as usize).min(end)
        };
        exact.push((pile[n].0, to));
    }
    let is_clear = |pair: &[(Rgb, usize)]| {
        let (low, high) = (pair[0].1, pair[1].1);
        low == high || low.is_multiple_of(8) || low.div_ceil(8) < high.div_ceil(8)
    };
    if exact.windows(2).all(is_clear) {
        return exact;
    }
    let usual = usual();
    let mut from = 0;
    for (n, one) in exact.iter_mut().enumerate() {
        let size = sizes[n];
        let is_near = |usual: &&(Rgb, f64)| {
            usual.0 == one.0 && usual.1 >= 1.2 && (size - usual.1).abs() < 2.8
        };
        let own = match usual.iter().find(is_near) {
            Some((_, middle)) => ((middle / 4.0).round() as usize * 4).max(4),
            None => (size / 4.0).round() as usize * 4,
        };
        from = if n == last {
            end
        } else {
            (from + own).min(end)
        };
        one.1 = from;
    }
    exact
}

/// The two colors and the cut between them that are closest to eight dots.
fn halves(cell: &[Rgb; 8]) -> (Rgb, Rgb, usize) {
    let mut best = (0, (cell[0], cell[0], 8));
    if cell.iter().all(|dot| *dot == cell[0]) {
        return best.1;
    }
    for cut in 1..8 {
        let (low, high) = (most(&cell[..cut]), most(&cell[cut..]));
        if low.0 + high.0 >= best.0 {
            best = (low.0 + high.0, (low.1, high.1, cut));
        }
    }
    best.1
}

/// The color that most of the dots have, and how many.
fn most(dots: &[Rgb]) -> (usize, Rgb) {
    let mut best = (0, dots[0]);
    for color in dots {
        let count = dots.iter().filter(|other| *other == color).count();
        if count >= best.0 {
            best = (count, *color);
        }
    }
    best
}

/// Something small is still something.
fn eighths(part: f64, rows: u16) -> usize {
    let steps = f64::from(rows) * 8.0;
    if part <= 1e-4 || rows == 0 {
        0
    } else {
        (part * steps).round().clamp(1.0, steps) as usize
    }
}

/// One quantity over time. The higher a place, the brighter its color. Steps back toward the past,
/// like all live graphs.
pub fn bars(buf: &mut Buffer, area: Rect, values: &[f64], of: &Ramp) {
    rising(buf, area, values, of, |column| {
        faded(column, values.len()) * 0.8
    });
}

/// Like `bars`, for the past, where no time matters more than another.
pub fn steady_bars(buf: &mut Buffer, area: Rect, values: &[f64], of: &Ramp) {
    rising(buf, area, values, of, |_| 0.0);
}

fn rising(buf: &mut Buffer, area: Rect, values: &[f64], of: &Ramp, gone: impl Fn(usize) -> f64) {
    let area = area.intersection(buf.area);
    for (at, value) in values.iter().enumerate().take(usize::from(area.width)) {
        let (x, tall) = (area.x + at as u16, eighths(*value, area.height));
        for row in 0..tall.div_ceil(8) {
            let dots = (tall - row * 8).min(8);
            // A graph of one row has only its color to say more than its height.
            let place = (row as f64 + 0.5) / f64::from(area.height);
            let part = if area.height == 1 {
                *value
            } else {
                place * 0.6 + value * 0.4
            };
            let color = mix(ramp(of, part), PANEL, gone(at));
            let cell = &mut buf[(x, area.bottom() - 1 - row as u16)];
            if dots == 8 {
                cell.set_symbol(" ").set_bg(color.into());
            } else {
                cell.set_symbol(PARTS[dots - 1]).set_fg(color.into());
            }
        }
    }
}

/// Two quantities over time: the first grows up from the middle line, the second down.
pub fn mirror(buf: &mut Buffer, area: Rect, values: &[(f64, f64)]) {
    both_ways(buf, area, values, |column| {
        faded(column, values.len()) * 0.8
    });
}

/// Like `mirror`, for the past.
pub fn steady_mirror(buf: &mut Buffer, area: Rect, values: &[(f64, f64)]) {
    both_ways(buf, area, values, |_| 0.0);
}

fn both_ways(buf: &mut Buffer, area: Rect, values: &[(f64, f64)], gone: impl Fn(usize) -> f64) {
    let area = area.intersection(buf.area);
    let (up, down) = (area.height / 2, area.height - area.height / 2);
    let middle = area.y + up;
    if up > 0 {
        for x in area.left()..area.right() {
            buf[(x, middle - 1)].set_symbol("▁").set_fg(TICK.into());
        }
    }
    let ups: Vec<f64> = values.iter().map(|value| value.0).collect();
    rising(buf, Rect { height: up, ..area }, &ups, &IN, &gone);
    for (at, (_, value)) in values.iter().enumerate().take(usize::from(area.width)) {
        let (x, tall) = (area.x + at as u16, eighths(*value, down));
        for row in 0..tall.div_ceil(8) {
            let dots = (tall - row * 8).min(8);
            let part = (row as f64 + 0.6) / f64::from(down);
            let color = mix(ramp(&OUT, part), PANEL, gone(at));
            let y = middle + row as u16;
            let free = ground_of(buf, x, y);
            let cell = &mut buf[(x, y)];
            cell.set_bg(color.into());
            if dots == 8 {
                cell.set_symbol(" ");
            } else {
                // The free part of the cell is its floor.
                cell.set_symbol(PARTS[7 - dots]).set_fg(free.into());
            }
        }
    }
}

/// A thin line at the highest values, only where nothing else is. It can also hang from the top.
pub fn crest(buf: &mut Buffer, area: Rect, values: &[Option<f64>], color: Rgb, hangs: bool) {
    let area = area.intersection(buf.area);
    for (at, value) in values.iter().enumerate().take(usize::from(area.width)) {
        let dots = eighths(value.unwrap_or(0.0), area.height);
        if dots == 0 {
            continue;
        }
        let row = ((dots - 1) / 8) as u16;
        let (y, marks) = if hangs {
            (area.y + row, ["▔", "─", "▁"])
        } else {
            (area.bottom() - 1 - row, ["▁", "─", "▔"])
        };
        let x = area.x + at as u16;
        let is_free = [" ", "│"].contains(&buf[(x, y)].symbol())
            && [PANEL, GROUND, TRACK].contains(&ground_of(buf, x, y));
        if is_free {
            buf[(x, y)]
                .set_symbol(marks[(dots - 1) % 8 / 3])
                .set_fg(color.into());
        }
    }
}

/// A thin line from top to bottom.
pub fn rule(buf: &mut Buffer, x: u16, area: Rect) {
    for y in area.top()..area.bottom() {
        put(buf, x, y, 1, "│", TICK);
    }
}

/// A slightly lighter ground, so that a quiet graph still has a shape.
pub fn track(buf: &mut Buffer, area: Rect) {
    ground(buf, area, TRACK);
}

/// Large figures out of half blocks, three rows high. Returns where they end.
pub fn figures(buf: &mut Buffer, x: u16, y: u16, text: &str, color: Rgb) -> u16 {
    let mut at = x;
    for figure in text.chars() {
        let rows: [&str; 3] = match figure {
            '0' => ["█▀█", "█ █", "▀▀▀"],
            '1' => ["▀█ ", " █ ", "▀▀▀"],
            '2' => ["▀▀█", "█▀▀", "▀▀▀"],
            '3' => ["▀▀█", " ▀█", "▀▀▀"],
            '4' => ["█ █", "▀▀█", "  ▀"],
            '5' => ["█▀▀", "▀▀█", "▀▀▀"],
            '6' => ["█▀▀", "█▀█", "▀▀▀"],
            '7' => ["▀▀█", "  █", "  ▀"],
            '8' => ["█▀█", "█▀█", "▀▀▀"],
            '9' => ["█▀█", "▀▀█", "▀▀▀"],
            '.' => [" ", " ", "▀"],
            _ => ["   ", "▀▀▀", "   "],
        };
        for (y, row) in (y..).zip(rows) {
            bold(buf, at, y, 3, row, color);
        }
        at += rows[0].chars().count() as u16 + 1;
    }
    at
}

/// The same figures in twice the size, five rows high, for the lead of a full screen.
pub fn large_figures(buf: &mut Buffer, x: u16, y: u16, text: &str, color: Rgb) -> u16 {
    // Drawn small beside the screen first, and then every half cell becomes a square.
    let mut small = Buffer::empty(Rect::new(0, 0, text.len() as u16 * 4, 3));
    let end = figures(&mut small, 0, 0, text, color).min(small.area.width);
    for row in 0..5 {
        for column in 0..end {
            let is_on = match small[(column, row / 2)].symbol() {
                "█" => true,
                "▀" => row % 2 == 0,
                _ => false,
            };
            if is_on {
                ground(buf, Rect::new(x + column * 2, y + row, 2, 1), color);
            }
        }
    }
    x + end * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Rgb = Rgb(1, 0, 0);
    const B: Rgb = Rgb(2, 0, 0);
    const C: Rgb = Rgb(3, 0, 0);

    #[test]
    fn layers_are_exact_or_calm() {
        // Three eighths of the first row, then up to the third row: one border in each row.
        let pile = vec![(A, 3.0 / 32.0), (B, 17.0 / 32.0)];
        assert_eq!(borders(&pile, 32, 20, Vec::new), [(A, 3), (B, 20)]);
        // Two borders in one row do not fit, so they move to halves.
        let pile = vec![(A, 3.0 / 32.0), (B, 3.0 / 32.0), (C, 14.0 / 32.0)];
        assert_eq!(borders(&pile, 32, 20, Vec::new), [(A, 4), (B, 8), (C, 20)]);
        // A small wave around the usual size is not drawn.
        let few = |n: f64| vec![(A, n / 32.0), (B, 3.0 / 32.0), (C, 14.0 / 32.0)];
        let usual = || vec![(A, 2.0), (B, 3.0)];
        assert_eq!(
            borders(&few(1.7), 32, 20, usual),
            borders(&few(2.4), 32, 20, usual)
        );
    }

    #[test]
    fn the_usual_size_counts_empty_columns() {
        let mut piles = vec![vec![(A, 0.5)]; 3];
        piles.resize(10, Pile::new());
        assert_eq!(usual(&piles, 8), [(A, 0.0)]);
        assert_eq!(usual(&vec![vec![(A, 0.5)]; 4], 8), [(A, 4.0)]);
    }
}
