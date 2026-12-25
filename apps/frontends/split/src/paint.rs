//! Colors, words and bars: the few marks that everything is drawn with.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<Rgb> for Color {
    fn from(color: Rgb) -> Self {
        Self::Rgb(color.0, color.1, color.2)
    }
}

pub const BG: Rgb = Rgb(8, 10, 15);
/// The surface under words.
pub const PANEL: Rgb = Rgb(33, 38, 52);
/// The darker ground under every picture, so that its colors stand out.
pub const WELL: Rgb = Rgb(19, 22, 31);
/// The picked row, and controls.
pub const LIT: Rgb = Rgb(60, 68, 93);
/// Titles, numbers that count now, what is picked.
pub const HIGH: Rgb = Rgb(244, 246, 251);
pub const TEXT: Rgb = Rgb(203, 209, 223);
/// Words that explain. Still easy to read on every surface.
pub const DIM: Rgb = Rgb(152, 161, 184);
/// Only for trouble.
pub const WARN: Rgb = Rgb(255, 170, 60);
pub const BAD: Rgb = Rgb(255, 92, 82);
/// The computer itself: cores, drives, adapters, graphics cards. No program has this color. What comes
/// in is full, and what goes out is pale.
pub const AQUA: Rgb = Rgb(48, 196, 206);
pub const ICE: Rgb = Rgb(178, 226, 236);
/// A bar with words on it.
pub const DEEP: Rgb = Rgb(36, 126, 140);
/// What the system used itself, or programs too short to be seen.
pub const SYSTEM: Rgb = Rgb(42, 100, 116);
/// Programs. None of them is close to the computer or to trouble. The last six are for programs that
/// come later, or that ran in the past.
pub const HUES: [Rgb; 12] = [
    Rgb(84, 150, 255),
    Rgb(236, 92, 190),
    Rgb(52, 186, 104),
    Rgb(138, 88, 238),
    Rgb(202, 218, 72),
    Rgb(238, 196, 252),
    Rgb(66, 98, 206),
    Rgb(168, 60, 146),
    Rgb(118, 146, 52),
    Rgb(168, 160, 255),
    Rgb(158, 228, 142),
    Rgb(206, 190, 158),
];
/// All programs that have no color of their own.
pub const REST: Rgb = Rgb(126, 137, 166);

pub fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

pub fn hue(place: Option<usize>) -> Rgb {
    place.map_or(REST, |place| HUES[place])
}

/// Names in color need to be read, so they are a bit lighter than the graphs.
pub fn name_color(place: Option<usize>) -> Rgb {
    place.map_or(TEXT, |place| {
        let Rgb(r, g, b) = HUES[place];
        let light = (f64::from(r) * 0.21 + f64::from(g) * 0.72 + f64::from(b) * 0.07) / 255.0;
        mix(HUES[place], HIGH, (0.75 - light).clamp(0.0, 0.42))
    })
}

/// How busy a part of the computer is: from deep to bright.
pub fn glow(part: f64) -> Rgb {
    let low = Rgb(30, 82, 98);
    if part < 0.5 {
        mix(low, AQUA, part * 2.0)
    } else {
        mix(AQUA, Rgb(196, 250, 244), part * 2.0 - 1.0)
    }
}

/// Cells that a text takes. Some letters take two, others none.
pub fn width(text: &str) -> u16 {
    let cells = if text.is_ascii() {
        text.len()
    } else {
        Span::raw(text).width()
    };
    cells.min(usize::from(u16::MAX)) as u16
}

/// As much of a text as there is room for.
pub fn fit(text: &str, room: u16) -> String {
    if width(text) <= room {
        return text.into();
    }
    let mut cut = start(text, room.saturating_sub(1));
    if room > 0 {
        cut.push('…');
    }
    cut
}

/// The first letters that fit into so many cells.
fn start(text: &str, room: u16) -> String {
    let mut left = room;
    let fits = |letter: &char| {
        let own = width(letter.encode_utf8(&mut [0; 4]));
        let is_fitting = own <= left;
        left = left.saturating_sub(own);
        is_fitting
    };
    text.chars().take_while(fits).collect()
}

/// The last letters that fit into so many cells.
pub fn end(text: &str, room: u16) -> String {
    let backwards: String = text.chars().rev().collect();
    start(&backwards, room).chars().rev().collect()
}

/// Cuts a name that is too long. When another one would then look the same, the middle goes, so that
/// both ends are still there to tell them apart.
pub fn apart<'a>(text: &str, room: u16, mut others: impl Iterator<Item = &'a str>) -> String {
    let cut = fit(text, room);
    if cut == text || room < 6 || !others.any(|other| other != text && fit(other, room) == cut) {
        return cut;
    }
    let tail = (room - 1) * 3 / 5;
    format!("{}…{}", start(text, room - 1 - tail), end(text, tail))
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
    if !buf.area.contains((x, y).into()) || room == 0 {
        return x;
    }
    let room = room.min(buf.area.right() - x);
    buf.set_stringn(x, y, fit(text, room), usize::from(room), style)
        .0
}

/// The text ends before this column.
pub fn right(buf: &mut Buffer, end: u16, y: u16, text: &str, color: Rgb) {
    put(buf, end.saturating_sub(width(text)), y, end, text, color);
}

pub fn right_bold(buf: &mut Buffer, end: u16, y: u16, text: &str, color: Rgb) {
    bold(buf, end.saturating_sub(width(text)), y, end, text, color);
}

pub fn fill(buf: &mut Buffer, area: Rect, color: Rgb) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            cell.reset();
            cell.set_bg(color.into()).set_fg(TEXT.into());
        }
    }
}

/// Changes only the ground, not the text on it.
pub fn ground(buf: &mut Buffer, area: Rect, color: Rgb) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].set_bg(color.into());
        }
    }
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
            _ => [" ", " ", " "],
        };
        for (row, text) in rows.iter().enumerate() {
            put(buf, at, y + row as u16, 3, text, color);
        }
        at += width(rows[0]) + 1;
    }
    at
}

/// A bar that is filled to a part of it, with eight steps per cell.
pub fn meter(buf: &mut Buffer, area: Rect, part: f64, color: Rgb, track: Rgb) {
    const ENDS: [&str; 8] = [" ", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    let steps = (part.clamp(0.0, 1.0) * f64::from(area.width) * 8.0).round() as u16;
    let steps = steps.max(u16::from(part > 0.002));
    for i in 0..area.width {
        let Some(cell) = buf.cell_mut((area.x + i, area.y)) else {
            return;
        };
        let full = steps.saturating_sub(i * 8).min(8);
        cell.reset();
        if full == 8 {
            cell.set_bg(color.into());
        } else {
            cell.set_symbol(ENDS[usize::from(full)])
                .set_fg(color.into())
                .set_bg(track.into());
        }
    }
}

/// Text on a bar: every letter can be read on the full and on the empty part.
pub fn over(buf: &mut Buffer, mut x: u16, y: u16, text: &str, is_strong: bool) {
    for letter in text.chars() {
        let symbol = letter.to_string();
        let long = width(&symbol);
        if x + long > buf.area.right() {
            return;
        }
        for x in x..x + long * u16::from(letter != ' ') {
            let Some(cell) = buf.cell_mut((x, y)) else {
                return;
            };
            let ground = match cell.symbol() {
                // A cell that is half full takes the side with more of it.
                "▌" | "▋" | "▊" | "▉" => cell.fg,
                _ => cell.bg,
            };
            let is_light = matches!(ground, Color::Rgb(r, g, b)
                if u32::from(r) * 2 + u32::from(g) * 7 + u32::from(b) > 1100);
            let color = match (is_light, is_strong) {
                (true, _) => BG,
                (_, true) => HIGH,
                _ => TEXT,
            };
            cell.reset();
            cell.set_fg(color.into()).set_bg(ground);
        }
        if letter != ' '
            && long > 0
            && let Some(cell) = buf.cell_mut((x, y))
        {
            cell.set_symbol(&symbol);
            if is_strong {
                cell.set_style(Style::new().add_modifier(Modifier::BOLD));
            }
        }
        x += long;
    }
}

/// How full something is: a bar with the percentage in it. Red means nearly full.
pub fn fullness(buf: &mut Buffer, area: Rect, part: f64) {
    meter(buf, area, part, full_color(part), WELL);
    let text = format!("{:.0}%", part * 100.0);
    let x = area.x + area.width.saturating_sub(width(&text)) / 2;
    over(buf, x, area.y, &text, true);
}

/// From here on, a drive is nearly full.
pub const NEARLY: f64 = 0.9;

pub fn full_color(part: f64) -> Rgb {
    if part >= NEARLY {
        mix(BAD, WELL, 0.2)
    } else {
        DEEP
    }
}

/// Such as `862M`. Short, because it stands in columns.
pub fn bytes(amount: f64) -> String {
    let (number, unit) = split_bytes(amount);
    format!("{number}{unit}")
}

pub fn split_bytes(amount: f64) -> (String, &'static str) {
    const UNITS: [&str; 6] = ["B", "K", "M", "G", "T", "P"];
    let (mut amount, mut unit) = (amount.max(0.0), 0);
    while amount >= 999.5 && unit + 1 < UNITS.len() {
        amount /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && amount < 9.95);
    (format!("{amount:.digits$}"), UNITS[unit])
}

pub fn rate(amount: f64) -> String {
    format!("{}/s", bytes(amount))
}

pub fn percent(part: f64) -> String {
    if part < 9.95 {
        format!("{part:.1}%")
    } else {
        format!("{part:.0}%")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_names_stay_different() {
        let all = [
            "shop-dev-postgres-1",
            "shop-dev-postgres-2",
            "a-long-name-of-one",
        ];
        let cut = |i: usize| apart(all[i], 12, all.iter().copied());
        assert_eq!(
            [cut(0), cut(1), cut(2)],
            ["shop-…gres-1", "shop-…gres-2", "a-long-name…"]
        );
    }

    #[test]
    fn wide_letters_take_two_cells() {
        assert_eq!(fit("日本語日本語", 6), "日本…");
        assert_eq!(fit("日本語", 6), "日本語");
        assert_eq!(end("日本語", 3), "語");
        let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
        assert_eq!(put(&mut buf, 5, 0, 9, "日本", TEXT), 8);
        for x in 0..9 {
            over(&mut buf, x, 0, "日本", true);
            right(&mut buf, x, 0, "日本", TEXT);
        }
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!(bytes(1023.0 * 1024.0), "1.0M");
        assert_eq!(bytes(0.0), "0B");
        assert_eq!(percent(9.96), "10%");
        let all = [1e3, 1e5, 9.9e6, 1e9, 1e12, 1e15];
        assert!(all.iter().all(|amount| bytes(*amount).len() <= 4));
    }
}
