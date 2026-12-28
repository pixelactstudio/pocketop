//! Writes to the terminal what has changed. ratatui remembers whole screens for that, which was half of
//! the memory of this program. A number for each character is enough to tell whether it is another one.

use std::hash::{Hash, Hasher};
use std::mem;

use ratatui::backend::Backend;
use ratatui::buffer::{Buffer, Cell, CellWidth};
use ratatui::layout::Rect;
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
    // The places before these are covered by a wide character, or have to be written in any case.
    let (mut covered, mut again) = (0, 0);
    let cells = next.content.iter().zip(shown).enumerate();
    cells.filter_map(move |(index, (cell, shown))| {
        let now = Mark::of(cell);
        let before = mem::replace(shown, now);
        let is_same = now == before && index >= again;
        // A wide one that is gone or partly covered leaves nothing useful in its other places.
        if !is_same || index < covered {
            again = again.max(index + before.width());
        }
        if index < covered {
            return None;
        }
        // Some terminals take this mark after a character for nothing, and show the next place too.
        let is_unsure = now.width() > 1 && cell.symbol().contains('\u{FE0F}');
        if !is_unsure {
            covered = index + now.width();
        }
        if is_same {
            return None;
        }
        if is_unsure {
            again = again.max(index + now.width());
        }
        let (x, y) = next.pos_of(index);
        Some((x, y, cell))
    })
}

/// Stands for a character with its colors. The last two bits are how many places it takes.
#[derive(Clone, Copy, PartialEq)]
struct Mark(u64);

impl Mark {
    fn of(cell: &Cell) -> Self {
        let mut mixer = Mixer(0);
        let symbol = cell.symbol();
        mixer.write(symbol.as_bytes());
        (cell.fg, cell.bg, cell.underline_color, cell.modifier).hash(&mut mixer);
        let width = match symbol.len() {
            1 => 1,
            _ => cell.cell_width().clamp(1, 3),
        };
        Self(mixer.0 & !3 | u64::from(width))
    }

    fn width(self) -> usize {
        (self.0 & 3) as usize
    }
}

/// Fast, and good enough where nobody tries to find two that are the same.
struct Mixer(u64);

impl Mixer {
    fn add(&mut self, number: u64) {
        let mixed = (self.0.rotate_left(5) ^ number).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 32);
    }
}

impl Hasher for Mixer {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut number = [0; 8];
            number[..part.len()].copy_from_slice(part);
            self.add(u64::from_ne_bytes(number));
        }
    }

    fn write_u8(&mut self, number: u8) {
        self.add(number.into());
    }

    fn write_u16(&mut self, number: u16) {
        self.add(number.into());
    }

    fn write_isize(&mut self, number: isize) {
        self.add(number as u64);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;
    use ratatui::style::{Color, Modifier, Style};

    use super::*;

    /// Each place of a terminal. Nothing where a wide character from before goes on.
    struct Shown(Vec<Option<Cell>>);

    impl Shown {
        fn write(&mut self, at: usize, cell: &Cell) {
            // As on the terminals for which it is written twice.
            let is_single = cell.symbol().contains('\u{FE0F}');
            let width = if is_single {
                1
            } else {
                cell.cell_width() as usize
            };
            for place in at..at + width {
                self.clear(place);
                self.0[place] = None;
            }
            self.0[at] = Some(cell.clone());
        }

        /// Half of a wide character cannot stay.
        fn clear(&mut self, place: usize) {
            let start = (0..=place).rfind(|place| self.0[*place].is_some());
            let start = start.unwrap_or(place);
            let rest = self.0[start + 1..].iter();
            let end = start + 1 + rest.take_while(|cell| cell.is_none()).count();
            if end - start > 1 {
                self.0[start..end].fill(Some(Cell::new("?")));
            }
        }
    }

    #[test]
    fn small_changes_lead_to_the_same_as_writing_everything() {
        const TEXTS: [&str; 9] = ["a", "b", " ", "é", "─", "漢", "🚀", "⚙️", "👩‍💻"];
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
        let mut screen = Shown(vec![Some(Cell::EMPTY); length]);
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
                texts.push((pick(10) as u16, pick(3) as u16, TEXTS[pick(9)], style));
            }
            let mut next = Buffer::empty(area);
            for (x, y, text, style) in &texts {
                next.set_string(*x, *y, text, *style);
            }
            for (x, y, cell) in changes(&mut shown, &next) {
                screen.write(next.index_of(x, y), cell);
            }
            let mut whole = Shown(vec![Some(Cell::new("?")); length]);
            for (x, y, cell) in changes(&mut vec![Mark(1); length], &next) {
                whole.write(next.index_of(x, y), cell);
            }
            assert!(!whole.0.contains(&Some(Cell::new("?"))), "round {round}");
            for (place, (is, should)) in screen.0.iter().zip(&whole.0).enumerate() {
                assert_eq!(is, should, "place {place} in round {round}");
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
