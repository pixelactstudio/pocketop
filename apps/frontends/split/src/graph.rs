//! Graphs out of blocks, with eight steps in each row. A cell of the terminal has two colors, so layers
//! are drawn where they fit best.

use std::cell::OnceCell;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::paint::{Rgb, WELL, mix};

/// One column of a graph, from the floor up. Sizes are parts of the whole height.
pub type Pile = Vec<(Rgb, f64)>;

const PARTS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

/// So many columns on each side say what the usual size of a layer is.
pub const AROUND: usize = 12;

#[derive(Debug, Clone, Copy, Default)]
pub struct Look {
    /// The color steps back toward the past, so that the eye goes to now.
    pub fades: bool,
    /// Hangs from the ceiling, for what goes out below what comes in.
    pub hangs: bool,
}

impl Look {
    /// How much of the color is gone in a column.
    fn gone(self, column: usize, of: usize) -> f64 {
        if !self.fades {
            return 0.0;
        }
        let age = 1.0 - (column + 1) as f64 / of.max(1) as f64;
        age.max(0.0).powf(1.2) * 0.48
    }

    /// The row on the screen, counted from the floor of the graph.
    fn row(self, area: Rect, row: usize) -> u16 {
        if self.hangs {
            area.y + row as u16
        } else {
            area.bottom() - 1 - row as u16
        }
    }
}

fn steps_of(area: Rect) -> usize {
    usize::from(area.height) * 8
}

/// Something small is still something.
fn tall_of(part: f64, steps: usize) -> usize {
    let tall = ((part * steps as f64).round() as usize).min(steps);
    if tall == 0 && part > 1e-4 { 1 } else { tall }
}

/// A graph of one thing only: deep at its floor and bright at its top, so that a large steady use is no
/// plain wall of color.
pub fn shaded(buf: &mut Buffer, area: Rect, parts: &[f64], color: Rgb, look: Look) {
    let steps = steps_of(area);
    for (i, part) in parts.iter().enumerate().take(usize::from(area.width)) {
        let tall = tall_of(*part, steps);
        let gone = look.gone(i, parts.len());
        let rows = tall as f64 / 8.0;
        for row in 0..tall.div_ceil(8) {
            let Some(cell) = buf.cell_mut((area.x + i as u16, look.row(area, row))) else {
                break;
            };
            // The top of every column is equally bright, and its floor equally deep.
            let shade = |up: f64| {
                let depth = (1.0 - (row as f64 + up) / rows).max(0.0) * (rows / 8.0).min(1.0);
                mix(mix(color, WELL, depth * 0.5), WELL, gone)
            };
            let (far, near) = (shade(0.5), shade(1.0));
            let full = (tall - row * 8).min(8);
            if full == 8 {
                // Two halves, so that the steps of the color are small.
                let (upper, lower) = if look.hangs { (far, near) } else { (near, far) };
                cell.set_symbol("▀")
                    .set_fg(upper.into())
                    .set_bg(lower.into());
            } else if look.hangs {
                // From the ceiling down there are only blocks for the empty part.
                let ground = cell.bg;
                cell.set_symbol(PARTS[7 - full])
                    .set_fg(ground)
                    .set_bg(near.into());
            } else {
                cell.set_symbol(PARTS[full - 1]).set_fg(near.into());
            }
        }
    }
}

/// Layers on top of each other. What lies above a pile keeps the ground it has.
pub fn layers(buf: &mut Buffer, area: Rect, piles: &[Pile], look: Look) {
    if area.is_empty() {
        return;
    }
    let steps = steps_of(area);
    let whole = OnceCell::new();
    for (i, pile) in piles.iter().enumerate().take(usize::from(area.width)) {
        let tall = pile.iter().map(|layer| layer.1).sum();
        let end = tall_of(tall, steps);
        if end == 0 {
            continue;
        }
        // The usual size of the whole graph counts first, so that a steady layer has no steps.
        let known = || {
            let near = i.saturating_sub(AROUND)..(i + AROUND + 1).min(piles.len());
            let near = usual(&piles[near], steps);
            let whole = whole.get_or_init(|| usual(piles, steps));
            whole.iter().copied().chain(near).collect()
        };
        let mut dots: Vec<Option<Rgb>> = vec![None; steps];
        let mut from = 0;
        for (color, to) in borders(pile, steps, end, known) {
            dots[from..to].fill(Some(color));
            from = to;
        }
        let gone = look.gone(i, piles.len());
        for (row, dots) in dots
            .as_chunks::<8>()
            .0
            .iter()
            .enumerate()
            .take(end.div_ceil(8))
        {
            let Some(cell) = buf.cell_mut((area.x + i as u16, look.row(area, row))) else {
                break;
            };
            let ground = match cell.bg {
                Color::Rgb(r, g, b) => Rgb(r, g, b),
                _ => WELL,
            };
            let shade = |color: Option<Rgb>| color.map_or(ground, |color| mix(color, WELL, gone));
            let mut dots = *dots;
            if look.hangs {
                dots.reverse();
            }
            let (low, high, cut) = two(&dots);
            let (low, high) = (shade(low), shade(high));
            if low == high {
                cell.set_symbol(" ").set_bg(low.into());
            } else {
                cell.set_symbol(PARTS[cut - 1])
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
        match all.iter_mut().find(|one| one.0 == *color) {
            Some(one) => one.1.push(size * steps as f64),
            None => all.push((*color, vec![size * steps as f64])),
        }
    }
    let middle = |mut sizes: Vec<f64>| {
        // Columns without this color count as nothing.
        sizes.resize(piles.len(), 0.0);
        let at = sizes.len() / 2;
        *sizes.select_nth_unstable_by(at, f64::total_cmp).1
    };
    all.into_iter()
        .map(|(color, sizes)| (color, middle(sizes)))
        .collect()
}

/// Where each color of a pile ends. The borders are exact when there is at most one in each row, and
/// stand at halves of a row otherwise. Then a layer also keeps its usual size as long as it is close to
/// it, so that rounding makes no pattern.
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
        let to = if n == last { end } else { sum.round() as usize };
        exact.push((pile[n].0, to.min(end)));
    }
    let is_clear = exact.windows(2).all(|two| {
        let (low, high) = (two[0].1, two[1].1);
        low == high || low % 8 == 0 || low.div_ceil(8) < high.div_ceil(8)
    });
    if is_clear {
        return exact;
    }
    let usual = usual();
    let mut from = 0;
    for (n, layer) in exact.iter_mut().enumerate() {
        let size = sizes[n];
        let is_usual =
            |one: &&(Rgb, f64)| one.0 == layer.0 && one.1 >= 1.2 && (size - one.1).abs() < 2.0;
        let own = match usual.iter().find(is_usual) {
            Some((_, middle)) => ((middle / 4.0).round() as usize * 4).max(4),
            None => (size / 4.0).round() as usize * 4,
        };
        from = if n == last {
            end
        } else {
            (from + own).min(end)
        };
        layer.1 = from;
    }
    exact
}

/// The two colors and the cut between them that are closest to eight dots.
fn two(dots: &[Option<Rgb>; 8]) -> (Option<Rgb>, Option<Rgb>, usize) {
    let mut best = (dots[0], dots[0], 8);
    let Some(border) = dots.iter().position(|dot| *dot != dots[0]) else {
        return best;
    };
    if dots[border..].iter().all(|dot| *dot == dots[border]) {
        return (dots[0], dots[border], border);
    }
    let most = |part: &[Option<Rgb>]| {
        let count = |color: &Option<Rgb>| part.iter().filter(|dot| *dot == color).count();
        let all = part.iter().map(|color| (count(color), *color));
        all.max_by_key(|one| one.0).unwrap_or((0, dots[0]))
    };
    let mut hits = 0;
    for cut in 1..8 {
        let (low, high) = (most(&dots[..cut]), most(&dots[cut..]));
        if low.0 + high.0 >= hits {
            hits = low.0 + high.0;
            best = (low.1, high.1, cut);
        }
    }
    best
}

/// The highest values over a graph as a dotted line. It covers nothing.
pub fn dotted(
    buf: &mut Buffer,
    area: Rect,
    parts: &[Option<f64>],
    color: impl Fn(usize) -> Rgb,
    look: Look,
) {
    let steps = usize::from(area.height) * 4;
    for (i, part) in parts.iter().enumerate().take(usize::from(area.width)) {
        let Some(part) = part.filter(|part| *part > 0.0 && steps > 0) else {
            continue;
        };
        let dot = ((part * steps as f64).round() as usize).clamp(1, steps) - 1;
        let Some(cell) = buf.cell_mut((area.x + i as u16, look.row(area, dot / 4))) else {
            continue;
        };
        let is_free = cell.symbol() == " "
            && matches!(cell.bg, Color::Rgb(r, g, b) if u32::from(r) + u32::from(g) + u32::from(b) < 200);
        if is_free {
            let at = if look.hangs { dot % 4 } else { 3 - dot % 4 };
            cell.set_char(['⠉', '⠒', '⠤', '⣀'][at])
                .set_fg(color(i).into());
        }
    }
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
        let few = |size: f64| vec![(A, size / 32.0), (B, 3.0 / 32.0), (C, 14.0 / 32.0)];
        assert_eq!(
            borders(&few(3.0), 32, 20, Vec::new),
            [(A, 4), (B, 8), (C, 20)]
        );
        // A small wave around the usual size is not drawn.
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
