//! The picker of dates, as a table too: a row for each month of a year, a column for each day, and every
//! day as bright as it was busy.

use kit::calendar::{Calendar, Press};
use kit::{Date, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::paint::*;
use crate::words::width;

/// Years, days, twelve months, what is marked, and air around them.
const ROWS: u16 = 19;

/// Over the page, from the row `y` down when it fits there.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, y: u16) {
    let cell = ((area.width.saturating_sub(16)) / 31).clamp(2, 5);
    let label = if cell > 2 { 11 } else { 5 };
    let mut wide = (label + cell * 31 + 4).min(area.width);
    if area.width - wide < 10 {
        // A thin rest of the page beside it would only be noise.
        wide = area.width;
    }
    let rows = ROWS.min(area.height);
    let sheet = Rect::new(
        area.x + (area.width - wide) / 2,
        y.min(area.bottom() - rows),
        wide,
        rows,
    );
    // Nothing below it can be pressed.
    app.hit(area, Hit::Calendar(Press::Close));
    app.hit(sheet, Hit::Trail);
    fill(buf, sheet, GROUND);
    frame(buf, sheet);
    let inner = Rect::new(sheet.x + 2, sheet.y + 1, wide - 4, rows - 2);
    years(app, buf, inner);

    let days = inner.y + 2;
    let table = inner.x + label;
    for day in 1..=31 {
        let end = table + day * cell - u16::from(cell > 2);
        // Two cells for each day leave no air, so every second number has to do.
        if cell > 2 || day % 2 == 1 {
            right(buf, end, days, &day.to_string(), DIM);
        }
    }
    let year = app.past.calendar.at.year();
    for (month, y) in (1..=12).zip(days + 1..inner.bottom().saturating_sub(1)) {
        if let Ok(first) = Date::new(year, month, 1) {
            row(app, buf, (inner.x, table, y), cell, first);
        }
    }
    foot(app, buf, inner);
}

/// Thin lines around a sheet that lies over the page.
pub fn frame(buf: &mut Buffer, area: Rect) {
    let (last, end) = (area.bottom() - 1, area.right() - 1);
    for x in area.x..=end {
        dot(buf, x, area.y, "─", BUTTON);
        dot(buf, x, last, "─", BUTTON);
    }
    for y in area.y..=last {
        dot(buf, area.x, y, "│", BUTTON);
        dot(buf, end, y, "│", BUTTON);
    }
    for (x, y, sign) in [
        (area.x, area.y, "┌"),
        (end, area.y, "┐"),
        (area.x, last, "└"),
        (end, last, "┘"),
    ] {
        dot(buf, x, y, sign, BUTTON);
    }
}

/// The years, and what the colors mean.
fn years(app: &mut App, buf: &mut Buffer, area: Rect) {
    let calendar = &app.past.calendar;
    let at = calendar.at;
    let year = at.year();
    let (oldest, newest) = (calendar.ends.0.year(), calendar.ends.1.year());
    let mut x = bold(buf, area.x, area.y, 14, "CHOOSE A TIME", HIGH) + 2;
    if newest > oldest {
        for other in oldest..=newest {
            let spot = button(buf, x, area.y, &other.to_string(), other == year);
            let press = if other == year {
                Press::Year(at)
            } else {
                Press::Turn(i32::from(other - year) * 12)
            };
            app.hit(spot, Hit::Calendar(press));
            x = spot.right();
        }
        x += 1;
    }
    let spot = button(buf, x, area.y, &format!("y  whole {year}"), false);
    app.hit(spot, Hit::Calendar(Press::Year(at)));
    let end = area.right();
    if end < spot.right() + 34 {
        return;
    }
    right(buf, end, area.y, "trouble", TEXT);
    dot(buf, end - 9, area.y, "●", WARN);
    right(buf, end - 11, area.y, "busy", DIM);
    for n in 0..8 {
        fill(
            buf,
            Rect::new(end - 24 + n, area.y, 1, 1),
            ice(f64::from(n) / 7.0),
        );
    }
    right(buf, end - 25, area.y, "quiet", DIM);
}

fn row(app: &mut App, buf: &mut Buffer, (x, table, y): (u16, u16, u16), cell: u16, month: Date) {
    let calendar: &Calendar = &app.past.calendar;
    let most = calendar.marks.values().map(|mark| mark.busy);
    let most = most.fold(1.0, f64::max);
    let ends = calendar.ends;
    let has_records = month <= ends.1 && month.last_of_month() >= ends.0;
    let format = if cell > 2 { "%B" } else { "%b" };
    let text = month.strftime(format).to_string();
    let is_here = calendar.at.month() == month.month();
    let color = match () {
        () if is_here => HIGH,
        () if has_records => TEXT,
        () => RULE,
    };
    put(buf, x, y, table - x - 1, &text, color);
    let mut hits = Vec::new();
    if has_records {
        let name = Rect::new(x, y, table - x, 1);
        hits.push((name, Press::Month(month)));
    }
    let long = cell - u16::from(cell > 2);
    for day in 1..=month.days_in_month() {
        let Ok(date) = Date::new(month.year(), month.month(), day) else {
            continue;
        };
        let spot = Rect::new(table + (day as u16 - 1) * cell, y, long, 1);
        let mark = calendar.marks.get(&date);
        let is_marked = calendar.is_marked(date);
        let how = mark.map_or(Trouble::None, |mark| mark.trouble);
        let color = match mark {
            _ if is_marked => {
                // Days beside each other that are picked are one surface.
                let is_open = date < calendar.range().1 && day < month.days_in_month();
                let width = if is_open { cell } else { long };
                fill(buf, Rect { width, ..spot }, HIGH);
                GROUND
            }
            Some(mark) => {
                let ground = ice((mark.busy / most).powf(0.8));
                fill(buf, spot, ground);
                on(ground)
            }
            None => RULE,
        };
        let text = day.to_string();
        if is_marked {
            right_bold(buf, spot.right(), y, &text, color);
        } else if mark.is_some() || cell > 2 {
            right(buf, spot.right(), y, &text, color);
        }
        if how != Trouble::None && !is_marked && cell > 2 {
            dot(buf, spot.right(), y, "●", trouble(how));
        }
        if (ends.0..=ends.1).contains(&date) {
            hits.push((
                Rect {
                    width: cell,
                    ..spot
                },
                Press::Day(date),
            ));
        }
    }
    for (spot, press) in hits {
        app.hit(spot, Hit::Calendar(press));
    }
}

/// What is picked, and the two ways out.
fn foot(app: &mut App, buf: &mut Buffer, area: Rect) {
    let calendar = &app.past.calendar;
    let (from, to) = calendar.range();
    let title = calendar.title(from, to);
    let mark = calendar.marks.get(&calendar.at).copied();
    let y = area.bottom() - 1;
    let show = button(buf, area.x, y, &format!("enter  show {title}"), true);
    let close = button(buf, show.right() + 1, y, "esc  close", false);
    let text = match mark {
        _ if from != to => String::new(),
        None => "nothing was recorded".into(),
        Some(mark) => {
            let how = match mark.trouble {
                Trouble::None => "no trouble",
                _ => "some trouble",
            };
            format!("processor {:.0}% busy, {how}", mark.busy)
        }
    };
    let x = close.right() + 2;
    if x + width(&text) <= area.right() {
        put(buf, x, y, width(&text), &text, TEXT);
    }
    app.hit(show, Hit::Calendar(Press::Show));
    app.hit(close, Hit::Calendar(Press::Close));
}
