//! The one layout of all pages: a lead over the full width, and equal cards as its companions.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::paint::{PANEL, fill, put};

/// Cells between the edge of a card and its text.
const PAD: u16 = 2;

/// The part of a card that has text and graphs in it.
pub fn inside(area: Rect) -> Rect {
    Rect {
        x: area.x + PAD,
        width: area.width.saturating_sub(PAD * 2),
        ..area
    }
}

/// Equal widths beside each other. Cells that are left over go to the gaps, the outer ones first.
pub fn split(area: Rect, count: u16) -> Vec<Rect> {
    let count = count.max(1);
    let gaps = count - 1;
    let width = area.width.saturating_sub(gaps * 2) / count;
    let spare = area.width - width * count;
    let card = |n: u16| {
        // Each gap ends where an even share of the spare cells ends.
        let before = (u32::from(spare) * u32::from(n)).div_ceil(u32::from(gaps.max(1)));
        Rect {
            x: area.x + width * n + before as u16,
            width,
            ..area
        }
    };
    (0..count).map(card).collect()
}

/// Puts panels below each other. When there is room, a surface has half a row of air above and
/// below its content, and the gap between two of them is as high as the one beside them is wide.
pub struct Stack {
    area: Rect,
    y: u16,
    pub airy: bool,
}

impl Stack {
    pub fn new(area: Rect, airy: bool) -> Self {
        Self {
            area,
            y: area.y,
            airy,
        }
    }

    /// Rows that `count` panels need besides their content.
    pub fn extra(count: u16, airy: bool) -> u16 {
        if airy {
            count * 2
        } else {
            count.saturating_sub(1)
        }
    }

    pub fn width(&self) -> u16 {
        self.area.width
    }

    /// Rows for the content of the next panel, if it is the last one.
    pub fn left(&self) -> u16 {
        let air = if self.airy { 2 } else { 0 };
        self.area.bottom().saturating_sub(self.y + air)
    }

    /// Draws one surface over the full width, and returns the rows for its content.
    pub fn panel(&mut self, buf: &mut Buffer, rows: u16) -> Rect {
        let row = self.take(rows);
        self.surface(buf, row)
    }

    /// Equal surfaces beside each other.
    pub fn cards(&mut self, buf: &mut Buffer, rows: u16, count: u16) -> Vec<Rect> {
        let row = self.take(rows);
        let cards = split(row, count).into_iter();
        cards.map(|card| self.surface(buf, card)).collect()
    }

    /// One narrow surface and a wide one, in the places of three equal cards.
    pub fn aside(&mut self, buf: &mut Buffer, rows: u16) -> [Rect; 2] {
        let row = self.take(rows);
        let cards = split(row, 3);
        let wide = Rect {
            width: row.right() - cards[1].x,
            ..cards[1]
        };
        [cards[0], wide].map(|card| self.surface(buf, card))
    }

    fn take(&mut self, rows: u16) -> Rect {
        let height = rows.min(self.left());
        let air = u16::from(self.airy);
        let y = self.y + air;
        self.y += height + air * 2 + u16::from(!self.airy);
        Rect {
            y,
            height,
            ..self.area
        }
    }

    fn surface(&self, buf: &mut Buffer, content: Rect) -> Rect {
        fill(buf, content, PANEL);
        if self.airy && content.height > 0 {
            for x in content.left()..content.right() {
                put(buf, x, content.y.saturating_sub(1), 1, "▄", PANEL);
                put(buf, x, content.bottom(), 1, "▀", PANEL);
            }
        }
        content
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_equal_and_reach_both_edges() {
        for (width, count) in [
            (109, 3),
            (216, 3),
            (216, 4),
            (134, 3),
            (134, 4),
            (78, 3),
            (216, 2),
            (50, 1),
        ] {
            let cards = split(Rect::new(2, 0, width, 5), count);
            assert!(cards.iter().all(|card| card.width == cards[0].width));
            let ends = (cards[0].x, cards[cards.len() - 1].right());
            assert_eq!(ends, (2, 2 + width));
            let gaps: Vec<u16> = cards
                .windows(2)
                .map(|two| two[1].x - two[0].right())
                .collect();
            assert!(gaps.iter().all(|gap| (2..=4).contains(gap)), "{gaps:?}");
        }
    }
}
