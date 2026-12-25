//! Colors, and the few marks that everything is drawn with.

use kit::Trouble;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::words::{fit, width};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<Rgb> for Color {
    fn from(color: Rgb) -> Self {
        Self::Rgb(color.0, color.1, color.2)
    }
}

/// The streets between the blocks.
pub const GROUND: Rgb = Rgb(10, 10, 16);
/// The ground of graphs and lists.
pub const LAND: Rgb = Rgb(23, 23, 34);
/// The titles of all parts of a page.
pub const HEAD: Rgb = Rgb(45, 45, 68);
/// The empty part of a bar, a tile that does no work by itself, and lines of time.
pub const EMPTY: Rgb = Rgb(48, 48, 70);
/// The row that is picked.
pub const PICKED: Rgb = Rgb(62, 64, 100);
/// Something that can be pressed.
pub const BUTTON: Rgb = Rgb(74, 76, 118);
/// Numbers that count now, titles, what is chosen.
pub const HIGH: Rgb = Rgb(245, 246, 251);
pub const TEXT: Rgb = Rgb(206, 208, 224);
/// Words that explain. Still easy to read.
pub const DIM: Rgb = Rgb(160, 163, 188);
/// Keys, wherever they stand.
pub const KEY: Rgb = Rgb(196, 178, 255);
/// Only for trouble.
pub const WARN: Rgb = Rgb(255, 163, 58);
pub const BAD: Rgb = Rgb(255, 92, 82);

/// Work, from rest to all that the processor has. The same everywhere: programs, cores, graphics cards.
/// It ends in a pale lemon, so that nothing in it looks like trouble.
pub const WORK: [Rgb; 8] = [
    Rgb(47, 45, 76),
    Rgb(62, 60, 124),
    Rgb(47, 88, 156),
    Rgb(22, 116, 142),
    Rgb(38, 166, 134),
    Rgb(104, 198, 92),
    Rgb(166, 212, 70),
    Rgb(234, 238, 116),
];
/// Where the next color starts, in percent.
pub const STEPS: [f64; 7] = [0.1, 1.0, 3.0, 10.0, 25.0, 50.0, 75.0];

/// An amount: memory, what is read, what is received.
pub const AMOUNT: Rgb = Rgb(170, 148, 248);
/// The other direction: what is written, what is sent.
pub const BACK: Rgb = Rgb(236, 142, 202);
/// How full something is, under words.
pub const FULL: Rgb = Rgb(94, 80, 156);
/// The same for something that is too full.
pub const FULL_BAD: Rgb = Rgb(172, 40, 40);
pub const FULL_WARN: Rgb = Rgb(150, 82, 10);

/// Programs in graphs of the past. Pale like chalk, so that nobody takes them for work.
pub const CHALK: [Rgb; 12] = [
    Rgb(150, 188, 255),
    Rgb(250, 176, 212),
    Rgb(196, 168, 255),
    Rgb(168, 232, 222),
    Rgb(240, 222, 188),
    Rgb(210, 132, 196),
    Rgb(118, 146, 226),
    Rgb(214, 226, 250),
    Rgb(142, 186, 190),
    Rgb(226, 200, 246),
    Rgb(180, 142, 150),
    Rgb(150, 124, 214),
];
/// All programs without a color of their own, together.
pub const OTHER: Rgb = Rgb(98, 100, 138);
/// What no program accounts for: the system, and memory that is shared.
pub const SYSTEM: Rgb = Rgb(64, 65, 96);

pub fn mix(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as u8;
    Rgb(one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
}

/// The place on the scale of a part of the whole processor, or of one core, in percent.
pub fn step(percent: f64) -> usize {
    STEPS.iter().filter(|start| percent >= **start).count()
}

pub fn work(percent: f64) -> Rgb {
    WORK[step(percent)]
}

/// The color of words on a ground.
pub fn on(ground: Rgb) -> Rgb {
    let all = [Rgb(8, 8, 14), Rgb(255, 255, 255)];
    if contrast(all[0], ground) > contrast(all[1], ground) {
        all[0]
    } else {
        all[1]
    }
}

/// A shade of a ground for a graph on it, away from the color of the words when the ground is light.
pub fn shade(ground: Rgb, part: f64) -> Rgb {
    let to = if on(ground).0 > 128 {
        Rgb(255, 255, 255)
    } else {
        GROUND
    };
    mix(ground, to, part)
}

/// How well one color can be read on the other. Text needs 4.5.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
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

/// Several texts beside each other, as many as fit completely. Returns where the last one ends.
pub fn say(buf: &mut Buffer, x: u16, y: u16, end: u16, texts: &[(&str, Rgb)]) -> u16 {
    let mut at = x;
    for (n, (text, color)) in texts.iter().filter(|one| !one.0.is_empty()).enumerate() {
        let air = if n == 0 { 0 } else { 2 };
        if at + air + width(text) > end {
            break;
        }
        at = put(buf, at + air, y, width(text), text, *color);
    }
    at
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

/// A place whose rows are halves of a cell. A half is about as high as a cell is wide, so the streets
/// between blocks are equal in both directions.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Spot {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}

impl Spot {
    pub fn of(area: Rect) -> Self {
        Self {
            left: area.x,
            top: area.y * 2,
            right: area.right(),
            bottom: area.bottom() * 2,
        }
    }

    /// Without its outermost cells and halves, for a frame that stands on them.
    pub fn shrink(self) -> Self {
        Self {
            left: self.left + 1,
            top: self.top + 1,
            right: self.right.saturating_sub(1),
            bottom: self.bottom.saturating_sub(1),
        }
    }

    /// Only at its sides, where it has neighbors.
    pub fn shrink_sides(self) -> Self {
        Self {
            top: self.top,
            bottom: self.bottom,
            ..self.shrink()
        }
    }

    pub fn width(self) -> u16 {
        self.right.saturating_sub(self.left)
    }

    pub fn halves(self) -> u16 {
        self.bottom.saturating_sub(self.top)
    }

    /// The cells that belong to it completely. Words stand only there.
    pub fn inside(self) -> Rect {
        let top = self.top.div_ceil(2);
        Rect::new(
            self.left,
            top,
            self.width(),
            (self.bottom / 2).saturating_sub(top),
        )
    }

    /// All cells that it touches.
    pub fn around(self) -> Rect {
        let top = self.top / 2;
        Rect::new(
            self.left,
            top,
            self.width(),
            self.bottom.div_ceil(2).saturating_sub(top),
        )
    }
}

/// One half of a cell. The other half stays as it is.
pub fn half(buf: &mut Buffer, x: u16, y: u16, color: Rgb) {
    let Some(cell) = buf.cell_mut((x, y / 2)) else {
        return;
    };
    let (mut high, mut low) = if cell.symbol() == "▀" {
        (cell.fg, cell.bg)
    } else {
        (cell.bg, cell.bg)
    };
    if y.is_multiple_of(2) {
        high = color.into();
    } else {
        low = color.into();
    }
    if high == low {
        cell.set_symbol(" ").set_bg(low);
    } else {
        cell.set_symbol("▀").set_fg(high).set_bg(low);
    }
}

pub fn block(buf: &mut Buffer, spot: Spot, color: Rgb) {
    fill(buf, spot.inside(), color);
    let inside = spot.inside();
    for x in spot.left..spot.right {
        if !spot.top.is_multiple_of(2) && spot.top < spot.bottom {
            half(buf, x, spot.top, color);
        }
        if !spot.bottom.is_multiple_of(2) && spot.bottom > inside.y * 2 {
            half(buf, x, spot.bottom - 1, color);
        }
    }
}

/// A line in the streets around a block.
pub fn frame(buf: &mut Buffer, spot: Spot, color: Rgb) {
    let (left, top) = (spot.left.checked_sub(1), spot.top.checked_sub(1));
    for y in top.unwrap_or(spot.top)..=spot.bottom {
        left.into_iter().for_each(|x| half(buf, x, y, color));
        half(buf, spot.right, y, color);
    }
    for x in spot.left..spot.right {
        top.into_iter().for_each(|y| half(buf, x, y, color));
        half(buf, x, spot.bottom, color);
    }
}

/// A tile that is filled from the left. Returns its ground where words begin.
pub fn level(buf: &mut Buffer, spot: Spot, part: f64, full: Rgb, empty: Rgb) {
    block(buf, spot, empty);
    let wide = (part.clamp(0.0, 1.0) * f64::from(spot.width())).round() as u16;
    // Something is never nothing.
    let wide = if part > 0.0 { wide.max(1) } else { 0 };
    let right = spot.left + wide;
    block(buf, Spot { right, ..spot }, full);
}

/// A word that can be pressed. When it starts with a key and two spaces, the key has a color.
pub fn button(buf: &mut Buffer, x: u16, y: u16, text: &str, is_on: bool) -> Rect {
    let spot = Rect::new(x, y, width(text) + 2, 1).intersection(buf.area);
    fill(buf, spot, if is_on { HIGH } else { BUTTON });
    let room = spot.width.saturating_sub(1);
    bold(buf, x + 1, y, room, text, if is_on { GROUND } else { HIGH });
    if let Some((key, _)) = text.split_once("  ") {
        let color = if is_on { Rgb(86, 54, 170) } else { KEY };
        bold(buf, x + 1, y, room, key, color);
    }
    spot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_can_be_read_on_every_block() {
        for ground in WORK
            .iter()
            .chain(&CHALK)
            .chain([&FULL, &FULL_BAD, &FULL_WARN])
        {
            assert!(contrast(on(*ground), *ground) > 4.6, "{ground:?}");
        }
        for ground in WORK {
            let graph = shade(ground, 0.22);
            assert!(contrast(on(ground), graph) > 3.0, "{ground:?}");
        }
        for (words, ground) in [(DIM, HEAD), (DIM, LAND), (TEXT, PICKED), (HIGH, FULL)] {
            assert!(contrast(words, ground) > 3.9, "{words:?} on {ground:?}");
        }
        assert!(contrast(HIGH, EMPTY) > 4.5 && contrast(DIM, LAND) > 6.0);
    }

    #[test]
    fn every_step_of_the_scale_starts_where_it_says() {
        let seen = [0.0, 0.1, 2.9, 3.0, 24.9, 74.0, 100.0].map(step);
        assert_eq!(seen, [0, 1, 2, 3, 4, 6, 7]);
    }

    #[test]
    fn halves_keep_their_other_half() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 3, 3));
        fill(&mut buf, Rect::new(0, 0, 3, 3), GROUND);
        let spot = Spot {
            left: 0,
            top: 1,
            right: 2,
            bottom: 4,
        };
        block(&mut buf, spot, AMOUNT);
        assert_eq!((buf[(0, 0)].symbol(), buf[(0, 1)].symbol()), ("▀", " "));
        assert_eq!(buf[(0, 0)].bg, AMOUNT.into());
        assert_eq!(buf[(0, 1)].bg, AMOUNT.into());
        assert_eq!(
            (buf[(0, 2)].bg, buf[(2, 1)].bg),
            (GROUND.into(), GROUND.into())
        );
        assert_eq!(spot.inside(), Rect::new(0, 1, 2, 1));
        assert_eq!(spot.around(), Rect::new(0, 0, 2, 2));
    }
}
