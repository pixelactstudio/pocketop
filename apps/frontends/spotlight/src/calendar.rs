//! The picker of dates: months beside each other, with every date in the color of how busy it was.

use kit::calendar::{Calendar, Press, weeks};
use kit::{Date, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page};
use crate::paint::*;
use crate::stage::mood;
use crate::words::width;

/// Rows of a month: its name, the weekdays, and up to six weeks.
const MONTH: u16 = 8;

/// Fills the page below its head.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let mood = mood(app, Page::History);
    fill(buf, area, mix(GROUND, mood, 0.1));
    // Nothing below it can be pressed.
    app.hit(area, Hit::Trail);
    let top = years(app, buf, area, mood);
    let room = Rect {
        y: area.y + top,
        height: area.height.saturating_sub(top + 3),
        ..area
    };
    // The whole year if it fits, or else the months before and after the mark.
    let sizes = [(6, 2), (5, 2), (4, 2), (5, 1), (4, 1), (3, 1)];
    let fits = |&(cell, line): &(u16, u16)| {
        let per = ((room.width - 2) / (cell * 7 + 2)).max(1);
        let rows = room.height / (2 + 6 * line + 1);
        per * rows >= 12
    };
    let (cell, line) = sizes.into_iter().find(fits).unwrap_or(match room.width {
        0..64 => (3, 1),
        64..100 => (4, 1),
        _ => (5, 1),
    });
    let high = 2 + 6 * line;
    let fit = ((room.width - 2) / (cell * 7 + 2)).max(1);
    let rows = ((room.height + 1) / (high + 1)).max(1);
    let per = [6, 4, 3, 2, 1]
        .into_iter()
        .find(|per| *per <= fit)
        .unwrap_or(1);
    let rows = rows.min(12_u16.div_ceil(per));
    let count = (per * rows).min(12);
    let at = app.past.calendar.at;
    let first = (at.month() as u16 - 1) / count * count;
    let each = (room.width - 2) / per;
    let air = ((room.height + 1).saturating_sub(rows * (high + 1)) / rows).min(4);
    for n in 0..count.min(12 - first) {
        let Ok(month) = Date::new(at.year(), (first + n + 1) as i8, 1) else {
            continue;
        };
        let spot = (
            room.x + 2 + n % per * each,
            room.y + n / per * (high + 1 + air),
        );
        if spot.1 + MONTH <= area.bottom() {
            draw_month(app, buf, spot, (cell, line), month, mood);
        }
    }
    foot(app, buf, area, mood);
}

/// The years, and what the colors mean. Returns how many rows that takes.
fn years(app: &mut App, buf: &mut Buffer, area: Rect, mood: Rgb) -> u16 {
    let calendar = &app.past.calendar;
    let at = calendar.at;
    let (oldest, newest) = (calendar.ends.0.year(), calendar.ends.1.year());
    let y = area.y + 1;
    let mut x = bold(
        buf,
        area.x + 2,
        y,
        16,
        "CHOOSE A TIME",
        mix(mood, HIGH, 0.35),
    ) + 2;
    for year in oldest..=newest {
        let spot = button(buf, x, y, &year.to_string(), year == at.year(), mood);
        let press = if year == at.year() {
            Press::Year(at)
        } else {
            Press::Turn(i32::from(year - at.year()) * 12)
        };
        app.hit(spot, Hit::Calendar(press));
        x = spot.right() + 1;
    }
    let spot = button(buf, x, y, &format!("y all of {}", at.year()), false, mood);
    app.hit(spot, Hit::Calendar(Press::Year(at)));
    let end = area.right() - 2;
    let words = 6 + 8 + 5 + 10;
    if spot.right() + words + 3 < end {
        right(buf, end, y, "● trouble", WARN);
        right(buf, end - 11, y, "busy", TEXT);
        for n in 0..8 {
            let color = ramp(mood, f64::from(n) / 7.0);
            ground(buf, Rect::new(end - 24 + n, y, 1, 1), color);
        }
        right(buf, end - 25, y, "calm", TEXT);
    }
    3
}

fn draw_month(
    app: &mut App,
    buf: &mut Buffer,
    (x, y): (u16, u16),
    (cell, line): (u16, u16),
    month: Date,
    mood: Rgb,
) {
    let calendar = &app.past.calendar;
    // From the calmest date to the busiest one, so that the differences are seen.
    let busy = || calendar.marks.values().map(|mark| mark.busy);
    let most = busy().fold(1.0, f64::max);
    let least = busy().fold(most, f64::min);
    let has_records = month <= calendar.ends.1 && month.last_of_month() >= calendar.ends.0;
    let text = month.strftime("%B").to_string();
    let after = bold(
        buf,
        x,
        y,
        cell * 7,
        &text,
        if has_records { HIGH } else { FAINT },
    );
    let days = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
    for (n, name) in (0..).zip(days) {
        put(
            buf,
            x + n * cell,
            y + 1,
            2,
            name,
            if has_records { DIM } else { FAINT },
        );
    }
    let mut hits = Vec::new();
    if has_records {
        hits.push((Rect::new(x, y, after - x, 1), Press::Month(month)));
    }
    for (row, week) in (0..).zip(weeks(month)) {
        for (n, date) in (0..).zip(week) {
            let Some(date) = date else { continue };
            let spot = Rect::new(x + n * cell, y + 2 + row * line, cell - 1, line);
            day(buf, spot, calendar, date, (least, most), mood);
            if (calendar.ends.0..=calendar.ends.1).contains(&date) {
                hits.push((
                    Rect {
                        width: cell,
                        ..spot
                    },
                    Press::Day(date),
                ));
            }
        }
    }
    for (spot, press) in hits {
        app.hit(spot, Hit::Calendar(press));
    }
}

fn day(
    buf: &mut Buffer,
    spot: Rect,
    calendar: &Calendar,
    date: Date,
    (least, most): (f64, f64),
    mood: Rgb,
) {
    let text = date.day().to_string();
    let Some(mark) = calendar.marks.get(&date) else {
        let is_marked = calendar.is_marked(date);
        if is_marked {
            fill(buf, spot, HIGH);
        }
        put(
            buf,
            spot.x,
            spot.y,
            spot.width,
            &text,
            if is_marked { ink_on(HIGH) } else { FAINT },
        );
        return;
    };
    let color = if calendar.is_marked(date) {
        HIGH
    } else {
        ramp(mood, (mark.busy - least) / (most - least).max(1.0))
    };
    fill(buf, spot, color);
    let ink = ink_on(color);
    bold(buf, spot.x, spot.y, spot.width, &text, ink);
    if mark.trouble != Trouble::None {
        let y = spot.bottom() - 1;
        // Narrow days have no room for it. There it stands in the gap before the next day.
        if spot.width <= 2 {
            sign(buf, spot.right(), y, "•", trouble(mark.trouble));
        } else {
            // On a light day the mark needs a dark ground to be seen.
            let end = spot.right() - 1;
            ground(buf, Rect::new(end, y, 1, 1), GROUND);
            sign(buf, end, y, "●", trouble(mark.trouble));
        }
    }
}

/// What is picked, and the two ways out.
fn foot(app: &mut App, buf: &mut Buffer, area: Rect, mood: Rgb) {
    let calendar = &app.past.calendar;
    let (from, to) = calendar.range();
    let title = calendar.title(from, to);
    let mark = calendar.marks.get(&calendar.at).copied();
    let y = area.bottom() - 2;
    let show = button(
        buf,
        area.x + 2,
        y,
        &format!("enter: show {title}"),
        true,
        mood,
    );
    let close = button(buf, show.right() + 1, y, "esc close", false, mood);
    let text = match mark {
        _ if from != to => String::new(),
        None => "nothing was recorded".into(),
        Some(mark) => {
            let how = match mark.trouble {
                Trouble::None => "no trouble",
                _ => "some trouble",
            };
            format!("CPU {:.0}% on average, {how}", mark.busy)
        }
    };
    let x = close.right() + 2;
    if x + width(&text) + 2 <= area.right() {
        put(buf, x, y, width(&text), &text, TEXT);
    }
    app.hit(show, Hit::Calendar(Press::Show));
    app.hit(close, Hit::Calendar(Press::Close));
}
