//! A History page without a look.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use demo::{Kind, MOMENT};
use kit::clock::{self, DAY, HOUR};
use kit::{Api, Machine, News, Past, RANGES, Trouble, Wake};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

struct Page {
    past: Past,
    woken: Receiver<()>,
    api: Api,
    _news: Receiver<News>,
}

impl Page {
    fn open(kind: Kind) -> Self {
        Self::of(demo::Machine::new(kind, MOMENT))
    }

    fn of(machine: demo::Machine) -> Self {
        let (requests, messages) = demo::connect(machine).unwrap();
        let (machine, news) = Machine::connect(requests, messages, MOMENT).unwrap();
        let (to, woken) = channel();
        machine.wake_with(Wake::new(move || _ = to.send(())));
        let mut page = Self {
            past: Past::new(&machine),
            api: machine.api.clone(),
            woken,
            _news: news,
        };
        page.settle();
        page
    }

    fn settle(&mut self) {
        self.past.need(60);
        loop {
            if self.woken.recv_timeout(Duration::from_millis(80)).is_ok() {
                self.past.woken();
                self.past.need(60);
            } else if !self.api.is_waiting() {
                break;
            }
        }
    }

    fn keys(&mut self, keys: &str) {
        for key in keys.chars() {
            let code = match key {
                '←' => KeyCode::Left,
                '→' => KeyCode::Right,
                '⏎' => KeyCode::Enter,
                key => KeyCode::Char(key),
            };
            self.past.key(KeyEvent::new(code, KeyModifiers::NONE));
        }
        self.settle();
    }
}

#[test]
fn from_minutes_to_everything() {
    let mut page = Page::open(Kind::Busy);
    let past = &page.past;
    assert_eq!(past.range.map(|range| RANGES[range].0), Some("1d"));
    assert_eq!((past.from, past.to), (MOMENT - DAY, MOMENT));
    assert!(past.follows() && past.title().ends_with("to now"));
    assert!(!past.window.series.is_empty() && !past.whole.series.is_empty());
    let column = |past: &Past, column| {
        past.part(past.time(column, 60))
            .map_or(0, |part| part.groups.len())
    };
    assert!(
        (0..60).all(|at| column(past, at) > 5),
        "every column knows its programs"
    );

    page.keys("a");
    assert_eq!(page.past.from, MOMENT - 397 * DAY);
    let events = &page.past.window.events;
    assert!(events.len() > 1000, "more than one answer holds");
    assert!(events.is_sorted_by(|a, b| a.time > b.time), "none twice");
    let first = events.last().map(|event| event.time);
    assert!(first < Some(page.past.from + 7 * DAY));
    let day = |day| kit::Date::constant(2025, 8, day);
    page.past.show_dates(day(22), day(28));
    page.settle();
    assert!(
        (0..60).all(|at| column(&page.past, at) == 0),
        "it was off in that week"
    );
    assert!(
        page.past.part(page.past.from).is_some(),
        "the archive has answered"
    );
    page.keys("0++++++++++++");
    assert_eq!(
        (page.past.width(), page.past.to),
        (5 * clock::MINUTE, MOMENT)
    );
    page.keys("------------");
    assert_eq!(page.past.from, page.past.oldest);
}

#[test]
fn what_does_not_fit_cannot_be_chosen() {
    let mut page = Page::open(Kind::Quiet);
    let fits: Vec<&str> = (0..RANGES.len())
        .filter(|range| page.past.fits(*range))
        .map(|range| RANGES[range].0)
        .collect();
    assert_eq!(fits, ["5m", "15m", "1h", "6h", "1d", "7d", "30d", "all"]);
    page.past.choose(8);
    assert_eq!(page.past.width(), DAY);
}

#[test]
fn the_calendar_chooses_dates() {
    let mut page = Page::open(Kind::Busy);
    let marks = &page.past.calendar.marks;
    assert!(
        marks.len() > 370 && marks.len() < 397,
        "{} dates, without the holiday",
        marks.len()
    );
    assert!(marks.values().any(|mark| mark.trouble != Trouble::None));
    page.keys("c[m");
    assert_eq!(page.past.title(), "December 2025");
    assert_eq!(clock::text(page.past.from, "%-d %b %H:%M"), "1 Dec 00:00");
    assert_eq!(clock::text(page.past.to, "%-d %b %H:%M"), "1 Jan 00:00");
    page.keys("[");
    assert_eq!(page.past.title(), "November 2025");
    page.keys("0");
    assert!(page.past.follows());
}

#[test]
fn the_cursor_knows_what_ran_and_what_happened() {
    let mut page = Page::open(Kind::Busy);
    page.keys("←←");
    let moment = page.past.moment.as_ref().unwrap();
    assert!(!moment.processes.is_empty());
    assert!((moment.from - page.past.cursor.unwrap()).abs() < HOUR);
    page.past.peak(&["cpu.used_percent"]);
    let peak = page.past.cursor.unwrap();
    assert!((page.past.from..=page.past.to).contains(&peak));

    page.keys("0a");
    page.past.only_problems = true;
    page.keys("e");
    let at = page.past.cursor.unwrap();
    let found = page.past.trail().find(|entry| entry.time == at).unwrap();
    assert!(found.is_event && found.trouble != Trouble::None);
    page.past.only_problems = false;
    page.past.show(at);
    page.settle();
    assert_eq!(page.past.width(), HOUR);
    assert!(
        page.past.trail().any(|entry| !entry.is_event),
        "the log of that time"
    );
    assert!(page.past.leave() && page.past.follows() && !page.past.leave());
}

#[test]
fn the_present_goes_on() {
    let mut page = Page::open(Kind::Busy);
    page.keys("+");
    assert!(!page.past.moved_on(MOMENT + 1000), "less than a column");
    assert!(page.past.moved_on(MOMENT + HOUR));
    assert_eq!(page.past.to, MOMENT + HOUR);
    page.keys("[");
    assert!(
        !page.past.moved_on(MOMENT + 2 * HOUR),
        "the past stays where it is"
    );
}

#[test]
fn what_could_not_be_read_is_the_newest_line() {
    let mut machine = demo::Machine::new(Kind::Busy, MOMENT);
    machine.broken = vec!["usage".into(), "logs".into()];
    let mut page = Page::of(machine);
    assert!(page.past.failure.is_none() && !page.past.window.series.is_empty());
    let last = |page: &Page| page.past.trail().next().map(|entry| entry.text.clone());
    let text = "The records of single programs and lines of the system log are not available:";
    assert!(
        last(&page).is_some_and(|last| last.starts_with(text)),
        "{:?} {:?}",
        last(&page),
        page.past.missing
    );
    page.keys("o");
    assert!(
        last(&page).is_some_and(|last| last.starts_with(text)),
        "{:?} {:?}",
        last(&page),
        page.past.missing
    );
}
