//! Events and log lines, newest first, around the cursor or up to the end of the window.

use kit::clock::{self, DAY};
use kit::{Entry, Event, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{READING, is_reading};
use crate::app::{App, Hit};
use crate::grid::inside;
use crate::model::unit;
use crate::paint::{DIM, HIGH, LIT, TEXT, bold, ground, name, put, right, width};
use crate::shell::{choice, color_of};
use crate::words::{self, date_and_time};

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    if area.height < 2 {
        return;
    }
    let row = inside(area);
    let x = bold(buf, row.x, area.y, 20, "WHAT HAPPENED", HIGH) + 3;
    let only = app.history.past.only_problems;
    let list = [
        (' ', "everything", !only, Hit::Problems(false)),
        ('o', "only problems", only, Hit::Problems(true)),
    ];
    let x = choice(app, buf, x, area.y, &list) + 2;
    let below = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    app.hit(below, Hit::Trail);
    let past = &app.history.past;
    let entries: Vec<&Entry> = past.trail().collect();
    let count = match entries.len() {
        0 => String::new(),
        1 => "one line".into(),
        n => format!("newest first, {n} lines"),
    };
    if !past.filter.is_empty() && !app.is_typing {
        let x = put(buf, x, area.y, 6, "with ", DIM);
        bold(
            buf,
            x,
            area.y,
            row.right().saturating_sub(x),
            &past.filter,
            HIGH,
        );
    } else if x + 24 < row.right() {
        right(buf, row.right(), area.y, &count, DIM);
    }
    let hits = if entries.is_empty() {
        before(app, buf, below)
    } else {
        list_of(app, buf, below, &entries)
    };
    app.hits.extend(hits);
}

/// The entry at the cursor, or the last one before it, stands in the middle.
fn list_of(app: &App, buf: &mut Buffer, area: Rect, entries: &[&Entry]) -> Vec<(Rect, Hit)> {
    let past = &app.history.past;
    let row = inside(area);
    let fits = usize::from(area.height);
    let last = entries.len().saturating_sub(1);
    let at = past.cursor.map(|cursor| {
        entries
            .partition_point(|entry| entry.time > cursor)
            .min(last)
    });
    let first = at.unwrap_or(0) as isize - if at.is_some() { fits as isize / 2 } else { 0 };
    let most = entries.len().saturating_sub(fits);
    let first = first
        .saturating_add(app.history.scrolled)
        .clamp(0, most as isize) as usize;
    let long = past.to - past.from;
    let mut hits = Vec::new();
    for (y, (n, entry)) in (area.y..).zip(entries.iter().enumerate().skip(first).take(fits)) {
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        let is_on = at == Some(n);
        if is_on {
            ground(buf, line, LIT);
        }
        let time = if long > 180 * DAY {
            format!(
                "{:>11} {}",
                clock::text(entry.time, "%-d %b %Y"),
                words::hm(entry.time)
            )
        } else if long > DAY {
            format!("{:>6} {}", words::day(entry.time), words::hm(entry.time))
        } else {
            words::hms(entry.time)
        };
        let x = put(buf, row.x, y, 18, &time, if is_on { HIGH } else { DIM }) + 2;
        let group = app.model.of_unit(&entry.source).filter(|_| !entry.is_event);
        let (source, color) = match group {
            Some(id) => (&*app.model.groups[id].name, name(app.model.groups[id].hue)),
            None => (unit(&entry.source), if entry.is_event { TEXT } else { DIM }),
        };
        put(buf, x, y, 14, source, color);
        let color = match entry.trouble {
            Trouble::None if is_on => HIGH,
            // What the machine did stands out from what programs wrote.
            Trouble::None if entry.is_event => TEXT,
            Trouble::None => DIM,
            trouble => color_of(trouble),
        };
        let times = match entry.times {
            1 => String::new(),
            n => format!(" ×{n}"),
        };
        let room = row.right().saturating_sub(x + 16 + width(&times));
        let end = put(buf, x + 16, y, room, &entry.text, color);
        put(buf, end, y, 8, &times, TEXT);
        hits.push((line, Hit::Time(entry.time)));
    }
    hits
}

/// When nothing fits, the last events before this time say more than an empty area.
fn before(app: &App, buf: &mut Buffer, area: Rect) -> Vec<(Rect, Hit)> {
    let past = &app.history.past;
    let row = inside(area);
    let is_filtered = past.only_problems || !past.filter.is_empty();
    let text = if is_reading(app) {
        READING
    } else if is_filtered {
        "Nothing like that in this time."
    } else {
        "Nothing was recorded in this time."
    };
    put(buf, row.x, area.y, row.width, text, TEXT);
    let is_wanted = |event: &&Event| {
        event.time < past.from && (!past.only_problems || event.trouble() != Trouble::None)
    };
    let mut before: Vec<&Event> = past.whole.events.iter().filter(is_wanted).collect();
    before.sort_by_key(|event| std::cmp::Reverse(event.time));
    if before.is_empty() || !past.filter.is_empty() || area.height < 4 {
        return Vec::new();
    }
    let y = area.y + 2;
    let x = put(buf, row.x, y, row.width, "What came before.", DIM) + 1;
    let x = bold(buf, x, y, 2, "e", HIGH) + 1;
    put(buf, x, y, 20, "goes to the last one.", DIM);
    let mut hits = Vec::new();
    for (y, event) in (y + 1..area.bottom()).zip(before) {
        let time = format!("{:>21}", date_and_time(event.time));
        let x = put(buf, row.x, y, 22, &time, DIM) + 2;
        let color = color_of(event.trouble());
        put(
            buf,
            x,
            y,
            row.right().saturating_sub(x),
            &event.sentence(),
            color,
        );
        hits.push((
            Rect {
                y,
                height: 1,
                ..area
            },
            Hit::Time(event.time),
        ));
    }
    hits
}
