//! The surface of a tile and of a page, in the color of what it shows.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::Page;
use crate::paint::{BLACK, GROUND, HIGH, Rgb, bold, fill, ground_of, mix, put, right, width};
use crate::shell::Size;

/// The colors of one part of the machine.
#[derive(Debug, Clone, Copy)]
pub struct Tone {
    /// The surface, at its top and at its bottom.
    pub top: Rgb,
    pub bottom: Rgb,
    /// The picture.
    pub main: Rgb,
    /// Words.
    pub light: Rgb,
}

const fn tone(top: Rgb, bottom: Rgb, main: Rgb, light: Rgb) -> Tone {
    Tone {
        top,
        bottom,
        main,
        light,
    }
}

const VIOLET: Tone = tone(
    Rgb(52, 38, 124),
    Rgb(33, 24, 84),
    Rgb(158, 134, 255),
    Rgb(216, 208, 255),
);
const BLUE: Tone = tone(
    Rgb(14, 46, 92),
    Rgb(9, 32, 68),
    Rgb(58, 146, 255),
    Rgb(192, 222, 255),
);
const PINK: Tone = tone(
    Rgb(92, 26, 82),
    Rgb(60, 16, 56),
    Rgb(250, 112, 210),
    Rgb(255, 208, 241),
);
const TEAL: Tone = tone(
    Rgb(5, 68, 65),
    Rgb(4, 46, 48),
    Rgb(44, 222, 188),
    Rgb(184, 246, 231),
);
const LIME: Tone = tone(
    Rgb(52, 66, 16),
    Rgb(36, 46, 10),
    Rgb(184, 232, 66),
    Rgb(228, 244, 180),
);
const YELLOW: Tone = tone(
    Rgb(76, 63, 16),
    Rgb(52, 43, 11),
    Rgb(255, 220, 74),
    Rgb(255, 241, 186),
);
const GREEN: Tone = tone(
    Rgb(22, 60, 44),
    Rgb(14, 42, 32),
    Rgb(104, 214, 150),
    Rgb(200, 240, 216),
);
const CYAN: Tone = tone(
    Rgb(12, 58, 80),
    Rgb(8, 40, 57),
    Rgb(76, 198, 240),
    Rgb(190, 233, 250),
);
const MAUVE: Tone = tone(
    Rgb(64, 42, 82),
    Rgb(44, 29, 58),
    Rgb(200, 158, 240),
    Rgb(234, 216, 250),
);
const SLATE: Tone = tone(
    Rgb(33, 36, 52),
    Rgb(25, 27, 40),
    Rgb(152, 164, 204),
    Rgb(205, 211, 229),
);
/// A tile that needs a person.
const RED: Tone = tone(
    Rgb(116, 26, 28),
    Rgb(78, 16, 22),
    Rgb(255, 98, 82),
    Rgb(255, 216, 208),
);

impl Tone {
    pub const NEUTRAL: Self = SLATE;
    pub const TROUBLE: Self = RED;

    pub fn of(page: Page) -> Self {
        match page {
            Page::Processor => VIOLET,
            Page::Memory => BLUE,
            Page::Storage => PINK,
            Page::Network => TEAL,
            Page::Graphics | Page::Battery => LIME,
            Page::Heat => YELLOW,
            Page::Services => GREEN,
            Page::Containers => CYAN,
            Page::Ports => MAUVE,
            _ => SLATE,
        }
    }

    /// For the page of one program, in its color.
    pub fn from(color: Rgb) -> Self {
        Self {
            top: mix(color, Rgb(14, 15, 24), 0.7),
            bottom: mix(color, Rgb(12, 13, 20), 0.8),
            main: color,
            light: mix(color, HIGH, 0.68),
        }
    }

    /// Words that explain.
    pub fn dim(self) -> Rgb {
        mix(self.light, self.top, 0.3)
    }

    /// The other one of two pictures on the same tile, such as written beside read.
    pub fn second(self) -> Rgb {
        mix(self.main, self.light, 0.68)
    }

    /// The ground of a graph, so that one sees how high it could go.
    pub fn well(self) -> Rgb {
        mix(self.bottom, BLACK, 0.42)
    }

    /// The part of a picture that is empty.
    pub fn empty(self) -> Rgb {
        mix(self.bottom, self.main, 0.2)
    }

    /// Controls, and the row that is picked.
    pub fn raised(self) -> Rgb {
        mix(self.top, self.main, 0.3)
    }

    /// A line of the scale in a graph.
    pub fn line(self) -> Rgb {
        mix(self.well(), self.light, 0.16)
    }

    /// The page behind the tiles that a tile opens into.
    pub fn page(self) -> Rgb {
        mix(self.bottom, GROUND, 0.62)
    }
}

/// A surface with round corners.
pub fn surface(buf: &mut Buffer, area: Rect, tone: Tone) {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    let under = ground_of(buf, area.x, area.y);
    for y in area.y..area.bottom() {
        let part = f64::from(y - area.y) / f64::from(area.height.max(2) - 1);
        let row = Rect {
            y,
            height: 1,
            ..area
        };
        fill(buf, row, mix(tone.top, tone.bottom, part));
    }
    round(buf, area, under);
}

/// Cuts the corners off, down to what is under the surface.
pub fn round(buf: &mut Buffer, area: Rect, under: Rgb) {
    let area = area.intersection(buf.area);
    if area.width < 4 || area.height < 2 {
        return;
    }
    let (left, right) = (area.x, area.right() - 1);
    let (top, bottom) = (area.y, area.bottom() - 1);
    for (x, y, letter, beside) in [
        (left, top, "▟", left + 1),
        (right, top, "▙", right - 1),
        (left, bottom, "▜", left + 1),
        (right, bottom, "▛", right - 1),
    ] {
        let own = ground_of(buf, beside, y);
        buf[(x, y)].set_symbol(letter);
        buf[(x, y)].set_fg(own.into()).set_bg(under.into());
    }
}

/// A line around the chosen tile, in the space between tiles.
pub fn ring(buf: &mut Buffer, area: Rect) {
    let all = buf.area;
    let mut line = |x: u16, y: u16, letter: &str| {
        if all.contains((x, y).into()) {
            buf[(x, y)].set_symbol(letter).set_fg(HIGH.into());
        }
    };
    for x in area.x..area.right() {
        if area.y > 0 {
            line(x, area.y - 1, "▁");
        }
        line(x, area.bottom(), "▔");
    }
    for y in area.y..area.bottom() {
        if area.x > 0 {
            line(area.x - 1, y, "▕");
        }
        line(area.right(), y, "▏");
    }
}

/// The part of a tile for words and pictures.
pub fn inside(area: Rect) -> Rect {
    let x = match area.width {
        ..24 => 1,
        24..64 => 2,
        _ => 3,
    };
    let y = u16::from(area.height >= 9);
    Rect {
        x: area.x + x.min(area.width),
        y: area.y + y,
        width: area.width.saturating_sub(2 * x),
        height: area.height.saturating_sub(2 * y),
    }
}

/// The same on an opened page, where also low surfaces have a free row above and below.
pub fn inner(area: Rect, size: Size) -> Rect {
    let (x, y) = match size {
        Size::Tiny => (1, 0),
        _ if area.width < 64 => (2, 1),
        _ => (3, 1),
    };
    Rect {
        x: area.x + x.min(area.width),
        y: area.y + y.min(area.height),
        width: area.width.saturating_sub(2 * x),
        height: area.height.saturating_sub(2 * y),
    }
}

/// Cuts rows off the top of an area.
pub fn below(area: Rect, rows: u16) -> Rect {
    let rows = rows.min(area.height);
    Rect {
        y: area.y + rows,
        height: area.height - rows,
        ..area
    }
}

/// The first rows of an area.
pub fn above(area: Rect, rows: u16) -> Rect {
    Rect {
        height: rows.min(area.height),
        ..area
    }
}

/// Two areas beside each other with some room between them. The first one is this wide.
pub fn beside(area: Rect, wide: u16, gap: u16) -> (Rect, Rect) {
    let wide = wide.min(area.width);
    let start = (wide + gap).min(area.width);
    (
        Rect {
            width: wide,
            ..area
        },
        Rect {
            x: area.x + start,
            width: area.width - start,
            ..area
        },
    )
}

/// Parts of a width or height with room between them, in this ratio. They fill it exactly.
pub fn shares(all: u16, gap: u16, ratio: &[u16]) -> Vec<(u16, u16)> {
    let sum: u32 = ratio.iter().map(|one| u32::from(*one)).sum();
    let gaps = gap * (ratio.len().max(1) as u16 - 1);
    let room = u32::from(all.saturating_sub(gaps));
    let edge = |upto: u32| (room * upto / sum.max(1)) as u16;
    let mut done = 0;
    let mut parts = Vec::new();
    for (at, one) in ratio.iter().enumerate() {
        let start = edge(done);
        done += u32::from(*one);
        parts.push((start + gap * at as u16, edge(done) - start));
    }
    parts
}

/// Several areas beside each other.
pub fn across(area: Rect, gap: u16, ratio: &[u16]) -> Vec<Rect> {
    let place = |(start, width)| Rect {
        x: area.x + start,
        width,
        ..area
    };
    shares(area.width, gap, ratio)
        .into_iter()
        .map(place)
        .collect()
}

/// Several areas below each other.
pub fn down(area: Rect, gap: u16, ratio: &[u16]) -> Vec<Rect> {
    let place = |(start, height)| Rect {
        y: area.y + start,
        height,
        ..area
    };
    shares(area.height, gap, ratio)
        .into_iter()
        .map(place)
        .collect()
}

/// A word and its value, one pair in each row. Returns the row after the last one.
pub fn facts(buf: &mut Buffer, area: Rect, tone: Tone, all: &[(String, String, Rgb)]) -> u16 {
    // Words and their values belong together, so they do not stand far apart.
    let area = Rect {
        width: area.width.min(34),
        ..area
    };
    let mut y = area.y;
    for (word, value, color) in all.iter().take(usize::from(area.height)) {
        let long = width(value).min(area.width);
        put(
            buf,
            area.x,
            y,
            area.width.saturating_sub(long + 1),
            word,
            tone.dim(),
        );
        right(buf, area.right(), y, value, *color);
        y += 1;
    }
    y
}

/// The name of a section on a tile, and what it says about itself.
pub fn section(buf: &mut Buffer, area: Rect, tone: Tone, name: &str, note: &str) {
    if area.height == 0 {
        return;
    }
    let x = bold(buf, area.x, area.y, area.width, name, tone.light) + 2;
    put(
        buf,
        x,
        area.y,
        area.right().saturating_sub(x),
        note,
        tone.dim(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_fill_the_whole() {
        for all in [10, 47, 109, 216] {
            for ratio in [&[1, 1][..], &[5, 3, 2], &[7]] {
                let parts = shares(all, 2, ratio);
                let last = parts[parts.len() - 1];
                assert_eq!(last.0 + last.1, all, "{ratio:?} in {all}");
                for two in parts.windows(2) {
                    assert_eq!(two[0].0 + two[0].1 + 2, two[1].0);
                }
            }
        }
        assert_eq!(shares(1, 2, &[1, 1, 1]).len(), 3);
    }
}
