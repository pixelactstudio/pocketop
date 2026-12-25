//! The page of the past: the time that one looks at, one large graph that leads, all others as slim
//! companions on the same axis, the programs of that time, and what happened.

mod calendar;
mod chart;
mod loose;
mod page;
mod picture;
mod programs;
mod strip;
mod trail;

use kit::clock::DAY;
use kit::{Machine, Past};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use crate::app::{App, Hit};
use crate::model::{Gid, Model, Use, What, add, count};

use loose::Loose;

pub use calendar::draw as draw_calendar;
pub use page::{draw, prepare};

/// What a graph of the past can show. One of them leads, the others stand below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    Of(What),
    Heat,
    Cards,
    Battery,
}

impl Reading {
    const ALL: [Self; 7] = [
        Self::Of(What::Cpu),
        Self::Of(What::Memory),
        Self::Of(What::Disk),
        Self::Of(What::Network),
        Self::Heat,
        Self::Cards,
        Self::Battery,
    ];

    fn metrics(self) -> &'static [&'static str] {
        match self {
            Self::Of(What::Cpu) => &["cpu.used_percent"],
            Self::Of(What::Memory) => &["memory.used_percent"],
            Self::Of(What::Disk) => &["disk.read_rate", "disk.write_rate"],
            Self::Of(What::Network) => &["network.down_rate", "network.up_rate"],
            Self::Heat => &["temperature.celsius"],
            Self::Cards => &["gpu.used_percent"],
            Self::Battery => &["battery.percent"],
        }
    }
}

/// What stands where the archive did not answer yet.
const READING: &str = "Reading the records";

/// Without this, a page that is still empty would say that there is nothing.
fn is_reading(app: &App) -> bool {
    let past = &app.history.past;
    if !past.window.series.is_empty() || past.failure.is_some() {
        return false;
    }
    let has_records = app.model.extra.status.oldest.is_some();
    has_records && (past.whole.series.is_empty() || app.api.is_waiting())
}

pub struct History {
    pub past: Past,
    /// What the large graph shows.
    lead: Reading,
    loose: Loose,
    /// So many entries further down than the cursor, when the wheel moved the trail.
    pub scrolled: isize,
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
            lead: Reading::ALL[0],
            loose: Loose::default(),
            scrolled: 0,
        }
    }

    /// False when the key means nothing here.
    pub fn key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            _ if self.past.calendar.is_open => _ = self.past.key(key),
            KeyCode::Char('p') => self.past.peak(self.lead.metrics()),
            KeyCode::Char('r') => self.turn(1),
            KeyCode::Char('R') => self.turn(-1),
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

    /// Another graph takes the lead.
    fn turn(&mut self, by: isize) {
        let all = self.readings();
        let at = all.iter().position(|reading| *reading == self.lead);
        let next = (at.unwrap_or(0) as isize + by).rem_euclid(all.len() as isize);
        self.lead = all[next as usize];
    }

    /// Those that this archive has.
    fn readings(&self) -> Vec<Reading> {
        let series = &self.past.window.series;
        let has = |metric: &str| series.iter().any(|one| one.metric == metric);
        let is_there = |reading: &Reading| match reading {
            Reading::Of(_) => true,
            other => has(other.metrics()[0]),
        };
        Reading::ALL.into_iter().filter(is_there).collect()
    }

    pub fn press(&mut self, hit: Hit, column: u16, width: u16) {
        self.scrolled = 0;
        match hit {
            Hit::Strip => self.slide(column, width),
            Hit::Chart => self.past.stand(self.past.time(column, width)),
            Hit::Range(range) => self.past.choose(range),
            Hit::Shift(by) => self.past.shift(by),
            Hit::Calendar => self.past.open_calendar(),
            Hit::Press(press) => self.past.press_calendar(press),
            Hit::Lead(reading) => self.lead = reading,
            Hit::Problems(only) => self.past.only_problems = only,
            Hit::Back => self.past.back(),
            _ => {}
        }
    }

    /// Moves the window to a place in the strip of the whole archive.
    fn slide(&mut self, column: u16, width: u16) {
        let past = &mut self.past;
        let part = (f64::from(column) + 0.5) / f64::from(width.max(1));
        let at = past.oldest + ((past.now - past.oldest) as f64 * part) as i64;
        if past.range.is_none() {
            // Picked dates stay whole. The cursor takes the page there.
            return past.stand(at);
        }
        let long = past.width();
        past.cursor = None;
        past.to = (at + long / 2).clamp((past.oldest + long).min(past.now), past.now);
        past.from = past.to - long;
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

    /// Takes the answers of the archive. True when there were any.
    pub fn woken(&mut self, model: &mut Model) -> bool {
        let is_new = self.past.woken() | self.loose.woken(model);
        if is_new {
            self.color(model);
        }
        is_new
    }

    /// Programs of the past get their group, and the heavy ones a color, if there is a free one.
    fn color(&self, model: &mut Model) {
        const LOOKS: u16 = 60;
        const MOST: usize = 8;
        let (mut sums, mut all): (Vec<(Gid, Use)>, Use) = (Vec::new(), Use::default());
        for look in 0..LOOKS {
            let time = self.past.time(look, LOOKS);
            let part = self.past.part(time);
            for name in part.iter().flat_map(|part| &part.groups) {
                model.meet_unit(&name.name);
            }
            let own = part.map(|part| picture::Who::new(model, part).groups);
            let loose = self.loose.at(time).to_vec();
            for (id, used) in own.into_iter().flatten().chain(loose) {
                let used = used.map(|sum| sum / f64::from(LOOKS));
                add(&mut all, &used, 1.0);
                count(&mut sums, id, &used);
            }
        }
        let mut heavy: Vec<(Gid, f64)> = sums
            .iter()
            .map(|(id, used)| (*id, model.weight(used, &all)))
            .filter(|(id, weight)| *weight > 0.01 && !model.is_kernel(*id))
            .collect();
        heavy.sort_by(|a, b| b.1.total_cmp(&a.1));
        let heavy: Vec<Gid> = heavy.into_iter().take(MOST).map(|one| one.0).collect();
        model.lend(&heavy);
    }
}
