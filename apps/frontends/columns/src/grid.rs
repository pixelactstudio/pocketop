//! The one layout of all pages: a column for names, then one column for each resource, with rules
//! between them from the top of the screen to its end.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::model::{CPU, DOWN, Field, MEMORY, READ, UP, Use, WRITE};
use crate::paint::*;
use crate::words::width;

/// What a column is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum What {
    Cpu,
    Memory,
    Disk,
    Network,
}

pub const ALL: [What; 4] = [What::Cpu, What::Memory, What::Disk, What::Network];

impl What {
    pub fn title(self) -> &'static str {
        ["CPU", "MEMORY", "DISK", "NETWORK"][self as usize]
    }

    /// What stands above the line of zero, and what below it.
    pub fn fields(self) -> &'static [Field] {
        match self {
            Self::Cpu => &[CPU],
            Self::Memory => &[MEMORY],
            Self::Disk => &[READ, WRITE],
            Self::Network => &[DOWN, UP],
        }
    }

    pub fn words(self) -> &'static [&'static str] {
        match self {
            Self::Cpu => &["cpu"],
            Self::Memory => &["memory"],
            Self::Disk => &["read", "write"],
            Self::Network => &["down", "up"],
        }
    }

    pub fn sum(self, used: &Use) -> f64 {
        self.fields().iter().map(|field| used[*field]).sum()
    }

    /// Whether programs have a graph of it. Of disk and network they have only numbers.
    pub fn has_lanes(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Column {
    pub what: What,
    pub x: u16,
    pub width: u16,
    /// The cells for a graph. What is right of them is for numbers. None in a column that only has
    /// numbers.
    pub lane: u16,
}

impl Column {
    pub fn right(&self) -> u16 {
        self.x + self.width
    }

    pub fn is_wide(&self) -> bool {
        self.lane > 0
    }

    /// A part of the column.
    pub fn area(&self, y: u16, height: u16) -> Rect {
        Rect::new(self.x, y, self.width, height)
    }
}

/// How the width of a page is divided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// All four with graphs.
    Full,
    /// Two with graphs, two with numbers. True when disk and network are the ones with graphs.
    Front(bool),
    /// Most of the width is for words about the rows.
    Words,
}

#[derive(Debug, Clone)]
pub struct Grid {
    pub area: Rect,
    /// The first column, without the mark of a color at its edge.
    pub x: u16,
    pub names: u16,
    pub columns: [Column; 4],
    pub shape: Shape,
    /// Cells between two columns, with the rule in them.
    gap: u16,
}

/// Cells for a number and air before it.
fn gutter(lane: u16) -> u16 {
    if lane >= 30 { 7 } else { 6 }
}

impl Grid {
    /// For the live page and the past. `is_turned` brings disk and network to the front.
    pub fn new(area: Rect, is_turned: bool) -> Self {
        let gap = if area.width >= 100 { 3 } else { 2 };
        let names = match area.width {
            0..90 => 16,
            90..130 => 19,
            130..180 => 24,
            _ => (area.width * 15 / 100).min(38),
        };
        let left = area.width - 1 - names - gap * 4 - 1;
        if left / 4 >= 27 {
            return Self::of(area, gap, [left / 4; 4], Shape::Full);
        }
        let narrow = if area.width >= 100 { 13 } else { 9 };
        let wide = (left - narrow * 2) / 2;
        let widths = if is_turned {
            [narrow, narrow, wide, wide]
        } else {
            [wide, wide, narrow, narrow]
        };
        Self::of(area, gap, widths, Shape::Front(is_turned))
    }

    /// For lists of things with many words: the resources are at the end.
    pub fn words(area: Rect) -> Self {
        let (gap, wide, narrow) = match area.width {
            0..100 => (2, 11, 5),
            100..150 => (3, 18, 7),
            150..200 => (3, 24, 12),
            _ => (3, 27, 27),
        };
        Self::of(area, gap, [wide, wide, narrow, narrow], Shape::Words)
    }

    fn of(area: Rect, gap: u16, widths: [u16; 4], shape: Shape) -> Self {
        // What the division leaves over goes to the names, so that the right edge is straight.
        let names = (area.width - 2).saturating_sub(widths.iter().sum::<u16>() + gap * 4);
        let most = widths.into_iter().max().unwrap_or(0);
        let mut x = area.x + 1 + names;
        let columns = std::array::from_fn(|n| {
            x += gap;
            let width = widths[n];
            let column = Column {
                what: ALL[n],
                x,
                width,
                lane: if width == most && width > 8 {
                    width - gutter(width)
                } else {
                    0
                },
            };
            x += width;
            column
        });
        Self {
            area,
            x: area.x + 1,
            names,
            columns,
            shape,
            gap,
        }
    }

    /// The width of all graphs.
    pub fn lane(&self) -> u16 {
        self.columns.iter().map(|one| one.lane).max().unwrap_or(0)
    }

    /// Where the names end.
    pub fn end(&self) -> u16 {
        self.x + self.names
    }

    pub fn right(&self) -> u16 {
        self.columns[3].right()
    }

    fn rule(&self, column: &Column) -> u16 {
        column.x - self.gap.div_ceil(2)
    }

    /// The rules between the columns, over what is there.
    pub fn rules(&self, buf: &mut Buffer, top: u16, bottom: u16) {
        for column in &self.columns {
            rule(buf, self.rule(column), top, bottom);
        }
    }

    /// The first row of a part of the table.
    pub fn head(&self, buf: &mut Buffer, y: u16, color: Rgb) {
        fill(buf, Rect::new(self.area.x, y, self.area.width, 1), color);
        self.rules(buf, y, y + 1);
    }

    /// The same for a part of one column.
    pub fn head_of(&self, buf: &mut Buffer, column: &Column, y: u16, color: Rgb) {
        let x = self.rule(column);
        fill(buf, Rect::new(x, y, self.outer(column) - x, 1), color);
        rule(buf, x, y, y + 1);
    }

    /// Where the next rule stands, or the edge of the screen.
    fn outer(&self, column: &Column) -> u16 {
        let next = self.columns.iter().find(|one| one.x > column.x);
        next.map_or(self.area.right(), |next| self.rule(next))
    }
}

/// From this height on, short lists get higher rows, and pages show more.
pub const TALL: u16 = 60;

/// Divides rows between lists that want so many. A short one gets all it wants, and the longer ones share
/// what is left.
pub fn share(rows: u16, wants: &[usize]) -> Vec<u16> {
    let mut order: Vec<usize> = (0..wants.len()).collect();
    order.sort_by_key(|at| wants[*at]);
    let mut all = vec![0; wants.len()];
    let mut left = usize::from(rows);
    for (n, at) in order.into_iter().enumerate() {
        let own = wants[at].min(left / (wants.len() - n));
        all[at] = own as u16;
        left -= own;
    }
    all
}

/// How many columns of short things a wide page has, when each needs `least` cells.
pub fn columns(width: u16, count: usize, least: u16) -> u16 {
    let most = if width >= 160 { width / least } else { 1 };
    most.min(count.div_ceil(4) as u16).max(1)
}

/// Cells for one sentence of a list in columns, with `other` cells before it. The longest one sets it, but a
/// very long one is cut.
pub fn least<'a>(sentences: impl Iterator<Item = &'a str>, other: u16) -> u16 {
    sentences.map(width).max().unwrap_or(0).clamp(28, 76) + other
}

/// Places for many short things in columns of equal width, filled from top to bottom, with rules between
/// them. As many as fit.
pub fn tiles(buf: &mut Buffer, area: Rect, count: usize, least: u16) -> Vec<Rect> {
    let per = columns(area.width, count, least);
    let rows = count.div_ceil(per.into()).min(area.height.into());
    let wide = area.width / per;
    for n in 1..per {
        let x = area.x + n * wide;
        rule(buf, x - 1, area.y, area.y + rows as u16);
    }
    let place = |n: usize| {
        let (column, row) = ((n / rows) as u16, (n % rows) as u16);
        Rect::new(area.x + column * wide, area.y + row, wide - 1, 1)
    };
    (0..count.min(rows * usize::from(per))).map(place).collect()
}

pub fn rule(buf: &mut Buffer, x: u16, top: u16, bottom: u16) {
    for y in top..bottom {
        dot(buf, x, y, "│", RULE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fill_every_window() {
        for width in crate::shell::LEAST.0..320 {
            let area = Rect::new(0, 0, width, 50);
            for grid in [
                Grid::new(area, false),
                Grid::new(area, true),
                Grid::words(area),
            ] {
                assert_eq!(grid.right(), width - 1, "{width}");
                assert!(grid.names >= 15 && grid.lane() >= 5, "{width}: {grid:?}");
                let lanes = grid.columns.iter().filter(|one| one.is_wide());
                assert!(lanes.count() >= 2, "{width}");
            }
        }
    }

    #[test]
    fn lists_share_rows() {
        assert_eq!(share(16, &[6, 200]), [6, 10]);
        assert_eq!(share(16, &[200, 200]), [8, 8]);
        assert_eq!(share(20, &[3, 2, 4]), [3, 2, 4]);
        assert_eq!(share(1, &[3, 2]), [1, 0]);
    }

    #[test]
    fn a_small_window_has_two_columns_in_front() {
        let area = Rect::new(0, 0, 113, 50);
        let wide = |turned| Grid::new(area, turned).columns.map(|one| one.is_wide());
        assert_eq!(wide(false), [true, true, false, false]);
        assert_eq!(wide(true), [false, false, true, true]);
        assert_eq!(Grid::new(Rect::new(0, 0, 220, 74), true).shape, Shape::Full);
    }
}
