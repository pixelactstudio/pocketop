//! Colors, words on the screen, and the small things that everything is drawn with.

use kit::Trouble;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::words::{fit, width};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<Rgb> for Color {
    fn from(color: Rgb) -> Self {
        Self::Rgb(color.0, color.1, color.2)
    }
}

/// The stage without light.
pub const GROUND: Rgb = Rgb(9, 10, 16);
/// Below the list at the side.
pub const SIDE: Rgb = Rgb(20, 22, 32);
/// Titles, large numbers, and what counts now.
pub const HIGH: Rgb = Rgb(246, 248, 253);
pub const TEXT: Rgb = Rgb(206, 212, 228);
/// Words that explain. Still easy to read on every surface.
pub const DIM: Rgb = Rgb(156, 164, 190);
/// Lines and marks that are no words.
pub const FAINT: Rgb = Rgb(74, 82, 110);
/// Words on light colors.
const INK: Rgb = Rgb(6, 8, 14);
/// Only for trouble.
pub const WARN: Rgb = Rgb(255, 166, 62);
pub const BAD: Rgb = Rgb(255, 88, 78);

/// Programs. None is close to the colors of trouble. The last ones are for programs that come later, or
/// that ran in the past.
pub const HUES: [Rgb; 14] = [
    Rgb(72, 142, 255),
    Rgb(238, 88, 176),
    Rgb(38, 184, 116),
    Rgb(150, 98, 248),
    Rgb(204, 218, 84),
    Rgb(72, 212, 232),
    Rgb(226, 178, 255),
    Rgb(24, 142, 150),
    Rgb(152, 236, 192),
    Rgb(218, 202, 156),
    Rgb(122, 204, 58),
    Rgb(206, 84, 222),
    Rgb(176, 212, 255),
    Rgb(108, 112, 226),
];
/// All programs without a color of their own.
pub const OTHER: Rgb = Rgb(112, 122, 164);
/// What belongs to no program: the kernel, and memory that all of them share.
pub const SYSTEM: Rgb = Rgb(66, 72, 108);

pub fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

/// The surface of a program in the graphs.
pub fn hue(hue: Option<usize>) -> Rgb {
    hue.and_then(|hue| HUES.get(hue)).copied().unwrap_or(OTHER)
}

/// Its name. It has to be read, so without a color it is as light as other words.
pub fn name(of: Option<usize>) -> Rgb {
    of.map_or(TEXT, |_| mix(hue(of), HIGH, 0.3))
}

pub fn trouble(how: Trouble) -> Rgb {
    match how {
        Trouble::Critical => BAD,
        Trouble::Warning => WARN,
        Trouble::None => TEXT,
    }
}

/// From the color of a part, dark for little, to nearly white for much. Always beside a number.
pub fn ramp(mood: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    if part < 0.55 {
        mix(mix(GROUND, mood, 0.58), mood, part / 0.55)
    } else {
        mix(mood, HIGH, (part - 0.55) / 0.45 * 0.72)
    }
}

/// How light a surface is for the eye, from 0 to 1.
fn light(color: Rgb) -> f64 {
    let one = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * one(color.0) + 0.7152 * one(color.1) + 0.0722 * one(color.2)
}

/// Black or white, whichever is easier to read on this surface.
pub fn ink_on(surface: Rgb) -> Rgb {
    if light(surface) > 0.18 { INK } else { HIGH }
}

/// Returns where the text ends.
pub fn put(buf: &mut Buffer, x: u16, y: u16, room: u16, text: &str, color: Rgb) -> u16 {
    styled(buf, x, y, room, text, Style::new().fg(color.into()))
}

pub fn bold(buf: &mut Buffer, x: u16, y: u16, room: u16, text: &str, color: Rgb) -> u16 {
    let style = Style::new().fg(color.into()).add_modifier(Modifier::BOLD);
    styled(buf, x, y, room, text, style)
}

fn styled(buf: &mut Buffer, x: u16, y: u16, room: u16, text: &str, style: Style) -> u16 {
    if room == 0 || !buf.area.contains((x, y).into()) {
        return x;
    }
    let room = room.min(buf.area.right() - x);
    buf.set_stringn(x, y, fit(text, room), room.into(), style).0
}

/// The same, but `end` is where the text ends.
pub fn right(buf: &mut Buffer, end: u16, y: u16, text: &str, color: Rgb) {
    let long = width(text);
    put(buf, end.saturating_sub(long), y, long, text, color);
}

pub fn right_bold(buf: &mut Buffer, end: u16, y: u16, text: &str, color: Rgb) {
    let long = width(text);
    bold(buf, end.saturating_sub(long), y, long, text, color);
}

/// Words with different colors in one line. The first one is bold when `is_strong`.
pub fn say(buf: &mut Buffer, x: u16, y: u16, end: u16, parts: &[(String, Rgb)]) -> u16 {
    let mut at = x;
    for (text, color) in parts {
        let room = end.saturating_sub(at);
        at = if *color == HIGH {
            bold(buf, at, y, room, text, *color)
        } else {
            put(buf, at, y, room, text, *color)
        };
    }
    at
}

/// One sign on the ground that is there.
pub fn sign(buf: &mut Buffer, x: u16, y: u16, sign: &str, color: Rgb) {
    if let Some(cell) = buf.cell_mut((x, y)) {
        cell.set_symbol(sign).set_fg(color.into());
    }
}

/// Words on whatever is there: on the sky, or on the colors of a graph.
pub fn over(buf: &mut Buffer, x: u16, y: u16, text: &str, is_bold: bool) {
    let mut at = x;
    for letter in text.chars() {
        let mut bytes = [0; 4];
        let letter = &*letter.encode_utf8(&mut bytes);
        let Some(cell) = buf.cell_mut((at, y)) else {
            return;
        };
        // A half cell belongs to the surface that has more of it.
        let is_land = matches!(cell.symbol(), "▄" | "▅" | "▆" | "▇" | "█");
        let surface = if is_land { cell.fg } else { cell.bg };
        let ink = match surface {
            Color::Rgb(r, g, b) => ink_on(Rgb(r, g, b)),
            _ => HIGH,
        };
        let ink = if is_bold { ink } else { mix(ink, DIM, 0.25) };
        cell.set_symbol(letter).set_fg(ink.into()).set_bg(surface);
        cell.modifier = if is_bold {
            Modifier::BOLD
        } else {
            Modifier::empty()
        };
        at += width(letter).max(1);
    }
}

pub fn fill(buf: &mut Buffer, area: Rect, color: Rgb) {
    for spot in area.intersection(buf.area).positions() {
        let cell = &mut buf[spot];
        cell.reset();
        cell.set_bg(color.into()).set_fg(TEXT.into());
    }
}

/// Changes only the ground, not what stands on it.
pub fn ground(buf: &mut Buffer, area: Rect, color: Rgb) {
    for spot in area.intersection(buf.area).positions() {
        buf[spot].set_bg(color.into());
    }
}

/// The sky over a graph: the light of the spotlight, which fades on its way down.
pub fn sky(buf: &mut Buffer, area: Rect, from: Rgb, to: Rgb) {
    let steps = f64::from(area.height.max(2) - 1);
    for (n, y) in (area.top()..area.bottom()).enumerate() {
        let row = Rect {
            y,
            height: 1,
            ..area
        };
        fill(buf, row, mix(from, to, n as f64 / steps));
    }
}

/// How full something is, as a line that fills from the left.
pub fn meter(buf: &mut Buffer, x: u16, y: u16, width: u16, part: f64, color: Rgb) {
    let full = share(width, part);
    for n in 0..width {
        let (line, color) = if n < full {
            ("━", color)
        } else {
            ("─", FAINT)
        };
        sign(buf, x + n, y, line, color);
    }
}

/// Cells of a length for a part of it. Something is never nothing, and nearly full is not full.
pub fn share(long: u16, part: f64) -> u16 {
    let full = (part.clamp(0.0, 1.0) * f64::from(long)).round() as u16;
    match part {
        _ if part <= 0.0 => 0,
        _ if part < 0.97 => full.clamp(1, long.saturating_sub(1).max(1)),
        _ => full,
    }
}

/// A word that can be pressed. When it starts with a key and a space, the key has the color `mood`.
pub fn button(buf: &mut Buffer, x: u16, y: u16, text: &str, is_on: bool, mood: Rgb) -> Rect {
    let spot = Rect::new(x, y, width(text) + 2, 1).intersection(buf.area);
    let plain = mix(GROUND, mood, 0.32);
    fill(buf, spot, if is_on { mix(mood, HIGH, 0.35) } else { plain });
    let room = spot.width.saturating_sub(1);
    let color = if is_on { INK } else { HIGH };
    bold(buf, x + 1, y, room, text, color);
    if !is_on
        && let Some((key, _)) = text.split_once(' ')
        && (width(key) == 1 || key == "esc")
    {
        bold(buf, x + 1, y, width(key), key, key_color(mood));
    }
    spot
}

/// Keys, wherever they are named.
pub fn key_color(mood: Rgb) -> Rgb {
    mix(mood, HIGH, 0.45)
}

/// Large figures out of half blocks, 3, 5 or 7 rows high. Returns where they end.
pub fn figures(buf: &mut Buffer, x: u16, y: u16, rows: u16, text: &str, mood: Rgb) -> u16 {
    let mut at = x;
    for letter in text.chars() {
        let dots = crate::figures::dots(letter, rows);
        let long = dots.first().map_or(0, |line| line.len() as u16);
        for (row, pair) in (0..).zip(dots.chunks(2)) {
            // A little of the light falls on them too.
            let color = mix(HIGH, mood, f64::from(row) / f64::from(rows.max(1)) * 0.42);
            for n in 0..long {
                let lit = |line: Option<&&str>| {
                    line.is_some_and(|line| line.as_bytes().get(usize::from(n)) == Some(&b'#'))
                };
                let block = match (lit(pair.first()), lit(pair.get(1))) {
                    (true, true) => "█",
                    (true, false) => "▀",
                    (false, true) => "▄",
                    _ => continue,
                };
                sign(buf, at + n, y + row, block, color);
            }
        }
        at += long + if rows > 5 { 2 } else { 1 };
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn words_can_be_read_on_every_color() {
        for step in 0..=100 {
            for mood in HUES {
                let surface = ramp(mood, f64::from(step) / 100.0);
                let ink = ink_on(surface);
                assert!(contrast(ink, surface) > 4.2, "{surface:?}");
            }
        }
        for color in [TEXT, DIM, WARN, BAD] {
            assert!(contrast(color, SIDE) > 4.5 && contrast(color, GROUND) > 4.5);
        }
    }

    #[test]
    fn something_is_never_nothing() {
        assert_eq!(share(10, 0.0), 0);
        assert_eq!(share(10, 0.001), 1);
        assert_eq!(share(10, 0.96), 9);
        assert_eq!(share(10, 1.0), 10);
    }
}
