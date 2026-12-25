//! The page of the past: the lines of the live page over any time that was recorded, with all records
//! above them, and below them the programs of that time and what happened.

use kit::clock::HOUR;
use kit::rows::Key;
use kit::{RANGES, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Part, Pick};
use crate::calendar;
use crate::devices;
use crate::model::CPU;
use crate::paint::*;
use crate::parts::{self, Place, rule, say};
use crate::plot::{self, Ink, Line, height};
use crate::records::{Ran, slots};
use crate::scene::{Axis, Cols, Scene};
use crate::shell;
use crate::table::{self, Item, Of, Places, Table};
use crate::words::{count, date, long, moment, percent, short, to_minutes, weekday, width, worked};

/// The two rows under the head: how much time one sees, and which exactly.
pub fn tools(app: &mut App, buf: &mut Buffer, line: Rect) {
    let mut x = line.x;
    for (n, (name, _)) in RANGES.iter().enumerate() {
        let spot = button(buf, x, line.y, name, app.past.range == Some(n));
        if app.past.fits(n) {
            app.hit(spot, Hit::Range(n));
        } else {
            // The archive is shorter than this.
            fill(buf, spot, BAR);
            put(buf, x + 1, line.y, 4, name, RULE);
        }
        x = spot.right();
    }
    let is_wide = line.width >= 100;
    if app.has_agent() {
        let text = if is_wide { "c choose dates" } else { "c dates" };
        let is_on = app.past.calendar.is_open || app.past.range.is_none();
        let spot = button(buf, x + 1, line.y, text, is_on);
        app.hit(spot, Hit::Key(KeyCode::Char('c')));
    }
    let past = &app.past;
    if !past.follows() || past.cursor.is_some() {
        let text = if is_wide { "0 back to now" } else { "0 now" };
        let x = line.right() - width(text) - 2;
        let spot = button(buf, x, line.y, text, false);
        app.hit(spot, Hit::Key(KeyCode::Char('0')));
    }

    let past = &app.past;
    let y = line.y + 1;
    let x = bold(buf, line.x, y, line.width, &past.title(), HIGH);
    let room = |x: u16| line.right().saturating_sub(x);
    let length = format!(", {}", long(past.to - past.from));
    let x = put(buf, x, y, room(x), &length, TEXT);
    let Some(at) = past.cursor else { return };
    let ago = short((past.now - at) / 1000);
    let time = flag(app).unwrap_or_default();
    let text = format!("the cursor is at {time}, {ago} ago");
    if x + 3 + width(&text) < line.right() {
        right(buf, line.right(), y, &text, KEY);
    }
}

/// The time of the cursor, as exact as the window is.
fn flag(app: &App) -> Option<String> {
    let past = &app.past;
    Some(moment(past.cursor?, past.to - past.from))
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let cols = Cols::new(body);
    app.past.need(cols.width.into());
    app.order.clear();
    if !app.has_agent() {
        let y = shell::no_agent(app, buf, body, "There is no history without the agent.");
        let rest = Rect {
            y,
            height: body.bottom().saturating_sub(y),
            ..body
        };
        trail(app, buf, rest, cols, None);
        return;
    }
    let (scene, ran) = app.records.scene(&mut app.model, &app.past, cols.width);
    let mut y = body.y;
    if body.height >= 26 {
        strip(app, buf, cols, y);
        y += 3;
    }
    let room = body.bottom() - y;
    let places = match app.open {
        Some(part) => vec![Place {
            part,
            rows: (room / 2 / 2 * 2).max(2),
            shelf: 0,
        }],
        None => plan(app, cols, room),
    };
    let flag = flag(app);
    let top = y;
    for (n, place) in places.iter().enumerate() {
        let times = (n == 0).then_some(flag.as_deref());
        parts::draw(app, buf, cols, y, *place, &scene, times);
        app.hit(cols.chart(y + 1, place.rows), Hit::Chart);
        y += place.height();
    }
    silence(app, buf, cols, (top, y), &scene);
    let mut order: Vec<Pick> = places.iter().map(|place| Pick::Part(place.part)).collect();

    // The programs, and what happened. Both get about half of what is left.
    let left = body.bottom() - y;
    let events = app.past.trail().take(200).count() as u16 + 2;
    let wants = ran.len().max(1) as u16 + 1;
    let half = if left < 12 { left } else { left / 2 };
    let height = half.max(left.saturating_sub(events)).min(wants);
    let area = Rect { y, height, ..body };
    programs(app, buf, area, &scene, &ran);
    order.append(&mut app.order);
    let area = Rect {
        y: area.bottom(),
        height: left - height,
        ..body
    };
    trail(app, buf, area, cols, Some(&scene.axis));
    order.append(&mut app.order);
    app.order = order;
    if app.past.calendar.is_open {
        calendar::draw(app, buf, body);
    }
}

fn plan(app: &App, cols: Cols, room: u16) -> Vec<Place> {
    // Of processor, memory, disk and network, cards, and sensors, with single drives below.
    let (cpu, memory, flow, cards, heat, shelf) = match room {
        0..24 => (5, 1, 2, 0, 0, 0),
        24..34 => (7, 3, 2, 1, 0, 0),
        34..50 => (9, 3, 4, 1, 0, 0),
        _ => (12, 7, 6, 4, 3, 2),
    };
    let many = |most: u16, number: usize| (number as u16).min(most);
    let place = |part| {
        let rows = match part {
            Part::Cpu => cpu,
            Part::Memory => memory,
            Part::Disk | Part::Network => flow,
            Part::Cards => many(cards, app.model.now.gpus.len()),
            Part::Heat => many(heat, app.model.sensors.len()),
            Part::Cores => 0,
        };
        let shelf = devices::shelf_rows(app, cols.end - cols.x, part, shelf);
        Place { part, rows, shelf }
    };
    let all = app.parts().into_iter().map(place);
    all.filter(|place| place.rows > 0).collect()
}

/// A page without lines says why.
fn silence(app: &App, buf: &mut Buffer, cols: Cols, (top, bottom): (u16, u16), scene: &Scene) {
    let (text, color) = if let Some(why) = &app.past.failure {
        (format!("The archive cannot be read: {why}"), WARN)
    } else if scene.columns.iter().any(|column| column.is_there) {
        return;
    } else if app.past.window.series.is_empty() {
        ("One moment, the archive is reading.".into(), TEXT)
    } else {
        ("Nothing was recorded in this time.".into(), TEXT)
    };
    if top + 2 < bottom {
        put(buf, cols.chart + 1, top + 2, cols.width - 2, &text, color);
    }
}

/// All records as one line, and in it the time that the page shows.
fn strip(app: &mut App, buf: &mut Buffer, cols: Cols, y: u16) {
    let past = &app.past;
    let span = (past.now - past.oldest).max(1);
    let graph = Rect::new(cols.x, y + 1, cols.end - cols.x, 2);
    let axis = Axis::new(
        past.oldest,
        span as f64 / f64::from(graph.width),
        graph.width,
    );
    let wide = Cols {
        chart: graph.x,
        width: graph.width,
        ..cols
    };
    let x = rule(buf, wide, y, "ALL RECORDS", Some(&axis), false);
    let text = format!("{}, since {}", long(span), date(past.oldest));
    let x = say(buf, x, y, cols.end, &text, DIM);
    axis.times(buf, graph.x, y, x + 1, None);
    axis.plate(buf, graph);
    let place = |time: i64| (time - past.oldest) as f64 / span as f64 * f64::from(graph.width);
    let first = (place(past.from) as u16).min(graph.width - 1);
    let last = (place(past.to).ceil() as u16).clamp(first + 1, graph.width);
    let shown = Rect {
        x: graph.x + first,
        width: last - first,
        ..graph
    };
    ground(buf, shown, LIT);
    let mut cpu = past.whole.series.iter();
    let cpu = cpu.find(|series| series.metric == "cpu.used_percent");
    let points = cpu.map_or(&[][..], |series| &series.points);
    let slots = slots(points, past.oldest, past.now, graph.width * 2);
    // Halfway between both, so that short peaks are seen and long work is too.
    let part = |slot: &Option<(f64, f64)>| {
        slot.map(|(mean, peak)| height(f64::midpoint(mean, peak) / 100.0))
    };
    let line = Line {
        trace: slots.iter().map(part).collect(),
        ink: Ink::Height(|height| ramp(height * height)),
        is_dotted: false,
    };
    plot::line(buf, graph, &line);
    // Times with trouble have its color, so one sees where to go. What is everywhere shows nothing, so
    // then only the worst has it.
    let mut troubles = vec![Trouble::None; graph.width.into()];
    for event in &past.whole.events {
        if let Some(slot) = troubles.get_mut(place(event.time) as usize) {
            *slot = event.trouble().max(*slot);
        }
    }
    let many = troubles.iter().filter(|how| **how != Trouble::None).count();
    let least = if many * 5 > troubles.len() {
        Trouble::Critical
    } else {
        Trouble::Warning
    };
    for (x, how) in (graph.x..).zip(troubles) {
        if how >= least {
            sign(buf, x, graph.bottom() - 1, "●", trouble(how));
        }
    }
    // The two ends of the time that the page shows.
    for x in [shown.x, shown.right() - 1] {
        ground(
            buf,
            Rect {
                x,
                width: 1,
                ..graph
            },
            KEY,
        );
    }
    app.hit(graph, Hit::Strip);
}

/// What a program used, in the words of its row: over the whole time, or at the cursor.
fn cpu_of(scene: &Scene, ran: &Ran) -> String {
    if scene.axis.cursor.is_some() {
        percent(ran.used[CPU])
    } else {
        worked(ran.used[CPU])
    }
}

/// The programs of this time with their own lines.
fn programs(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, ran: &[Ran]) {
    if area.height < 2 {
        app.scroll(Vec::new(), 1);
        return;
    }
    let items: Vec<Item> = ran
        .iter()
        .map(|one| {
            let group = &app.model.groups[one.id];
            let key = Key::Group(group.name.to_string());
            let mut item = Item::new(Pick::Row(key), &group.name);
            item.group = Some(one.id);
            item.is_head = group.hue.is_some();
            (item.used, item.cpu) = (Some(one.used), Some(cpu_of(scene, one)));
            item.of = Of::Group(one.id);
            item.cells = vec![group.kind.word().into()];
            if app
                .model
                .program(one.id)
                .is_none_or(|one| one.pids.is_empty())
            {
                item.cells[0].push_str(", does not run now");
            }
            item
        })
        .collect();
    let table = Table {
        title: "PROGRAMS",
        heads: &[table::Head {
            text: "what it is",
            width: 0,
            is_right: false,
        }],
        items: &items,
        least: if area.width >= 160 { 38 } else { 0 },
    };
    let order = items.iter().map(|item| item.pick.clone()).collect();
    app.scroll(order, usize::from(area.height - 1));
    let small = scene.narrow(Places::new(area, table.least).line());
    table::draw(app, buf, area, &table, &small, 1);
    if items.is_empty() {
        let text = if app.past.window.usage.is_empty() && app.past.window.series.is_empty() {
            "One moment, the archive is reading.".into()
        } else {
            app.past
                .missing
                .or(kit::Topic::Usage, "No programs are known from this time.")
        };
        put(buf, area.x + 1, area.y + 1, area.width - 2, &text, DIM);
    }
}

/// What happened: a row of marks on the common time, and all of it in words.
fn trail(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, axis: Option<&Axis>) {
    if area.height < 2 {
        return;
    }
    let y = area.y;
    let title = if axis.is_some() {
        "WHAT HAPPENED"
    } else {
        "SYSTEM LOG"
    };
    let mut x = rule(buf, cols, y, title, axis, false);
    let mut marks = vec![Trouble::None; cols.width.into()];
    let mut some = vec![false; cols.width.into()];
    let (mut number, mut problems) = (0, 0);
    for entry in app.past.trail() {
        number += 1;
        problems += usize::from(entry.trouble != Trouble::None);
        if let Some(at) = axis.and_then(|axis| axis.cell(entry.time)).map(usize::from)
            && at < marks.len()
        {
            marks[at] = marks[at].max(entry.trouble);
            some[at] |= entry.is_event;
        }
    }
    let text = if problems > 0 {
        format!(
            "{}, {}",
            count(number, "line", "lines"),
            count(problems, "problem", "problems")
        )
    } else {
        count(number, "line", "lines")
    };
    x = say(buf, x, y, cols.end, &text, DIM);
    let only = app.past.only_problems;
    for (text, is_on, problems) in [
        ("everything", !only, false),
        ("o only problems", only, true),
    ] {
        let spot = button(buf, x, y, text, is_on);
        app.hit(spot, Hit::Problems(problems));
        x = spot.right();
    }
    sign(buf, x, y, " ", TEXT);
    let mut top = y + 1;
    if let Some(axis) = axis.filter(|_| area.height >= 6) {
        let graph = cols.chart(top, 1);
        axis.plate(buf, graph);
        for (x, (how, is_some)) in (graph.x..).zip(marks.into_iter().zip(some)) {
            match how {
                Trouble::None if is_some => sign(buf, x, top, "│", DIM),
                Trouble::None => {}
                how => sign(buf, x, top, "│", trouble(how)),
            }
        }
        app.hit(graph, Hit::Chart);
        put(
            buf,
            cols.ends,
            top,
            cols.end - cols.ends,
            "events and problems",
            DIM,
        );
        top += 1;
    }
    let rest = Rect {
        y: top,
        height: area.bottom() - top,
        ..area
    };
    lines(app, buf, rest);
}

/// Events and log lines, newest first, around the cursor or from the end of the time.
fn lines(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.hit(area, Hit::Trail);
    let shown: Vec<kit::Entry> = app.past.trail().cloned().collect();
    if shown.is_empty() {
        nothing(app, buf, area);
        app.order.clear();
        return;
    }
    // On a wide screen the list goes on in a second half.
    let halves = if area.width >= 160 { 2 } else { 1 };
    let half = (area.width - 2) / halves;
    let fits = usize::from(area.height * halves);
    // The entry at the cursor, or the last one before it.
    let cursor = app.past.cursor;
    let at = cursor.map(|time| shown.partition_point(|entry| entry.time > time));
    let at = at.map(|at| at.min(shown.len() - 1));
    let middle = at.map_or(0, |at| at.saturating_sub(fits / 2)) as isize;
    let last = shown.len().saturating_sub(fits) as isize;
    let first = (middle + app.scrolled).clamp(0, last);
    app.scrolled = first - middle;
    let range = app.past.to - app.past.from;
    let longest = if range > 24 * HOUR { 13 } else { 9 };
    let entries = shown.iter().enumerate().skip(first as usize).take(fits);
    for (n, (place, entry)) in (0..).zip(entries) {
        let y = area.y + n % area.height;
        let x = area.x + 1 + n / area.height * half;
        let end = x + half - u16::from(halves > 1) * 2;
        let is_on = at == Some(place);
        let line = Rect::new(x, y, end - x, 1);
        if is_on {
            ground(buf, line, LIT);
        }
        let (text, tone) = match entry.trouble {
            Trouble::None if entry.is_event || is_on => (HIGH, TEXT),
            // What the machine did stands out from what programs wrote.
            Trouble::None => (DIM, DIM),
            how => (trouble(how), trouble(how)),
        };
        put(buf, x, y, longest, &moment(entry.time, range), DIM);
        let x = x + longest + 1;
        put(buf, x, y, 13, &entry.source, tone);
        let x = x + 14;
        let times = if entry.times > 1 {
            format!("  {} times", entry.times)
        } else {
            String::new()
        };
        let room = end.saturating_sub(x + width(&times));
        let next = put(buf, x, y, room, &entry.text, text);
        put(buf, next, y, width(&times), &times, DIM);
        app.hit(line, Hit::Pick(Pick::Event(place)));
    }
    app.order = (0..shown.len()).map(Pick::Event).collect();
}

/// Why the list is empty, and where the last event was.
fn nothing(app: &App, buf: &mut Buffer, area: Rect) {
    let past = &app.past;
    let (x, room) = (area.x + 1, area.width - 2);
    let is_limited = past.only_problems || !past.filter.is_empty();
    let text = if is_limited {
        "Nothing like that in this time."
    } else {
        "Nothing was recorded in this time."
    };
    if area.height > 0 {
        put(buf, x, area.y, room, text, TEXT);
    }
    let times = past.whole.events.iter().map(|event| event.time);
    let before = times.filter(|time| *time < past.from).max();
    if let Some(time) = before.filter(|_| !is_limited && area.height > 1) {
        let when = format!("{} at {}", weekday(time), to_minutes(time));
        let text = format!("The last event before it was on {when}. ");
        let next = put(buf, x, area.y + 1, room, &text, DIM);
        let next = bold(buf, next, area.y + 1, 2, "e", KEY);
        put(buf, next, area.y + 1, 12, " goes there.", DIM);
    }
}
