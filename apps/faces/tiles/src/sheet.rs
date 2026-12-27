//! What lies over a page: a question, and the calendar.

use kit::calendar::{Press, weeks};
use kit::{Trouble, clock};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page};
use crate::paint::{HIGH, WARN, bold, center, fill, ink_on, mix, put, right, width, wrap};
use crate::shell::choice;
use crate::tile::{Tone, surface};

/// A surface in the middle of the window. A click beside it closes it.
pub fn sheet(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    wide: u16,
    rows: u16,
    tone: Tone,
) -> Rect {
    let (wide, rows) = (wide.min(area.width), rows.min(area.height));
    let place = Rect {
        x: area.x + (area.width - wide) / 2,
        y: area.y + (area.height - rows) / 2,
        width: wide,
        height: rows,
    };
    // What is below steps back.
    for spot in area.positions() {
        let cell = &mut buf[spot];
        for color in [&mut cell.fg, &mut cell.bg] {
            if let ratatui::style::Color::Rgb(r, g, b) = *color {
                let dark = |n: u8| (u16::from(n) * 2 / 5) as u8;
                *color = ratatui::style::Color::Rgb(dark(r), dark(g), dark(b));
            }
        }
    }
    surface(buf, place, tone);
    app.hit(place, Hit::Sheet);
    Rect {
        x: place.x + 3,
        y: place.y + 1,
        width: wide.saturating_sub(6),
        height: rows.saturating_sub(2),
    }
}

/// Asks before something is done, and says how it went when it did not work.
pub fn question(app: &mut App, buf: &mut Buffer, area: Rect) {
    let Some(request) = &app.request else { return };
    let (text, choices) = (request.text(), request.choices());
    let failed = request.failure().is_some();
    let tone = if failed { Tone::TROUBLE } else { Tone::NEUTRAL };
    let wide = 66.min(area.width);
    let lines = wrap(&text, wide.saturating_sub(6));
    let rows = lines.len() as u16 + 6;
    let inner = sheet(app, buf, area, wide, rows, tone);
    let mut y = inner.y;
    for line in lines {
        bold(buf, inner.x, y, inner.width, &line, HIGH);
        y += 1;
    }
    y += 1;
    if choices.is_empty() {
        let text = if failed {
            "any key closes this"
        } else {
            "one moment"
        };
        put(buf, inner.x, y, inner.width, text, tone.light);
        return;
    }
    let mut x = inner.x;
    for (key, word, decision) in choices {
        let text = format!("{key} {word}");
        x = choice(
            app,
            buf,
            x,
            y + 1,
            tone,
            &[(&text, false, Hit::Decide(*decision))],
        ) + 2;
    }
}

/// A year, or as many months as there is room for, with buttons for whole months and years.
pub fn calendar(app: &mut App, buf: &mut Buffer, area: Rect) {
    // With the room between two of them.
    const MONTH: (u16, u16) = (7 * 4 + 3, 9);
    let tone = Tone::of(Page::History);
    let across = ((area.width.saturating_sub(4)) / MONTH.0).clamp(1, 6);
    let down = (area.height.saturating_sub(6) / MONTH.1).clamp(1, 12 / across);
    let count = across * down;
    let wide = (across * MONTH.0 + 3).max(58);
    let inner = sheet(app, buf, area, wide, down * MONTH.1 + 6, tone);
    let calendar = &app.history.past.calendar;
    let (at, first) = (calendar.at, calendar.first);
    let month = |back: i32| {
        let mut date = at.first_of_month();
        for _ in 0..back {
            date = date.yesterday().map_or(date, |date| date.first_of_month());
        }
        date
    };
    let title = "Choose the time";
    bold(buf, inner.x, inner.y, inner.width, title, HIGH);
    let note = match first {
        Some(_) => "now the last date, then enter",
        None => "enter shows a date, space starts a range",
    };
    right(buf, inner.right(), inner.y, note, tone.dim());
    for n in 0..count {
        let (x, y) = (n % across * MONTH.0, n / across * MONTH.1);
        let place = Rect::new(inner.x + x, inner.y + 2 + y, MONTH.0 - 3, MONTH.1);
        one_month(app, buf, place, month(i32::from(count - 1 - n)), tone);
    }
    let y = inner.bottom() - 1;
    let ways = [
        ("[", false, Hit::Press(Press::Turn(-1))),
        ("]", false, Hit::Press(Press::Turn(1))),
        ("<", false, Hit::Press(Press::Turn(-12))),
        (">", false, Hit::Press(Press::Turn(12))),
    ];
    let mut x = inner.x;
    for way in ways {
        x = choice(app, buf, x, y, tone, &[way]) + 1;
    }
    let (month, year) = (
        at.strftime("m %B").to_string(),
        at.strftime("y %Y").to_string(),
    );
    let whole = [
        (month.as_str(), Hit::Press(Press::Month(at))),
        (year.as_str(), Hit::Press(Press::Year(at))),
        ("enter show", Hit::Press(Press::Show)),
        ("esc close", Hit::Press(Press::Close)),
    ];
    for (word, hit) in whole {
        if x + width(word) + 2 <= inner.right() + 2 {
            x = choice(app, buf, x + 1, y, tone, &[(word, false, hit)]);
        }
    }
}

fn one_month(app: &mut App, buf: &mut Buffer, area: Rect, month: kit::Date, tone: Tone) {
    let title = clock::text(clock::start_of(month), "%B %Y");
    let x = area.x;
    let end = bold(buf, x, area.y, area.width, &title, HIGH);
    let spot = Rect::new(x, area.y, end - x, 1);
    app.hit(spot, Hit::Press(Press::Month(month)));
    for (n, day) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
        .into_iter()
        .enumerate()
    {
        put(buf, x + n as u16 * 4 + 1, area.y + 1, 2, day, tone.dim());
    }
    let calendar = &app.history.past.calendar;
    let most = calendar
        .marks
        .values()
        .map(|mark| mark.busy)
        .fold(1.0, f64::max);
    let mut hits = Vec::new();
    for (y, week) in (area.y + 2..).zip(weeks(month)) {
        for (n, date) in week.into_iter().enumerate() {
            let Some(date) = date else { continue };
            let spot = Rect::new(x + n as u16 * 4, y, 4, 1);
            let mark = calendar.marks.get(&date);
            let is_inside = (calendar.ends.0..=calendar.ends.1).contains(&date);
            let busy = Tone::of(Page::Processor).main;
            let color = match mark {
                _ if calendar.is_marked(date) => HIGH,
                Some(mark) if is_inside => mix(tone.top, busy, 0.12 + 0.6 * mark.busy / most),
                _ => tone.well(),
            };
            fill(buf, Rect { width: 3, ..spot }, color);
            let ink = match mark.map(|mark| mark.trouble) {
                Some(Trouble::Warning | Trouble::Critical) if !calendar.is_marked(date) => WARN,
                _ if is_inside => ink_on(color),
                _ => mix(tone.dim(), color, 0.5),
            };
            center(buf, spot.x, y, 3, &date.day().to_string(), ink);
            if is_inside {
                hits.push((spot, Hit::Press(Press::Day(date))));
            }
        }
    }
    app.hits.extend(hits);
}
