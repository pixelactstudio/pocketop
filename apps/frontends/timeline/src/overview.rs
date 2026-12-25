//! The live pages with programs: the overview, and all processes.

use kit::rows::View;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Device, Hit, Page, VIEWS};
use crate::paint::*;
use crate::parts::Canvas;
use crate::scene::Scene;
use crate::sheet::Sheet;
use crate::words::{self, count, width};

/// From this height on, every part has a row for its title.
pub const BANDS: u16 = 34;

/// How many rows each part of the machine gets.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plan {
    cpu: u16,
    cores: u16,
    memory: u16,
    disk: u16,
    network: u16,
    cards: u16,
}

impl Plan {
    /// For a page of this height, with rows of cores and of cards. The programs get all that is left,
    /// and that is never next to nothing.
    fn new(height: u16, cores: u16, cards: u16, adapters: u16) -> Self {
        let mut plan = match height {
            0..12 => Self::rows([2, 0, 0, 0, 0, 0]),
            12..18 => Self::rows([2, 0, 1, 2, 2, 0]),
            18..BANDS => Self::rows([3, 2, 1, 2, 2, 0]),
            BANDS..60 => Self::rows([5, 8, 2, 4, 2, 2]),
            60..80 => Self::rows([8, 8, 4, 6, 4, 8]),
            _ => Self::rows([10, 16, 4, 6, 6, 8]),
        };
        plan.cores = plan.cores.min(cores);
        plan.cards = plan.cards.min(cards);
        if height >= BANDS {
            plan.network = plan.network.max(adapters);
        }
        let programs = (height * 3 / 10).min(22);
        while plan.height(height >= BANDS) + programs > height && plan.shrink() {}
        plan
    }

    fn rows([cpu, cores, memory, disk, network, cards]: [u16; 6]) -> Self {
        Self {
            cpu,
            cores,
            memory,
            disk,
            network,
            cards,
        }
    }

    /// With the row that names the leaders, and one row for each title.
    fn height(&self, has_bands: bool) -> u16 {
        let Self {
            cpu,
            cores,
            memory,
            disk,
            network,
            cards,
        } = *self;
        let all = [cpu, cores, memory, disk, network, cards];
        let titles = all.iter().filter(|rows| **rows > 0).count() as u16;
        all.iter().sum::<u16>() + 1 + if has_bands { titles } else { 0 }
    }

    /// Takes away where most is left. False when nothing can go any more.
    fn shrink(&mut self) -> bool {
        let all = [
            (&mut self.cpu, 3, 1),
            (&mut self.cores, 2, 1),
            (&mut self.memory, 1, 1),
            (&mut self.disk, 2, 2),
            (&mut self.network, 2, 2),
            (&mut self.cards, 1, 1),
        ];
        let most = all
            .into_iter()
            .filter(|(rows, least, _)| **rows > *least)
            .max_by_key(|(rows, least, _)| **rows - *least);
        most.map(|(rows, _, by)| *rows -= by).is_some()
    }
}

/// The widths of the words on the left and of the numbers. The sheet of time gets all the rest.
pub fn widths(area: Rect) -> (u16, u16) {
    match area.width {
        0..60 => (10, 11),
        60..100 => (15, 22),
        100..130 => (18, 32),
        130..180 => (24, 34),
        _ => (20, 62),
    }
}

impl<'a> Canvas<'a> {
    /// A page of the last minutes.
    pub fn live(app: &'a mut App, buf: &'a mut Buffer, area: Rect, label: u16, nums: u16) -> Self {
        let sheet = Sheet::new(area, label, nums);
        let scene = Scene::live(&app.model, app.cursor, sheet.width);
        Self {
            app,
            buf,
            sheet,
            scene: scene.into(),
            has_bands: area.height >= BANDS,
        }
    }

    /// The axis of the last minutes, on which a click chooses a moment. Returns the row below.
    pub fn live_axis(&mut self, y: u16) -> u16 {
        let axis = self.scene.axis.clone();
        let is_cut = self.app.model.oldest() - axis.from > 60_000;
        let text = if is_cut {
            "since the start".into()
        } else {
            format!("last {}", words::long(axis.span()))
        };
        self.app.live_sheet(self.sheet.rows(y, u16::MAX), &axis);
        self.axis(y, &text)
    }

    /// The sentences about the moment, over the full width.
    pub fn moment_in_words(&mut self, y: u16) -> u16 {
        let area = self.sheet.area;
        let rows = match area {
            _ if area.height < 12 => 0,
            _ if area.height < BANDS || area.width >= 180 => 1,
            _ => 2,
        };
        let spot = Rect::new(area.x + 1, y, area.width.saturating_sub(2), rows);
        self.telling().draw(self.buf, spot);
        y + rows
    }

    /// The row of time, and the empty sheet below it.
    pub fn axis(&mut self, y: u16, what: &str) -> u16 {
        let sheet = self.sheet;
        put(self.buf, sheet.label, y, sheet.label_room(), what, DIM);
        let axis = &self.scene.axis;
        let flag = axis.cursor.map(|_| self.moment(axis.moment));
        sheet.times(self.buf, &self.scene.axis, y, flag.as_deref());
        if flag.is_some() {
            let x = sheet.nums;
            hint(self.buf, x, y, sheet.end, "0", "back to now");
            let spot = Rect::new(x, y, sheet.nums_room(), 1);
            self.app.hit(spot, Hit::Key(KeyCode::Char('0')));
            if !self.scene.is_past && self.is_wide() && self.app.has_agent() {
                let next = hint(self.buf, x + 17, y, sheet.end, "h", "this time in History");
                let spot = Rect::new(x + 17, y, next - (x + 17), 1);
                self.app.hit(spot, Hit::Key(KeyCode::Char('h')));
            }
        }
        sheet.lay(self.buf, y + 1);
        y + 1
    }

    /// Comes last, over everything on the sheet.
    pub fn end(&mut self, y: u16) {
        self.sheet.lines(self.buf, &self.scene.axis, y);
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let (label, nums) = widths(area);
    let cores = app.model.now.cpu.as_ref().map_or(0, |cpu| cpu.cores.len());
    let cards = app.model.now.gpus.len();
    let mut page = Canvas::live(app, buf, area, label, nums);
    let y = page.moment_in_words(area.y);
    let top = page.live_axis(y);
    let end = area.bottom();
    let height = end.saturating_sub(top);
    if page.app.has_cores {
        let y = page.short_processor(top, cores);
        page.all_cores(y, end);
        page.end(top);
        return;
    }
    // Who asks for the virtual adapters wants to see them.
    let adapters = if page.app.has_virtuals {
        page.app.adapters().len().min(8)
    } else {
        0
    };
    let mut plan = Plan::new(height, cores as u16, cards as u16, adapters as u16);
    // Programs take two rows each, and no row should be left over.
    let left = height.saturating_sub(plan.height(page.has_bands));
    plan.cpu += u16::from(page.has_bands && left % 2 == 1);
    let y = page.processor(top, plan.cpu);
    let y = page.cores(y, plan.cores);
    let y = if plan.memory > 0 {
        page.memory(y, plan.memory)
    } else {
        y
    };
    let mut y = y;
    for (device, rows) in [(Device::Disk, plan.disk), (Device::Network, plan.network)] {
        if rows > 0 {
            y = page.device(device, y, rows);
        }
    }
    let y = page.cards(y, plan.cards);
    let lines = page.groups();
    page.programs(y, end, "PROGRAMS", &lines, true);
    page.end(top);
}

pub fn processes(app: &mut App, buf: &mut Buffer, area: Rect) {
    let (label, nums) = widths(area);
    let label = label + label / 2;
    let count_of = app.model.now.processes.len();
    let mut page = Canvas::live(app, buf, area, label, nums);
    let y = page.moment_in_words(area.y);
    let top = page.live_axis(y);
    let end = area.bottom();
    let y = page.short_processor(top, count_of * 2);
    let y = page.controls(y);
    let rows = page.app.rows.clone();
    let lines = page.processes(&rows);
    let title = count(count_of, "PROCESS", "PROCESSES");
    page.programs(y, end, &title, &lines, false);
    page.end(top);
}

impl Canvas<'_> {
    /// The whole processor above a list, so that one sees which row makes its peaks.
    /// When the list has few rows, it gets the room that they leave, and the memory too.
    pub fn short_processor(&mut self, y: u16, list: usize) -> u16 {
        let (least, most) = match self.sheet.area.height {
            0..12 => return y,
            12..BANDS => (2, 3),
            BANDS..60 => (4, 9),
            _ => (6, 16),
        };
        let left = usize::from(self.sheet.area.bottom().saturating_sub(y + 4));
        let spare = left.saturating_sub(list);
        let y = self.processor(y, spare.clamp(least, most) as u16);
        match spare.saturating_sub(most + 2) {
            rows @ 3.. => self.memory(y, rows.min(12) as u16),
            _ => y,
        }
    }

    /// How the processes are ordered, and what one can do with them.
    fn controls(&mut self, y: u16) -> u16 {
        let area = self.sheet.area;
        fill(self.buf, Rect::new(area.x, y, area.width, 1), GROUND);
        let mut x = self.sheet.label;
        let view = self.app.rows.view;
        for (one, key, name) in VIEWS {
            let spot = key_button(self.buf, x, y, &key.to_string(), name, one == view);
            self.app.hit(spot, Hit::View(one));
            x = spot.right() + 1;
        }
        x += 1;
        let end = self.sheet.end;
        let mut hints: Vec<(&str, &str, KeyCode)> = Vec::new();
        if view != View::List {
            let words = if self.app.is_all_folded() {
                "open all"
            } else {
                "close all"
            };
            hints.push(("a", words, KeyCode::Char('a')));
            hints.push(("space", "one", KeyCode::Char(' ')));
        }
        hints.push(("enter", "closely", KeyCode::Enter));
        hints.push(("x", "end", KeyCode::Char('x')));
        for (key, what, code) in hints {
            let next = hint(self.buf, x, y, end, key, what);
            if next > x {
                self.app.hit(Rect::new(x, y, next - x, 1), Hit::Key(code));
                x = next + 2;
            }
        }
        self.finder(x, y);
        y + 1
    }

    /// The search, or how to begin one.
    pub fn finder(&mut self, x: u16, y: u16) {
        let end = self.sheet.end;
        let filter = if self.app.page == Page::History {
            &self.app.past.filter
        } else {
            &self.app.rows.filter
        };
        let spot = Rect::new(x, y, end.saturating_sub(x), 1);
        if self.app.is_typing || !filter.is_empty() {
            let x = bold(self.buf, x, y, 2, "/", KEY) + 1;
            let text = if self.app.is_typing {
                format!("{filter}▏")
            } else {
                filter.clone()
            };
            // The end of a long text is where one writes.
            let room = end.saturating_sub(x);
            let skip = width(&text).saturating_sub(room);
            let text: String = text.chars().skip(skip.into()).collect();
            bold(self.buf, x, y, room, &text, HIGH);
        } else {
            hint(self.buf, x, y, end, "/", "find");
        }
        self.app.hit(spot, Hit::Key(KeyCode::Char('/')));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_always_have_room() {
        for height in 10..120 {
            for (cores, cards, adapters) in [(1, 0, 0), (32, 4, 8), (128, 8, 0)] {
                let plan = Plan::new(height, cores, cards, adapters);
                let left = height.saturating_sub(plan.height(height >= BANDS));
                assert!(left >= 4, "{height}: {plan:?}");
            }
        }
    }
}
