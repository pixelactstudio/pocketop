//! The calendar of all that was recorded: one square for each date, as bright as the processor was busy.

use kit::calendar::Mark;
use kit::clock;
use kit::{Date, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page};
use crate::draft::columns;
use crate::graph::bar;
use crate::paint::{HIGH, Rgb, WARN, bold, fill, ink_on, mix, put, right, width};
use crate::shell::no_agent;
use crate::tile::{Tone, below};
use crate::words::percent;

/// The first Monday that is on it, how many weeks it has, and how busy the busiest date was.
struct Year {
    monday: Date,
    weeks: u16,
    most: f64,
}

/// The last weeks that fit, with the present at the right edge.
fn year(app: &App, weeks: u16) -> Year {
    let calendar = &app.history.past.calendar;
    let (first, last) = calendar.ends;
    let monday = |date: Date| {
        let back = i64::from(date.weekday().to_monday_zero_offset());
        clock::date(clock::start_of(date) - back * clock::DAY + clock::DAY / 2)
    };
    let (start, end) = (monday(first), monday(last));
    let all = (between(start, end) / 7 + 1).clamp(1, i64::from(weeks.max(1))) as u16;
    let start = after(end, -7 * (i64::from(all) - 1));
    let most = calendar.marks.values().map(|mark| mark.busy);
    Year {
        monday: start,
        weeks: all,
        most: most.fold(1.0, f64::max),
    }
}

/// Days from one date to another. Noon to noon, because dates are not all equally long.
fn between(from: Date, to: Date) -> i64 {
    let noon = |date: Date| clock::start_of(date) + clock::DAY / 2;
    ((noon(to) - noon(from)) as f64 / clock::DAY as f64).round() as i64
}

fn after(date: Date, days: i64) -> Date {
    clock::date(clock::start_of(date) + days * clock::DAY + clock::DAY / 2)
}

fn color(tone: Tone, mark: Option<&Mark>, most: f64) -> Rgb {
    let busy = Tone::of(Page::Processor).main;
    match mark {
        Some(mark) => mix(
            mix(tone.top, busy, 0.08),
            mix(busy, HIGH, 0.3),
            mark.busy / most,
        ),
        None => tone.well(),
    }
}

/// One small square for each date, two dates in the height of a row.
pub fn squares(app: &App, buf: &mut Buffer, area: Rect, tone: Tone) {
    let year = year(app, area.width);
    let calendar = &app.history.past.calendar;
    let colors: Vec<Option<Rgb>> = (0..i64::from(year.weeks) * 7)
        .map(|day| {
            let date = after(year.monday, day);
            if date < calendar.ends.0 || date > calendar.ends.1 {
                return None;
            }
            Some(color(tone, calendar.marks.get(&date), year.most))
        })
        .collect();
    let area = Rect {
        height: area.height.min(4),
        ..area
    };
    columns(buf, area, |x, y| {
        let row = y / 4;
        let at = usize::from(x) * 7 + usize::from(row);
        colors.get(at).copied().flatten().filter(|_| row < 7)
    });
}

/// The dates that the page shows, or that the mouse draws now.
fn shown(app: &App) -> (Date, Date) {
    let past = &app.history.past;
    match app.history.drawn {
        Some((from, to)) => (from.min(to), from.max(to)),
        None => (clock::date(past.from), clock::date(past.to - 1)),
    }
}

/// The names of months over the weeks that they begin in.
fn months(app: &App, buf: &mut Buffer, area: Rect, tone: Tone, each: u16) {
    let year = year(app, area.width / each);
    let mut free = area.x;
    for week in 0..year.weeks {
        let monday = after(year.monday, i64::from(week) * 7);
        let date = (0..7)
            .map(|day| after(monday, day))
            .find(|day| day.day() == 1);
        let Some(date) = date else { continue };
        let format = if date.month() == 1 { "%Y" } else { "%b" };
        let text = clock::text(clock::start_of(date), format);
        let x = area.x + week * each;
        if x >= free && x + width(&text) <= area.right() {
            put(buf, x, area.y, 5, &text, tone.dim());
            free = x + width(&text) + 1;
        }
    }
}

/// The calendar with squares that are large enough to click. Returns its width.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) -> u16 {
    const WORDS: u16 = 5;
    let weeks = area.width.saturating_sub(WORDS);
    let (first, last) = app.history.past.calendar.ends;
    let all = (between(first, last) / 7 + 2) as u16;
    // Old records can be further back than there is room. The calendar with `c` has all of them.
    let each = (weeks / all.max(1)).clamp(2, 5);
    let year = year(app, weeks / each);
    let place = Rect {
        x: area.x + WORDS,
        width: weeks,
        ..area
    };
    months(app, buf, place, tone, each);
    let shown = shown(app);
    let marks = app.history.past.calendar.marks.clone();
    for (row, name) in (0..7).zip(["Mon", "", "Wed", "", "Fri", "", "Sun"]) {
        let y = area.y + 1 + row;
        if y >= area.bottom() {
            break;
        }
        put(buf, area.x, y, WORDS, name, tone.dim());
        for week in 0..year.weeks {
            let date = after(year.monday, i64::from(week * 7 + row));
            if date < first || date > last {
                continue;
            }
            let mark = marks.get(&date);
            let x = place.x + week * each;
            let spot = Rect::new(x, y, each, 1);
            let is_shown = (shown.0..=shown.1).contains(&date);
            let own = color(tone, mark, year.most);
            let own = if is_shown { HIGH } else { own };
            let wide = if each > 2 { each - 1 } else { each };
            fill(
                buf,
                Rect {
                    width: wide,
                    ..spot
                },
                own,
            );
            match mark.map(|mark| mark.trouble) {
                Some(Trouble::Warning | Trouble::Critical) => {
                    let ink = if is_shown {
                        mix(WARN, ink_on(HIGH), 0.35)
                    } else {
                        WARN
                    };
                    put(buf, x + (wide - 1) / 2, y, 1, "●", ink);
                }
                // Months would run into each other without a mark.
                _ if date.day() == 1 && wide >= 2 => {
                    put(buf, x, y, wide, "1", mix(ink_on(own), own, 0.3));
                }
                _ => {}
            }
            app.hit(spot, Hit::Day(date));
        }
    }
    WORDS + year.weeks * each
}

/// How the calendar is used, and what its squares mean, from the darkest to the brightest.
pub fn legend(app: &App, buf: &mut Buffer, area: Rect, tone: Tone) {
    let most = year(app, 1).most;
    let text = "A click shows a date. With the button held down, draw a range.";
    let lines = crate::paint::wrap(text, area.width);
    let mut y = area.y;
    for line in lines {
        put(buf, area.x, y, area.width, &line, tone.dim());
        y += 1;
    }
    y += 1;
    if y + 1 >= area.bottom() {
        return;
    }
    let x = put(buf, area.x, y, 1, "●", WARN) + 1;
    put(
        buf,
        x,
        y,
        area.width - 2,
        "something went wrong",
        tone.dim(),
    );
    y += 1;
    let mut x = put(buf, area.x, y, 3, "0%", tone.dim()) + 1;
    for step in 0..5 {
        let mark = Mark {
            busy: most * f64::from(step) / 4.0,
            trouble: Trouble::None,
        };
        fill(buf, Rect::new(x, y, 2, 1), color(tone, Some(&mark), most));
        x += 2;
    }
    let text = format!("{} busy", percent(most));
    put(buf, x + 1, y, 12, &text, tone.dim());
}

/// The latest dates in words. A short calendar leaves room for them.
pub fn list(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) {
    const WIDE: u16 = 44;
    let calendar = &app.history.past.calendar;
    let (first, last) = calendar.ends;
    let most = year(app, 1).most;
    let rows = usize::from(area.height.saturating_sub(1)).max(1);
    let fits = rows * usize::from((area.width + 4) / (WIDE + 4));
    let dates = (0..=between(first, last)).map(|back| after(last, -back));
    let known = dates.filter_map(|date| Some((date, *calendar.marks.get(&date)?)));
    let known: Vec<(Date, Mark)> = known.take(fits).collect();
    let text = "How busy the processor was, newest first";
    put(buf, area.x, area.y, area.width, text, tone.dim());
    for (at, (date, mark)) in known.into_iter().enumerate() {
        let row = Rect {
            x: area.x + (at / rows) as u16 * (WIDE + 4),
            y: area.y + 1 + (at % rows) as u16,
            width: WIDE,
            height: 1,
        };
        let text = clock::text(clock::start_of(date), "%a %-d %b");
        put(buf, row.x, row.y, 11, &text, tone.light);
        let ink = color(tone, Some(&mark), most);
        let part = mark.busy / 100.0;
        bar(buf, row.x + 12, row.y, 24, part, ink, tone.empty());
        right(buf, row.x + 41, row.y, &percent(mark.busy), HIGH);
        if mark.trouble != Trouble::None {
            put(buf, row.right() - 1, row.y, 1, "●", WARN);
        }
        app.hit(row, Hit::Day(date));
    }
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::History);
    if !app.has_agent() {
        let text = no_agent(app, "nothing is kept");
        let rows = below(area, 1);
        if area.height < 3 {
            put(buf, area.x, rows.y, area.width, "no agent", tone.dim());
            return;
        }
        for (y, line) in (rows.y..rows.bottom()).zip(crate::paint::wrap(&text, area.width)) {
            put(buf, area.x, y, area.width, &line, tone.light);
        }
        return;
    }
    let past = &app.history.past;
    let (first, last) = past.calendar.ends;
    let days = between(first, last) + 1;
    let long = match days {
        ..60 => format!("{days} days"),
        _ => format!("{} months", (days + 15) / 30),
    };
    if area.height < 3 {
        put(buf, area.x, area.y + 1, area.width, &long, tone.light);
        return;
    }
    let is_high = area.height >= 7;
    let x = area.x + 9;
    let note = if is_high {
        format!("{long}, a square is a date, bright if busy")
    } else {
        long
    };
    put(
        buf,
        x,
        area.y,
        area.width.saturating_sub(12),
        &note,
        tone.dim(),
    );
    let picture = below(area, if is_high { 2 } else { 1 });
    squares(app, buf, picture, tone);
    if is_high {
        let row = below(picture, 4);
        months(app, buf, row, tone, 1);
    }
    // Beside a short calendar there is room for what happened last.
    let wide = year(app, area.width).weeks;
    latest(app, buf, area, picture, wide, tone);
}

/// The last things that happened, beside the squares.
fn latest(app: &App, buf: &mut Buffer, area: Rect, picture: Rect, wide: u16, tone: Tone) {
    let x = area.x + wide + 3;
    let room = area.right().saturating_sub(x);
    if room < 24 {
        return;
    }
    for (y, event) in (picture.y..picture.bottom()).zip(&app.model.extra.events) {
        let end = put(buf, x, y, 6, &crate::words::hm(event.time), tone.dim());
        put(
            buf,
            end + 1,
            y,
            area.right().saturating_sub(end + 1),
            &event.sentence(),
            tone.light,
        );
    }
}

/// The dates in words, with how long they are.
pub fn title(app: &App, buf: &mut Buffer, end: u16, y: u16, tone: Tone) -> u16 {
    let past = &app.history.past;
    let long = crate::words::long(past.to - past.from);
    let title = past.title();
    let x = end.saturating_sub(width(&title) + width(&long) + 2);
    bold(buf, x, y, end.saturating_sub(x), &title, HIGH);
    right(buf, end, y, &long, tone.dim());
    x
}
