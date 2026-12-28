//! Writes to the terminal what has changed. ratatui remembers whole screens for that, which was half of
//! the memory of this program. A number for each character is enough to tell whether it is another one.

use std::mem;

use ratatui::backend::Backend;
use ratatui::buffer::{Buffer, Cell, CellWidth};
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::{Frame, Terminal};

pub struct Output<B: Backend> {
    terminal: Terminal<B>,
    area: Rect,
    /// What the terminal shows at each place, from left to right and from top to bottom.
    shown: Vec<Mark>,
}

impl<B: Backend> Output<B> {
    pub fn new(mut terminal: Terminal<B>) -> Result<Self, B::Error> {
        terminal.hide_cursor()?;
        Ok(Self {
            terminal,
            // Another one than any terminal has, so that everything is new.
            area: Rect::ZERO,
            shown: Vec::new(),
        })
    }

    pub fn draw(&mut self, draw: impl FnOnce(&mut Frame)) -> Result<(), B::Error> {
        let terminal = &mut self.terminal;
        // Clears the terminal when its size is another one.
        terminal.autoresize()?;
        let area = terminal.get_frame().area();
        if self.area != area {
            self.area = area;
            self.shown.clear();
            self.shown
                .resize(area.area() as usize, Mark::of(&Cell::EMPTY));
            // Gives back the two screens that ratatui has now.
            terminal.swap_buffers();
            *terminal.current_buffer_mut() = Buffer::default();
            terminal.swap_buffers();
        }
        *terminal.current_buffer_mut() = Buffer::empty(area);
        draw(&mut terminal.get_frame());
        let next = mem::take(terminal.current_buffer_mut());

        let changed = changes(&mut self.shown, &next);
        terminal.backend_mut().draw(changed)?;
        terminal.backend_mut().flush()
    }
}

/// What to write, so that a terminal that has `shown` shows `next`.
fn changes<'a>(
    shown: &'a mut [Mark],
    next: &'a Buffer,
) -> impl Iterator<Item = (u16, u16, &'a Cell)> {
    static BLANK: Cell = Cell::EMPTY;

    let cells = &next.content;
    // The places before these are covered by a wide character, or have to be written in any case.
    let (mut covered, mut again) = (0, 0);
    (0..cells.len()).flat_map(move |index| {
        let now = Mark::of(&cells[index]);
        let before = mem::replace(&mut shown[index], now);
        let is_same = now == before && index >= again;
        // A wide one that is gone or partly covered leaves nothing useful in its other places.
        if !is_same || index < covered {
            again = again.max(index + before.width());
        }
        let mut places = index..index;
        if index >= covered {
            covered = index + now.width();
            // Some terminals take this mark after a character for nothing, and show the next place too.
            let is_unsure = now.width() > 1 && cells[index].symbol().contains('\u{FE0F}');
            let end = match is_unsure {
                true => covered.min(cells.len()),
                false => index + 1,
            };
            let mut others = index + 1..end;
            if !is_same || others.any(|place| shown[place] != Mark::of(&cells[place])) {
                places = index..end;
            }
        }
        // The character itself comes last. It covers the others on most terminals, and the cursor is
        // moved after it, wherever it is then.
        places.rev().map(move |place| {
            let (x, y) = next.pos_of(place);
            let is_other_wide = place > index && Mark::of(&cells[place]).width() > 1;
            (x, y, if is_other_wide { &BLANK } else { &cells[place] })
        })
    })
}

/// Stands for a character with its colors. The last four bits are how many places it takes.
#[derive(Clone, Copy, PartialEq)]
struct Mark(u64);

impl Mark {
    /// Quick to work out, because every drawing does it for each place. It is good enough where nobody
    /// tries to find two characters that get the same.
    fn of(cell: &Cell) -> Self {
        // Odd numbers without a pattern, so that a difference in one part is never lost.
        const MIX: [u64; 3] = [
            0x9e37_79b9_7f4a_7c15,
            0xbf58_476d_1ce4_e5b9,
            0x94d0_49bb_1331_11eb,
        ];

        let symbol = cell.symbol();
        let mut mixed = 0_u64;
        for part in symbol.as_bytes().chunks(8) {
            let mut number = [0; 8];
            number[..part.len()].copy_from_slice(part);
            mixed = (mixed.rotate_left(29) ^ u64::from_ne_bytes(number)).wrapping_mul(MIX[0]);
        }
        let colors = u64::from(number(cell.fg)) << 32 | u64::from(number(cell.bg));
        mixed = mixed
            .wrapping_add(colors.wrapping_mul(MIX[1]))
            .wrapping_add(u64::from(cell.modifier.bits()).wrapping_mul(MIX[2]));
        let width = match symbol.len() {
            1 => 1,
            _ => cell.cell_width().clamp(1, 15),
        };
        Self((mixed ^ mixed >> 32) & !15 | u64::from(width))
    }

    fn width(self) -> usize {
        (self.0 & 15) as usize
    }
}

/// Another one for each color.
fn number(color: Color) -> u32 {
    match color {
        Color::Reset => 0,
        Color::Black => 1,
        Color::Red => 2,
        Color::Green => 3,
        Color::Yellow => 4,
        Color::Blue => 5,
        Color::Magenta => 6,
        Color::Cyan => 7,
        Color::Gray => 8,
        Color::DarkGray => 9,
        Color::LightRed => 10,
        Color::LightGreen => 11,
        Color::LightYellow => 12,
        Color::LightBlue => 13,
        Color::LightMagenta => 14,
        Color::LightCyan => 15,
        Color::White => 16,
        Color::Indexed(index) => 1 << 24 | u32::from(index),
        Color::Rgb(red, green, blue) => 2 << 24 | u32::from_be_bytes([0, red, green, blue]),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;
    use ratatui::style::{Modifier, Style};

    use super::*;

    /// A terminal, with the cursor where the last character has left it.
    struct Shown {
        /// Nothing where a wide character from before goes on.
        places: Vec<Option<Cell>>,
        /// Whether it knows that U+FE0F makes some characters wide.
        knows_mark: bool,
        cursor: usize,
        last: usize,
    }

    impl Shown {
        fn new(length: usize, knows_mark: bool) -> Self {
            Self {
                places: vec![Some(Cell::EMPTY); length],
                knows_mark,
                cursor: 0,
                last: usize::MAX - 1,
            }
        }

        fn width(&self, cell: &Cell) -> usize {
            match cell.symbol().contains('\u{FE0F}') && !self.knows_mark {
                true => 1,
                false => cell.cell_width() as usize,
            }
        }

        fn write(&mut self, at: usize, cell: &Cell) {
            // The backend only moves the cursor when the place is not the one after the last.
            if at != self.last + 1 {
                self.cursor = at;
            }
            self.last = at;
            let start = self.cursor;
            self.cursor += self.width(cell);
            for place in start..self.cursor {
                self.clear(place);
                self.places[place] = None;
            }
            self.places[start] = Some(cell.clone());
        }

        /// Half of a wide character cannot stay.
        fn clear(&mut self, place: usize) {
            let start = (0..=place).rfind(|place| self.places[*place].is_some());
            let start = start.unwrap_or(place);
            let rest = self.places[start + 1..].iter();
            let end = start + 1 + rest.take_while(|cell| cell.is_none()).count();
            if end - start > 1 {
                self.places[start..end].fill(Some(Cell::new("?")));
            }
        }

        /// What it has to show in the end.
        fn check(&self, next: &Buffer, round: usize) {
            let mut at = 0;
            while at < next.content.len() {
                let cell = &next.content[at];
                let end = at + cell.cell_width() as usize;
                assert_eq!(self.places[at].as_ref(), Some(cell), "{at} in {round}");
                for place in at + 1..end {
                    let is = self.places[place].as_ref();
                    if at + self.width(cell) == end {
                        assert_eq!(is, None, "{place} in {round}");
                    } else {
                        let other = &next.content[place];
                        let is_wide = other.cell_width() > 1;
                        let should = if is_wide { &Cell::EMPTY } else { other };
                        assert_eq!(is, Some(should), "{place} in {round}");
                    }
                }
                at = end;
            }
        }
    }

    #[test]
    fn small_changes_lead_to_the_same_as_writing_everything() {
        const TEXTS: [&str; 10] = ["a", "b", " ", "é", "─", "漢", "🚀", "⚙️", "👩‍💻", "क्क्क्क"];
        const COLORS: [Color; 4] = [
            Color::Reset,
            Color::Red,
            Color::Indexed(1),
            Color::Rgb(1, 2, 3),
        ];

        let mut random = 7_u64;
        let mut pick = |count: usize| {
            random = random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (random >> 33) as usize % count
        };
        let area = Rect::new(0, 0, 12, 3);
        let length = area.area() as usize;
        let mut screens = [true, false].map(|knows_mark| Shown::new(length, knows_mark));
        let mut shown = vec![Mark::of(&Cell::EMPTY); length];
        let mut texts = Vec::new();
        for round in 0..20_000 {
            // Mostly a small change of the screen before.
            if pick(20) == 0 {
                texts.clear();
            }
            for _ in 0..pick(4) {
                let style = Style::new()
                    .fg(COLORS[pick(4)])
                    .bg(COLORS[pick(4)])
                    .add_modifier([Modifier::BOLD, Modifier::REVERSED][pick(2)]);
                texts.push((pick(12) as u16, pick(3) as u16, TEXTS[pick(10)], style));
            }
            let mut next = Buffer::empty(area);
            for (x, y, text, style) in &texts {
                next.set_string(*x, *y, text, *style);
            }
            for screen in &mut screens {
                // Drawing starts with a move of the cursor.
                screen.last = usize::MAX - 1;
            }
            for (x, y, cell) in changes(&mut shown, &next) {
                for screen in &mut screens {
                    screen.write(next.index_of(x, y), cell);
                }
            }
            for screen in &screens {
                screen.check(&next, round);
            }
        }
    }

    #[test]
    fn writes_only_what_changed() {
        let mut output = Output::new(Terminal::new(TestBackend::new(20, 2)).unwrap()).unwrap();
        let mut show = |text: &'static str| {
            output.terminal.backend_mut().clear().unwrap();
            output
                .draw(|frame| frame.render_widget(text, frame.area()))
                .unwrap();
            output.terminal.backend().to_string()
        };
        assert!(show("CPU 10%").contains("CPU 10%"));
        // The rest is not written again, and was cleared behind its back.
        assert!(show("CPU 12%").contains("     2 "));
        assert!(output.terminal.current_buffer_mut().content.is_empty());
        output.terminal.swap_buffers();
        assert!(output.terminal.current_buffer_mut().content.is_empty());
    }
}
