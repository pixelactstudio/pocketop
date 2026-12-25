//! Shapes and columns out of block letters. A cell shows two colors at most, so each one gets the
//! letter that comes closest.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::paint::{Rgb, ground_of};

const EIGHTHS: [&str; 8] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇"];

/// A picture that is made of columns: `color` says what is at a column and at so many eighths of a row
/// from the top. Nothing leaves the ground as it is.
pub fn columns(buf: &mut Buffer, area: Rect, color: impl Fn(u16, u16) -> Option<Rgb>) {
    let area = area.intersection(buf.area);
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let top = (y - area.y) * 8;
            let ground = ground_of(buf, x, y);
            let at = |n: u16| color(x - area.x, top + n).unwrap_or(ground);
            let all: [Rgb; 8] = std::array::from_fn(|n| at(n as u16));
            let low = all[7];
            let split = all.iter().rev().take_while(|one| **one == low).count();
            // Of all that lies above, what there is most of.
            let above = &all[..8 - split];
            let count = |one: &&Rgb| above.iter().filter(|other| other == one).count();
            let high = above.iter().max_by_key(count);
            match high {
                None if low == ground => {}
                None => paint(buf, x, y, " ", low, low),
                Some(high) => paint(buf, x, y, EIGHTHS[split], low, *high),
            }
        }
    }
}

fn paint(buf: &mut Buffer, x: u16, y: u16, letter: &str, fg: Rgb, bg: Rgb) {
    let cell = &mut buf[(x, y)];
    cell.set_symbol(letter);
    cell.fg = Color::from(fg);
    cell.bg = Color::from(bg);
}

/// Two in the width of a cell and four in its height, which are about squares.
const ACROSS: u16 = 2;
const DOWN: u16 = 4;

/// A drawing of any shape. Places are in half rows, which are about as high as a cell is wide.
pub struct Draft {
    area: Rect,
    points: Vec<Option<Rgb>>,
}

impl Draft {
    pub fn new(buf: &Buffer, area: Rect) -> Self {
        let area = area.intersection(buf.area);
        let count = usize::from(area.width * ACROSS) * usize::from(area.height * DOWN);
        Self {
            area,
            points: vec![None; count],
        }
    }

    /// `color` gets the place of a point, from the left and from the top.
    pub fn shape(&mut self, color: impl Fn(f64, f64) -> Option<Rgb>) {
        let wide = usize::from(self.area.width * ACROSS).max(1);
        for (at, point) in self.points.iter_mut().enumerate() {
            let middle = |n: usize| (n as f64 + 0.5) / 2.0;
            if let Some(color) = color(middle(at % wide), middle(at / wide)) {
                *point = Some(color);
            }
        }
    }

    pub fn show(self, buf: &mut Buffer) {
        let wide = usize::from(self.area.width * ACROSS);
        for spot in self.area.positions() {
            let (x, y) = (spot.x - self.area.x, spot.y - self.area.y);
            let ground = ground_of(buf, spot.x, spot.y);
            let points: [Option<Rgb>; 8] = std::array::from_fn(|n| {
                let n = n as u16;
                let (x, y) = (x * ACROSS + n % ACROSS, y * DOWN + n / ACROSS);
                self.points[usize::from(y) * wide + usize::from(x)]
            });
            if points.iter().any(Option::is_some) {
                let (letter, fg, bg) = closest(points.map(|point| point.unwrap_or(ground)));
                paint(buf, spot.x, spot.y, letter, fg, bg);
            }
        }
    }
}

/// One bit for each point of the letter, row by row. Simple letters come first.
const LETTERS: [(&str, u8); 9] = [
    ("▀", 0b0000_1111),
    ("▌", 0b0101_0101),
    ("▂", 0b1100_0000),
    ("▆", 0b1111_1100),
    ("▘", 0b0000_0101),
    ("▝", 0b0000_1010),
    ("▖", 0b0101_0000),
    ("▗", 0b1010_0000),
    ("▞", 0b0101_1010),
];

fn closest(points: [Rgb; 8]) -> (&'static str, Rgb, Rgb) {
    if points.iter().all(|point| *point == points[0]) {
        return (" ", points[0], points[0]);
    }
    let side = |mask: u8| {
        let mut sum = [0_i64; 3];
        for (_, Rgb(r, g, b)) in points
            .iter()
            .enumerate()
            .filter(|(at, _)| mask >> at & 1 == 1)
        {
            sum = [
                sum[0] + i64::from(*r),
                sum[1] + i64::from(*g),
                sum[2] + i64::from(*b),
            ];
        }
        (sum, i64::from(mask.count_ones()))
    };
    // The best letter keeps its two sides the furthest apart.
    let weight = |(sum, n): ([i64; 3], i64)| sum.iter().map(|one| one * one).sum::<i64>() * 24 / n;
    let mut best = (i64::MIN, LETTERS[0]);
    for letter in LETTERS {
        let score = weight(side(letter.1)) + weight(side(!letter.1));
        if score > best.0 {
            best = (score, letter);
        }
    }
    // One of the colors, and not something between them, so that edges stay sharp.
    let color = |mask: u8| {
        let own = || (0..8).filter(|at| mask >> at & 1 == 1).map(|at| points[at]);
        let count = |one: &Rgb| own().filter(|other| other == one).count();
        own().max_by_key(count).unwrap_or(points[0])
    };
    let (letter, mask) = best.1;
    (letter, color(mask), color(!mask))
}

/// The bars of a digit: top, upper right, lower right, bottom, lower left, upper left, and middle.
const BARS: [(char, [bool; 7]); 12] = {
    const O: bool = false;
    const X: bool = true;
    [
        ('0', [X, X, X, X, X, X, O]),
        ('1', [O, X, X, O, O, O, O]),
        ('2', [X, X, O, X, X, O, X]),
        ('3', [X, X, X, X, O, O, X]),
        ('4', [O, X, X, O, O, X, X]),
        ('5', [X, O, X, X, O, X, X]),
        ('6', [X, O, X, X, X, X, X]),
        ('7', [X, X, X, O, O, O, O]),
        ('8', [X, X, X, X, X, X, X]),
        ('9', [X, X, X, X, O, X, X]),
        ('–', [O, O, O, O, O, O, X]),
        ('.', [O, O, O, O, O, O, O]),
    ]
};

/// Large digits with round corners, `rows` high. Returns where they end.
pub fn digits(buf: &mut Buffer, x: u16, y: u16, rows: u16, text: &str, color: Rgb) -> u16 {
    let tall = f64::from(rows * 2);
    // Half cells across and half rows down, because letters for those are exact.
    let (across, down) = if rows <= 3 { (1.5, 1.0) } else { (2.0, 2.0) };
    let wide = ((tall * 1.16).round() / 2.0).max(across * 2.0 + 1.0);
    let gap = 1.0;
    let mut at = 0.0;
    let mut all = Vec::new();
    for letter in text.chars() {
        let Some((_, bars)) = BARS.iter().find(|bars| bars.0 == letter) else {
            continue;
        };
        let own = match letter {
            '.' => across,
            '1' => across + 1.0,
            _ => wide,
        };
        all.push((letter, *bars, at, own));
        at += own + gap;
    }
    let area = Rect::new(x, y, (at - gap).max(0.0).ceil() as u16, rows);
    let mut draft = Draft::new(buf, area);
    draft.shape(|px, py| {
        let own = all
            .iter()
            .find(|one| (one.2..one.2 + one.3).contains(&px))?;
        let (letter, bars, start, wide) = own;
        let x = px - start;
        let is_on = match letter {
            '.' => py >= tall - down,
            // Its flag is at the upper left.
            '1' => x >= wide - across || py < down,
            _ => is_on(bars, (x, py), (*wide, tall), (across, down)),
        };
        is_on.then_some(color)
    });
    draft.show(buf);
    area.right()
}

/// Whether a point of a digit is on one of its bars, which are so thick across and down.
fn is_on(bars: &[bool; 7], at: (f64, f64), size: (f64, f64), thick: (f64, f64)) -> bool {
    let ((x, y), (wide, tall), (across, down)) = (at, size, thick);
    let [
        top,
        right_up,
        right_down,
        bottom,
        left_down,
        left_up,
        middle,
    ] = *bars;
    // The bar in the middle lies a little higher, as in good type.
    let from = ((tall - down) / 2.0).floor();
    let is_upper = y < from + down;
    let is_lower = y >= from;
    let is_left = x < across;
    let is_right = x >= wide - across;
    let is_hit = top && y < down
        || bottom && y >= tall - down
        || middle && is_upper && is_lower
        || is_left && (left_up && is_upper || left_down && is_lower)
        || is_right && (right_up && is_upper || right_down && is_lower);
    // Only where two bars meet at an edge is there a corner to round.
    let meets = match (x < wide / 2.0, y < tall / 2.0) {
        (true, true) => top && left_up,
        (false, true) => top && right_up,
        (true, false) => bottom && left_down,
        (false, false) => bottom && right_down,
    };
    is_hit && !(meets && is_corner(at, size))
}

/// The quarter of a cell in each corner of a shape, without which it looks round.
pub fn is_corner((x, y): (f64, f64), (wide, tall): (f64, f64)) -> bool {
    x.min(wide - x) < 0.5 && y.min(tall - y) < 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::{GROUND, HIGH, fill};

    #[test]
    fn columns_are_as_high_as_they_say() {
        let area = Rect::new(0, 0, 3, 2);
        let mut buf = Buffer::empty(area);
        fill(&mut buf, area, GROUND);
        // Nothing, five eighths, and all of it.
        columns(&mut buf, area, |x, y| {
            (y >= 16 - [0, 5, 16][usize::from(x)]).then_some(HIGH)
        });
        let letters: Vec<&str> = buf.content().iter().map(|cell| cell.symbol()).collect();
        assert_eq!(letters, [" ", " ", " ", " ", "▅", " "]);
        assert_eq!(ground_of(&buf, 2, 0), HIGH);
        assert_eq!(ground_of(&buf, 1, 1), GROUND);
    }

    #[test]
    fn digits_say_where_they_end() {
        let area = Rect::new(0, 0, 40, 5);
        let mut buf = Buffer::empty(area);
        fill(&mut buf, area, GROUND);
        let end = digits(&mut buf, 1, 0, 5, "10.5", HIGH);
        assert!(end > 15 && end < 30, "{end}");
        let is_empty = |x| (0..5).all(|y| ground_of(&buf, x, y) == GROUND);
        assert!(is_empty(end) && is_empty(0));
        // A window that is too small cuts them.
        digits(&mut buf, 38, 3, 5, "88", HIGH);
    }
}
