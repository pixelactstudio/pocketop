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

pub const GROUND: Rgb = Rgb(13, 15, 20);
/// The names of the columns, and the sheets at the bottom.
pub const TOP: Rgb = Rgb(52, 60, 86);
/// The first row of each part of the table.
pub const HEAD: Rgb = Rgb(33, 38, 54);
/// The rules between the columns.
pub const RULE: Rgb = Rgb(66, 75, 104);
/// The row that is picked.
pub const PICKED: Rgb = Rgb(48, 56, 82);
/// The empty part of a bar, and lines of time.
pub const EMPTY: Rgb = Rgb(45, 51, 70);
/// Something that can be pressed.
pub const BUTTON: Rgb = Rgb(76, 87, 124);
/// Numbers that count now, titles, what is chosen.
pub const HIGH: Rgb = Rgb(240, 242, 248);
pub const TEXT: Rgb = Rgb(200, 206, 221);
/// Words that explain. Still easy to read.
pub const DIM: Rgb = Rgb(148, 156, 178);
/// Keys, wherever they stand.
pub const KEY: Rgb = Rgb(150, 212, 240);
/// Only for trouble.
pub const WARN: Rgb = Rgb(248, 178, 74);
pub const BAD: Rgb = Rgb(250, 96, 86);

/// Programs. None of them is close to the two colors of trouble. The last ones are for programs that come
/// later, or that ran in the past.
pub const HUES: [Rgb; 14] = [
    Rgb(74, 190, 170),
    Rgb(104, 142, 242),
    Rgb(208, 124, 208),
    Rgb(166, 194, 98),
    Rgb(104, 196, 236),
    Rgb(152, 118, 226),
    Rgb(168, 232, 200),
    Rgb(230, 226, 166),
    Rgb(58, 128, 150),
    Rgb(206, 194, 248),
    Rgb(110, 148, 92),
    Rgb(72, 98, 178),
    Rgb(240, 168, 206),
    Rgb(156, 130, 160),
];
/// All programs without a color of their own, together.
pub const OTHER: Rgb = Rgb(98, 111, 154);
/// What no program accounts for: the system, and memory that is shared.
pub const SYSTEM: Rgb = Rgb(60, 68, 104);
/// How high it went in the past, above the average.
pub const PEAK: Rgb = Rgb(32, 37, 52);
/// Memory with files in it, which is given back when a program needs it.
pub const CACHE: Rgb = Rgb(30, 35, 49);
/// When no program is known: what comes from a drive or an adapter, and what goes to it.
pub const FLOWS: [Rgb; 2] = [Rgb(128, 158, 206), Rgb(92, 116, 164)];
/// Graphs of the machine that no program made, and of a program without a color when it is alone.
pub const PLAIN: Rgb = Rgb(126, 176, 214);
/// How full something is.
pub const FULL: Rgb = Rgb(136, 154, 204);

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
    mix(hue(of), HIGH, (0.72 - light(hue(of))).clamp(0.0, 0.4))
}

fn light(color: Rgb) -> f64 {
    (f64::from(color.0) * 0.21 + f64::from(color.1) * 0.72 + f64::from(color.2) * 0.07) / 255.0
}

/// The color of words on a ground.
pub fn on(ground: Rgb) -> Rgb {
    // Only pure black and white can be read on every shade between them.
    let all = [Rgb(0, 0, 0), Rgb(255, 255, 255)];
    if contrast(all[0], ground) > contrast(all[1], ground) {
        all[0]
    } else {
        all[1]
    }
}

/// How well one color can be read on the other. Text needs 4.5.
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let part = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let bright = |c: Rgb| part(c.0) * 0.2126 + part(c.1) * 0.7152 + part(c.2) * 0.0722 + 0.05;
    let (a, b) = (bright(a), bright(b));
    a.max(b) / a.min(b)
}

pub fn trouble(how: Trouble) -> Rgb {
    match how {
        Trouble::Critical => BAD,
        Trouble::Warning => WARN,
        Trouble::None => TEXT,
    }
}

/// The ground of a cell with a number in it, by how busy it is: from deep blue to the white of ice.
pub fn ice(part: f64) -> Rgb {
    // The shades between both halves are left out: neither black nor white can be read well on them.
    const QUIET: [Rgb; 3] = [Rgb(30, 38, 62), Rgb(38, 66, 116), Rgb(46, 104, 160)];
    const BUSY: [Rgb; 3] = [Rgb(72, 144, 192), Rgb(104, 178, 214), Rgb(172, 224, 244)];
    let part = part.clamp(0.0, 1.0);
    let (stops, at) = if part < 0.5 {
        (QUIET, part * 4.0)
    } else {
        (BUSY, part * 4.0 - 2.0)
    };
    let n = (at as usize).min(1);
    mix(stops[n], stops[n + 1], at - n as f64)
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

/// A line that fills from the left. Lines below each other stay apart.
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

/// A word that can be pressed. When it starts with a key and a space, the key has a color.
pub fn button(buf: &mut Buffer, x: u16, y: u16, text: &str, is_on: bool) -> Rect {
    let spot = Rect::new(x, y, width(text) + 2, 1).intersection(buf.area);
    fill(buf, spot, if is_on { HIGH } else { BUTTON });
    let room = spot.width.saturating_sub(1);
    bold(buf, x + 1, y, room, text, if is_on { GROUND } else { HIGH });
    if let Some((key, _)) = text.split_once("  ") {
        let color = if is_on { Rgb(30, 92, 140) } else { KEY };
        bold(buf, x + 1, y, room, key, color);
    }
    spot
}

/// Thin figures, three rows high. Returns where they end.
pub fn figures(buf: &mut Buffer, x: u16, y: u16, text: &str, color: Rgb) -> u16 {
    let mut at = x;
    for letter in text.chars() {
        let rows = shape(letter);
        for (n, row) in (0..).zip(rows) {
            bold(buf, at, y + n, 3, row, color);
        }
        at += width(rows[0]);
    }
    at
}

fn shape(letter: char) -> [&'static str; 3] {
    match letter {
        '0' => ["╭─╮", "│ │", "╰─╯"],
        '1' => ["╶╮ ", " │ ", "╶┴╴"],
        '2' => ["╶─╮", "╭─╯", "╰─╴"],
        '3' => ["╶─╮", "╶─┤", "╶─╯"],
        '4' => ["╷ ╷", "╰─┤", "  ╵"],
        '5' => ["╭─╴", "╰─╮", "╶─╯"],
        '6' => ["╭─╴", "├─╮", "╰─╯"],
        '7' => ["╶─╮", "  │", "  ╵"],
        '8' => ["╭─╮", "├─┤", "╰─╯"],
        '9' => ["╭─╮", "╰─┤", "╶─╯"],
        '.' => [" ", " ", "."],
        _ => ["   ", "╶─╴", "   "],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_can_be_read_on_every_cell() {
        for part in 0..=200 {
            let ground = ice(f64::from(part) / 200.0);
            assert!(contrast(on(ground), ground) > 5.5, "{part}: {ground:?}");
        }
    }
}
