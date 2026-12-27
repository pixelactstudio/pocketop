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

pub const GROUND: Rgb = Rgb(8, 13, 15);
/// The sheet of time, on which all graphs of a page stand.
pub const SHEET: Rgb = Rgb(15, 25, 28);
/// The row that a part of the page begins with.
pub const BAND: Rgb = Rgb(27, 47, 52);
/// Lines of time on the sheet, and on a band.
pub const HAIR: Rgb = Rgb(38, 60, 66);
/// The empty part of a bar, and the line of zero.
pub const EMPTY: Rgb = Rgb(42, 66, 72);
/// What is picked, and buttons.
pub const LIT: Rgb = Rgb(38, 68, 76);
/// Titles, numbers that count now, what is chosen.
pub const HIGH: Rgb = Rgb(246, 248, 240);
pub const TEXT: Rgb = Rgb(205, 216, 211);
/// Words that explain. Still easy to read on every ground.
pub const DIM: Rgb = Rgb(156, 176, 172);
/// Keys, wherever they are named.
pub const KEY: Rgb = Rgb(140, 224, 210);
/// Only for trouble.
pub const WARN: Rgb = Rgb(255, 166, 64);
pub const BAD: Rgb = Rgb(255, 96, 84);
/// Programs. None of them is close to the colors of trouble, or to those of the machine.
pub const HUES: [Rgb; 12] = [
    Rgb(232, 204, 104),
    Rgb(178, 142, 250),
    Rgb(120, 190, 255),
    Rgb(244, 134, 196),
    Rgb(158, 214, 84),
    Rgb(236, 226, 204),
    Rgb(122, 96, 226),
    Rgb(206, 84, 178),
    Rgb(200, 216, 255),
    Rgb(152, 150, 60),
    Rgb(226, 176, 246),
    Rgb(72, 122, 236),
];
/// Programs that did too little for a color of their own.
pub const OTHER: Rgb = Rgb(120, 154, 158);
/// What comes in, and what goes out: read and written, received and sent.
pub const INTO: Rgb = Rgb(66, 176, 168);
pub const OUT: Rgb = Rgb(76, 132, 182);

pub fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

/// The machine itself, from deep petrol at rest to light aqua at full work.
pub fn ramp(part: f64) -> Rgb {
    const STOPS: [Rgb; 5] = [
        Rgb(20, 62, 72),
        Rgb(24, 98, 108),
        Rgb(38, 146, 146),
        Rgb(98, 198, 180),
        Rgb(186, 240, 214),
    ];
    let at = part.clamp(0.0, 1.0) * 4.0;
    let n = (at as usize).min(3);
    mix(STOPS[n], STOPS[n + 1], at - n as f64)
}

/// The color of a program in graphs, by its place in [`HUES`].
pub fn hue(hue: Option<usize>) -> Rgb {
    hue.and_then(|hue| HUES.get(hue)).copied().unwrap_or(OTHER)
}

/// Its name has to be read, so dark colors are a bit lighter there.
pub fn name(of: Option<usize>) -> Rgb {
    if of.is_none() {
        return TEXT;
    }
    mix(hue(of), HIGH, (0.7 - light(hue(of))).clamp(0.0, 0.4))
}

fn light(color: Rgb) -> f64 {
    (f64::from(color.0) * 0.21 + f64::from(color.1) * 0.72 + f64::from(color.2) * 0.07) / 255.0
}

/// How much two colors stand out from each other, from 1 to 21. Words need at least 4.5.
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let linear = |part: u8| {
        let part = f64::from(part) / 255.0;
        if part <= 0.04 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    let light =
        |color: Rgb| 0.2126 * linear(color.0) + 0.7152 * linear(color.1) + 0.0722 * linear(color.2);
    let (a, b) = (light(a) + 0.05, light(b) + 0.05);
    a.max(b) / a.min(b)
}

/// The color of words on a colored ground: whichever of the two is easier to read.
pub fn on(ground: Rgb) -> Rgb {
    const DARK: Rgb = Rgb(0, 4, 6);
    const WHITE: Rgb = Rgb(255, 255, 255);
    if contrast(ground, DARK) > contrast(ground, WHITE) {
        DARK
    } else {
        WHITE
    }
}

pub fn trouble(how: Trouble) -> Rgb {
    match how {
        Trouble::Critical => BAD,
        Trouble::Warning => WARN,
        Trouble::None => TEXT,
    }
}

/// How full a drive is. It speaks up when little is left.
pub fn fullness(part: f64) -> Rgb {
    match part {
        _ if part >= 0.9 => BAD,
        _ if part >= 0.8 => WARN,
        _ => INTO,
    }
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

/// A cell with one color below and another one above, cut at an eighth of its height. Only for cells that
/// are not empty: lines of time leave them alone.
pub fn split(buf: &mut Buffer, x: u16, y: u16, eighths: usize, below: Rgb, above: Rgb) {
    const SIGNS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    if let Some(cell) = buf.cell_mut((x, y)) {
        let (eighths, below, above) = match eighths {
            0 => (8, above, above),
            1..8 => (eighths, below, above),
            _ => (8, below, below),
        };
        cell.set_symbol(SIGNS[eighths])
            .set_fg(below.into())
            .set_bg(above.into());
    }
}

/// A thin bar that fills from the left.
pub fn bar(buf: &mut Buffer, x: u16, y: u16, width: u16, part: f64, color: Rgb) {
    let full = (part.clamp(0.0, 1.0) * f64::from(width)).round() as u16;
    // Something is never nothing, and nearly full is not full.
    let full = match part {
        _ if part <= 0.0 => 0,
        _ if part < 0.97 => full.clamp(1, width.saturating_sub(1).max(1)),
        _ => full,
    };
    for n in 0..width {
        dot(buf, x + n, y, "━", if n < full { color } else { EMPTY });
    }
}

/// A word that can be pressed. Returns where it is.
pub fn button(buf: &mut Buffer, x: u16, y: u16, text: &str, is_on: bool) -> Rect {
    let spot = Rect::new(x, y, width(text) + 2, 1).intersection(buf.area);
    fill(buf, spot, if is_on { HIGH } else { LIT });
    let room = spot.width.saturating_sub(1);
    bold(buf, x + 1, y, room, text, if is_on { GROUND } else { HIGH });
    spot
}

/// The same with its key in front.
pub fn key_button(buf: &mut Buffer, x: u16, y: u16, key: &str, text: &str, is_on: bool) -> Rect {
    let spot = button(buf, x, y, &format!("{key} {text}"), is_on);
    if !is_on {
        bold(buf, x + 1, y, width(key), key, KEY);
    }
    spot
}

/// A key and what it does. Returns where the words end.
pub fn hint(buf: &mut Buffer, x: u16, y: u16, end: u16, key: &str, what: &str) -> u16 {
    let long = width(key) + 1 + width(what);
    if x + long > end {
        return x;
    }
    let next = bold(buf, x, y, end - x, key, KEY) + 1;
    put(buf, next, y, end - next, what, DIM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_can_be_read_on_every_color() {
        let ramp = (0..=100).map(|part| ramp(f64::from(part) / 100.0));
        for color in ramp.chain(HUES).chain([OTHER, INTO, OUT, WARN, BAD]) {
            assert!(contrast(color, on(color)) >= 4.5, "{color:?}");
        }
        for ground in [GROUND, SHEET, BAND, LIT] {
            assert!(contrast(ground, DIM) >= 4.5, "{ground:?}");
        }
    }
}
