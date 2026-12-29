//! The state of a History page: which part of the archive one looks at, what is loaded for it, and the
//! keys. How it looks is up to each face.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use jiff::ToSpan;
use jiff::civil::Date;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::calendar::{Calendar, Mark, Press};
use crate::clock::{self, DAY, HOUR, MINUTE};
use crate::{Archive, Event, Failure, LogLine, Machine, Missing, Moment, Part, Topic, Window};

/// The ranges that one can always choose from. The last one is the whole archive.
pub const RANGES: [(&str, Option<i64>); 10] = [
    ("5m", Some(5 * MINUTE)),
    ("15m", Some(15 * MINUTE)),
    ("1h", Some(HOUR)),
    ("6h", Some(6 * HOUR)),
    ("1d", Some(DAY)),
    ("7d", Some(7 * DAY)),
    ("30d", Some(30 * DAY)),
    ("90d", Some(90 * DAY)),
    ("1y", Some(365 * DAY)),
    ("all", None),
];

/// What the page starts with.
const START: usize = 4;
/// A record is not finished for about this long.
const FRESH: i64 = MINUTE;
/// More lines of the log than anyone reads.
const LINES: usize = 3000;

/// How bad something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Trouble {
    #[default]
    None,
    Warning,
    Critical,
}

impl Trouble {
    /// From `info`, `warning` or `critical`.
    pub fn of(severity: &str) -> Self {
        match severity {
            "critical" => Self::Critical,
            "warning" => Self::Warning,
            _ => Self::None,
        }
    }
}

impl Event {
    /// What a person would call trouble. A service that somebody stopped is none.
    pub fn trouble(&self) -> Trouble {
        match Trouble::of(&self.severity) {
            Trouble::Warning if matches!(&*self.kind, "alertFiring" | "crash" | "outOfMemory") => {
                Trouble::Warning
            }
            Trouble::Warning if self.kind == "service" && self.message.contains("fail") => {
                Trouble::Warning
            }
            Trouble::Critical => Trouble::Critical,
            _ => Trouble::None,
        }
    }

    /// What happened, in words. Some records say only what, and not to whom.
    pub fn sentence(&self) -> String {
        let who = self.subject.trim_end_matches(".service");
        let text = self.message.replace(".service", "");
        match self.kind.as_str() {
            "alertResolved" => format!("over: {who}, {text}"),
            "alertFiring" => text,
            _ if who.is_empty() || text.contains(who) => text,
            _ => format!("{who} {text}"),
        }
    }
}

/// An event, or a line of the system log.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub time: i64,
    /// Who wrote the line, or what kind of event it is.
    pub source: String,
    pub text: String,
    pub trouble: Trouble,
    pub is_event: bool,
    /// The same line again and again is one entry.
    pub times: usize,
}

enum Ask {
    Whole {
        now: i64,
    },
    Window {
        from: i64,
        to: i64,
        points: usize,
    },
    Logs {
        from: i64,
        to: i64,
    },
    Moment {
        time: i64,
    },
    /// Parts of this length, by where they start.
    Parts {
        part: i64,
        starts: Vec<i64>,
    },
}

enum Told {
    Whole {
        oldest: i64,
        window: Window,
        dates: BTreeMap<Date, Mark>,
    },
    Window(Window),
    Logs {
        from: i64,
        to: i64,
        lines: Vec<LogLine>,
    },
    Moment {
        time: i64,
        moment: Moment,
    },
    Parts {
        part: i64,
        parts: Vec<Part>,
    },
    /// Nothing can be seen, and why.
    Failed(Failure),
    /// Only this is not there.
    Missing(Topic, Failure),
}

/// Asks nothing before [`Past::need`] says that the page is on the screen. All answers come later: see
/// [`Past::woken`].
pub struct Past {
    archive: Sender<Ask>,
    sums: Sender<Ask>,
    told: Receiver<Told>,
    /// Start of the oldest record, and the time of the newest reading.
    pub oldest: i64,
    pub now: i64,
    /// What the graphs show.
    pub from: i64,
    pub to: i64,
    /// Which one of [`RANGES`]. Nothing when the dates were picked.
    pub range: Option<usize>,
    /// The picked dates, in words.
    picked: Option<String>,
    pub calendar: Calendar,
    /// The moment that one looks at.
    pub cursor: Option<i64>,
    /// The readings between `from` and `to`, and what each program used in all of this time. While a new
    /// one loads, this is still the last one.
    pub window: Window,
    /// The whole archive in about 200 steps, for an overview of all that there is, and all events.
    pub whole: Window,
    /// What ran at the cursor.
    pub moment: Option<Moment>,
    /// Why there is nothing to see.
    pub failure: Option<Failure>,
    /// What else could not be read. It is also the newest line of [`Past::trail`].
    pub missing: Missing,
    parts: BTreeMap<i64, Part>,
    part: i64,
    logs: Vec<LogLine>,
    logs_near: Vec<LogLine>,
    /// Events and log lines between `from` and `to`, oldest first.
    trail: Vec<Entry>,
    pub only_problems: bool,
    /// Only entries with this text.
    pub filter: String,
    points: usize,
    asked: Option<(i64, i64, usize)>,
    is_opened: bool,
}

impl Past {
    pub fn new(machine: &Machine) -> Self {
        let now = machine
            .past
            .last()
            .map_or_else(clock::now, |last| last.time);
        let (tell, told) = channel();
        let worker = |archive: Archive| {
            let (to, asks) = channel();
            let tell = tell.clone();
            thread::spawn(move || work(&archive, &asks, &tell));
            to
        };
        let mut calendar = Calendar::new(clock::date(now));
        // Without an agent there is still the log of the system.
        let silent = if machine.extra.source.agent {
            MINUTE
        } else {
            30 * DAY
        };
        let oldest = machine.extra.status.oldest.unwrap_or(now - silent);
        calendar.ends.0 = clock::date(oldest);
        Self {
            archive: worker(machine.archive.clone()),
            sums: worker(machine.archive.clone()),
            told,
            oldest: oldest.min(now - MINUTE),
            now,
            from: now - DAY,
            to: now,
            range: Some(START),
            picked: None,
            calendar,
            cursor: None,
            window: Window::default(),
            whole: Window::default(),
            moment: None,
            failure: None,
            missing: Missing::default(),
            parts: BTreeMap::new(),
            part: 1,
            logs: Vec::new(),
            logs_near: Vec::new(),
            trail: Vec::new(),
            only_problems: false,
            filter: String::new(),
            points: 1,
            asked: None,
            is_opened: false,
        }
    }

    /// Call it when the page is drawn, with the number of columns of its graphs. Asks for what is
    /// missing.
    pub fn need(&mut self, columns: usize) {
        self.points = columns.max(1);
        if !self.is_opened {
            self.is_opened = true;
            self.ask(Ask::Whole { now: self.now });
            self.place(self.now);
        }
        let want = (self.from, self.to, self.points);
        if self.asked != Some(want) {
            self.asked = Some(want);
            self.ask(Ask::Window {
                from: self.from,
                to: self.to,
                points: self.points,
            });
            self.ask(Ask::Logs {
                from: self.from,
                to: self.to,
            });
            self.need_parts();
        }
    }

    fn ask(&self, ask: Ask) {
        let to = if matches!(ask, Ask::Parts { .. }) {
            &self.sums
        } else {
            &self.archive
        };
        let _ = to.send(ask);
    }

    /// The parts are bound to the clock, so when the window moves on with the present, only the newest
    /// ones are missing.
    fn need_parts(&mut self) {
        let part = (self.width() / self.points as i64).max(5000);
        if part != self.part {
            self.part = part;
            self.parts.clear();
        }
        let start = |time: i64| time.div_euclid(part) * part;
        let (first, last) = (start(self.from), start(self.to - 1));
        let long = self.width();
        self.parts
            .retain(|time, _| *time >= first - long && *time <= last + long);
        let starts: Vec<i64> = (0..=(last - first) / part)
            .map(|n| first + n * part)
            .filter(|time| {
                !self
                    .parts
                    .get(time)
                    .is_some_and(|_| time + part + FRESH < self.now)
            })
            .collect();
        self.ask(Ask::Parts { part, starts });
    }

    /// A new reading came. True when the page shows something else now.
    pub fn moved_on(&mut self, now: i64) -> bool {
        let follows = self.follows();
        self.now = now.max(self.now);
        self.calendar.ends.1 = clock::date(self.now);
        let step = (self.width() / self.points as i64).max(5000);
        if self.is_opened && follows && self.cursor.is_none() && self.now - self.to >= step {
            self.place(self.now);
            return true;
        }
        false
    }

    /// Takes the answers that have arrived. True when there were any.
    pub fn woken(&mut self) -> bool {
        let mut is_new = false;
        while let Ok(told) = self.told.try_recv() {
            is_new = true;
            match told {
                Told::Whole {
                    oldest,
                    window,
                    dates,
                } => {
                    self.failure = None;
                    self.oldest = oldest.min(self.now - MINUTE);
                    self.whole = window;
                    self.calendar.marks = dates.into_iter().collect();
                    self.calendar.ends = (clock::date(self.oldest), clock::date(self.now));
                    if self.range.is_some_and(|range| !self.fits(range)) {
                        self.range = Some(RANGES.len() - 1);
                        self.place(self.to);
                    }
                }
                Told::Window(window) => {
                    self.failure = window.missing.why(Topic::History).map(Into::into);
                    for topic in [Topic::Events, Topic::Usage] {
                        self.missing.remove(topic);
                        if let Some(why) = window.missing.why(topic) {
                            self.missing.add(topic, why.into());
                        }
                    }
                    self.window = window;
                    self.merge();
                }
                Told::Logs { from, to, lines } => {
                    self.missing.remove(Topic::Log);
                    if (from, to) == (self.from, self.to) {
                        self.logs = lines;
                        self.logs_near.clear();
                    } else if self.cursor.is_some_and(|at| (from..=to).contains(&at)) {
                        self.logs_near = lines;
                    }
                    self.merge();
                }
                Told::Moment { time, moment } => {
                    if self.cursor == Some(time) {
                        self.moment = Some(moment);
                    }
                    self.missing.remove(Topic::Moment);
                    self.merge();
                }
                Told::Parts { part, parts } => {
                    if part == self.part {
                        self.parts
                            .extend(parts.into_iter().map(|part| (part.from, part)));
                    }
                }
                Told::Failed(why) => {
                    self.failure = Some(why);
                    self.merge();
                }
                Told::Missing(topic, why) => {
                    self.missing.add(topic, why);
                    self.merge();
                }
            }
        }
        is_new
    }

    pub fn width(&self) -> i64 {
        let whole = (self.now - self.oldest).max(MINUTE);
        match self.range {
            Some(range) => RANGES[range].1.unwrap_or(whole).min(whole),
            None => (self.to - self.from).max(MINUTE),
        }
    }

    /// The window ends now, and goes on with the time.
    pub fn follows(&self) -> bool {
        self.range.is_some() && self.now - self.to < (self.width() / 100).max(10_000)
    }

    /// False for a range that is longer than the archive: it would show nothing more.
    pub fn fits(&self, range: usize) -> bool {
        RANGES[range]
            .1
            .is_none_or(|long| long < self.now - self.oldest)
    }

    /// Exactly what the graphs show, in words.
    pub fn title(&self) -> String {
        if let Some(picked) = &self.picked {
            return picked.clone();
        }
        let day = |time| clock::text(time, "%a %-d %b %Y %H:%M");
        if self.follows() {
            return format!("{} to now", day(self.from));
        }
        let is_one = clock::date(self.from) == clock::date(self.to);
        let end = if is_one {
            clock::text(self.to, "%H:%M")
        } else {
            day(self.to)
        };
        format!("{} to {end}", day(self.from))
    }

    /// The column of a time in a graph of this width.
    pub fn column(&self, time: i64, width: u16) -> Option<u16> {
        let part = (time - self.from) as f64 / (self.to - self.from).max(1) as f64;
        (0.0..1.0)
            .contains(&part)
            .then(|| (part * f64::from(width)) as u16)
    }

    /// The time in the middle of a column.
    pub fn time(&self, column: u16, width: u16) -> i64 {
        let part = (f64::from(column) + 0.5) / f64::from(width.max(1));
        self.from + ((self.to - self.from) as f64 * part) as i64
    }

    /// Who used the machine at a time, in the part that belongs to it. Nothing while it loads.
    pub fn part(&self, time: i64) -> Option<&Part> {
        self.parts.get(&(time.div_euclid(self.part) * self.part))
    }

    /// Events and log lines, newest first, as the person wants to see them.
    pub fn trail(&self) -> impl Iterator<Item = &Entry> {
        let want = self.filter.to_lowercase();
        self.trail.iter().rev().filter(move |entry| {
            (!self.only_problems || entry.trouble != Trouble::None)
                && (want.is_empty()
                    || entry.text.to_lowercase().contains(&want)
                    || entry.source.to_lowercase().contains(&want))
        })
    }

    fn merge(&mut self) {
        let events = self.window.events.iter().map(|event| Entry {
            time: event.time,
            source: match event.kind.as_str() {
                "alertFiring" | "alertResolved" => "alert".into(),
                "outOfMemory" => "memory".into(),
                kind => kind.into(),
            },
            text: event.sentence(),
            trouble: event.trouble(),
            is_event: true,
            times: 1,
        });
        // The log of a long window has only its last lines. Those around the cursor are better.
        let is_near = !self.logs_near.is_empty();
        let logs = if is_near { &self.logs_near } else { &self.logs };
        let logs = logs.iter().map(|line| Entry {
            time: line.time,
            source: line.source.trim_end_matches(".service").into(),
            text: line.message.clone(),
            // The kernel warns about much that is no trouble.
            trouble: match Trouble::of(&line.severity) {
                Trouble::Critical => Trouble::Critical,
                _ => Trouble::None,
            },
            is_event: false,
            times: 1,
        });
        let is_inside = |entry: &Entry| (self.from..=self.to).contains(&entry.time);
        let mut all: Vec<Entry> = events.chain(logs).filter(is_inside).collect();
        all.sort_by_key(|entry| entry.time);
        self.trail.clear();
        for entry in all {
            match self.trail.last_mut() {
                Some(last)
                    if !entry.is_event
                        && last.text == entry.text
                        && last.source == entry.source =>
                {
                    last.times += 1;
                }
                _ => self.trail.push(entry),
            }
        }
        // Otherwise the page says why there is nothing at all.
        if self.failure.is_none() {
            let to = self.to;
            let entry = |text| Entry {
                time: to,
                source: "pocketop".into(),
                text,
                trouble: Trouble::Warning,
                is_event: true,
                times: 1,
            };
            self.trail
                .extend(self.missing.sentences().into_iter().map(entry));
        }
    }

    /// Lets the window end at this time.
    fn place(&mut self, to: i64) {
        let width = self.width();
        self.to = to.clamp((self.oldest + width).min(self.now), self.now);
        self.from = self.to - width;
    }

    pub fn choose(&mut self, range: usize) {
        self.change(range, self.cursor);
    }

    fn change(&mut self, range: usize, around: Option<i64>) {
        if !self.fits(range) {
            return;
        }
        let follows = self.follows();
        let (from, to) = (self.from, self.to);
        (self.range, self.picked) = (Some(range), None);
        let width = self.width();
        match around {
            // The place under the mouse or the cursor stays where it is.
            Some(at) => {
                let part = (at - from) as f64 / (to - from).max(1) as f64;
                let part = if (0.0..=1.0).contains(&part) {
                    part
                } else {
                    0.5
                };
                self.place(at + (width as f64 * (1.0 - part)) as i64);
            }
            None if follows => self.place(self.now),
            None => self.place(i64::midpoint(from, to) + width / 2),
        }
    }

    /// To the next shorter range with -1, or the next longer one with 1. Around a time, or the cursor.
    pub fn zoom(&mut self, by: i32, around: Option<i64>) {
        let width = self.width();
        let long = |range: &usize| RANGES[*range].1.unwrap_or(self.now - self.oldest);
        let mut all = (0..RANGES.len()).filter(|range| self.fits(*range));
        let next = if by < 0 {
            all.rfind(|range| long(range) < width)
        } else {
            all.find(|range| long(range) > width)
        };
        if let Some(next) = next {
            self.change(next, around.or(self.cursor));
        }
    }

    /// Earlier with -1, later with 1. Half of the window, or as many days as were picked.
    pub fn shift(&mut self, by: i32) {
        self.set_cursor(None);
        if self.picked.is_none() {
            self.place(self.to + i64::from(by) * self.width() / 2);
            return;
        }
        let (from, to) = (clock::date(self.from), clock::date(self.to - 1));
        let days = from.until(to).map_or(0, |span| span.get_days()) + 1;
        let is_month =
            from.day() == 1 && (to == from.last_of_month() || to == self.calendar.ends.1);
        let (from, to) = if is_month {
            let month = from.saturating_add(by.months());
            (month, month.last_of_month())
        } else {
            (
                from.saturating_add((by * days).days()),
                to.saturating_add((by * days).days()),
            )
        };
        if to >= self.calendar.ends.0 && from <= self.calendar.ends.1 {
            self.show_dates(from, to);
        }
    }

    /// Shows whole days, both included.
    pub fn show_dates(&mut self, from: Date, to: Date) {
        self.picked = Some(self.calendar.title(from, to));
        self.range = None;
        self.set_cursor(None);
        self.from = clock::start_of(from).max(self.oldest);
        let end = to.tomorrow().map_or(self.now, clock::start_of);
        self.to = end.min(self.now).max(self.from + MINUTE);
    }

    pub fn open_calendar(&mut self) {
        self.calendar
            .open(clock::date(self.cursor.unwrap_or(self.to - 1)));
    }

    fn set_cursor(&mut self, at: Option<i64>) {
        if self.cursor != at {
            self.cursor = at;
            self.logs_near.clear();
            self.moment = None;
        }
    }

    /// Puts the cursor somewhere, and moves the window there if it has to.
    pub fn stand(&mut self, at: i64) {
        let at = at.clamp(self.oldest, self.now);
        let width = self.width();
        if at < self.from || at > self.to {
            self.range = self.range.or_else(|| {
                // Picked dates end here. The next shorter range is about as long.
                (0..RANGES.len()).rfind(|range| RANGES[*range].1.is_some_and(|long| long <= width))
            });
            self.range = self.range.or(Some(START));
            self.picked = None;
            let width = self.width();
            self.place(if at < self.from {
                at + width * 3 / 4
            } else {
                at + width / 4
            });
        }
        self.set_cursor(Some(at));
        self.ask(Ask::Moment { time: at });
        if self.logs.first().is_some_and(|line| line.time > at) && self.logs.len() >= LINES / 2 {
            self.ask(Ask::Logs {
                from: at - 20 * MINUTE,
                to: at + 5 * MINUTE,
            });
        }
    }

    /// Opens the hour around something that happened, such as an alert.
    pub fn show(&mut self, at: i64) {
        (self.range, self.picked) = (Some(2), None);
        self.place(at + self.width() / 2);
        self.stand(at);
    }

    /// Moves the cursor by columns.
    pub fn step(&mut self, columns: i64) {
        let one = (self.width() / self.points as i64).max(1000);
        let at = self
            .cursor
            .unwrap_or(if columns < 0 { self.to } else { self.from });
        self.stand(at + columns * one);
    }

    /// To the next event with 1, or the one before with -1, also outside of the window.
    pub fn walk(&mut self, by: i32) {
        let at = self
            .cursor
            .unwrap_or(if by < 0 { self.to } else { self.from });
        let all = self.whole.events.iter().chain(&self.window.events);
        let times = all
            .filter(|event| !self.only_problems || event.trouble() != Trouble::None)
            .map(|event| event.time);
        let next = if by < 0 {
            times.filter(|time| *time < at).max()
        } else {
            times.filter(|time| *time > at).min()
        };
        if let Some(next) = next {
            self.stand(next);
        }
    }

    /// To the highest place of these metrics, such as `["disk.read_rate", "disk.write_rate"]`.
    pub fn peak(&mut self, metrics: &[&str]) {
        let highest = self
            .window
            .series
            .iter()
            .filter(|one| metrics.contains(&one.metric.as_str()))
            .flat_map(|one| &one.points)
            .filter(|point| (self.from..=self.to).contains(&point.time))
            .max_by(|a, b| (a.peak + a.average).total_cmp(&(b.peak + b.average)));
        // A record stands at the start of its column.
        let half = self.width() / self.points as i64 / 2;
        if let Some(time) = highest.map(|point| point.time + half) {
            self.stand(time);
        }
    }

    /// Back to the present.
    pub fn back(&mut self) {
        self.set_cursor(None);
        self.picked = None;
        self.range = self.range.or(Some(START)).filter(|range| self.fits(*range));
        self.range = self.range.or(Some(RANGES.len() - 1));
        self.place(self.now);
        self.merge();
    }

    /// Undoes one thing. False when there is nothing to undo, and the page can be left.
    pub fn leave(&mut self) -> bool {
        if self.calendar.is_open {
            self.calendar.key(KeyCode::Esc);
        } else if !self.filter.is_empty() {
            self.filter.clear();
        } else if self.cursor.is_some() || !self.follows() {
            self.back();
        } else {
            return false;
        }
        true
    }

    pub fn press_calendar(&mut self, press: Press) {
        if let Some((from, to)) = self.calendar.press(press) {
            self.show_dates(from, to);
        }
    }

    /// The button of the mouse went up.
    pub fn release(&mut self) {
        if let Some((from, to)) = self.calendar.release() {
            self.show_dates(from, to);
        }
    }

    /// The same keys in all faces. False when the key means nothing here.
    ///
    /// `←` `→` cursor, with Shift ten columns. `+` `-` range. `[` `]` earlier and later. `c` calendar.
    /// `e` `E` event before and the next one. `a` everything. `o` only problems. `0` or End now, Home the
    /// oldest. For the peak, use [`Past::peak`] with the metrics that the page shows.
    pub fn key(&mut self, key: KeyEvent) -> bool {
        if self.calendar.is_open {
            if let Some((from, to)) = self.calendar.key(key.code) {
                self.show_dates(from, to);
            }
            return true;
        }
        let far = if key.modifiers.contains(KeyModifiers::SHIFT) {
            10
        } else {
            1
        };
        match key.code {
            KeyCode::Left => self.step(-far),
            KeyCode::Right => self.step(far),
            KeyCode::Char('+' | '=') => self.zoom(-1, None),
            KeyCode::Char('-') => self.zoom(1, None),
            KeyCode::Char('[') => self.shift(-1),
            KeyCode::Char(']') => self.shift(1),
            KeyCode::Char('c') => self.open_calendar(),
            KeyCode::Home => self.stand(self.oldest),
            KeyCode::End | KeyCode::Char('0') => self.back(),
            KeyCode::Char('a') => self.choose(RANGES.len() - 1),
            KeyCode::Char('e') => self.walk(-1),
            KeyCode::Char('E') => self.walk(1),
            KeyCode::Char('o') => self.only_problems = !self.only_problems,
            _ => return false,
        }
        true
    }
}

/// Answers one after the other. Of the same kind, only the newest question matters.
fn work(archive: &Archive, asks: &Receiver<Ask>, tell: &Sender<Told>) {
    let mut waiting: Vec<Ask> = Vec::new();
    loop {
        if waiting.is_empty() {
            let Ok(ask) = asks.recv() else { return };
            waiting.push(ask);
        }
        for ask in asks.try_iter() {
            waiting.retain(|old| std::mem::discriminant(old) != std::mem::discriminant(&ask));
            waiting.push(ask);
        }
        let told = answer(archive, waiting.remove(0)).unwrap_or_else(Told::Failed);
        if tell.send(told).is_err() {
            return;
        }
        archive.0.wake();
    }
}

fn answer(archive: &Archive, ask: Ask) -> Result<Told, Failure> {
    Ok(match ask {
        Ask::Whole { now } => {
            let oldest = archive.oldest()?.unwrap_or(now - MINUTE);
            let window = archive.window(oldest, now, 200)?;
            // Dates are not all equally long, but close enough for one point each.
            let start = clock::start_of(clock::date(oldest));
            let days = (now - start) / DAY + 1;
            let one = archive.window_of(
                start,
                start + days * DAY,
                days as usize,
                &["cpu.used_percent"],
            )?;
            let mut dates = BTreeMap::new();
            for point in one.series.iter().flat_map(|one| &one.points) {
                let mark = Mark {
                    busy: point.average,
                    trouble: Trouble::None,
                };
                dates.insert(clock::date(point.time + HOUR), mark);
            }
            for event in &one.events {
                if let Some(mark) = dates.get_mut(&clock::date(event.time)) {
                    mark.trouble = mark.trouble.max(event.trouble());
                }
            }
            Told::Whole {
                oldest,
                window,
                dates,
            }
        }
        Ask::Window { from, to, points } => {
            let mut window = archive.window(from, to, points)?;
            // Old times are kept in long steps. A short window then needs its neighbors to be seen.
            if window.series.iter().all(|one| one.points.len() < 6) {
                let more = 6 * HOUR;
                let slot = ((to - from) / points as i64).max(1000);
                let points = ((to - from + 2 * more) / slot) as usize;
                window.series = archive.window(from - more, to + more, points)?.series;
            }
            Told::Window(window)
        }
        Ask::Logs { from, to } => {
            // A system without a log still has everything else.
            match archive.logs(from, to, LINES) {
                Ok(lines) => Told::Logs { from, to, lines },
                Err(why) => Told::Missing(Topic::Log, why),
            }
        }
        Ask::Moment { time } => match archive.moment(time) {
            Ok(moment) => Told::Moment { time, moment },
            Err(why) => Told::Missing(Topic::Moment, why),
        },
        Ask::Parts { part, starts } => {
            let mut parts = Vec::new();
            for together in starts.chunk_by(|a, b| b - a == part) {
                let to = together[together.len() - 1] + part;
                match archive.who(together[0], to, together.len()) {
                    Ok(some) => parts.extend(some),
                    Err(why) => return Ok(Told::Missing(Topic::Usage, why)),
                }
            }
            Told::Parts { part, parts }
        }
    })
}
