//! The page of the past: the tracks of the live page over any time that was recorded, with all records
//! above them, and below them the programs of that time and what happened.

use std::rc::Rc;

use kit::clock::{DAY, HOUR};
use kit::rows::Key;
use kit::{RANGES, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick, Size, Track};
use crate::calendar;
use crate::machine;
use crate::model::{CPU, MEMORY};
use crate::overview::{self, Place, Words};
use crate::paint::*;
use crate::piles::{Pile, Stand, piles};
use crate::records::{Ran, slots};
use crate::scene::{Cols, Scene};
use crate::shell;
use crate::table::{self, Lanes, Line, Places, Table};
use crate::track::{self, said};
use crate::words::{
    count, date, long, moment, percent, short, ticks, to_minutes, weekday, width, worked,
};

/// The two lines under the pages: how much time one sees, and which exactly.
pub fn tools(app: &mut App, buf: &mut Buffer, line: Rect) {
    let mut x = line.x;
    for (n, (name, _)) in RANGES.iter().enumerate() {
        let spot = button(buf, x, line.y, name, app.past.range == Some(n));
        if app.past.fits(n) {
            app.hit(spot, Hit::Range(n));
        } else {
            // The archive is shorter than this.
            fill(buf, spot, mix(GROUND, HEAD, 0.6));
            put(buf, x + 1, line.y, 4, name, mix(DIM, GROUND, 0.45));
        }
        x = spot.right();
    }
    let is_wide = line.width >= 100;
    if app.has_agent() {
        let text = if is_wide {
            "c  choose dates"
        } else {
            "c  dates"
        };
        let is_on = app.past.calendar.is_open || app.past.range.is_none();
        let spot = button(buf, x + 1, line.y, text, is_on);
        app.hit(spot, Hit::Key(KeyCode::Char('c')));
    }
    let past = &app.past;
    if !past.follows() || past.cursor.is_some() {
        let text = if is_wide { "0  back to now" } else { "0  now" };
        let spot = button(buf, line.right() - width(text) - 2, line.y, text, false);
        app.hit(spot, Hit::Key(KeyCode::Char('0')));
    }

    let past = &app.past;
    let y = line.y + 1;
    let x = bold(buf, line.x + 1, y, line.width - 1, &past.title(), HIGH);
    let length = long(past.to - past.from);
    let room = |x: u16| line.right().saturating_sub(x);
    let x = put(buf, x + 2, y, room(x + 2), &length, TEXT);
    let Some(at) = past.cursor else { return };
    let ago = short((past.now - at) / 1000);
    let time = flag(app).unwrap_or_default();
    let text = format!("the cursor stands at {time}, {ago} ago");
    if x + 3 + width(&text) < line.right() {
        right(buf, line.right() - 1, y, &text, TEXT);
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
        trail(app, buf, rest, cols, "SYSTEM LOG");
        return;
    }
    let (scene, ran) = app.records.scene(&mut app.model, &app.past, cols.width);
    let mut y = body.y;
    let is_small = body.height < 28;
    if !is_small {
        let height = if body.height >= 56 { 4 } else { 3 };
        strip(app, buf, Rect { height, ..body }, cols);
        y += height;
    }
    axis(app, buf, cols, y, &scene);
    let rest = Rect {
        y: y + 1,
        height: body.bottom() - y - 1,
        ..body
    };
    let places = plan(app, body, cols);
    let y = overview::tracks(app, buf, rest, cols, &scene, &places);
    let mut edges: Vec<u16> = Vec::new();
    for place in &places {
        edges.push(edges.last().unwrap_or(&rest.y) + place.height());
    }
    silence(app, buf, cols, (rest.y, y), &scene);
    app.order = app.tracks().into_iter().map(Pick::Track).collect();

    // The programs, and what happened. Both get about half of what is left.
    let left = body.bottom() - y;
    let events = events_height(app);
    let lines = app.past.trail().take(200).count().max(1) as u16 + events;
    let each = if body.height >= 56 { 2 } else { 1 };
    let air = u16::from(!is_small);
    let wants = ran.len().max(1) as u16 * each + 1 + air;
    let half = if is_small { left - left / 3 } else { left / 2 };
    let programs = half.max(left.saturating_sub(lines)).min(wants);
    // No half of a program.
    let programs = programs - programs.saturating_sub(1 + air) % each;
    let area = Rect {
        y: y + air,
        height: programs.saturating_sub(air),
        ..body
    };
    if each == 1 {
        small_list(app, buf, area, &scene, &ran);
    } else {
        list(app, buf, area, cols, &scene, &ran);
    }
    let area = Rect {
        y: y + programs,
        height: left - programs,
        ..body
    };
    events_track(app, buf, area, cols, &scene, events);
    if app.past.calendar.is_open {
        calendar::draw(app, buf, body, &edges);
    }
}

/// One time over all tracks, and what the marks in them mean.
fn axis(app: &App, buf: &mut Buffer, cols: Cols, y: u16, scene: &Scene) {
    let flag = flag(app);
    let (x, end) = cols.words();
    dot(buf, x, y, "■", TEXT);
    let after = put(buf, x + 2, y, 8, "average", DIM);
    if after + 12 < end {
        put(buf, after + 2, y, 12, "⠒⠒ highest", DIM);
    }
    scene.axis.times(buf, cols.chart, y, flag.as_deref());
    if cols.who > 0 {
        let text = flag.map_or("used by, on average".into(), |time| {
            format!("used by, {time}")
        });
        put(buf, cols.right() + 1, y, cols.who - 2, &text, DIM);
    }
}

fn plan(app: &App, body: Rect, cols: Cols) -> Vec<Place> {
    let room = body.height;
    let (is_small, is_big) = (room < 28, room >= 56);
    let share = |part: f64, least: u16, most: u16| {
        ((f64::from(room) * part).round() as u16).clamp(least, most)
    };
    let mut places = Vec::new();
    for track in app.tracks() {
        let size = app.size(track);
        let mut rows = match track {
            Track::Cpu => share(0.13, 3, 11).min(if is_big { 11 } else { 5 }),
            Track::Memory => share(0.085, 2, 7),
            Track::Cards if is_small => continue,
            Track::Cards if is_big => app.model.now.gpus.len() as u16,
            Track::Cards => 1,
            _ => share(0.085, 2, 6) / 2 * 2,
        };
        let mut shelf = 0;
        if is_big || size == Size::Tall {
            shelf = machine::shelf_rows(app, cols.end - cols.x, track);
        }
        match size {
            Size::Line => (rows, shelf) = (1, 0),
            Size::Tall if track != Track::Cards => rows = rows * 2 + 2,
            _ => {}
        }
        places.push(Place {
            track,
            rows,
            shelf,
            has_air: true,
        });
    }
    overview::air(app, &mut places);
    if is_small {
        let last = places.iter_mut().filter(|one| one.track == Track::Network);
        last.for_each(|place| place.has_air = false);
    }
    places
}

/// Times without records have no surface, and a page without any says why.
fn silence(app: &App, buf: &mut Buffer, cols: Cols, (top, bottom): (u16, u16), scene: &Scene) {
    if let Some(why) = &app.past.failure {
        let text = format!("The archive cannot be read: {why}");
        let room = cols.end.saturating_sub(cols.chart + 2);
        put(buf, cols.chart + 1, top + 1, room, &text, WARN);
        return;
    }
    if scene.columns.iter().all(|column| !column.is_there) {
        let text = if app.past.window.series.is_empty() {
            "One moment, the archive is reading."
        } else {
            "Nothing was recorded in this time."
        };
        put(buf, cols.chart + 1, top + 1, cols.width - 2, text, TEXT);
        return;
    }
    let dark = mix(GROUND, WELL, 0.3);
    for (n, column) in (0..cols.width).zip(&scene.columns) {
        if column.is_there {
            continue;
        }
        for y in top..bottom {
            if let Some(cell) = buf.cell_mut((cols.chart + n, y))
                && [WELL, TICK].iter().any(|one| cell.bg == (*one).into())
            {
                cell.set_bg(dark.into());
            }
        }
    }
}

/// All records in one small graph, and the time of the page in it.
fn strip(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols) {
    let past = &app.past;
    let (x, end) = cols.words();
    fill(
        buf,
        Rect {
            width: cols.head,
            ..area
        },
        HEAD,
    );
    bold(buf, x, area.y, end - x, "ALL RECORDS", HIGH);
    right(buf, end, area.y, &long(past.now - past.oldest), TEXT);
    said(buf, x, end, area.y + 1, "since", &date(past.oldest), TEXT);
    let from = cols.well() + 1;
    let graph = Rect {
        x: from,
        width: cols.end - from,
        height: area.height - 1,
        ..area
    };
    let surface = Rect {
        height: area.height,
        ..graph
    };
    fill(buf, surface, WELL);
    let span = (past.now - past.oldest).max(1);
    let wide = f64::from(graph.width);
    let place = |time: i64| {
        let part = (time - past.oldest) as f64 / span as f64;
        (part * wide).clamp(0.0, wide)
    };
    let mut free = graph.x;
    for (time, text) in ticks(past.oldest, past.now, (span as f64 * 7.0 / wide) as i64) {
        let x = graph.x + place(time) as u16;
        if x >= free && x + width(&text) + 4 < graph.right() {
            free = put(buf, x, graph.bottom(), 9, &text, DIM) + 2;
        }
    }
    right(buf, graph.right(), graph.bottom(), "now", DIM);
    let first = (place(past.from) as u16).min(graph.width - 1);
    let last = (place(past.to).ceil() as u16).clamp(first + 1, graph.width);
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
    let mut cpu = past.whole.series.iter();
    let cpu = cpu.find(|series| series.metric == "cpu.used_percent");
    let points = cpu.map_or(&[][..], |series| &series.points);
    let slots = slots(points, past.oldest, past.now, graph.width);
    let shown = Rect {
        x: graph.x + first,
        width: last - first,
        ..graph
    };
    ground(buf, shown, LIT);
    let pile = |((n, slot), how): ((u16, _), &Trouble)| {
        let Some((average, peak)) = slot else {
            return Pile::new();
        };
        // Halfway between both, so that short peaks are seen and long work is too.
        let tall = track::height(CPU, f64::midpoint(average, peak), 100.0);
        let color = if *how >= least {
            trouble(*how)
        } else {
            ramp((average / 40.0_f64).min(1.0).powf(0.8))
        };
        let is_shown = (first..last).contains(&n);
        let color = if is_shown {
            color
        } else {
            mix(color, WELL, 0.55)
        };
        vec![(color, tall * 0.94)]
    };
    let all: Vec<Pile> = (0..).zip(slots).zip(&troubles).map(pile).collect();
    piles(buf, graph, &all, Stand::default());
    // The two ends of the time that the page shows.
    for x in [shown.x, shown.right() - 1] {
        fill(
            buf,
            Rect {
                x,
                width: 1,
                ..graph
            },
            HIGH,
        );
    }
    app.hit(surface, Hit::Strip);
}

/// What a program used, in the words of its row: over the whole time, or at the cursor.
fn cpu_of(scene: &Scene, ran: &Ran) -> String {
    if scene.axis.cursor.is_some() {
        percent(ran.used[CPU])
    } else {
        worked(ran.used[CPU])
    }
}

fn no_programs(app: &App, buf: &mut Buffer, area: Rect) {
    let text = if app.past.window.usage.is_empty() && app.past.window.series.is_empty() {
        "One moment, the archive is reading.".into()
    } else {
        app.past
            .missing
            .or(kit::Topic::Usage, "No programs are known from this time.")
    };
    let room = area.width.saturating_sub(2);
    put(buf, area.x + 1, area.y + 1, room, &text, TEXT);
}

/// One row for each program, with both graphs beside each other.
fn small_list(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, ran: &[Ran]) {
    if area.height < 2 {
        return;
    }
    if ran.is_empty() {
        no_programs(app, buf, area);
        return;
    }
    let lines: Vec<Line> = ran
        .iter()
        .map(|one| {
            let group = &app.model.groups[one.id];
            let key = Key::Group(group.name.to_string());
            let mut line = Line::new(Pick::Row(key), &group.name);
            line.before = " ".into();
            line.group = Some(one.id);
            (line.used, line.cpu) = (Some(one.used), Some(cpu_of(scene, one)));
            line.lanes = Lanes::Group(one.id);
            line
        })
        .collect();
    let least = if area.width >= 125 { 10 } else { 0 };
    let table = Table {
        title: "PROGRAMS",
        heads: &[],
        lines: &lines,
        least,
    };
    scroll(
        app,
        lines.iter().map(|line| line.pick.clone()),
        area.height - 1,
    );
    let scene = scene.narrow(Places::new(area, least).graph());
    table::with(app, buf, area, &table, &scene);
}

/// The programs come after the tracks in the order of the page.
fn scroll(app: &mut App, programs: impl Iterator<Item = Pick>, fits: u16) {
    let mut before = std::mem::take(&mut app.order);
    app.scroll(programs.collect(), fits.into());
    before.append(&mut app.order);
    app.order = before;
}

/// The programs as tracks of two rows, on the common time.
fn list(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, scene: &Scene, ran: &Rc<[Ran]>) {
    if area.height < 3 {
        return;
    }
    let (x, end) = cols.words();
    bold(buf, x, area.y, end - x, "PROGRAMS OF THIS TIME", HIGH);
    let is_whole = scene.axis.cursor.is_none();
    let note = match scene.axis.cursor {
        None => "processor time in all, memory on average, most processor time first".into(),
        Some(at) => {
            let (from, to) = (scene.axis.time(at), scene.axis.time(at + 1));
            let range = app.past.to - app.past.from;
            let day = if range > DAY + HOUR {
                format!("{} ", weekday(from))
            } else {
                String::new()
            };
            let clock = if scene.axis.step < 60_000.0 {
                crate::words::to_seconds
            } else {
                to_minutes
            };
            format!("what they used from {day}{} to {}", clock(from), clock(to))
        }
    };
    put(buf, cols.chart, area.y, cols.width, &note, DIM);
    overview::flow_heads(buf, cols, area.y);
    if ran.is_empty() {
        no_programs(app, buf, area);
        return;
    }
    let fits = (area.height - 1) / 2;
    let name = |one: &Ran| app.model.groups[one.id].name.to_string();
    let picks: Vec<Pick> = ran
        .iter()
        .map(|one| Pick::Row(Key::Group(name(one))))
        .collect();
    scroll(app, picks.into_iter(), fits);
    let full = [CPU, MEMORY].map(|field| track::row_full(&app.model, scene, field));
    right(buf, cols.chart - 1, area.y, &percent(full[0]), DIM);
    let mut spot = Rect {
        y: area.y + 1,
        height: 2,
        ..area
    };
    for one in ran.iter().skip(app.top).take(fits.into()) {
        overview::program_track(app, buf, spot, cols, scene, one.id, full);
        let words = Words {
            cpu: cpu_of(scene, one),
            kind: app.model.groups[one.id].kind.word().into(),
            used: one.used,
            is_rate: !is_whole,
        };
        overview::words_of(app, buf, spot, cols, one.id, &words);
        spot.y += 2;
    }
}

/// Rows of the graph of events, with the air above it.
fn events_height(app: &App) -> u16 {
    match app.size(Track::Events) {
        Size::Line => 2,
        Size::Normal => 3,
        Size::Tall => 5,
    }
}

/// What happened, as a track: how much of it at each time, with trouble in its color, and all of it in
/// words below.
fn events_track(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, scene: &Scene, rows: u16) {
    if area.height < rows {
        // Without room for a graph, the list has its own head.
        trail(app, buf, area, cols, "EVENTS");
        return;
    }
    app.order.push(Pick::Track(Track::Events));
    let is_on = app.picked == Some(Pick::Track(Track::Events));
    let band = Rect {
        height: rows,
        ..area
    };
    let band = track::surface(buf, band, cols, scene, is_on, true);
    let graph = cols.chart(band);
    // Critical, warning, and everything else.
    let mut sums = vec![[0.0_f64; 3]; cols.width.into()];
    let (mut number, mut problems) = (0, 0);
    for entry in app.past.trail() {
        number += 1;
        problems += usize::from(entry.trouble != Trouble::None);
        if let Some(at) = scene.axis.column(entry.time) {
            let kind = match entry.trouble {
                Trouble::Critical => 0,
                Trouble::Warning => 1,
                Trouble::None => 2,
            };
            sums[usize::from(at)][kind] += entry.times as f64;
        }
    }
    let most = sums.iter().map(|sum| sum.iter().sum());
    let most = most.fold(1.0, f64::max);
    // A single problem among many lines must still be seen. When there is one everywhere, it tells more
    // where there are many.
    let bad = sums.iter().filter(|sum| sum[0] + sum[1] > 0.0).count();
    let least = if bad * 4 > sums.len() { 0.12 } else { 0.45 };
    let pile = |(sum, column): (&[f64; 3], &Rc<crate::model::Column>)| {
        let all: f64 = sum.iter().sum();
        if all == 0.0 {
            return if column.is_there {
                track::zero()
            } else {
                Pile::new()
            };
        }
        let tall = 0.2 + 0.74 * (all / most).sqrt();
        let part = |of: f64| if of > 0.0 { (of / all).max(least) } else { 0.0 };
        let bad = part(sum[0]);
        let warn = part(sum[1]).min(1.0 - bad);
        let quiet = (1.0 - bad - warn).max(0.0);
        let calm = mix(ABOVE, WELL, 0.35);
        vec![(BAD, bad * tall), (WARN, warn * tall), (calm, quiet * tall)]
    };
    let all: Vec<Pile> = sums.iter().zip(&scene.columns).map(pile).collect();
    piles(buf, graph, &all, Stand::default());
    scene.axis.cursor(buf, graph);
    app.hit(cols.chart(band), Hit::Chart);

    let (x, end) = cols.words();
    let head = Rect {
        width: cols.head,
        ..band
    };
    app.hit(head, Hit::Pick(Pick::Track(Track::Events)));
    track::title(app, buf, cols, band.y, Track::Events, "EVENTS");
    right(buf, end, band.y, &number.to_string(), HIGH);
    if band.height > 1 {
        let color = if problems > 0 { WARN } else { DIM };
        dot(buf, x + 2, band.y + 1, "●", color);
        let color = if problems > 0 { WARN } else { HIGH };
        said(
            buf,
            x + 4,
            end,
            band.y + 1,
            "problems",
            &problems.to_string(),
            color,
        );
    }
    if cols.who > 0 {
        filters(app, buf, cols.right() + 1, band.y);
        let text = "newest first";
        if band.height > 1 {
            put(buf, cols.right() + 1, band.y + 1, cols.who - 2, text, DIM);
        }
    }
    if app.size(Track::Events) != Size::Line {
        let rest = Rect {
            y: band.bottom(),
            height: area.bottom() - band.bottom(),
            ..area
        };
        lines(app, buf, rest, cols);
    }
}

/// Everything, or only problems. Returns where the buttons end.
fn filters(app: &mut App, buf: &mut Buffer, x: u16, y: u16) -> u16 {
    let only = app.past.only_problems;
    let mut x = x;
    for (text, is_on, problems) in [
        ("everything", !only, false),
        ("o only problems", only, true),
    ] {
        let spot = button(buf, x, y, text, is_on);
        app.hit(spot, Hit::Problems(problems));
        x = spot.right();
    }
    x
}

/// Events and log lines with a head of their own.
fn trail(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, title: &str) {
    if area.height < 2 {
        return;
    }
    let (x, end) = cols.words();
    bold(buf, x, area.y, end - x, title, HIGH);
    let at = filters(app, buf, cols.chart, area.y) + 2;
    let number = app.past.trail().count();
    let text = format!("newest first, {}", count(number, "line", "lines"));
    if at + width(&text) + 1 < cols.end {
        right(buf, cols.end - 1, area.y, &text, DIM);
    }
    let rest = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    lines(app, buf, rest, cols);
}

/// Events and log lines, newest first, around the cursor or from the end of the time.
fn lines(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols) {
    app.hit(area, Hit::Trail);
    // On a full screen the list goes on in a second half.
    let half = if cols.who > 0 {
        area.width / 2
    } else {
        area.width
    };
    let halves = area.width / half.max(1);
    for n in 0..halves {
        let part = Rect {
            x: area.x + n * half,
            width: half - u16::from(n + 1 < halves),
            ..area
        };
        fill(buf, part, WELL);
        fill(
            buf,
            Rect {
                width: cols.head,
                ..part
            },
            HEAD,
        );
    }
    let shown: Vec<kit::Entry> = app.past.trail().cloned().collect();
    if shown.is_empty() {
        nothing(app, buf, area, cols);
        return;
    }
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
    let (x, end) = cols.words();
    let from = cols.well() + 1;
    for (n, (at_row, entry)) in (0..).zip(shown.iter().enumerate().skip(first as usize).take(fits))
    {
        let (y, over) = (area.y + n % area.height, n / area.height * half);
        let is_last = n / area.height + 1 == halves;
        let line = Rect {
            x: area.x + over,
            y,
            width: half - u16::from(!is_last),
            height: 1,
        };
        let is_on = at == Some(at_row);
        if is_on {
            ground(buf, line, LIT);
        }
        let time = moment(entry.time, range);
        let next = put(buf, x + over, y, 13, &time, if is_on { HIGH } else { DIM });
        let next = next.max(x + over + 12) + 1;
        let tone = if entry.is_event { TEXT } else { DIM };
        let room = (end + over).saturating_sub(next);
        put(buf, next, y, room, &entry.source, tone);
        let color = match entry.trouble {
            Trouble::None if is_on => HIGH,
            // What the machine did stands out from what programs wrote.
            Trouble::None if !entry.is_event => DIM,
            how => trouble(how),
        };
        let mut from = from + over;
        if entry.trouble != Trouble::None {
            dot(buf, from, y, "●", color);
            from += 2;
        }
        let times = if entry.times > 1 {
            format!("  {} times", entry.times)
        } else {
            String::new()
        };
        let room = (line.right() - 1).saturating_sub(from + width(&times));
        let next = put(buf, from, y, room, &entry.text, color);
        put(buf, next, y, width(&times), &times, TEXT);
        app.hit(line, Hit::Pick(Pick::Event(at_row)));
    }
    app.order.extend((0..shown.len()).map(Pick::Event));
}

/// Why the list is empty, and where the last event was.
fn nothing(app: &App, buf: &mut Buffer, area: Rect, cols: Cols) {
    let past = &app.past;
    let from = cols.well() + 1;
    let room = cols.end.saturating_sub(from + 1);
    let is_limited = past.only_problems || !past.filter.is_empty();
    let text = if is_limited {
        "Nothing like that in this time."
    } else {
        "Nothing was recorded in this time."
    };
    if area.height > 0 {
        put(buf, from, area.y, room, text, TEXT);
    }
    let times = past.whole.events.iter().map(|event| event.time);
    let before = times.filter(|time| *time < past.from).max();
    if let Some(time) = before.filter(|_| !is_limited && area.height > 1) {
        let when = format!("{} at {}", weekday(time), to_minutes(time));
        let text = format!("The last event before it was on {when}. ");
        let next = put(buf, from, area.y + 1, room, &text, DIM);
        let room = cols.end.saturating_sub(next + 1);
        let next = bold(buf, next, area.y + 1, room, "e", KEY);
        put(
            buf,
            next,
            area.y + 1,
            room.saturating_sub(1),
            " goes there.",
            DIM,
        );
    }
}
