//! The one layout of all pages: panels on a dark ground, and in every panel what it is on the left, what
//! it did in the middle, and the readings on the right.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::paint::*;

/// From this width on, the panels stand in two columns.
const WIDE: u16 = 160;

/// The three parts of a panel. They are the same in every panel of the same width, so all graphs below
/// each other share one time.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub x: u16,
    /// Cells for what it is.
    pub left: u16,
    pub chart: u16,
    /// Cells of the graph.
    pub width: u16,
    /// Where the readings start. There are none when this is the end.
    pub right: u16,
    pub end: u16,
}

/// Cells of air at both sides of a panel. In a small window every cell counts.
pub fn pad(panel: Rect) -> u16 {
    match panel.width {
        0..44 | 64..84 => 1,
        _ => 2,
    }
}

impl Grid {
    pub fn new(panel: Rect) -> Self {
        let pad = pad(panel);
        let (left, scale, right) = match panel.width {
            0..44 => (9, 0, 0),
            44..64 => (10, 5, 12),
            64..125 => (19, 5, 18),
            125..140 => (24, 6, 22),
            _ => (26, 6, 24),
        };
        let (x, end) = (panel.x + pad, panel.right().saturating_sub(pad));
        let chart = x + left + scale + 1;
        let right = end - right;
        let gap = u16::from(right < end) * pad.max(1);
        Self {
            x,
            left,
            chart,
            width: right.saturating_sub(gap + chart),
            right,
            end,
        }
    }

    pub fn graph(&self, area: Rect) -> Rect {
        Rect {
            x: self.chart,
            width: self.width,
            ..area
        }
    }
}

/// How the panels of a page stand.
#[derive(Clone, Copy)]
pub struct Air {
    /// Half a row of air above and below what is in a panel, when the window is high.
    is_airy: bool,
}

impl Air {
    pub fn new(body: Rect) -> Self {
        Self {
            is_airy: body.height >= 54,
        }
    }

    /// Rows that a panel needs besides its own.
    pub fn around(self) -> u16 {
        if self.is_airy { 2 } else { 1 }
    }
}

/// What a panel asks for.
#[derive(Clone, Copy)]
pub struct Want {
    pub least: u16,
    /// More rows than these only when nobody else can use them. The same as `least` for a list that is
    /// complete then.
    pub most: u16,
    /// How fast it grows. Never beyond `most` with 0.
    pub share: u16,
    /// Who goes first when there is no room. The panels with 0 stay.
    pub rank: u8,
}

/// Panels below each other, so that they fill their place without a hole.
pub struct Stack {
    area: Rect,
    y: u16,
    air: Air,
    rows: std::vec::IntoIter<u16>,
}

impl Stack {
    pub fn new(area: Rect, air: Air, wants: &[Want]) -> Self {
        // The last panel has no gap below it.
        let room = area.height + u16::from(!air.is_airy);
        let rows = divide(room, air.around(), wants);
        Self {
            area,
            y: area.y,
            air,
            rows: rows.into_iter(),
        }
    }

    /// The surface of the next panel. Returns the place for what is in it, or nothing when there was no
    /// room for it.
    pub fn next(&mut self, buf: &mut Buffer) -> Option<Rect> {
        let height = self.rows.next().filter(|rows| *rows > 0)?;
        let half = u16::from(self.air.is_airy);
        let panel = Rect {
            y: self.y + half,
            height,
            ..self.area
        };
        self.y += height + self.air.around();
        surface(buf, panel, self.air.is_airy);
        Some(panel)
    }
}

/// The rows of each panel, with 0 for one that found no room.
fn divide(room: u16, around: u16, wants: &[Want]) -> Vec<u16> {
    let mut rows: Vec<u16> = wants.iter().map(|want| want.least).collect();
    let used = |rows: &[u16]| -> u16 {
        let there = rows.iter().filter(|rows| **rows > 0);
        there.map(|rows| rows + around).sum()
    };
    while used(&rows) > room {
        let there = (0..wants.len()).filter(|n| rows[*n] > 0 && wants[*n].rank > 0);
        let Some(first) = there.max_by_key(|n| wants[*n].rank) else {
            break;
        };
        rows[first] = 0;
    }
    // What does not fit even so is cut at the end.
    while used(&rows) > room {
        let Some(largest) = (0..rows.len()).max_by_key(|n| rows[*n]) else {
            break;
        };
        rows[largest] -= 1;
        if rows[largest] == 0 {
            break;
        }
    }
    let mut left = room.saturating_sub(used(&rows));
    for is_last_resort in [false, true] {
        while left > 0 {
            // The one that has grown the least for its share.
            let can_grow = |n: &usize| {
                let want = &wants[*n];
                rows[*n] > 0 && want.share > 0 && (is_last_resort || rows[*n] < want.most)
            };
            let grown = |n: &usize| {
                u32::from(rows[*n].saturating_sub(wants[*n].least)) * 1000
                    / u32::from(wants[*n].share)
            };
            let Some(next) = (0..rows.len()).filter(can_grow).min_by_key(grown) else {
                break;
            };
            rows[next] += 1;
            left -= 1;
        }
    }
    rows
}

pub fn surface(buf: &mut Buffer, panel: Rect, is_airy: bool) {
    fill(buf, panel, PANEL);
    if is_airy {
        for x in panel.left()..panel.right() {
            dot(buf, x, panel.y.saturating_sub(1), "▄", PANEL);
            dot(buf, x, panel.bottom(), "▀", PANEL);
        }
    }
}

/// Two columns of 3 to 2 on a full screen: what leads, and beside it the parts of the machine. The gap
/// looks as wide as one row.
pub fn columns(body: Rect) -> Option<[Rect; 2]> {
    if body.width < WIDE {
        return None;
    }
    let first = (body.width - 2) * 3 / 5;
    Some([
        Rect {
            width: first,
            ..body
        },
        Rect {
            x: body.x + first + 2,
            width: body.width - first - 2,
            ..body
        },
    ])
}

/// Two panels of the same width beside each other.
pub fn halves(area: Rect) -> [Rect; 2] {
    let width = area.width.saturating_sub(2) / 2;
    [
        Rect { width, ..area },
        Rect {
            x: area.right() - width,
            width,
            ..area
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(least: u16, most: u16, share: u16, rank: u8) -> Want {
        Want {
            least,
            most,
            share,
            rank,
        }
    }

    #[test]
    fn panels_fill_their_place() {
        let wants = [want(4, 10, 2, 0), want(2, 5, 1, 0), want(3, 3, 0, 1)];
        for room in 12..60 {
            let rows = divide(room, 1, &wants);
            assert_eq!(rows.iter().sum::<u16>() + 3, room, "{rows:?}");
            assert_eq!(rows[2], 3);
        }
        assert_eq!(
            divide(17, 1, &wants),
            [7, 4, 3],
            "in the ratio of the shares"
        );
    }

    #[test]
    fn the_least_important_goes_first() {
        let wants = [want(4, 9, 1, 0), want(4, 4, 0, 1), want(4, 4, 0, 2)];
        assert_eq!(divide(12, 1, &wants), [6, 4, 0]);
        assert_eq!(divide(7, 1, &wants), [6, 0, 0]);
        assert_eq!(divide(3, 1, &wants), [2, 0, 0], "and the last one is cut");
        assert_eq!(divide(0, 1, &wants), [0, 0, 0]);
    }

    #[test]
    fn no_width_is_too_small() {
        for width in 0..320 {
            let panel = Rect::new(3, 0, width, 5);
            if width >= 36 {
                let grid = Grid::new(panel);
                assert!(grid.chart + grid.width <= grid.right && grid.right <= grid.end);
                assert!(grid.width >= 10, "{width}: {grid:?}");
            }
            let [a, b] = halves(panel);
            assert_eq!(a.width, b.width);
        }
    }
}
