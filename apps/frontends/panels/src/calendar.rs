//! The picker of dates, as a panel with the three parts of all others: what is picked, the months, and
//! what one can do with it. Dates with records have the color of how busy they were.

use kit::calendar::{Calendar, Press, weeks};
use kit::{Date, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::grid::pad;
use crate::paint::*;
use crate::words::wrap;

/// Rows of a month: its name, the weekdays, up to six weeks, and one of air.
const MONTH: u16 = 9;
/// Cells of a month: two for the number of a date, and one for the mark of trouble.
const WEEK: u16 = 21;

/// How the months stand: beside each other, below each other, and where they start and end.
struct Plan {
    per: u16,
    lines: u16,
    from: u16,
    to: u16,
}

fn plan(area: Rect) -> Plan {
    let pad = pad(area);
    let (left, right) = match area.width {
        0..100 => (21, 0),
        100..160 => (22, 0),
        _ => (32, 34),
    };
    let (from, to) = (area.x + pad + left, area.right() - pad - right);
    let fits = ((to - from + 2) / (WEEK + 2)).max(1);
    // Rows of months that divide the year evenly.
    let per = [6, 4, 3, 2, 1].into_iter().find(|per| *per <= fits);
    let per = per.unwrap_or(1);
    let lines = ((area.height + 1) / MONTH).clamp(1, 12 / per);
    Plan {
        per,
        lines,
        from,
        to,
    }
}

/// The rows that the picker needs on a page.
pub fn rows(body: Rect) -> u16 {
    let plan = plan(Rect {
        height: body.height.saturating_sub(2),
        ..body
    });
    (plan.lines * MONTH - 1).max(15).min(body.height)
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let plan = plan(area);
    // Nothing below it can be pressed.
    app.hit(area, Hit::Trail);
    let at = app.past.calendar.at;
    let shown = plan.per * plan.lines;
    let first = (at.month() as u16 - 1) / shown * shown;
    let space = (plan.to - plan.from).saturating_sub(plan.per * WEEK);
    for n in 0..shown.min(12 - first) {
        let Ok(month) = Date::new(at.year(), (first + n + 1) as i8, 1) else {
            continue;
        };
        // The space between them is spread evenly.
        let place = n % plan.per;
        let gap = place * space / (plan.per - 1).max(1);
        let x = plan.from + place * WEEK + gap;
        let y = area.y + n / plan.per * MONTH;
        draw_month(app, buf, (x, y), area.bottom(), month);
    }
    let pad = pad(area);
    let left = Rect {
        x: area.x + pad,
        width: plan.from - area.x - pad - 2,
        ..area
    };
    let y = picked(app, buf, left);
    let is_wide = plan.to + 10 < area.right();
    let side = if is_wide {
        Rect {
            x: plan.to + 4,
            width: area.right() - pad - plan.to - 4,
            ..area
        }
    } else {
        Rect {
            y: y + 1,
            height: area.bottom().saturating_sub(y + 1),
            ..left
        }
    };
    actions(app, buf, side, is_wide);
}

/// The title, the years, and what is marked. Returns the row after it.
fn picked(app: &mut App, buf: &mut Buffer, area: Rect) -> u16 {
    bold(buf, area.x, area.y, area.width, "CHOOSE DATES", HIGH);
    let calendar = &app.past.calendar;
    let (at, ends) = (calendar.at, calendar.ends);
    let (from, to) = calendar.range();
    let title = calendar.title(from, to);
    let mark = calendar.marks.get(&at).copied();
    let y = area.y + 2;
    let back = button(buf, area.x, y, "<", false);
    let year = bold(buf, back.right() + 1, y, 5, &at.year().to_string(), HIGH);
    let next = button(buf, year + 1, y, ">", false);
    // Years without records can still be walked to, but not past the ends.
    if at.year() > ends.0.year() {
        app.hit(back, Hit::Calendar(Press::Turn(-12)));
    }
    if at.year() < ends.1.year() {
        app.hit(next, Hit::Calendar(Press::Turn(12)));
    }
    let mut y = y + 2;
    for line in wrap(&title, area.width) {
        if y < area.bottom() {
            bold(buf, area.x, y, area.width, &line, HIGH);
        }
        y += 1;
    }
    let text = match mark {
        _ if from != to => return y,
        None => "nothing was recorded".into(),
        Some(mark) => {
            let how = match mark.trouble {
                Trouble::None => "no trouble",
                _ => "some trouble",
            };
            format!("CPU {:.0}%, {how}", mark.busy)
        }
    };
    if y < area.bottom() {
        put(buf, area.x, y, area.width, &text, TEXT);
    }
    y + 1
}

/// What one can do, and what the colors mean.
fn actions(app: &mut App, buf: &mut Buffer, area: Rect, is_wide: bool) {
    let at = app.past.calendar.at;
    let month = at.strftime("%B").to_string();
    let has_first = app.past.calendar.first.is_some();
    let first = if has_first {
        "space  not from here"
    } else {
        "space  from here"
    };
    let list = [
        ("enter  show it".to_owned(), Press::Show),
        (first.to_owned(), Press::First),
        (format!("m  all of {month}"), Press::Month(at)),
        (format!("y  all of {}", at.year()), Press::Year(at)),
        ("esc  close".to_owned(), Press::Close),
    ];
    let mut y = area.y;
    if is_wide {
        put(buf, area.x, y, area.width, "arrows walk, or click", DIM);
        y += 2;
    }
    for (n, (text, press)) in list.into_iter().enumerate() {
        if y >= area.bottom() {
            return;
        }
        let spot = button(buf, area.x, y, &text, n == 0);
        app.hit(spot, Hit::Calendar(press));
        y += if is_wide { 2 } else { 1 };
    }
    y += u16::from(!is_wide);
    if y >= area.bottom() {
        return;
    }
    let mut x = put(buf, area.x, y, 6, "quiet", DIM) + 1;
    for n in 0..6 {
        fill(buf, Rect::new(x, y, 1, 1), tile(f64::from(n) / 5.0));
        x += 1;
    }
    put(buf, x + 1, y, 5, "busy", DIM);
    if y + 1 < area.bottom() {
        dot(buf, area.x, y + 1, "●", WARN);
        put(buf, area.x + 2, y + 1, 10, "trouble", DIM);
    }
}

/// The ground of a date: the colors of the cores, a little calmer.
fn tile(part: f64) -> Rgb {
    mix(glow(part), PANEL, 0.15)
}

fn is_inside(calendar: &Calendar, date: Date) -> bool {
    (calendar.ends.0..=calendar.ends.1).contains(&date)
}

fn draw_month(app: &mut App, buf: &mut Buffer, (x, y): (u16, u16), bottom: u16, month: Date) {
    let calendar = &app.past.calendar;
    let most = calendar.marks.values().map(|mark| mark.busy);
    let most = most.fold(1.0, f64::max);
    let has_records = month <= calendar.ends.1 && month.last_of_month() >= calendar.ends.0;
    let text = month.strftime("%B").to_string();
    let color = if has_records { HIGH } else { DIM };
    let after = bold(buf, x, y, WEEK, &text, color);
    for (n, name) in (0..).zip(["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]) {
        put(buf, x + n * 3, y + 1, 2, name, DIM);
    }
    let mut hits = Vec::new();
    if has_records {
        hits.push((Rect::new(x, y, after - x, 1), Press::Month(month)));
    }
    for (y, week) in (y + 2..bottom).zip(weeks(month)) {
        for (n, date) in (0..).zip(week) {
            let Some(date) = date else { continue };
            let spot = Rect::new(x + n * 3, y, 2, 1);
            let mark = calendar.marks.get(&date);
            let is_marked = calendar.is_marked(date);
            let color = match mark {
                _ if is_marked => {
                    // Dates next to each other that are marked are one surface.
                    let goes_on = n < 6 && date < calendar.range().1;
                    let is_last = date == month.last_of_month();
                    let width = 2 + u16::from(goes_on && !is_last);
                    fill(buf, Rect { width, ..spot }, HIGH);
                    GROUND
                }
                Some(mark) => {
                    let part = (mark.busy / most).powf(0.8);
                    fill(buf, spot, tile(part));
                    if part > 0.6 { GROUND } else { HIGH }
                }
                None => mix(DIM, PANEL, 0.3),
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
                let wide = Rect { width: 3, ..spot };
                hits.push((wide, Press::Day(date)));
            }
        }
    }
    for (spot, press) in hits {
        app.hit(spot, Hit::Calendar(press));
    }
}
