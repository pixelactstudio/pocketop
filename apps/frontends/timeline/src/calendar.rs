//! Choosing dates: some months beside each other, with how busy each day was.

use kit::Date;
use kit::Trouble;
use kit::calendar::{Press, weeks};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::paint::*;
use crate::shell::card;
use crate::words::width;

/// Three cells for each day, and a gap to the next month.
const MONTH: u16 = 7 * 3 + 3;

/// The months from this one on, by numbers of months.
fn month_after(date: Date, by: i32) -> Date {
    let months = i32::from(date.year()) * 12 + i32::from(date.month()) - 1 + by;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    Date::new(year as i16, month as i8, 1).unwrap_or(date)
}

pub fn draw(app: &mut App, buf: &mut Buffer, page: Rect) {
    let count = ((page.width - 4) / MONTH).clamp(1, 4);
    let is_low = page.height < 18;
    let size = (
        (MONTH * count + 1).max(48).min(page.width),
        if is_low { 13 } else { 16 },
    );
    let inner = card(app, buf, page, size, "CHOOSE DATES");
    let calendar = &app.past.calendar;
    let (at, ends) = (calendar.at, calendar.ends);
    // The marked month is in the middle, except at the end of the records.
    let last = month_after(at, i32::from(count) / 2).min(month_after(ends.1, 0));
    let first = month_after(last.max(at), 1 - i32::from(count));
    let mut hits = vec![(inner, Hit::Trail)];
    for n in 0..count {
        let month = month_after(first, n.into());
        let area = Rect {
            x: inner.x + n * MONTH,
            width: MONTH - 3,
            ..inner
        };
        draw_month(app, buf, area, month, &mut hits);
    }
    let y = inner.y + 8 + u16::from(!is_low);
    let calendar = &app.past.calendar;
    let (from, to) = calendar.range();
    let chosen = calendar.title(from, to);
    let x = put(buf, inner.x, y, inner.width, "chosen: ", TEXT);
    bold(buf, x, y, inner.width, &chosen, HIGH);
    let mut x = inner.x;
    let mut y = y + 1 + u16::from(!is_low);
    let is_range = calendar.first.is_some();
    let buttons = [
        ("enter", "show it", Press::Show),
        (
            "space",
            if is_range {
                "not a range"
            } else {
                "first day of a range"
            },
            Press::First,
        ),
        ("m", "whole month", Press::Month(at)),
        ("y", "whole year", Press::Year(at)),
        ("pgup", "month before", Press::Turn(-1)),
        ("pgdn", "next month", Press::Turn(1)),
        ("<", "year before", Press::Turn(-12)),
        (">", "next year", Press::Turn(12)),
        ("esc", "close", Press::Close),
    ];
    for (key, words, press) in buttons {
        let long = width(key) + width(words) + 3;
        if x + long > inner.right() {
            (x, y) = (inner.x, y + 1);
        }
        if y > inner.bottom() {
            break;
        }
        let spot = key_button(buf, x, y, key, words, false);
        hits.push((spot, Hit::Calendar(press)));
        x = spot.right() + 1;
    }
    for (area, hit) in hits {
        app.hit(area, hit);
    }
    // The first line of the card also has a way out.
    let spot = Rect::new(inner.right() - 5, inner.y - 2, 5, 1);
    app.hit(spot, Hit::Key(KeyCode::Esc));
}

fn draw_month(app: &App, buf: &mut Buffer, area: Rect, month: Date, hits: &mut Vec<(Rect, Hit)>) {
    let calendar = &app.past.calendar;
    let title = month.strftime("%B %Y").to_string();
    bold(buf, area.x, area.y, area.width, &title, HIGH);
    let spot = Rect { height: 1, ..area };
    hits.push((spot, Hit::Calendar(Press::Month(month))));
    put(
        buf,
        area.x,
        area.y + 1,
        area.width,
        "Mo Tu We Th Fr Sa Su",
        DIM,
    );
    let busiest = calendar.marks.values().map(|mark| mark.busy);
    let busiest = busiest.fold(10.0, f64::max);
    for (week, y) in weeks(month).iter().zip(area.y + 2..) {
        for (day, x) in week.iter().zip((area.x..).step_by(3)) {
            let Some(date) = day else { continue };
            let spot = Rect::new(x, y, 2, 1);
            let is_inside = (calendar.ends.0..=calendar.ends.1).contains(date);
            let mark = calendar.marks.get(date);
            let (ink, under) = match mark {
                _ if calendar.is_marked(*date) => (GROUND, HIGH),
                Some(mark) => {
                    // Up to where white numbers are still easy to read, so that all look the same.
                    let under = ramp(0.42 * mark.busy / busiest);
                    (on(under), under)
                }
                None if is_inside => (TEXT, BAND),
                None => (mix(DIM, BAND, 0.45), BAND),
            };
            ground(buf, spot, under);
            put(buf, x, y, 2, &format!("{:>2}", date.day()), ink);
            let trouble_of = mark.map_or(Trouble::None, |mark| mark.trouble);
            if trouble_of != Trouble::None {
                ground(buf, Rect::new(x + 2, y, 1, 1), BAND);
                dot(buf, x + 2, y, "•", trouble(trouble_of));
            }
            if is_inside {
                hits.push((spot, Hit::Calendar(Press::Day(*date))));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_go_over_the_end_of_a_year() {
        let one = |year, month| Date::new(year, month, 1).unwrap();
        assert_eq!(month_after(one(2026, 1), -1), one(2025, 12));
        assert_eq!(month_after(one(2025, 11), 3), one(2026, 2));
    }
}
