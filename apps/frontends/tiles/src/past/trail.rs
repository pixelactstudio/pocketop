//! Events and log lines, newest first, around the cursor or up to the end of the window.

use kit::clock::{self, DAY};
use kit::{Entry, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{READING, is_reading};
use crate::app::{App, Hit};
use crate::graph::shade;
use crate::model::unit;
use crate::paint::{HIGH, bold, ground, mix, put, right, width};
use crate::shell::{choice, color_of};
use crate::tile::{Tone, below};
use crate::words;

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) {
    if area.height < 2 {
        return;
    }
    let x = bold(buf, area.x, area.y, 20, "What happened", tone.light) + 2;
    let only = app.history.past.only_problems;
    let list = [
        ("everything", !only, Hit::Problems(false)),
        ("o only problems", only, Hit::Problems(true)),
    ];
    let x = choice(app, buf, x, area.y, tone, &list) + 2;

    let rows = below(area, 1);
    app.hit(rows, Hit::Trail);
    let past = &app.history.past;
    let entries: Vec<&Entry> = past.trail().collect();
    let text = format!(
        "newest first, {}",
        words::count(entries.len(), "line", "lines")
    );
    if x + width(&text) + 1 < area.right() && !entries.is_empty() {
        right(buf, area.right(), area.y, &text, tone.dim());
    }
    if entries.is_empty() {
        let is_filtered = past.only_problems || !past.filter.is_empty();
        let text = match (is_reading(app), is_filtered) {
            (true, _) => READING,
            (_, true) => "Nothing like that in this time.",
            _ => "Nothing was recorded in this time.",
        };
        put(buf, area.x, rows.y, area.width, text, tone.light);
        return;
    }
    let hits = list_of(app, buf, rows, tone, &entries);
    app.hits.extend(hits);
}

/// The entry at the cursor, or the last one before it, stands in the middle.
fn list_of(
    app: &App,
    buf: &mut Buffer,
    area: Rect,
    tone: Tone,
    entries: &[&Entry],
) -> Vec<(Rect, Hit)> {
    let past = &app.history.past;
    let fits = usize::from(area.height);
    let last = entries.len().saturating_sub(1);
    let at = past.cursor.map(|cursor| {
        let after = entries.partition_point(|entry| entry.time > cursor);
        after.min(last)
    });
    let first = at.map_or(0, |at| at as isize - fits as isize / 2);
    let most = entries.len().saturating_sub(fits);
    let first = first
        .saturating_add(app.history.scrolled)
        .clamp(0, most as isize) as usize;
    let long = past.to - past.from;
    let mut hits = Vec::new();
    for (y, (n, entry)) in (area.y..area.bottom()).zip(entries.iter().enumerate().skip(first)) {
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        let is_on = at == Some(n);
        if is_on {
            ground(buf, line, tone.raised());
        }
        let hour = words::hm(entry.time);
        let time = match long {
            long if long > 180 * DAY => {
                format!("{:>11} {hour}", clock::text(entry.time, "%-d %b %Y"))
            }
            long if long > DAY => format!("{:>6} {hour}", words::day(entry.time)),
            _ => words::hms(entry.time),
        };
        let x = put(
            buf,
            area.x,
            y,
            18,
            &time,
            if is_on { HIGH } else { tone.dim() },
        ) + 2;
        let group = app.model.of_unit(&entry.source).filter(|_| !entry.is_event);
        let own = group.filter(|id| app.model.groups[*id].hue.is_some());
        let ink = match own {
            Some(id) => mix(shade(&app.model, id), HIGH, 0.35),
            None if entry.is_event => HIGH,
            None => tone.dim(),
        };
        put(buf, x, y, 14, unit(&entry.source), ink);
        let ink = match entry.trouble {
            Trouble::None if is_on || entry.is_event => HIGH,
            Trouble::None => tone.light,
            trouble => color_of(trouble),
        };
        let times = match entry.times {
            1 => String::new(),
            n => format!(" ×{n}"),
        };
        let room = area.right().saturating_sub(x + 16 + width(&times));
        let end = put(buf, x + 16, y, room, &entry.text, ink);
        put(buf, end, y, 8, &times, tone.dim());
        hits.push((line, Hit::Time(entry.time)));
    }
    hits
}
