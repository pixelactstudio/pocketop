//! The picker of dates: every month is a small map, every day a block, and its color says how busy the
//! computer was.

use kit::calendar::{Press, weeks};
use kit::{Date, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::paint::*;
use crate::words::width;

/// A month: seven days with four cells each, and its name, the days of the week and six weeks.
const MONTH: (u16, u16) = (28, 8);

/// Over the page, in the middle.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let across = ((area.width - 4) / (MONTH.0 + 3)).clamp(1, 4);
    let down = ((area.height.saturating_sub(5)) / (MONTH.1 + 1)).clamp(1, 12 / across);
    let wide = (across * (MONTH.0 + 3) + 1).max(56).min(area.width);
    let high = (down * (MONTH.1 + 1) + 5).min(area.height);
    let sheet = Rect::new(
        area.x + (area.width - wide) / 2,
        area.y + (area.height - high) / 2,
        wide,
        high,
    );
    // Nothing below it can be pressed.
    app.hit(area, Hit::Calendar(Press::Close));
    app.hit(sheet, Hit::Trail);
    fill(buf, sheet, LAND);
    crate::paint::frame(buf, Spot::of(sheet).shrink(), BUTTON);
    head(app, buf, Rect { height: 1, ..sheet });

    let number = i32::from(across * down);
    let at = app.past.calendar.at;
    // All months of a year when there is room, and otherwise the marked one is the last.
    let first = if number >= 12 {
        at.first_of_year()
    } else {
        let end = app.past.calendar.ends.1.first_of_month();
        // The marked month stays in sight, and the newest one is last as long as it can be.
        let mut last = end;
        while months_between(at, last) >= number {
            last = month(last, -1);
        }
        month(last, 1 - number)
    };
    let left = sheet.x + (sheet.width - across * (MONTH.0 + 3) + 3) / 2;
    for n in 0..across * down {
        let place = Rect::new(
            left + n % across * (MONTH.0 + 3),
            sheet.y + 2 + n / across * (MONTH.1 + 1),
            MONTH.0,
            MONTH.1,
        );
        one_month(app, buf, place, month(first, i32::from(n)));
    }
    let row = Rect::new(sheet.x + 2, sheet.bottom() - 2, sheet.width - 4, 1);
    foot(app, buf, row);
}

/// The first day of a month that is so many months away.
fn month(from: Date, by: i32) -> Date {
    let all = i32::from(from.year()) * 12 + i32::from(from.month()) - 1 + by;
    let (year, month) = (all.div_euclid(12), all.rem_euclid(12) + 1);
    Date::new(year as i16, month as i8, 1).unwrap_or(from)
}

fn months_between(from: Date, to: Date) -> i32 {
    let all = |date: Date| i32::from(date.year()) * 12 + i32::from(date.month());
    all(to) - all(from)
}

/// The years, and what the colors mean.
fn head(app: &mut App, buf: &mut Buffer, row: Rect) {
    fill(buf, row, HEAD);
    let calendar = &app.past.calendar;
    let at = calendar.at;
    let year = at.year();
    let (oldest, newest) = (calendar.ends.0.year(), calendar.ends.1.year());
    let mut x = bold(buf, row.x + 2, row.y, 14, "choose dates", HIGH) + 2;
    for other in oldest..=newest {
        let is_here = other == year;
        let text = if is_here {
            format!("y  whole {other}")
        } else {
            other.to_string()
        };
        let spot = button(buf, x, row.y, &text, is_here);
        let press = if is_here {
            Press::Year(at)
        } else {
            Press::Turn(i32::from(other - year) * 12)
        };
        app.hit(spot, Hit::Calendar(press));
        x = spot.right() + 1;
    }
    let legend = crate::home::scale_width(false);
    if x + legend + 14 <= row.right() {
        let end = row.right() - legend;
        crate::home::scale(buf, end, row.y, false);
        let next = put(buf, end - 13, row.y, 1, "●", WARN);
        put(buf, next + 1, row.y, 8, "trouble", TEXT);
    }
}

fn one_month(app: &mut App, buf: &mut Buffer, area: Rect, first: Date) {
    let ends = app.past.calendar.ends;
    let has_records = first <= ends.1 && first.last_of_month() >= ends.0;
    let name = first.strftime("%B %Y").to_string();
    if has_records {
        let spot = button(buf, area.x, area.y, &name, false);
        app.hit(spot, Hit::Calendar(Press::Month(first)));
    } else {
        put(buf, area.x + 1, area.y, area.width, &name, DIM);
    }
    for (n, day) in (0..).zip(["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]) {
        right(buf, area.x + n * 4 + 3, area.y + 1, day, DIM);
    }
    for (row, week) in (0..).zip(weeks(first)) {
        for (column, date) in (0..).zip(week) {
            if let Some(date) = date {
                day(app, buf, (area.x + column * 4, area.y + 2 + row), date);
            }
        }
    }
}

fn day(app: &mut App, buf: &mut Buffer, (x, y): (u16, u16), date: Date) {
    let calendar = &app.past.calendar;
    let mark = calendar.marks.get(&date);
    let is_marked = calendar.is_marked(date);
    let is_inside = (calendar.ends.0..=calendar.ends.1).contains(&date);
    let text = date.day().to_string();
    // Marked days beside each other are one surface.
    let is_open = is_marked && date < calendar.range().1;
    let spot = Rect::new(x, y, if is_open { 4 } else { 3 }, 1);
    let ground = match mark {
        _ if is_marked => Some(HIGH),
        Some(mark) => Some(work(mark.busy)),
        None => None,
    };
    if let Some(ground) = ground {
        fill(buf, spot, ground);
        right_bold(buf, x + 3, y, &text, on(ground));
    } else {
        right(buf, x + 3, y, &text, if is_inside { DIM } else { BUTTON });
    }
    let how = mark.map_or(Trouble::None, |mark| mark.trouble);
    if how != Trouble::None && !is_marked {
        dot(buf, x + 3, y, "●", trouble(how));
    }
    if is_inside {
        app.hit(Rect::new(x, y, 4, 1), Hit::Calendar(Press::Day(date)));
    }
}

/// What is marked, and the two ways out.
fn foot(app: &mut App, buf: &mut Buffer, row: Rect) {
    let calendar = &app.past.calendar;
    let (from, to) = calendar.range();
    let title = calendar.title(from, to);
    let mark = calendar.marks.get(&calendar.at).copied();
    let show = button(buf, row.x, row.y, &format!("enter  show {title}"), true);
    let close = button(buf, show.right() + 1, row.y, "esc  close", false);
    let text = match mark {
        _ if from != to => String::new(),
        None => "nothing was recorded".into(),
        Some(mark) => {
            let how = match mark.trouble {
                Trouble::None => "no trouble",
                _ => "some trouble",
            };
            format!("cpu {:.0}% busy, {how}", mark.busy)
        }
    };
    let x = close.right() + 2;
    if x + width(&text) <= row.right() {
        put(buf, x, row.y, width(&text), &text, TEXT);
    }
    app.hit(show, Hit::Calendar(Press::Show));
    app.hit(close, Hit::Calendar(Press::Close));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_are_counted_over_years() {
        let date = |year, month, day| Date::new(year, month, day).expect("a date");
        assert_eq!(month(date(2026, 1, 31), -1), date(2025, 12, 1));
        assert_eq!(month(date(2025, 11, 5), 14), date(2027, 1, 1));
        assert_eq!(months_between(date(2025, 11, 5), date(2026, 2, 1)), 3);
    }
}
