//! Colors, and the few signs that everything but the lines is drawn with.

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

pub const GROUND: Rgb = Rgb(8, 10, 16);
/// What the lines run over.
pub const PLATE: Rgb = Rgb(17, 20, 30);
/// The first and the last row of the screen.
pub const BAR: Rgb = Rgb(24, 28, 41);
/// Round times, as a lighter column in the plates.
pub const TICK: Rgb = Rgb(27, 31, 46);
/// The line that parts of a page begin with.
pub const RULE: Rgb = Rgb(92, 104, 148);
/// Half the height of a graph, and the empty part of a meter.
pub const FAINT: Rgb = Rgb(52, 59, 84);
/// What is picked, and controls.
pub const LIT: Rgb = Rgb(48, 56, 86);
/// Titles, the machine as a whole, and what counts now.
pub const HIGH: Rgb = Rgb(246, 248, 253);
pub const TEXT: Rgb = Rgb(203, 210, 227);
/// Words that explain. Still easy to read on every surface.
pub const DIM: Rgb = Rgb(149, 159, 186);
/// Keys, and what is chosen.
pub const KEY: Rgb = Rgb(158, 206, 255);
/// Only for trouble.
pub const WARN: Rgb = Rgb(255, 172, 64);
pub const BAD: Rgb = Rgb(255, 92, 84);
/// What comes in: read, down. And what goes out: written, up.
pub const IN: Rgb = Rgb(92, 214, 255);
pub const OUT: Rgb = Rgb(186, 146, 255);
/// How full something is.
pub const FULL: Rgb = Rgb(126, 160, 236);
/// Programs. All of them are light enough for a fine line, and none is close to the colors of trouble.
/// The last ones are for programs that come later, or that ran in the past.
pub const HUES: [Rgb; 14] = [
    Rgb(88, 156, 255),
    Rgb(255, 112, 200),
    Rgb(62, 220, 140),
    Rgb(166, 118, 255),
    Rgb(206, 226, 84),
    Rgb(60, 214, 222),
    Rgb(244, 190, 255),
    Rgb(168, 244, 200),
    Rgb(232, 218, 168),
    Rgb(214, 92, 226),
    Rgb(120, 190, 96),
    Rgb(176, 200, 255),
    Rgb(38, 170, 160),
    Rgb(226, 150, 176),
];
/// Programs without a color of their own.
pub const OTHER: Rgb = Rgb(138, 149, 190);

pub fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

/// The line of a program.
pub fn hue(hue: Option<usize>) -> Rgb {
    hue.and_then(|hue| HUES.get(hue)).copied().unwrap_or(OTHER)
}

/// Its name. It has to be read, so without a color it is as light as other words.
pub fn name(of: Option<usize>) -> Rgb {
    of.map_or(TEXT, |_| mix(hue(of), HIGH, 0.12))
}

pub fn trouble(how: Trouble) -> Rgb {
    match how {
        Trouble::Critical => BAD,
        Trouble::Warning => WARN,
        Trouble::None => TEXT,
    }
}

/// How busy a core or a card is, from blue over green to light yellow. Always beside a number.
pub fn ramp(part: f64) -> Rgb {
    const STOPS: [Rgb; 5] = [
        Rgb(86, 118, 226),
        Rgb(66, 164, 238),
        Rgb(46, 206, 190),
        Rgb(132, 226, 122),
        Rgb(240, 244, 132),
    ];
    let at = part.clamp(0.0, 1.0) * 4.0;
    let n = (at as usize).min(3);
    mix(STOPS[n], STOPS[n + 1], at - n as f64)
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

/// One sign on the ground that is there.
pub fn sign(buf: &mut Buffer, x: u16, y: u16, sign: &str, color: Rgb) {
    if let Some(cell) = buf.cell_mut((x, y)) {
        cell.set_symbol(sign).set_fg(color.into());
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

/// How full something is, as a line that fills from the left.
pub fn meter(buf: &mut Buffer, x: u16, y: u16, width: u16, part: f64, color: Rgb) {
    let full = (part.clamp(0.0, 1.0) * f64::from(width)).round() as u16;
    // Something is never nothing, and nearly full is not full.
    let full = match part {
        _ if part <= 0.0 => 0,
        _ if part < 0.97 => full.clamp(1, width.saturating_sub(1).max(1)),
        _ => full,
    };
    for n in 0..width {
        let (line, color) = if n < full {
            ("━", color)
        } else {
            ("─", FAINT)
        };
        sign(buf, x + n, y, line, color);
    }
}

/// A word that can be pressed. When it starts with a key and a space, the key has a color.
pub fn button(buf: &mut Buffer, x: u16, y: u16, text: &str, is_on: bool) -> Rect {
    let spot = Rect::new(x, y, width(text) + 2, 1).intersection(buf.area);
    fill(buf, spot, if is_on { KEY } else { LIT });
    let room = spot.width.saturating_sub(1);
    bold(buf, x + 1, y, room, text, if is_on { GROUND } else { HIGH });
    if !is_on
        && let Some((key, _)) = text.split_once(' ')
        && width(key) == 1
    {
        bold(buf, x + 1, y, 1, key, KEY);
    }
    spot
}

/// Large figures out of half blocks, three rows high. Returns where they end.
pub fn figures(buf: &mut Buffer, x: u16, y: u16, text: &str, color: Rgb) -> u16 {
    let mut at = x;
    for letter in text.chars() {
        let rows: [&str; 3] = match letter {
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
            _ => [" ", " ", "▬"],
        };
        for (n, row) in (0..).zip(rows) {
            put(buf, at, y + n, 3, row, color);
        }
        at += width(rows[0]) + 1;
    }
    at
}
