//! The page of the past: a calendar of all that was recorded, the graphs of the time that one looks at,
//! the programs of that time, and what happened.

mod dates;
mod loose;
mod page;
mod picture;
mod trail;

use kit::clock::DAY;
use kit::{Date, Machine, Past};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use crate::app::{App, Hit};
use crate::model::{Gid, Model, Use, count};

use loose::Loose;

pub use dates::tile;
pub use page::draw;

/// What stands where the archive did not answer yet.
pub const READING: &str = "Reading the records";

/// Without this, a page that is still empty would say that there is nothing.
pub fn is_reading(app: &App) -> bool {
    let past = &app.history.past;
    if !past.window.series.is_empty() || past.failure.is_some() {
        return false;
    }
    let has_records = app.model.extra.status.oldest.is_some();
    has_records && (past.whole.series.is_empty() || app.api.is_waiting())
}

pub struct History {
    pub past: Past,
    loose: Loose,
    /// So many entries further down than the cursor, when the wheel moved the trail.
    pub scrolled: isize,
    /// The dates that the mouse goes over with its button down.
    pub drawn: Option<(Date, Date)>,
    has_glanced: bool,
}

impl History {
    pub fn new(machine: &Machine) -> Self {
        let mut past = Past::new(machine);
        if !machine.extra.source.agent {
            // The log of the system is still there.
            past.oldest = past.now - 8 * DAY;
        }
        Self {
            past,
            loose: Loose::default(),
            scrolled: 0,
            drawn: None,
            has_glanced: false,
        }
    }

    /// False when the key means nothing here.
    pub fn key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            _ if self.past.calendar.is_open => _ = self.past.key(key),
            KeyCode::Char('p') => self.past.peak(&["cpu.used_percent"]),
            _ if !self.past.key(key) => return false,
            _ => {}
        }
        self.scrolled = 0;
        true
    }

    /// The calendar is open, or one searches in what happened. That ends first.
    pub fn is_asking(&self) -> bool {
        self.past.calendar.is_open || !self.past.filter.is_empty()
    }

    pub fn press(&mut self, hit: Hit, column: u16, width: u16) {
        self.scrolled = 0;
        match hit {
            Hit::Day(date) => self.drawn = Some((date, date)),
            Hit::Chart => self.past.stand(self.past.time(column, width)),
            Hit::Range(range) => self.past.choose(range),
            Hit::Shift(by) => self.past.shift(by),
            Hit::Calendar => self.past.open_calendar(),
            Hit::Press(press) => self.past.press_calendar(press),
            Hit::Problems(only) => self.past.only_problems = only,
            Hit::Now => self.past.back(),
            _ => {}
        }
    }

    pub fn drag(&mut self, to: Date) -> bool {
        let drawn = self.drawn.as_mut().filter(|drawn| drawn.1 != to);
        drawn.map(|drawn| drawn.1 = to).is_some()
    }

    /// The button went up: shows the dates that were drawn.
    pub fn drop(&mut self) -> bool {
        let Some((from, to)) = self.drawn.take() else {
            return false;
        };
        let (first, last) = self.past.calendar.ends;
        let (from, to) = (from.min(to).max(first), from.max(to).min(last));
        if from <= to {
            self.past.show_dates(from, to);
        }
        true
    }

    /// Opens the hour around something that happened.
    pub fn show(&mut self, time: i64) {
        self.scrolled = 0;
        self.past.show(time);
    }

    /// Opens the last minutes, at a time that one saw on a live graph.
    pub fn visit(&mut self, time: i64) {
        const QUARTER: usize = 1;
        self.scrolled = 0;
        self.past.back();
        self.past.choose(QUARTER);
        self.past.stand(time);
    }

    /// Reads the archive once for the calendar on the home screen. The page then opens at once.
    pub fn glance(&mut self) {
        const COLUMNS: usize = 60;
        if !self.has_glanced {
            self.has_glanced = true;
            self.past.need(COLUMNS);
        }
    }

    /// Takes the answers of the archive. True when there were any.
    pub fn woken(&mut self, model: &mut Model) -> bool {
        let is_new = self.past.woken() | self.loose.woken(model);
        if is_new {
            self.color(model);
        }
        is_new
    }

    /// Programs of the past get their group, and the heavy ones a color. One that was busy only for a
    /// short time needs one too, because its peak is what one asks about.
    fn color(&self, model: &mut Model) {
        const LOOKS: u16 = 60;
        const MOST: usize = 9;
        /// How much one busy moment counts against all of the time.
        const PEAK: f64 = 0.3;
        let mut sums: Vec<(Gid, f64, f64)> = Vec::new();
        for look in 0..LOOKS {
            let time = self.past.time(look, LOOKS);
            let part = self.past.part(time);
            for name in part.iter().flat_map(|part| &part.groups) {
                model.meet_unit(&name.name);
            }
            let own = part.map(|part| picture::Who::new(model, part).groups);
            let mut then: Vec<(Gid, Use)> = own.unwrap_or_default();
            for (id, used) in self.loose.at(time) {
                count(&mut then, *id, used);
            }
            // Against the whole machine, so that a quiet hour has no peaks.
            for (id, used) in then {
                let share = used[0] / 100.0;
                match sums.iter_mut().find(|sum| sum.0 == id) {
                    Some(sum) => *sum = (id, sum.1 + share, sum.2.max(share)),
                    None => sums.push((id, share, share)),
                }
            }
        }
        let mut heavy: Vec<(Gid, f64)> = sums
            .iter()
            .map(|(id, sum, peak)| (*id, sum / f64::from(LOOKS) + peak * PEAK))
            .filter(|(id, weight)| *weight > 0.002 && !model.is_kernel(*id))
            .collect();
        heavy.sort_by(|a, b| b.1.total_cmp(&a.1));
        let heavy: Vec<Gid> = heavy.into_iter().take(MOST).map(|one| one.0).collect();
        model.lend(&heavy);
    }
}
