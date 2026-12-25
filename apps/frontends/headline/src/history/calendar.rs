//! The calendar of the archive: a whole year at once, every date as busy as it was.

use kit::calendar::{Calendar, Press, weeks};
use kit::{Date, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::paint::{
    DIM, GROUND, HIGH, LIT, RAISED, Rgb, TRACK, WARN, WORK, bold, ground, mix, put, ramp, right,
    width,
};
use crate::shell::{button, color_of, sheet};
use crate::words::percent;

/// Cells of a date with the space for its mark, and of a month with the space after it.
const DATE: u16 = 3;
const MONTH: u16 = DATE * 7 + 3;
/// Name, days of the week, six weeks, and a free row.
const ROWS: u16 = 9;
const NAMES: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

fn shade(busy: f64) -> Rgb {
    let part = (busy / 100.0).clamp(0.0, 1.0).sqrt();
    mix(TRACK, ramp(&WORK, part * 0.85), 0.25 + part * 0.75)
}

fn text(date: Date, format: &str) -> String {
    date.strftime(format).to_string()
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let across = (area.width.saturating_sub(8) / MONTH).clamp(1, 4);
    let down = (area.height.saturating_sub(9) / ROWS).clamp(1, 12 / across);
    let count = i32::from(across * down);
    let s = sheet(app, buf, area, across * MONTH + 2, down * ROWS + 5);
    let at = app.history.past.calendar.at;
    years(app, buf, s, count.min(12));

    // A whole year, or the months around the mark.
    let month = i32::from(at.month()) - 1;
    let first = month - month % count;
    for n in 0..count.min(12 - first) {
        let Ok(date) = Date::new(at.year(), (first + n + 1) as i8, 1) else {
            continue;
        };
        let n = n as u16;
        let spot = Rect {
            x: s.x + n % across * MONTH,
            y: s.y + 2 + n / across * ROWS,
            width: MONTH - 4,
            height: ROWS - 1,
        };
        draw_month(app, buf, spot, date);
    }
    let last = Rect {
        y: s.bottom().saturating_sub(1),
        height: 1,
        ..s
    };
    buttons(app, buf, last);
}

/// The years, as far as there are records, and what the colors mean.
fn years(app: &mut App, buf: &mut Buffer, s: Rect, months: i32) {
    let (year, ends) = {
        let calendar = &app.history.past.calendar;
        let ends = (calendar.ends.0.year(), calendar.ends.1.year());
        (calendar.at.year(), ends)
    };
    let x = bold(buf, s.x, s.y, 20, "CHOOSE THE TIME", HIGH) + 3;
    let mut x = button(app, buf, x, s.y, "", "‹", Hit::Press(Press::Turn(-months)));
    for one in ends.0.max(ends.1 - 5)..=ends.1 {
        let spot = Rect::new(x, s.y, 6, 1);
        let (color, back) = if one == year {
            (GROUND, HIGH)
        } else {
            (HIGH, RAISED)
        };
        ground(buf, spot, back);
        bold(buf, x + 1, s.y, 4, &one.to_string(), color);
        app.hit(spot, Hit::Press(Press::Turn(i32::from(one - year) * 12)));
        x += 6;
    }
    x = button(app, buf, x, s.y, "", "›", Hit::Press(Press::Turn(months)));
    let start = s.right().saturating_sub(41);
    if start > x {
        let x = put(buf, start, s.y, 6, "quiet ", DIM);
        for step in 0..8 {
            let busy = f64::from(step * step) * 2.0;
            ground(buf, Rect::new(x + step * 2, s.y, 2, 1), shade(busy));
        }
        let x = put(buf, x + 17, s.y, 6, "busy", DIM);
        let x = put(buf, x + 3, s.y, 1, "●", WARN);
        put(buf, x + 1, s.y, 8, "problem", DIM);
    }
}

fn draw_month(app: &mut App, buf: &mut Buffer, area: Rect, first: Date) {
    let calendar = &app.history.past.calendar;
    let is_known = first.last_of_month() >= calendar.ends.0 && first <= calendar.ends.1;
    let is_on = (first.year(), first.month()) == (calendar.at.year(), calendar.at.month());
    let name = text(first, "%B");
    let title = Rect { height: 1, ..area };
    if is_on {
        let back = Rect {
            width: width(&name) + 2,
            ..title
        };
        ground(buf, back, RAISED);
        bold(buf, area.x + 1, area.y, 12, &name, HIGH);
    } else if is_known {
        bold(buf, area.x, area.y, 12, &name, HIGH);
    } else {
        put(buf, area.x, area.y, 12, &name, mix(DIM, LIT, 0.4));
    }
    let mut hits = vec![(title, Hit::Press(Press::Month(first)))];
    for (x, name) in (area.x..).step_by(usize::from(DATE)).zip(NAMES) {
        put(buf, x, area.y + 1, 2, name, mix(DIM, LIT, 0.25));
    }
    for (y, week) in (area.y + 2..area.bottom()).zip(weeks(first)) {
        for (x, date) in (area.x..).step_by(usize::from(DATE)).zip(week) {
            if let Some(date) = date {
                draw_date(calendar, buf, x, y, date);
                let spot = Rect::new(x, y, DATE, 1);
                hits.push((spot, Hit::Press(Press::Day(date))));
            }
        }
    }
    app.hits.extend(hits);
}

fn draw_date(calendar: &Calendar, buf: &mut Buffer, x: u16, y: u16, date: Date) {
    let spot = Rect::new(x, y, 2, 1);
    let number = format!("{:>2}", date.day());
    let mark = calendar.marks.get(&date);
    let is_inside = calendar.first.is_some() && calendar.is_marked(date);
    if date == calendar.at {
        ground(buf, spot, HIGH);
        bold(buf, x, y, 2, &number, GROUND);
    } else if is_inside {
        ground(buf, spot, mix(HIGH, WORK[1], 0.35));
        bold(buf, x, y, 2, &number, GROUND);
    } else if let Some(mark) = mark {
        let color = shade(mark.busy);
        let light = u32::from(color.0) + u32::from(color.1) * 2 + u32::from(color.2);
        ground(buf, spot, color);
        put(
            buf,
            x,
            y,
            2,
            &number,
            if light > 560 { GROUND } else { HIGH },
        );
    } else {
        put(buf, x, y, 2, &number, mix(DIM, LIT, 0.55));
    }
    // The range is one band, also over the spaces between its dates.
    let is_last = date == calendar.range().1 || date.weekday().to_sunday_zero_offset() == 0;
    if is_inside && !is_last {
        ground(buf, Rect::new(x + 2, y, 1, 1), HIGH);
    }
    if let Some(mark) = mark.filter(|mark| mark.trouble != Trouble::None) {
        put(buf, x + 2, y, 1, "•", color_of(mark.trouble));
    }
}

/// What one can do now, in words, and what each of it would show.
fn buttons(app: &mut App, buf: &mut Buffer, row: Rect) {
    let calendar = &app.history.past.calendar;
    let (at, (from, to)) = (calendar.at, calendar.range());
    let busy = calendar.marks.get(&at).filter(|_| from == to);
    let busy = busy.map(|mark| format!("{} busy", percent(mark.busy)));
    let show = if from == to {
        text(at, "show %a %-d %b %Y")
    } else {
        format!("show {} – {}", text(from, "%-d %b"), text(to, "%-d %b"))
    };
    let first = if calendar.first.is_some() {
        "now pick the last day"
    } else {
        "first day of a range"
    };
    let list = [
        ("enter", show, Press::Show),
        ("space", first.into(), Press::First),
        ("m", text(at, "%B"), Press::Month(at)),
        ("y", text(at, "all of %Y"), Press::Year(at)),
        ("esc", "close".into(), Press::Close),
    ];
    let mut x = row.x;
    for (key, what, press) in list {
        if x + width(key) + width(&what) + 3 <= row.right() {
            x = button(app, buf, x, row.y, key, &what, Hit::Press(press)) + 1;
        }
    }
    if let Some(busy) = busy.filter(|busy| x + width(busy) < row.right()) {
        right(buf, row.right(), row.y, &busy, DIM);
    }
}
