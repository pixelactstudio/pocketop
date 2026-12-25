//! The calendar of History: months with their days, colored by how busy they were.

use kit::calendar::{Press, weeks};
use kit::{Date, Trouble, clock};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::history::{Spot, color_of};
use crate::paint::*;
use crate::parts::*;
use crate::time::{month, month_number};

/// Cells of a day, and of the seven days of a week.
const DAY: u16 = 4;
const MONTH: u16 = DAY * 7;
/// Rows of a month: its name, the days of the week, and up to six weeks.
const ROWS: u16 = 8;

/// Rows that the calendar needs for so many rows of months.
pub fn rows_for(months: u16) -> u16 {
    months * (ROWS + 1) + 4
}

/// From a quiet day to a busy one.
fn shade(part: f64) -> Rgb {
    mix(Rgb(27, 60, 72), Rgb(34, 158, 170), part)
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    // The wheel turns the months everywhere on it.
    press(app, area, Press::Turn(0));
    let body = card(buf, area, "CALENDAR");
    if body.width < MONTH || area.height < ROWS + 4 {
        put(
            buf,
            body.x + 10,
            area.y,
            body.width,
            "needs a larger window",
            DIM,
        );
        return;
    }
    head(app, buf, Rect { y: area.y, ..body });
    let across = ((area.width - 2) / (MONTH + 2)).max(1);
    let down = (area.height.saturating_sub(4) / (ROWS + 1)).max(1);
    // The block of months in which the mark stands, such as a quarter or a whole year.
    let count = [12, 6, 4, 3, 2, 1]
        .into_iter()
        .find(|count| *count <= across * down);
    let count = count.unwrap_or(1);
    let at = month_number(app.past.calendar.at);
    let first = at.div_euclid(i64::from(count)) * i64::from(count);
    for n in 0..count {
        let spot = Rect {
            // Spread over the whole width.
            x: body.x + (n % across) * (body.width + 2) / across,
            y: area.y + 2 + (n / across) * (ROWS + 1),
            width: MONTH,
            height: ROWS,
        };
        if spot.bottom() <= area.bottom() {
            one_month(app, buf, spot, month(first + i64::from(n)), count == 12);
        }
    }
    let foot = Rect {
        y: area.bottom() - 2,
        height: 2,
        ..body
    };
    legend(app, buf, foot);
    choices(app, buf, foot);
}

fn press(app: &mut App, spot: Rect, press: Press) {
    app.hit(spot, Hit::History(Spot::Press(press)));
}

/// The years, and a way out.
fn head(app: &mut App, buf: &mut Buffer, row: Rect) {
    let calendar = &app.past.calendar;
    let (at, ends) = (calendar.at, calendar.ends);
    let close = Rect::new(row.right() - 9, row.y, 9, 1);
    let mut x = row.x + 11;
    let mut list = vec![("◄".to_owned(), false, Press::Turn(-12))];
    for year in ends.0.year().max(at.year() - 3)..=ends.1.year().min(at.year() + 3) {
        let date = Date::new(year, at.month(), 1).unwrap_or(at);
        list.push((year.to_string(), year == at.year(), Press::Year(date)));
    }
    list.push(("►".into(), false, Press::Turn(12)));
    for (text, is_on, what) in list {
        let spot = Rect::new(x, row.y, width(&text) + 2, 1);
        if spot.right() >= close.x {
            break;
        }
        chip(buf, spot, &text, is_on);
        press(app, spot, what);
        x = spot.right();
    }
    let hint = "click a year or a month to see all of it";
    if x + 2 + width(hint) < close.x {
        put(buf, x + 2, row.y, 50, hint, DIM);
    }
    chip(buf, close, "× close", false);
    press(app, close, Press::Close);
}

fn one_month(app: &mut App, buf: &mut Buffer, area: Rect, first: Date, is_year: bool) {
    let calendar = &app.past.calendar;
    let (at, ends) = (calendar.at, calendar.ends);
    let (from, to) = (clock::date(app.past.from), clock::date(app.past.to - 1));
    let busiest = calendar.marks.values().map(|mark| mark.busy);
    let busiest = busiest.fold(1.0, f64::max);
    let is_known = first <= ends.1 && first.last_of_month() >= ends.0;
    let is_here = first == at.first_of_month();
    let word = if is_year { "%B" } else { "%B %Y" };
    let color = match (is_here, is_known) {
        (true, _) => HIGH,
        (_, true) => TEXT,
        _ => DIM,
    };
    let title = first.strftime(word).to_string();
    let end = bold(buf, area.x + 1, area.y, MONTH, &title, color);
    for (x, word) in (area.x + 1..)
        .step_by(usize::from(DAY))
        .zip(["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"])
    {
        put(buf, x, area.y + 1, 2, word, DIM);
    }
    let mut hits = Vec::new();
    if is_known {
        let spot = Rect::new(area.x, area.y, end + 1 - area.x, 1);
        hits.push((spot, Press::Month(first)));
    }
    let days = weeks(first);
    let days = days.iter().enumerate().flat_map(|(week, days)| {
        let place = move |(day, date): (usize, &Option<Date>)| Some((week, day, (*date)?));
        days.iter().enumerate().filter_map(place)
    });
    for (week, day, date) in days {
        let spot = Rect::new(area.x + day as u16 * DAY, area.y + 2 + week as u16, DAY, 1);
        let is_inside = (from..=to).contains(&date);
        let is_picked = calendar.first.is_some() && calendar.is_marked(date);
        let mark = calendar.marks.get(&date);
        let (color, back) = match mark {
            _ if date == at => (BG, HIGH),
            _ if is_picked => (BG, mix(HIGH, AQUA, 0.45)),
            Some(mark) => {
                let color = shade(mark.busy / busiest);
                // What the page does not show now steps back.
                if is_inside {
                    (HIGH, color)
                } else {
                    (TEXT, mix(color, PANEL, 0.62))
                }
            }
            None => (mix(DIM, PANEL, 0.35), PANEL),
        };
        fill(buf, spot, back);
        let write = if is_inside || date == at { bold } else { put };
        write(
            buf,
            spot.x + 1,
            spot.y,
            2,
            &format!("{:>2}", date.day()),
            color,
        );
        let trouble = mark.map_or(Trouble::None, |mark| mark.trouble);
        if let Some(color) = color_of(trouble) {
            let is_light = date == at || is_picked;
            let color = if is_light {
                mix(color, BG, 0.25)
            } else {
                color
            };
            let sign = if trouble == Trouble::Critical {
                "●"
            } else {
                "•"
            };
            put(buf, spot.x + 3, spot.y, 1, sign, color);
        }
        if (ends.0..=ends.1).contains(&date) {
            hits.push((spot, Press::Day(date)));
        }
    }
    for (spot, what) in hits {
        press(app, spot, what);
    }
}

/// What the mark stands on, and what the colors mean.
fn legend(app: &App, buf: &mut Buffer, row: Rect) {
    let calendar = &app.past.calendar;
    let words = calendar.at.strftime("%a %-d %b %Y").to_string();
    let mut x = bold(buf, row.x, row.y, row.width, &words, HIGH) + 2;
    let mark = calendar.marks.get(&calendar.at);
    let text = match mark {
        Some(mark) => format!("cpu {} on average", percent(mark.busy)),
        None => "nothing was recorded".into(),
    };
    x = put(buf, x, row.y, row.right().saturating_sub(x), &text, TEXT) + 2;
    let trouble = mark.map_or(Trouble::None, |mark| mark.trouble);
    if let Some(color) = color_of(trouble) {
        let text = match trouble {
            Trouble::Critical => "● serious trouble",
            _ => "● a warning",
        };
        x = put(buf, x, row.y, row.right().saturating_sub(x), text, color) + 2;
    }
    let long = width("quiet      busy  ● trouble");
    if x + long > row.right() {
        return;
    }
    let x = put(buf, row.right() - long, row.y, 6, "quiet", DIM) + 1;
    for i in 0..4 {
        ground(
            buf,
            Rect::new(x + i, row.y, 1, 1),
            shade(f64::from(i) / 3.0),
        );
    }
    let x = put(buf, x + 5, row.y, 4, "busy", DIM);
    let x = put(buf, x + 2, row.y, 1, "•", WARN);
    put(buf, x + 1, row.y, 7, "trouble", DIM);
}

/// The keys, which can also be clicked.
fn choices(app: &mut App, buf: &mut Buffer, foot: Rect) {
    let calendar = &app.past.calendar;
    let at = calendar.at;
    let list = match calendar.first {
        Some(first) => {
            let text = format!("ends the range from {}", first.strftime("%a %-d %b"));
            vec![
                ("enter", text, Press::Show),
                ("space", "forgets it".into(), Press::First),
            ]
        }
        None => vec![
            ("enter", "this day".into(), Press::Show),
            ("m", "month".into(), Press::Month(at)),
            ("y", "year".into(), Press::Year(at)),
            ("space", "first day of a range".into(), Press::First),
        ],
    };
    let (mut x, y) = (foot.x, foot.y + 1);
    for (key, text, what) in list {
        let long = width(key) + 1 + width(&text);
        if x + long > foot.right() {
            break;
        }
        let next = bold(buf, x, y, 8, key, HIGH) + 1;
        put(buf, next, y, long, &text, TEXT);
        press(app, Rect::new(x, y, long, 1), what);
        x += long + 3;
    }
}
