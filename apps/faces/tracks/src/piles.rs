//! Graphs as columns of colored layers, with eight steps in each row.

use std::cell::OnceCell;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::paint::{GROUND, HIGH, HUES, LIT, Rgb, SYSTEM, TICK, WELL, bold, mix};
use crate::words::width;

/// One column of a graph, from the floor up: colors and their parts of the whole height.
pub type Pile = Vec<(Rgb, f64)>;
/// Where the colors of a column end, in eighths of a row.
pub type Ends = Vec<(Rgb, usize)>;

/// So many columns on each side say what the usual size of a layer is.
const AROUND: usize = 12;
const PARTS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
const SYSTEM_LOW: Rgb = Rgb(50, 54, 98);
const SYSTEM_HIGH: Rgb = Rgb(86, 88, 164);

/// How a graph stands.
#[derive(Clone, Copy, Default)]
pub struct Stand {
    /// From the ceiling down.
    pub is_down: bool,
    /// Colors step back toward the past, so that the eye goes to now.
    pub fades: bool,
    /// Deeper at the line of zero and brighter away from it, for graphs of a single color.
    pub glows: bool,
    /// The color on the floor is of the program that is picked. However thin it is, it is shown so.
    pub is_picked: bool,
}

/// How much of the color is gone in a column.
fn faded(column: usize, of: usize) -> f64 {
    (1.0 - (column + 1) as f64 / of.max(1) as f64)
        .max(0.0)
        .powf(1.3)
        * 0.34
}

/// What lies beyond a pile keeps the ground it has.
pub fn piles(buf: &mut Buffer, area: Rect, piles: &[Pile], stand: Stand) -> Vec<Ends> {
    let steps = usize::from(area.height) * 8;
    let usual = OnceCell::new();
    let mut all = Vec::with_capacity(piles.len());
    let mut dots: Vec<Option<Rgb>> = Vec::with_capacity(steps);
    for ((n, pile), x) in piles.iter().enumerate().zip(area.left()..area.right()) {
        let tall: f64 = pile.iter().map(|layer| layer.1).sum();
        let mut end = ((tall * steps as f64).round() as usize).min(steps);
        // Something small is still something.
        if end == 0 && tall > 1e-5 {
            end = 1.min(steps);
        }
        let steady = |color: Rgb, size: f64| {
            let usual = usual.get_or_init(|| Usual::new(piles, steps));
            usual.steady(n, color, size)
        };
        let ends = borders(pile, steps, end, steady, stand.is_picked);
        dots.clear();
        for (color, to) in &ends {
            dots.resize((*to).max(dots.len()), Some(*color));
        }
        dots.resize(steps, None);
        all.push(ends);
        let gone = if stand.fades {
            faded(n, piles.len())
        } else {
            0.0
        };
        for (row, dots) in (0..).zip(dots.chunks(8)) {
            let y = if stand.is_down {
                area.y + row
            } else {
                area.bottom() - 1 - row
            };
            let Some(floor) = dots[0] else { break };
            let Some(cell) = buf.cell_mut((x, y)) else {
                continue;
            };
            let ground = match cell.bg {
                Color::Rgb(r, g, b) => Rgb(r, g, b),
                _ => WELL,
            };
            let lift = f64::from(row + 1) / f64::from(area.height);
            let shade = |color: Rgb| match color {
                _ if color == ground => color,
                // A large part that nobody accounts for has some light in it, not one flat color.
                SYSTEM => mix(mix(SYSTEM_LOW, SYSTEM_HIGH, lift), WELL, gone),
                _ if stand.glows => mix(mix(color, WELL, 0.32 * (1.0 - lift)), WELL, gone),
                _ => mix(color, WELL, gone),
            };
            // Most cells have one color. The same one never comes twice in a pile.
            if dots[7] == Some(floor) {
                cell.set_symbol(" ").set_bg(shade(floor).into());
                continue;
            }
            let mut colors = [ground; 8];
            for (color, dot) in colors.iter_mut().zip(dots) {
                *color = dot.unwrap_or(ground);
            }
            if stand.is_down {
                colors.reverse();
            }
            let (low, high, cut) = two(&colors);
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
    all
}

/// How thick every color is in all columns, in eighths of a row.
struct Usual(Vec<Layer>);

struct Layer {
    color: Rgb,
    /// For each column. Zero where the color is not there.
    sizes: Vec<f64>,
    middle: f64,
}

impl Usual {
    fn new(piles: &[Pile], steps: usize) -> Self {
        let mut all: Vec<Layer> = Vec::new();
        for (n, pile) in piles.iter().enumerate() {
            for (color, size) in pile {
                let at = all.iter().position(|one| one.color == *color);
                let at = at.unwrap_or_else(|| {
                    all.push(Layer {
                        color: *color,
                        sizes: vec![0.0; piles.len()],
                        middle: 0.0,
                    });
                    all.len() - 1
                });
                all[at].sizes[n] = size * steps as f64;
            }
        }
        for one in &mut all {
            one.middle = middle(&one.sizes);
        }
        Self(all)
    }

    /// The size that a layer has in the whole graph, or else around this column, when it is close to
    /// that. The whole graph counts first, so that a steady layer has no steps.
    fn steady(&self, column: usize, color: Rgb, size: f64) -> Option<f64> {
        let own = self.0.iter().find(|one| one.color == color)?;
        let is_close = |usual: &f64| *usual >= 0.9 && (size - usual).abs() < 2.0;
        Some(own.middle).filter(is_close).or_else(|| {
            let to = (column + AROUND + 1).min(own.sizes.len());
            Some(middle(&own.sizes[column.saturating_sub(AROUND)..to])).filter(is_close)
        })
    }
}

fn middle(sizes: &[f64]) -> f64 {
    let mut sizes = sizes.to_vec();
    let at = sizes.len() / 2;
    *sizes.select_nth_unstable_by(at, f64::total_cmp).1
}

/// Where each color of a pile ends. A cell of the terminal can show two colors. So the borders are
/// exact when there is at most one in each row, and stand at halves of a row otherwise. Then a layer
/// also keeps its usual size as long as it is close to it, so that rounding makes no pattern.
fn borders(
    pile: &Pile,
    steps: usize,
    end: usize,
    steady: impl Fn(Rgb, f64) -> Option<f64>,
    is_picked: bool,
) -> Ends {
    let sizes: Vec<f64> = pile.iter().map(|layer| layer.1 * steps as f64).collect();
    let last = sizes.iter().rposition(|size| *size > 0.5).unwrap_or(0);
    let mut sum = 0.0;
    let mut ends: Ends = Vec::with_capacity(pile.len());
    for (n, layer) in pile.iter().enumerate().take(last + 1) {
        sum += sizes[n];
        let to = if n == last {
            end
        } else {
            (sum.round() as usize).min(end)
        };
        ends.push((layer.0, to));
    }
    let is_clear =
        |a: usize, b: usize| a == b || a.is_multiple_of(8) || a.div_ceil(8) < b.div_ceil(8);
    if ends.windows(2).all(|two| is_clear(two[0].1, two[1].1)) {
        return ends;
    }
    // The thin line of the picked one stays exact. Its row then has room for one more color, so what
    // is also thin gives way to the next layer.
    let thin =
        (is_picked && last > 0 && sizes[0] < 3.5).then(|| (sizes[0].round() as usize).max(1));
    let mut from = 0;
    for (n, one) in ends.iter_mut().enumerate() {
        let size = sizes[n];
        if let (Some(thin), 0) = (thin, n) {
            from = thin.min(end);
            one.1 = from;
            continue;
        }
        let steady = steady(one.0, size);
        if thin.is_some() && n < last && from < 8 && steady.unwrap_or(size) < 3.5 {
            one.1 = from;
            continue;
        }
        let halves = |size: f64| (size / 4.0).round() as usize * 4;
        let own = steady.map_or(halves(size), |size| halves(size).max(4));
        let least = if thin.is_some() { 8 } else { 0 };
        from = if n == last {
            end
        } else {
            (from + own).max(least).min(end)
        };
        one.1 = from;
    }
    // The highest row also shows the ground. Of several programs in it the thickest one is seen, not
    // one that was only rounded up. Dull colors and marks of trouble do not take part in this.
    let floor = end / 8 * 8;
    if end == floor {
        return ends;
    }
    if thin.is_some() && floor == 0 {
        let line = ends[0].1;
        let top = if end >= 4 { 8 } else { line };
        for one in ends.iter_mut().skip(1) {
            one.1 = if one.1 > line { top } else { line };
        }
        return ends;
    }
    let mut begin = 0;
    let mut thickest: Option<usize> = None;
    for (n, one) in ends.iter().enumerate() {
        let is_there = HUES.contains(&one.0) && one.1 > begin.max(floor);
        if is_there && thickest.is_none_or(|other| sizes[n] >= sizes[other]) {
            thickest = Some(n);
        }
        begin = one.1;
    }
    let below = ends.iter_mut().take(thickest.unwrap_or(0));
    for one in below.filter(|one| HUES.contains(&one.0)) {
        one.1 = one.1.min(floor);
    }
    ends
}

/// The two colors and the cut between them that are closest to eight dots.
fn two(dots: &[Rgb; 8]) -> (Rgb, Rgb, usize) {
    let mut cuts = (1..8).filter(|cut| dots[*cut] != dots[*cut - 1]);
    match (cuts.next(), cuts.next()) {
        (None, _) => return (dots[0], dots[0], 8),
        (Some(cut), None) => return (dots[0], dots[7], cut),
        _ => {}
    }
    let most = |part: &[Rgb]| {
        let count = |color: Rgb| part.iter().filter(|other| **other == color).count();
        part.iter()
            .map(|color| (count(*color), *color))
            .fold((0, part[0]), |a, b| if b.0 >= a.0 { b } else { a })
    };
    let mut best = (0, (dots[0], dots[7], 4));
    for cut in 1..8 {
        let (low, high) = (most(&dots[..cut]), most(&dots[cut..]));
        if low.0 + high.0 >= best.0 {
            best = (low.0 + high.0, (low.1, high.1, cut));
        }
    }
    best.1
}

/// Writes the name of a layer on it, where it is thick and long enough.
pub fn name_layer(buf: &mut Buffer, area: Rect, all: &[Ends], color: Rgb, text: &str) {
    let covers = |ends: &Ends, row: usize| {
        let Some(at) = ends.iter().position(|end| end.0 == color) else {
            return false;
        };
        let from = if at == 0 { 0 } else { ends[at - 1].1 };
        from <= row * 8 && ends[at].1 >= row * 8 + 8
    };
    // For every row the longest stretch: where it starts, and how long it is.
    let longest = |row: usize| {
        let (mut best, mut from) = ((0, 0), 0);
        for n in 0..=all.len() {
            if !all.get(n).is_some_and(|ends| covers(ends, row)) {
                if n - from > best.1 {
                    best = (from, n - from);
                }
                from = n + 1;
            }
        }
        best
    };
    let rows: Vec<(usize, usize)> = (0..area.height.into()).map(longest).collect();
    let most = rows.iter().map(|row| row.1).max().unwrap_or(0);
    if most < usize::from(width(text)) + 3 {
        return;
    }
    let same: Vec<_> = (0..).zip(&rows).filter(|row| row.1.1 + 2 >= most).collect();
    let (row, (from, long)) = same[same.len() / 2];
    let (x, y) = (area.x + *from as u16 + 1, area.bottom() - 1 - row);
    let is_light = [HUES[4], HUES[5], HUES[6], HUES[8]].contains(&color);
    let paint = if is_light { GROUND } else { HIGH };
    bold(buf, x, y, *long as u16, text, paint);
}

/// A dotted line at this height, over what is free there: the highest value above an average.
pub fn mark(buf: &mut Buffer, area: Rect, column: u16, part: f64, is_down: bool, color: Rgb) {
    if area.height == 0 {
        return;
    }
    let dots = (part.clamp(0.0, 1.0) * f64::from(area.height) * 4.0)
        .ceil()
        .max(1.0) as u16
        - 1;
    let (row, dot) = (dots / 4, usize::from(dots % 4));
    let (y, sign) = if is_down {
        (area.y + row, ["⠉", "⠒", "⠤", "⣀"][dot])
    } else {
        (area.bottom() - 1 - row, ["⣀", "⠤", "⠒", "⠉"][dot])
    };
    if let Some(cell) = buf.cell_mut((area.x + column, y))
        && cell.symbol() == " "
        && [WELL, TICK, LIT]
            .iter()
            .any(|free| cell.bg == Color::from(*free))
    {
        cell.set_symbol(sign).set_fg(color.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::{BAD, OTHER};

    const A: Rgb = Rgb(1, 0, 0);
    const B: Rgb = Rgb(2, 0, 0);
    const C: Rgb = Rgb(3, 0, 0);

    /// Four rows, with sizes in eighths of a row.
    fn ends(sizes: &[(Rgb, f64)], usual: &[(Rgb, f64)], is_picked: bool) -> Ends {
        let pile: Pile = sizes.iter().map(|one| (one.0, one.1 / 32.0)).collect();
        let end = sizes.iter().map(|one| one.1).sum::<f64>().round() as usize;
        let steady = |color: Rgb, size: f64| {
            let own = usual.iter().find(|one| one.0 == color)?.1;
            Some(own).filter(|own| (size - own).abs() < 2.0)
        };
        borders(&pile, 32, end, steady, is_picked)
    }

    #[test]
    fn layers_are_exact_or_calm() {
        let one_in_each_row = ends(&[(A, 3.0), (B, 17.0)], &[], false);
        assert_eq!(one_in_each_row, [(A, 3), (B, 20)]);
        let two_in_a_row = ends(&[(A, 3.0), (B, 3.0), (C, 14.0)], &[], false);
        assert_eq!(
            two_in_a_row,
            [(A, 4), (B, 8), (C, 20)],
            "they move to halves"
        );
        let few = |size: f64| {
            let usual = [(A, 2.0), (B, 3.0)];
            ends(&[(A, size), (B, 3.0), (C, 14.0)], &usual, false)
        };
        assert_eq!(few(1.7), few(2.4), "a small wave is not drawn");
    }

    #[test]
    fn the_thickest_layer_is_seen_at_the_top() {
        let two = |a: Rgb, b: Rgb| ends(&[(a, 1.7), (b, 4.3)], &[(a, 1.7)], false);
        assert_eq!(two(HUES[1], HUES[8]), [(HUES[1], 0), (HUES[8], 6)]);
        assert_eq!(
            two(BAD, OTHER),
            [(BAD, 4), (OTHER, 6)],
            "trouble is never hidden"
        );
    }

    #[test]
    fn the_picked_one_keeps_its_size() {
        let picked = ends(&[(A, 1.0), (B, 2.0), (C, 17.0)], &[], true);
        assert_eq!(picked, [(A, 1), (B, 1), (C, 20)]);
    }

    #[test]
    fn the_usual_size_counts_empty_columns() {
        let piles = vec![vec![(A, 0.5)], vec![(A, 0.5)], vec![]];
        assert_eq!(Usual::new(&piles, 8).0[0].middle, 4.0);
        let piles = vec![vec![(A, 0.5)], vec![], vec![]];
        assert_eq!(Usual::new(&piles, 8).0[0].middle, 0.0);
    }

    #[test]
    fn no_size_is_too_small() {
        for (width, height) in [(0, 0), (1, 1), (3, 0), (0, 3), (40, 5)] {
            let area = Rect::new(0, 0, width, height);
            let mut buf = Buffer::empty(area);
            let pile = vec![(A, 0.2), (B, 0.9), (C, 0.1)];
            let all = piles(&mut buf, area, &vec![pile; 40], Stand::default());
            name_layer(&mut buf, area, &all, B, "日本語");
            mark(&mut buf, area, 2, 0.5, false, A);
        }
    }
}
