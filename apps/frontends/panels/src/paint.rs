//! Colors, and the few marks that everything is drawn with.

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

pub const GROUND: Rgb = Rgb(8, 10, 15);
/// The surface of every panel.
pub const PANEL: Rgb = Rgb(29, 33, 45);
/// Lines of time in the graphs.
pub const TICK: Rgb = Rgb(38, 43, 58);
/// The head of a group in a list.
pub const HEAD: Rgb = Rgb(36, 41, 56);
/// The empty part of a bar.
pub const EMPTY: Rgb = Rgb(48, 54, 74);
/// The line of zero.
pub const ZERO: Rgb = Rgb(62, 70, 96);
/// What is picked, and controls.
pub const LIT: Rgb = Rgb(56, 64, 88);
/// Titles, numbers that count now, what is chosen.
pub const HIGH: Rgb = Rgb(244, 246, 251);
pub const TEXT: Rgb = Rgb(198, 204, 219);
/// Words that explain. Still easy to read on a panel.
pub const DIM: Rgb = Rgb(143, 152, 176);
/// Only for trouble.
pub const WARN: Rgb = Rgb(255, 170, 60);
pub const BAD: Rgb = Rgb(255, 92, 82);
/// Programs. None of them is close to the two colors of trouble. The last ones are for programs that
/// come later, or that ran in the past.
pub const HUES: [Rgb; 12] = [
    Rgb(84, 150, 255),
    Rgb(236, 92, 190),
    Rgb(40, 182, 120),
    Rgb(134, 84, 232),
    Rgb(86, 216, 236),
    Rgb(196, 214, 70),
    Rgb(238, 196, 252),
    Rgb(24, 132, 148),
    Rgb(160, 240, 196),
    Rgb(172, 58, 148),
    Rgb(112, 144, 56),
    Rgb(62, 98, 200),
];
/// All programs without a color of their own, together.
pub const OTHER: Rgb = Rgb(110, 124, 172);
/// What no program accounts for: the kernel, and memory that is shared.
pub const SYSTEM: Rgb = Rgb(70, 80, 122);
/// The highest values of the past, behind the averages.
pub const PEAK: Rgb = Rgb(50, 58, 90);
/// What comes in and what goes out, when no program is known.
pub const IN: Rgb = Rgb(112, 164, 255);
pub const OUT: Rgb = Rgb(74, 188, 180);
/// How full something is.
pub const FULL: Rgb = Rgb(112, 136, 214);

pub fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

/// The color of a program in graphs.
pub fn hue(hue: Option<usize>) -> Rgb {
    hue.and_then(|hue| HUES.get(hue)).copied().unwrap_or(OTHER)
}

/// Its name has to be read, so it is a bit lighter than the graphs.
pub fn name(of: Option<usize>) -> Rgb {
    if of.is_none() {
        return TEXT;
    }
    mix(hue(of), HIGH, (0.75 - light(hue(of))).clamp(0.0, 0.42))
}

fn light(color: Rgb) -> f64 {
    (f64::from(color.0) * 0.21 + f64::from(color.1) * 0.72 + f64::from(color.2) * 0.07) / 255.0
}

/// The color of words on a ground.
fn on(ground: Rgb) -> Rgb {
    if light(ground) > 0.4 { GROUND } else { HIGH }
}

pub fn trouble(how: Trouble) -> Rgb {
    match how {
        Trouble::Critical => BAD,
        Trouble::Warning => WARN,
        Trouble::None => TEXT,
    }
}

/// How busy a core or a card is, from deep blue to a light violet. Always beside a number.
pub fn glow(part: f64) -> Rgb {
    const STOPS: [Rgb; 5] = [
        Rgb(52, 74, 138),
        Rgb(58, 104, 200),
        Rgb(92, 118, 244),
        Rgb(152, 118, 250),
        Rgb(214, 138, 255),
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

/// A word on the left, and its value on the right.
pub fn said(buf: &mut Buffer, x: u16, end: u16, y: u16, word: &str, value: &str, color: Rgb) {
    let room = end.saturating_sub(x + width(value) + 1);
    put(buf, x, y, room, word, DIM);
    right(buf, end, y, value, color);
}

/// One sign on the ground that is there.
pub fn dot(buf: &mut Buffer, x: u16, y: u16, sign: &str, color: Rgb) {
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

/// A bar that fills from the left, half a row high, so that bars below each other stay apart.
pub fn bar(buf: &mut Buffer, x: u16, y: u16, width: u16, part: f64, color: Rgb) {
    let full = (part.clamp(0.0, 1.0) * f64::from(width)).round() as u16;
    // Something is never nothing, and nearly full is not full.
    let full = match part {
        _ if part <= 0.0 => 0,
        _ if part < 0.97 => full.clamp(1, width.saturating_sub(1).max(1)),
        _ => full,
    };
    for n in 0..width {
        dot(buf, x + n, y, "▄", if n < full { color } else { EMPTY });
    }
}

/// Two words on a ground that is filled like a bar, with air at both ends where there is room for it.
pub fn gauge(buf: &mut Buffer, spot: Rect, part: f64, color: Rgb, words: [&str; 2]) {
    let full = (part.clamp(0.0, 1.0) * f64::from(spot.width)).round() as u16;
    let full = Rect {
        width: full.min(spot.width),
        ..spot
    };
    fill(buf, spot, EMPTY);
    fill(buf, full, color);
    let air = u16::from(spot.width > 8);
    let (x, end) = (spot.x + air, spot.right() - air);
    let room = end.saturating_sub(x + width(words[1]) + 1);
    put(buf, x, spot.y, room, words[0], TEXT);
    right_bold(buf, end, spot.y, words[1], HIGH);
    for at in full.intersection(buf.area).positions() {
        buf[at].set_fg(on(color).into());
    }
}

/// A word that can be pressed. When it starts with a key and two spaces, the key steps back.
pub fn button(buf: &mut Buffer, x: u16, y: u16, text: &str, is_on: bool) -> Rect {
    let spot = Rect::new(x, y, width(text) + 2, 1).intersection(buf.area);
    fill(buf, spot, if is_on { HIGH } else { LIT });
    let room = spot.width.saturating_sub(1);
    bold(buf, x + 1, y, room, text, if is_on { GROUND } else { HIGH });
    if let Some((key, _)) = text.split_once("  ") {
        let color = if is_on { LIT } else { TEXT };
        put(buf, x + 1, y, room, key, color);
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
