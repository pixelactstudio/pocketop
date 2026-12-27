//! The sheet of time. Every line on it has the same three places: what it is, what it did over time, and
//! its numbers. The middle one is the same time from the top of the page to its bottom.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::model::Gid;
use crate::paint::*;
use crate::scene::Axis;
use crate::words::width;

#[derive(Debug, Clone, Copy)]
pub struct Sheet {
    pub area: Rect,
    /// Where the words on the left start.
    pub label: u16,
    /// The graphs.
    pub lane: u16,
    pub width: u16,
    /// Where the numbers start and end.
    pub nums: u16,
    pub end: u16,
    /// Where the sheet ends. Below it can be things that have no place in time.
    pub bottom: u16,
}

impl Sheet {
    /// `label` and `nums` are the widths of the words on the left and of the numbers.
    pub fn new(area: Rect, label: u16, nums: u16) -> Self {
        let lane = area.x + label + 2;
        let end = area.right().saturating_sub(1);
        let nums = end.saturating_sub(nums).max(lane);
        Self {
            area,
            label: area.x + 1,
            lane,
            width: nums.saturating_sub(lane + 1),
            nums,
            end,
            bottom: area.bottom(),
        }
    }

    pub fn lane_right(&self) -> u16 {
        self.lane + self.width
    }

    /// How many cells the words on the left have.
    pub fn label_room(&self) -> u16 {
        self.lane.saturating_sub(self.label + 1)
    }

    pub fn nums_room(&self) -> u16 {
        self.end.saturating_sub(self.nums)
    }

    pub fn rows(&self, y: u16, height: u16) -> Rect {
        let height = height.min(self.bottom.saturating_sub(y));
        Rect::new(self.lane, y, self.width, height)
    }

    /// The empty sheet, from this row to the end of the page.
    pub fn lay(&self, buf: &mut Buffer, y: u16) {
        fill(buf, self.rows(y, u16::MAX), SHEET);
    }

    /// The row that a part of the page starts with. Returns where its title ends.
    pub fn band(&self, buf: &mut Buffer, y: u16, title: &str) -> u16 {
        fill(buf, Rect::new(self.area.x, y, self.area.width, 1), BAND);
        bold(buf, self.label, y, self.end - self.label, title, HIGH)
    }

    /// A mark of the scale, right before the graph.
    pub fn mark(&self, buf: &mut Buffer, y: u16, text: &str) {
        right(buf, self.lane - 1, y, text, DIM);
    }

    /// Marks for the largest value and for a quarter of it, which stands at half of the height.
    pub fn scale(&self, buf: &mut Buffer, graph: Rect, top: &str, quarter: &str) {
        self.mark(buf, graph.y, top);
        if graph.height > 2 {
            let half = graph.height / 2;
            self.mark(buf, graph.bottom() - half, quarter);
        }
    }

    /// The words of time over the sheet. The time of the cursor lies on top of them.
    pub fn times(&self, buf: &mut Buffer, axis: &Axis, y: u16, cursor: Option<&str>) {
        let (x, end) = (self.lane, self.lane_right());
        let last = if axis.is_now { 4 } else { 0 };
        let flag = cursor.zip(axis.cursor).map(|(text, at)| {
            let long = width(text) + 2;
            let most = end.saturating_sub(long).max(x);
            let left = (x + at).saturating_sub(long / 2).clamp(x, most);
            (Rect::new(left, y, long, 1), text)
        });
        let is_free = |x: u16, long: u16| {
            flag.as_ref()
                .is_none_or(|(flag, _)| x + long < flag.x || x > flag.right())
        };
        let mut next = x;
        for (at, text) in &axis.ticks {
            let (at, long) = (x + at, width(text));
            if at >= next && at + long + last < end && is_free(at, long) {
                next = put(buf, at, y, long, text, DIM) + 2;
            }
        }
        if axis.is_now && is_free(end.saturating_sub(3), 3) {
            right_bold(buf, end, y, "now", HIGH);
        }
        if let Some((spot, text)) = flag {
            fill(buf, spot, HIGH);
            bold(buf, spot.x + 1, y, spot.width, text, GROUND);
        }
    }

    /// Lines of time where nothing else stands, from this row down, and the line of the cursor over
    /// everything. Comes last.
    pub fn lines(&self, buf: &mut Buffer, axis: &Axis, y: u16) {
        for (at, _) in &axis.ticks {
            let x = self.lane + at;
            for y in y..self.bottom {
                let is_free = |x: u16| buf.cell((x, y)).is_none_or(|cell| !is_word(cell.symbol()));
                let is_empty = buf.cell((x, y)).is_some_and(|cell| cell.symbol() == " ");
                if is_empty && is_free(x + 1) && (*at == 0 || is_free(x - 1)) {
                    dot(buf, x, y, "▏", HAIR);
                }
            }
        }
        let Some(at) = axis.cursor else { return };
        let light = |color: Color, part: f64| match color {
            Color::Rgb(r, g, b) => mix(Rgb(r, g, b), HIGH, part).into(),
            other => other,
        };
        for y in y..self.bottom {
            if let Some(cell) = buf.cell_mut((self.lane + at, y)) {
                cell.fg = light(cell.fg, 0.55);
                cell.bg = light(cell.bg, 0.4);
            }
        }
    }
}

/// Letters and figures. Lines of time leave some air around them.
fn is_word(symbol: &str) -> bool {
    let is_sign = |c: char| matches!(c, ' ' | '▏' | '\u{2500}'..='\u{259f}');
    !symbol.chars().all(is_sign)
}

/// One column of a graph. All heights are parts of the height of the graph.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bar {
    /// From the line of zero to here, it was this program.
    pub own: f64,
    pub who: Option<Gid>,
    /// All of it.
    pub all: f64,
    /// Something larger behind it, such as the highest value of a long time.
    pub behind: f64,
}

/// The colors of a graph.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    /// The ground that it stands on.
    pub ground: Rgb,
    /// The color of a program.
    pub own: &'a dyn Fn(Gid) -> Rgb,
    /// The color of the rest, by its height.
    pub rest: &'a dyn Fn(f64) -> Rgb,
    pub behind: Rgb,
    /// It hangs from the line of zero instead of standing on it.
    pub hangs: bool,
}

pub fn graph(buf: &mut Buffer, area: Rect, bars: &[Option<Bar>], look: Look) {
    let area = area.intersection(buf.area);
    let eighths = |part: f64| {
        let all = f64::from(area.height) * 8.0;
        // Something is never nothing.
        (part.clamp(0.0, 1.0) * all)
            .round()
            .max(f64::from(u8::from(part > 0.0))) as usize
    };
    for (x, bar) in (area.left()..area.right()).zip(bars) {
        let Some(bar) = bar else { continue };
        let own = if bar.own > 0.0 && bar.who.is_some() {
            eighths(bar.own)
        } else {
            0
        };
        let ends = [own, eighths(bar.all).max(own), eighths(bar.behind)];
        for row in 0..area.height {
            let height = (f64::from(row) + 0.6) / f64::from(area.height);
            let own = bar.who.map_or(look.ground, look.own);
            let colors = [
                // A large area of one color is easier on the eyes when it gets deeper to its foot.
                mix(own, look.ground, 0.18 * (1.0 - height)),
                (look.rest)(height),
                look.behind,
                look.ground,
            ];
            let Some((cut, near, far)) = cell(usize::from(row) * 8, ends, colors) else {
                break;
            };
            if look.hangs {
                split(buf, x, area.y + row, 8 - cut, far, near);
            } else {
                split(buf, x, area.bottom() - 1 - row, cut, near, far);
            }
        }
    }
}

/// What one cell shows: how many eighths have the color next to the line of zero, that color, and the
/// other one. A cell has two colors only, so the smallest of three parts gives way. Nothing when the
/// cell is empty.
fn cell(start: usize, ends: [usize; 3], colors: [Rgb; 4]) -> Option<(usize, Rgb, Rgb)> {
    let mut parts = [(0, colors[3]); 4];
    let mut count = 0;
    let mut at = start;
    for (end, color) in ends.into_iter().chain([start + 8]).zip(colors) {
        let end = end.min(start + 8);
        if end > at {
            parts[count] = (end - at, color);
            (at, count) = (end, count + 1);
        }
    }
    if count == 1 && parts[0].1 == colors[3] {
        return None;
    }
    while count > 2 {
        let (least, _) = (0..count).map(|n| (n, parts[n].0)).min_by_key(|n| n.1)?;
        let heir = if least == 0 { 1 } else { least - 1 };
        parts[heir].0 += parts[least].0;
        parts.copy_within(least + 1..count, least);
        count -= 1;
    }
    Some(match count {
        1 => (8, parts[0].1, parts[0].1),
        _ => (parts[0].0, parts[0].1, parts[1].1),
    })
}

/// Writes who it was into the graph itself, wherever one program fills the row next to the line of zero
/// for long enough.
pub fn names<'a>(
    buf: &mut Buffer,
    row: Rect,
    height: u16,
    bars: &[Option<Bar>],
    name: impl Fn(Gid) -> &'a str,
) {
    let full = |bar: &Option<Bar>| {
        let bar = bar.as_ref()?;
        bar.who
            .filter(|_| bar.own * f64::from(height) >= 0.94 && bar.own > 0.0)
    };
    let mut x = row.x;
    for run in bars.chunk_by(|a, b| full(a) == full(b)) {
        let spot = Rect::new(x, row.y, run.len() as u16, 1);
        if let Some(id) = full(&run[0]) {
            write_in(buf, spot, name(id));
        }
        x += spot.width;
    }
}

/// A word on a long color comes again after so many cells.
const AGAIN: u16 = 48;

/// Puts a word on the color that is there, if it fits.
pub fn write_in(buf: &mut Buffer, spot: Rect, text: &str) {
    let long = width(text);
    for x in (spot.x + 1..=spot.right().saturating_sub(long)).step_by(AGAIN.into()) {
        let Some(Color::Rgb(r, g, b)) = buf.cell((x, spot.y)).map(|cell| cell.fg) else {
            return;
        };
        let color = Rgb(r, g, b);
        ground(buf, Rect::new(x, spot.y, long, 1), color);
        bold(buf, x, spot.y, long, text, on(color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Rgb = Rgb(1, 0, 0);
    const B: Rgb = Rgb(2, 0, 0);
    const C: Rgb = Rgb(3, 0, 0);
    const NONE: Rgb = Rgb(4, 0, 0);

    #[test]
    fn a_cell_shows_its_two_largest_parts() {
        let one = |ends| cell(8, ends, [A, B, C, NONE]);
        assert_eq!(one([0, 0, 0]), None);
        assert_eq!(one([4, 8, 8]), None, "it ends below this cell");
        assert_eq!(one([16, 20, 0]), Some((8, A, A)));
        assert_eq!(one([0, 11, 0]), Some((3, B, NONE)));
        assert_eq!(one([12, 24, 0]), Some((4, A, B)));
        // One eighth of A, five of B, two of nothing.
        assert_eq!(one([9, 14, 0]), Some((6, B, NONE)));
        // Six of A, one of B, one of nothing.
        let (cut, near, far) = one([14, 15, 0]).unwrap();
        assert_eq!((cut, near, far), (7, A, NONE));
    }

    #[test]
    fn places_never_overlap() {
        for width in 0..300 {
            let sheet = Sheet::new(Rect::new(0, 0, width, 9), 18, 32);
            assert!(sheet.lane_right() <= sheet.nums.max(sheet.lane), "{width}");
        }
    }
}
