//! Colors, and text on surfaces of any color.

use std::borrow::Cow;

use ratatui::buffer::{Buffer, CellWidth};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<Rgb> for Color {
    fn from(color: Rgb) -> Self {
        Self::Rgb(color.0, color.1, color.2)
    }
}

/// Behind all tiles.
pub const GROUND: Rgb = Rgb(9, 10, 16);
pub const BLACK: Rgb = Rgb(0, 0, 0);
/// Numbers, names, and what is chosen.
pub const HIGH: Rgb = Rgb(247, 248, 252);
/// Words on the ground between the tiles.
pub const TEXT: Rgb = Rgb(202, 207, 222);
pub const DIM: Rgb = Rgb(150, 158, 180);
/// Only for trouble.
pub const WARN: Rgb = Rgb(255, 166, 58);
pub const BAD: Rgb = Rgb(255, 98, 82);
/// It runs, or it is switched on.
pub const GOOD: Rgb = Rgb(92, 214, 136);
/// Programs. None of them is close to the two colors of trouble. The last ones are for programs that
/// come later, or that ran in the past.
pub const HUES: [Rgb; 12] = [
    Rgb(92, 158, 255),
    Rgb(240, 102, 196),
    Rgb(52, 196, 132),
    Rgb(158, 112, 250),
    Rgb(84, 220, 238),
    Rgb(206, 222, 74),
    Rgb(240, 200, 252),
    Rgb(38, 152, 168),
    Rgb(166, 244, 202),
    Rgb(196, 74, 170),
    Rgb(132, 166, 66),
    Rgb(78, 112, 214),
];
/// All other programs together.
pub const REST: Rgb = Rgb(126, 137, 182);
/// What the machine used and no program accounts for.
pub const SYSTEM: Rgb = Rgb(72, 80, 120);

pub fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

pub fn hue(own: Option<usize>) -> Rgb {
    own.map_or(REST, |own| HUES[own])
}

/// How bright a color looks, from 0 to 1.
fn light(color: Rgb) -> f64 {
    let Rgb(r, g, b) = color;
    (f64::from(r) * 0.21 + f64::from(g) * 0.72 + f64::from(b) * 0.07) / 255.0
}

/// Dark or white, whatever is easier to read on this color.
pub fn ink_on(ground: Rgb) -> Rgb {
    if light(ground) > 0.42 {
        mix(ground, BLACK, 0.86)
    } else {
        HIGH
    }
}

/// Cells that a text takes. Some letters take two.
pub fn width(text: &str) -> u16 {
    if text.is_ascii() {
        text.len().try_into().unwrap_or(u16::MAX)
    } else {
        text.cell_width()
    }
}

fn width_of(letter: char) -> u16 {
    letter.encode_utf8(&mut [0; 4]).cell_width()
}

/// Cuts a text that is too long.
pub fn fit(text: &str, room: u16) -> Cow<'_, str> {
    // No letter takes more cells than bytes.
    if text.len() <= usize::from(room) {
        return text.into();
    }
    let (mut end, mut wide) = (0, 0);
    for (at, letter) in text.char_indices() {
        wide += width_of(letter);
        if wide > room {
            return if room == 0 {
                "".into()
            } else {
                format!("{}…", &text[..end]).into()
            };
        }
        // The mark needs a cell too.
        if wide < room {
            end = at + letter.len_utf8();
        }
    }
    text.into()
}

/// Cuts a name that is too long. When another one would then look the same, the middle goes, so that
/// both ends are still there to tell them apart.
pub fn apart<'a>(text: &'a str, room: u16, others: impl Iterator<Item = &'a str>) -> Cow<'a, str> {
    let cut = fit(text, room);
    let is_alike = |other: &str| other != text && fit(other, room) == cut;
    if cut == text || room < 6 || !others.into_iter().any(is_alike) {
        return cut;
    }
    let (most, mut tail, mut start) = ((room - 1) * 3 / 5, 0, text.len());
    for (at, letter) in text.char_indices().rev() {
        tail += width_of(letter);
        if tail > most {
            break;
        }
        start = at;
    }
    format!("{}{}", fit(text, room - most), &text[start..]).into()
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
    buf.set_stringn(x, y, fit(text, room), usize::from(room), style)
        .0
}

pub fn right(buf: &mut Buffer, end: u16, y: u16, text: &str, color: Rgb) {
    let long = width(text);
    put(buf, end.saturating_sub(long), y, long, text, color);
}

pub fn fill(buf: &mut Buffer, area: Rect, color: Rgb) {
    for spot in area.intersection(buf.area).positions() {
        buf[spot].reset();
        buf[spot].set_bg(color.into()).set_fg(TEXT.into());
    }
}

/// Changes only the ground, not the text on it.
pub fn ground(buf: &mut Buffer, area: Rect, color: Rgb) {
    for spot in area.intersection(buf.area).positions() {
        buf[spot].set_bg(color.into());
    }
}

/// The ground that a cell has now.
pub fn ground_of(buf: &Buffer, x: u16, y: u16) -> Rgb {
    match buf.cell((x, y)).map(|cell| cell.bg) {
        Some(Color::Rgb(r, g, b)) => Rgb(r, g, b),
        _ => GROUND,
    }
}

/// In the middle of a width.
pub fn center(buf: &mut Buffer, x: u16, y: u16, room: u16, text: &str, color: Rgb) {
    let text = fit(text, room);
    put(buf, x + (room - width(&text)) / 2, y, room, &text, color);
}

/// Words with colors of their own, one after the other. Returns where they end.
pub fn words(buf: &mut Buffer, x: u16, y: u16, end: u16, all: &[(&str, Rgb)]) -> u16 {
    let mut x = x;
    for (text, color) in all {
        x = put(buf, x, y, end.saturating_sub(x), text, *color);
    }
    x
}

/// Breaks a text at its spaces. A word that is too long is cut.
pub fn wrap(text: &str, room: u16) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let word = fit(word, room.max(4));
        match lines.last_mut() {
            Some(last) if width(last) + 1 + width(&word) <= room => {
                last.push(' ');
                last.push_str(&word);
            }
            _ => lines.push(word.into()),
        }
    }
    lines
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
    fn texts_are_cut_by_cells() {
        assert_eq!(fit("日本語日本語", 12), "日本語日本語");
        assert_eq!(fit("日本語日本語", 7), "日本語…");
        assert_eq!(fit("日本語日本語", 8), "日本語…");
        assert_eq!(fit("größer", 6), "größer");
        assert_eq!(fit("größer", 5), "größ…");
        assert_eq!(fit("x", 0), "");
        assert_eq!(fit("ab", 1), "…");
        for room in 0..20 {
            for text in ["日本語 mixed 日本", "ｶﾞｶﾞｶﾞｶﾞ", "a\u{301}bcdefg", "🦀🦀🦀🦀"]
            {
                assert!(width(&fit(text, room)) <= room, "{text} in {room}");
                let other = format!("{text}x");
                let all = [text, &other].into_iter();
                assert!(width(&apart(text, room, all)) <= room, "{text} in {room}");
                assert!(
                    wrap(text, room.max(4))
                        .iter()
                        .all(|line| width(line) <= room.max(4))
                );
            }
        }
    }
}
