//! Colors, surfaces and text.

use std::borrow::Cow;

use ratatui::buffer::{Buffer, CellWidth};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<Rgb> for Color {
    fn from(color: Rgb) -> Self {
        Self::Rgb(color.0, color.1, color.2)
    }
}

pub const GROUND: Rgb = Rgb(7, 9, 16);
/// Times in which nothing was recorded.
pub const VOID: Rgb = Rgb(12, 15, 24);
/// The surface that every area lies on.
pub const PANEL: Rgb = Rgb(25, 29, 44);
/// Lines of time, and dots that say little.
pub const TICK: Rgb = Rgb(48, 55, 80);
/// The ground of a small graph, so that a quiet one still has a shape.
pub const TRACK: Rgb = Rgb(33, 39, 60);
/// The filled part of a bar behind a name.
pub const BAR: Rgb = Rgb(58, 82, 140);
/// The picked row, and controls.
pub const LIT: Rgb = Rgb(52, 60, 90);
/// A control on what is lit already.
pub const RAISED: Rgb = Rgb(78, 90, 133);
/// Titles, numbers that count now, what is picked.
pub const HIGH: Rgb = Rgb(244, 246, 251);
pub const TEXT: Rgb = Rgb(198, 204, 219);
/// Words that explain. Still easy to read on a panel.
pub const DIM: Rgb = Rgb(143, 152, 174);
/// Only for trouble.
pub const WARN: Rgb = Rgb(255, 170, 60);
pub const BAD: Rgb = Rgb(255, 92, 82);
/// Programs. None of them is close to the two colors of trouble. The last six are for programs that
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
/// All other programs together.
pub const REST: Rgb = Rgb(112, 124, 172);
/// What the machine used and no program accounts for.
pub const SYSTEM: Rgb = Rgb(62, 71, 112);
/// The line of the highest values over the averages of the past.
pub const PEAK: Rgb = Rgb(150, 162, 200);
/// The line where the cursor stands.
pub const CURSOR: Rgb = Rgb(98, 110, 152);

pub type Ramp = [Rgb; 3];
/// How busy a core or a graphics card is.
pub const WORK: Ramp = [Rgb(54, 84, 158), Rgb(74, 160, 226), Rgb(178, 236, 255)];
/// What comes in: read, received.
pub const IN: Ramp = [Rgb(40, 116, 150), Rgb(70, 178, 204), Rgb(164, 236, 240)];
/// What goes out: written, sent.
pub const OUT: Ramp = [Rgb(92, 84, 170), Rgb(136, 126, 226), Rgb(200, 192, 255)];

pub fn ramp(of: &Ramp, part: f64) -> Rgb {
    if part < 0.5 {
        mix(of[0], of[1], part * 2.0)
    } else {
        mix(of[1], of[2], part * 2.0 - 1.0)
    }
}

pub fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

pub fn hue(own: Option<usize>) -> Rgb {
    own.map_or(REST, |own| HUES[own])
}

/// Names in color need to be read, so they are a bit lighter than the graphs.
pub fn name(own: Option<usize>) -> Rgb {
    own.map_or(TEXT, |own| {
        let Rgb(r, g, b) = HUES[own];
        let light = (f64::from(r) * 0.21 + f64::from(g) * 0.72 + f64::from(b) * 0.07) / 255.0;
        mix(HUES[own], HIGH, (0.75 - light).clamp(0.0, 0.42))
    })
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

pub fn right_bold(buf: &mut Buffer, end: u16, y: u16, text: &str, color: Rgb) {
    let long = width(text);
    bold(buf, end.saturating_sub(long), y, long, text, color);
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
    match buf[(x, y)].bg {
        Color::Rgb(r, g, b) => Rgb(r, g, b),
        _ => PANEL,
    }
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
