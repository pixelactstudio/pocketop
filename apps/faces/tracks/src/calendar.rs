//! The picker of dates: a whole year at a glance, with the dates that have records in the color of how
//! busy they were.

use kit::calendar::{Calendar, Press, weeks};
use kit::{Date, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::paint::*;

/// Rows of a month: its name, the weekdays, up to six weeks, and one of air.
const MONTH: u16 = 9;

/// Draws over the top of the page. Below it stays air up to the next track, so that none is cut.
pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, edges: &[u16]) {
    // A date is two or three cells for its number, and one for the mark of trouble.
    let (cell, month_width) = if body.width >= 160 { (4, 35) } else { (3, 23) };
    let fits = ((body.width - 2) / month_width).max(1);
    // Rows of months that divide the year evenly.
    let per = [6, 4, 3, 2, 1].into_iter().find(|per| *per <= fits);
    let per = per.unwrap_or(1);
    let rows = (body.height.saturating_sub(5) / MONTH).clamp(1, 12 / per);
    let needs = (rows * MONTH + 5).min(body.height);
    let is_near = |height: &u16| (needs + 1..needs + MONTH + 6).contains(height);
    let edge = edges.iter().map(|edge| edge - body.y).find(is_near);
    let whole = Rect {
        height: edge.unwrap_or(needs + 1).min(body.height),
        ..body
    };
    fill(buf, whole, GROUND);
    let area = Rect {
        height: needs,
        ..body
    };
    fill(buf, area, HEAD);
    // Nothing below it can be pressed.
    app.hit(whole, Hit::Trail);
    years(app, buf, area);

    let at = app.past.calendar.at;
    let count = per * rows;
    let first = (at.month() as u16 - 1) / count * count;
    let each = cell * 7;
    let gap = (area.width - 4).saturating_sub(per * each) / (per - 1).max(1);
    for n in 0..count.min(12 - first) {
        let Ok(month) = Date::new(at.year(), (first + n + 1) as i8, 1) else {
            continue;
        };
        let x = area.x + 2 + n % per * (each + if per > 1 { gap } else { 0 });
        let y = area.y + 3 + n / per * MONTH;
        if y + MONTH <= area.bottom() {
            draw_month(app, buf, (x, y), cell, month);
        }
    }
    foot(app, buf, area);
}

/// The years, and what the colors mean.
fn years(app: &mut App, buf: &mut Buffer, area: Rect) {
    let calendar = &app.past.calendar;
    let year = calendar.at.year();
    let (oldest, newest) = (calendar.ends.0.year(), calendar.ends.1.year());
    let at = calendar.at;
    let y = area.y + 1;
    let mut x = bold(buf, area.x + 2, y, 14, "CHOOSE A TIME", HIGH) + 3;
    if newest > oldest {
        for other in oldest..=newest {
            let spot = button(buf, x, y, &other.to_string(), other == year);
            let press = if other == year {
                Press::Year(at)
            } else {
                Press::Turn(i32::from(other - year) * 12)
            };
            app.hit(spot, Hit::Calendar(press));
            x = spot.right();
        }
        x += 2;
    }
    let spot = button(buf, x, y, &format!("y  whole year {year}"), false);
    app.hit(spot, Hit::Calendar(Press::Year(at)));
    if area.width < 100 {
        return;
    }
    let end = area.right() - 2;
    right(buf, end, y, "trouble", TEXT);
    dot(buf, end - 9, y, "●", WARN);
    right(buf, end - 12, y, "busy", DIM);
    for n in 0..8 {
        let spot = Rect::new(end - 25 + n, y, 1, 1);
        fill(buf, spot, tile(f64::from(n) / 7.0));
    }
    right(buf, end - 26, y, "quiet", DIM);
}

/// The ground of a date: the colors of the cores, a little calmer.
fn tile(part: f64) -> Rgb {
    mix(ramp(part), HEAD, 0.12)
}

fn is_inside(calendar: &Calendar, date: Date) -> bool {
    (calendar.ends.0..=calendar.ends.1).contains(&date)
}

fn draw_month(app: &mut App, buf: &mut Buffer, (x, y): (u16, u16), cell: u16, month: Date) {
    let calendar = &app.past.calendar;
    let most = calendar.marks.values().map(|mark| mark.busy);
    let most = most.fold(1.0, f64::max);
    let has_records = month <= calendar.ends.1 && month.last_of_month() >= calendar.ends.0;
    let text = month.strftime("%B").to_string();
    let after = bold(
        buf,
        x,
        y,
        cell * 7,
        &text,
        if has_records { HIGH } else { DIM },
    );
    for (n, name) in (0..).zip(["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]) {
        put(buf, x + n * cell + cell - 3, y + 1, 2, name, DIM);
    }
    let mut hits = Vec::new();
    if has_records {
        let name = Rect::new(x, y, after - x, 1);
        hits.push((name, Press::Month(month)));
    }
    for (y, week) in (y + 2..).zip(weeks(month)) {
        for (n, date) in (0..).zip(week) {
            let Some(date) = date else { continue };
            let spot = Rect::new(x + n * cell, y, cell - 1, 1);
            let mark = calendar.marks.get(&date);
            let is_marked = calendar.is_marked(date);
            let color = match mark {
                _ if is_marked => {
                    // Dates next to each other that are picked are one surface.
                    let goes_on = n < 6 && date < calendar.range().1;
                    let width = spot.width + u16::from(goes_on && date < month.last_of_month());
                    fill(buf, Rect { width, ..spot }, HIGH);
                    GROUND
                }
                Some(mark) => {
                    let part = (mark.busy / most).powf(0.8);
                    fill(buf, spot, tile(part));
                    if part > 0.6 { GROUND } else { HIGH }
                }
                None => DIM,
            };
            let text = date.day().to_string();
            if is_marked {
                right_bold(buf, spot.right(), y, &text, color);
            } else {
                right(buf, spot.right(), y, &text, color);
            }
            let how = mark.map_or(Trouble::None, |mark| mark.trouble);
            if how != Trouble::None {
                dot(buf, spot.right(), y, "●", trouble(how));
            }
            if is_inside(calendar, date) {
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

/// What is picked, and the two ways out.
fn foot(app: &mut App, buf: &mut Buffer, area: Rect) {
    let calendar = &app.past.calendar;
    let (from, to) = calendar.range();
    let title = calendar.title(from, to);
    let mark = calendar.marks.get(&calendar.at).copied();
    let y = area.bottom() - 2;
    let show = button(buf, area.x + 2, y, &format!("enter  show {title}"), true);
    let close = button(buf, show.right() + 2, y, "esc  close", false);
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
    let x = close.right() + 3;
    let room = (area.right() - 2).saturating_sub(x);
    put(buf, x, y, room, &text, TEXT);
    app.hit(show, Hit::Calendar(Press::Show));
    app.hit(close, Hit::Calendar(Press::Close));
}
