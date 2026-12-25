//! Any time of the archive, on one axis: the same graphs and programs as on the overview, and what
//! happened in it.

use kit::{Entry, RANGES, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Device, Hit, Pick};
use crate::overview::{BANDS, widths};
use crate::paint::*;
use crate::parts::Canvas;
use crate::sheet::Sheet;
use crate::shell::without_agent;
use crate::words::{self, count, fit, width};

/// Rows of processor, memory, drives, network, cards, programs and events for a page of this height.
struct Plan {
    cpu: u16,
    memory: u16,
    disk: u16,
    network: u16,
    cards: u16,
    /// With their titles.
    programs: u16,
    trail: u16,
}

impl Plan {
    fn new(height: u16, cards: u16) -> Self {
        let rows = |[cpu, memory, disk, network, cards, programs, trail]: [u16; 7]| Self {
            cpu,
            memory,
            disk,
            network,
            cards,
            programs,
            trail,
        };
        match height {
            0..13 => rows([2, 0, 0, 0, 0, 4, 0]),
            13..BANDS => rows([3, 1, 2, 2, 0, 5, 4]),
            BANDS..60 => rows([5, 2, 4, 2, 0, 11, 11]),
            60..80 => rows([8, 4, 6, 4, cards.min(4), 18, 13]),
            _ => rows([10, 6, 8, 6, cards.min(8), 22, 18]),
        }
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let (label, nums) = widths(area);
    let sheet = Sheet::new(area, label, nums);
    let y = ranges(app, buf, area);
    if app.has_agent() {
        app.past.need(sheet.width.into());
    } else {
        app.past.need(sheet.width.into());
        without_records(app, buf, sheet, y);
        return;
    }
    let App {
        records,
        model,
        past,
        ..
    } = app;
    let (scene, ran) = records.scene(model, past, sheet.width);
    let is_empty = scene.columns.iter().all(|column| !column.is_there);
    let mut page = Canvas {
        app,
        buf,
        sheet,
        scene,
        has_bands: area.height >= BANDS,
    };
    let y = page.strip(y);
    let y = if is_empty { y } else { page.moment_in_words(y) };
    page.app.hit(sheet.rows(y, u16::MAX), Hit::Chart);
    let long = words::long(page.scene.axis.span());
    let top = page.axis(y, &long);
    if is_empty {
        let text = match &page.app.past.failure {
            Some(why) => format!("The records cannot be read. {why}"),
            None if page.app.past.window.series.is_empty() => "Reading the records.".into(),
            None => "Nothing was recorded in this time. The machine was off, or the agent.".into(),
        };
        put(page.buf, sheet.label, top + 1, sheet.end, &text, HIGH);
        page.trail(top + 3, area.bottom());
        page.end(top);
        return;
    }
    let cards = page.app.model.now.gpus.len() as u16;
    let plan = Plan::new(area.height, cards);
    let mut y = page.processor(top, plan.cpu);
    if plan.memory > 0 {
        y = page.memory(y, plan.memory);
    }
    for (device, rows) in [(Device::Disk, plan.disk), (Device::Network, plan.network)] {
        if rows > 0 {
            y = page.device(device, y, rows);
        }
    }
    y = page.cards(y, plan.cards);
    let end = area.bottom();
    let bottom = (y + plan.programs)
        .min(end.saturating_sub(plan.trail))
        .max(y);
    let lines = page.ran(&ran);
    page.programs(y, bottom, "PROGRAMS", &lines, true);
    page.trail(bottom, end);
    page.end(top);
}

/// Without the agent there is no archive, but the system keeps a log.
fn without_records(app: &mut App, buf: &mut Buffer, sheet: Sheet, y: u16) {
    let area = sheet.area;
    let spot = Rect::new(
        area.x + 1,
        y + 1,
        area.width - 2,
        area.height.saturating_sub(3),
    );
    let what = "Only the agent keeps records of the past. Without it, there is only the log of the system.";
    let y = without_agent(app, buf, spot, what) + 1;
    let App {
        records,
        model,
        past,
        ..
    } = app;
    let (scene, _) = records.scene(model, past, sheet.width);
    let mut page = Canvas {
        app,
        buf,
        sheet,
        scene,
        has_bands: area.height >= BANDS,
    };
    page.app.hit(sheet.rows(y, u16::MAX), Hit::Chart);
    let long = words::long(page.scene.axis.span());
    let top = page.axis(y, &long);
    page.trail(top, area.bottom());
    page.end(top);
}

/// The ranges to choose from, and in words what is shown.
fn ranges(app: &mut App, buf: &mut Buffer, area: Rect) -> u16 {
    let y = area.y;
    let mut x = area.x + 1;
    let is_tight = area.width < 100;
    for (n, (name, _)) in RANGES.iter().enumerate() {
        let is_on = app.past.range == Some(n);
        let is_there = app.past.fits(n) || n == RANGES.len() - 1;
        let spot = if is_tight {
            let spot = Rect::new(x, y, width(name) + 1, 1);
            fill(buf, spot, if is_on { HIGH } else { LIT });
            let ink = if is_on { GROUND } else { TEXT };
            bold(buf, x, y, 4, name, if is_there { ink } else { OTHER });
            spot
        } else {
            let spot = button(buf, x, y, name, is_on);
            if !is_there {
                // A longer time than there are records.
                put(buf, x + 1, y, 4, name, OTHER);
            }
            spot
        };
        app.hit(spot, Hit::Range(n));
        x = spot.right() + u16::from(!is_tight);
    }
    let is_picked = app.past.range.is_none();
    x += u16::from(is_tight);
    let words = if is_tight { "dates" } else { "choose dates" };
    let spot = key_button(buf, x, y, "c", words, is_picked);
    app.hit(spot, Hit::Key(KeyCode::Char('c')));
    let x = spot.right() + 2;
    let end = area.right() - 1;
    let title = app.past.title();
    if x + width(&title) <= end {
        bold(buf, x, y, end - x, &title, HIGH);
        y + 1
    } else {
        // A long title needs a line of its own.
        bold(buf, area.x + 1, y + 1, area.width - 2, &title, HIGH);
        y + 2
    }
}

impl Canvas<'_> {
    /// All records there are, over the full width, with the place of the time below in it.
    fn strip(&mut self, y: u16) -> u16 {
        let area = self.sheet.area;
        if area.height < BANDS {
            return y;
        }
        let past = &self.app.past;
        let (oldest, now) = (past.oldest, past.now);
        let what = format!("all {}", words::long(now - oldest));
        let label = width(&what) + 2;
        let spot = Rect::new(area.x + label, y, area.width.saturating_sub(label + 1), 1);
        put(self.buf, area.x + 1, y, label, &what, DIM);
        let points = past
            .whole
            .series
            .iter()
            .find(|one| one.metric == "cpu.used_percent");
        let points = points.map_or(Vec::new(), |one| one.points.clone());
        let slots = crate::records::slots(&points, oldest, now, spot.width);
        let whole = (now - oldest).max(1) as f64;
        let place = |time: i64| {
            let part = (time - oldest) as f64 / whole;
            (part * f64::from(spot.width)) as u16
        };
        let window = place(past.from).min(spot.width - 1)..=place(past.to).min(spot.width - 1);
        let highest = slots
            .iter()
            .flatten()
            .map(|slot| slot.0)
            .fold(5.0, f64::max);
        for (at, slot) in (0..).zip(&slots) {
            let is_shown = window.contains(&at);
            let under = if is_shown { HIGH } else { SHEET };
            let x = spot.x + at;
            ground(self.buf, Rect::new(x, y, 1, 1), under);
            if let Some((average, _)) = slot {
                let part = (average / highest).sqrt();
                let color = if is_shown { OUT } else { ramp(part * 0.7) };
                split(
                    self.buf,
                    x,
                    y,
                    ((part * 8.0).round() as usize).clamp(1, 8),
                    color,
                    under,
                );
            }
        }
        self.app.hit(spot, Hit::Strip);
        // The names of months under it.
        let long = (whole / f64::from(spot.width.max(1)) * 9.0) as i64;
        let mut next = spot.x;
        for (time, text) in words::ticks(oldest, now, long) {
            let x = spot.x + place(time);
            if x >= next && x + width(&text) <= spot.right() {
                next = put(self.buf, x, y + 1, width(&text), &text, DIM) + 2;
            }
        }
        y + 2
    }

    /// What happened: marks on the axis, and below them the events and the log in words.
    fn trail(&mut self, y: u16, end: u16) {
        if y + 2 > end {
            return;
        }
        let all: Vec<Entry> = self.app.past.trail().cloned().collect();
        let (from, to) = (self.app.past.from, self.app.past.to);
        let problems = all
            .iter()
            .filter(|one| one.trouble != Trouble::None)
            .count();
        let title = format!("EVENTS {}", all.len());
        let x = self.sheet.band(self.buf, y, &title);
        let mut x = self.sheet.lane.max(x + 2);
        let is_on = self.app.past.only_problems;
        let words = format!("only {}", count(problems, "problem", "problems"));
        let spot = key_button(self.buf, x, y, "o", &words, is_on);
        self.app.hit(spot, Hit::Key(KeyCode::Char('o')));
        x = spot.right() + 2;
        for (key, words, code) in [
            ("e", "the one before", KeyCode::Char('e')),
            ("E", "next", KeyCode::Char('E')),
        ] {
            let next = hint(self.buf, x, y, self.sheet.lane_right(), key, words);
            if next > x {
                self.app.hit(Rect::new(x, y, next - x, 1), Hit::Key(code));
                x = next + 2;
            }
        }
        self.finder(self.sheet.nums, y);

        let mut y = y + 1;
        if end - y > 3 {
            self.marks(y, &all, from, to);
            y += 1;
        }
        let area = self.sheet.area;
        let spot = Rect::new(area.x, y, area.width, end - y);
        fill(self.buf, spot, GROUND);
        // From here on, words have the full width. The sheet ends.
        self.sheet.bottom = y;
        self.app.hit(spot, Hit::Trail);
        if all.is_empty() {
            let text = "Nothing is written about this time.";
            put(self.buf, self.sheet.label, y, area.width, text, DIM);
            return;
        }
        let columns = if area.width >= 160 { 2 } else { 1 };
        let rows = usize::from(end - y);
        let fits = rows * columns;
        // The entries around the cursor, with it in the upper half.
        let near = self.app.past.cursor.map_or(0, |cursor| {
            let at = all.partition_point(|one| one.time > cursor);
            at.saturating_sub(rows / 3)
        });
        let last = all.len().saturating_sub(fits);
        let first = near.saturating_add_signed(self.app.scrolled).min(last);
        self.app.scrolled = first as isize - near as isize;
        let long = area.width / columns as u16;
        for (n, entry) in all.iter().enumerate().skip(first).take(fits) {
            let at = n - first;
            let spot = Rect::new(
                area.x + (at / rows) as u16 * long,
                y + (at % rows) as u16,
                long,
                1,
            );
            self.entry(spot, n, entry, to - from);
        }
    }

    fn marks(&mut self, y: u16, all: &[Entry], from: i64, to: i64) {
        let Sheet { label, lane, .. } = self.sheet;
        let room = self.sheet.label_room();
        put(self.buf, label, y, room, "red: problems", DIM);
        let long = usize::from(self.sheet.width);
        let mut columns = vec![(0_usize, 0_usize, Trouble::None); long];
        for entry in all {
            let part = (entry.time - from) as f64 / (to - from).max(1) as f64;
            let at = (part * long as f64) as usize;
            if let Some(column) = columns.get_mut(at) {
                let bad = if entry.trouble == Trouble::None {
                    0
                } else {
                    entry.times
                };
                *column = (
                    column.0 + entry.times,
                    column.1 + bad,
                    column.2.max(entry.trouble),
                );
            }
        }
        let most = columns.iter().map(|one| one.0).max().unwrap_or(1).max(1) as f64;
        for (x, (number, bad, worst)) in (lane..).zip(columns) {
            if number == 0 {
                continue;
            }
            // How many there were is the brightness, and how many of them were trouble the height.
            let part = (number as f64 / most).sqrt();
            let color = ramp(0.2 + part * 0.35);
            let bad = bad as f64 / number as f64;
            let bad = match worst {
                Trouble::None => 0,
                _ => ((bad * 8.0).round() as usize).clamp(2, 8),
            };
            split(self.buf, x, y, bad, trouble(worst), color);
        }
    }

    fn entry(&mut self, spot: Rect, n: usize, entry: &Entry, range: i64) {
        let pick = Pick::Event(n);
        // The one that is nearest to the cursor from below, or the picked one.
        let is_here = self.app.picked.as_ref() == Some(&pick);
        if is_here {
            ground(self.buf, spot, LIT);
        }
        let end = spot.right().saturating_sub(2);
        let time = words::moment(entry.time, range);
        let x = put(self.buf, spot.x + 1, spot.y, 14, &time, DIM) + 2;
        let source = fit(&entry.source, 16);
        let ink = if entry.is_event { KEY } else { TEXT };
        put(self.buf, x, spot.y, 16, &source, ink);
        let mut x = x + 18;
        let color = trouble(entry.trouble);
        if entry.trouble != Trouble::None {
            x = put(self.buf, x, spot.y, 2, "● ", color);
        }
        let many = if entry.times > 1 {
            format!("  {} times", entry.times)
        } else {
            String::new()
        };
        let room = end.saturating_sub(x + width(&many));
        let ink = if entry.trouble == Trouble::None && !entry.is_event {
            DIM
        } else {
            color
        };
        let next = put(self.buf, x, spot.y, room, &entry.text, ink);
        put(self.buf, next, spot.y, width(&many), &many, TEXT);
        self.app.hit(spot, Hit::Pick(pick));
    }
}
