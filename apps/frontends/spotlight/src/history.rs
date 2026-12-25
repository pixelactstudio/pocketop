//! The page of the past. One part of the machine is large, all others are lanes below it over the same
//! time, and below them stand the programs of that time and what happened.

use kit::clock::HOUR;
use kit::rows::Key;
use kit::{RANGES, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Part, Pick};
use crate::bands;
use crate::calendar;
use crate::land::{self, Land, fields};
use crate::model::{CPU, Column, MEMORY, is_of_processor};
use crate::paint::*;
use crate::records::{Ran, slots};
use crate::scene::{Axis, Scene};
use crate::sheets;
use crate::stage::{
    BESIDE, Fact, Head, chooser, fact, figure_rows, heading, hot, lit, mood, shelf,
};
use crate::table::{self, Focus, Head as TableHead, Item, Of, Places, Table};
use crate::words::{
    bytes, count, date, long, moment, per_second, percent, short, split_bytes, to_minutes, weekday,
    width, worked,
};

/// The time of the cursor, as exact as the window is.
fn flag(app: &App) -> Option<String> {
    let past = &app.past;
    Some(moment(past.cursor?, past.to - past.from))
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.past.need(area.width.into());
    app.order.clear();
    let color = mood(app, Page::History);
    if !app.has_agent() {
        return without_agent(app, buf, area, color);
    }
    if !lanes_of(app).contains(&app.lane) {
        app.lane = Part::Cpu;
    }
    let (scene, ran) = app.records.scene(&mut app.model, &app.past, area.width);
    let part = app.lane;
    let own = mood(app, Page::Now(part));
    let rows = figure_rows(area, false);
    let high = Head::height(rows);
    let plan = Plan::new(app, area, high, ran.len() as u16);
    let light = Rect {
        height: high + 1,
        ..area
    };
    sky(buf, light, lit(color), mix(GROUND, color, 0.12));
    let head = head(app, &scene, part);
    let spots = head.draw(buf, area, rows, color);
    if matches!(part, Part::Disk | Part::Network) {
        chooser(app, buf, spots.title, part, own);
    }
    tools(
        app,
        buf,
        Rect {
            y: area.y + high,
            height: 1,
            ..area
        },
        color,
    );
    let mut y = area.y + high + 1;
    if app.past.calendar.is_open {
        let rest = Rect {
            y,
            height: area.bottom() - y,
            ..area
        };
        calendar::draw(app, buf, rest);
        return;
    }
    if plan.strip > 0 {
        strip(
            app,
            buf,
            Rect {
                y,
                height: plan.strip,
                ..area
            },
            color,
        );
        y += plan.strip;
    }

    // The large one, then the lanes, all over the same time.
    let top = y;
    let flag = flag(app);
    let graph = Rect {
        y,
        height: plan.land,
        ..area
    };
    large(app, buf, graph, &scene, part, flag.as_deref());
    app.hit(
        Rect {
            height: plan.land - 1,
            ..graph
        },
        Hit::Chart,
    );
    y += plan.land;
    let mut order = vec![Pick::Part(part)];
    for other in lanes_of(app).into_iter().filter(|other| *other != part) {
        if plan.lane == 0 {
            break;
        }
        let spot = Rect {
            y,
            height: plan.lane,
            ..area
        };
        lane(app, buf, spot, &scene, other);
        if app.picked == Some(Pick::Part(other)) {
            for y in spot.top()..spot.bottom() {
                sign(buf, spot.x, y, "▌", HIGH);
            }
        }
        app.hit(spot, Hit::Chart);
        let title = Rect {
            height: 1,
            width: if plan.lane > 1 { spot.width } else { 30 },
            ..spot
        };
        app.hit(title, Hit::Pick(Pick::Part(other)));
        order.push(Pick::Part(other));
        y += plan.lane;
    }
    silence(app, buf, area, (top, y), &scene);
    marks(
        app,
        buf,
        Rect {
            y,
            height: 1,
            ..area
        },
        &scene.axis,
        color,
    );
    y += 1;

    let rest = Rect {
        y,
        height: area.bottom().saturating_sub(y),
        ..area
    };
    // The programs, and what happened: beside each other when there is room.
    let (left, right) = if area.width >= BESIDE {
        let wide = area.width * 3 / 5;
        (
            Rect {
                width: wide,
                ..rest
            },
            Rect {
                x: rest.x + wide,
                width: rest.width - wide,
                ..rest
            },
        )
    } else {
        let wants = ran.len().max(1) as u16 + 1;
        let high = (rest.height / 2).min(wants).max(rest.height.min(3));
        (
            Rect {
                height: high,
                ..rest
            },
            Rect {
                y: rest.y + high,
                height: rest.height - high,
                ..rest
            },
        )
    };
    programs(app, buf, left, &scene, &ran, color);
    order.append(&mut app.order);
    trail(app, buf, right, color);
    order.append(&mut app.order);
    app.order = order;
}

/// Without the agent there is still the log of the system.
fn without_agent(app: &mut App, buf: &mut Buffer, area: Rect, color: Rgb) {
    let air = u16::from(area.height >= 34);
    let top = Rect {
        height: 3 + air,
        ..area
    };
    sky(buf, top, lit(color), mix(GROUND, color, 0.12));
    let text = format!(
        "{}, {}",
        app.past.title(),
        long(app.past.to - app.past.from)
    );
    let next = heading(buf, top, top.y + air, "History", "", color);
    put(buf, next, top.y + air, area.right() - next, &text, TEXT);
    tools(
        app,
        buf,
        Rect {
            y: top.bottom() - 1,
            height: 1,
            ..area
        },
        color,
    );
    let body = Rect {
        y: top.bottom(),
        height: area.height - top.height,
        ..area
    };
    let y = sheets::no_agent(
        app,
        buf,
        body,
        "There is no history without the agent.",
        color,
    );
    let rest = Rect {
        y,
        height: area.bottom().saturating_sub(y),
        ..area
    };
    trail(app, buf, rest, color);
}

/// How the page divides its height.
struct Plan {
    /// All records, with their title and their time.
    strip: u16,
    /// The large graph with its time.
    land: u16,
    /// Each of the others, with its title.
    lane: u16,
}

impl Plan {
    fn new(app: &App, area: Rect, head: u16, programs: u16) -> Self {
        let others = lanes_of(app).len() as u16 - 1;
        let room = area.height - head - 1;
        let (strip, lane) = match room {
            0..24 => (0, 0),
            24..34 => (3, 1),
            34..54 => (3, 2),
            _ => (4, 4),
        };
        let left = room - strip - lane * others - 1;
        // The lists below get about as much as the large graph, but never more than they need.
        let spare = if area.width >= BESIDE {
            left.saturating_sub(programs.max(8) + 1)
        } else {
            0
        };
        Self {
            strip,
            land: (left / 2).clamp(5, 26).max(spare).min(left),
            lane,
        }
    }
}

/// What the archive has: everything that is there now, except for the batteries.
fn lanes_of(app: &App) -> Vec<Part> {
    let mut all = app.parts();
    all.retain(|part| *part != Part::Battery);
    all
}

/// The value of a part in a column, as a number for people, and what that is as a part of all.
fn value(app: &App, column: &Column, part: Part) -> (String, &'static str) {
    let flow = |both: f64| {
        let (number, unit) = split_bytes(both);
        let unit = match unit {
            "B" => "B/s",
            "K" => "K/s",
            "M" => "M/s",
            "G" => "G/s",
            _ => "T/s",
        };
        (number, unit)
    };
    match part {
        Part::Cpu => (format!("{:.0}", column.total[CPU]), "%"),
        Part::Memory => {
            let all = app
                .model
                .now
                .memory
                .as_ref()
                .map_or(1, |memory| memory.total);
            (
                format!("{:.0}", column.total[MEMORY] / all.max(1) as f64 * 100.0),
                "%",
            )
        }
        Part::Graphics => (format!("{:.0}", cards(column)), "%"),
        Part::Heat => (
            heat(app, column).map_or("0".into(), |heat| format!("{heat:.0}")),
            "°C",
        ),
        _ => {
            let both = match app.chosen(part) {
                Some(at) => land::one_flow(column, part, at).iter().sum(),
                None => fields(part).iter().map(|field| column.total[*field]).sum(),
            };
            flow(both)
        }
    }
}

/// The busiest graphics card.
fn cards(column: &Column) -> f64 {
    column.cards.iter().map(|card| card[0]).fold(0.0, f64::max)
}

/// The processor, or the hottest sensor when there is none in it.
fn heat(app: &App, column: &Column) -> Option<f64> {
    let sensors = &app.model.sensors;
    let has_own = sensors.iter().any(|sensor| is_of_processor(sensor));
    let all = column.heats.iter().zip(sensors);
    let own = all.filter(|one| !has_own || is_of_processor(one.1));
    own.filter_map(|one| *one.0).reduce(f64::max)
}

fn head(app: &App, scene: &Scene, part: Part) -> Head {
    let past = &app.past;
    let here = &scene.here;
    let (number, unit) = value(app, here, part);
    let mut facts: Vec<Fact> = Vec::new();
    let is_then = scene.axis.cursor.is_some();
    let most = |of: &dyn Fn(&Column) -> f64| scene.highest(of);
    if !is_then {
        let text = match part {
            Part::Cpu => percent(most(&|column| column.peak[CPU])),
            Part::Memory => bytes(most(&|column| column.peak[MEMORY])),
            Part::Graphics => percent(most(&cards)),
            Part::Heat => format!("{:.0}°C", most(&|column| heat(app, column).unwrap_or(0.0))),
            _ => {
                let of = |column: &Column| match app.chosen(part) {
                    Some(at) => land::one_flow(column, part, at).iter().sum(),
                    None => fields(part).iter().map(|field| column.total[*field]).sum(),
                };
                per_second(most(&of))
            }
        };
        facts.push(fact("highest", text));
    }
    // What else is known of this time.
    for other in lanes_of(app).into_iter().filter(|other| *other != part) {
        let (number, unit) = value(app, here, other);
        let name = other.name().to_lowercase();
        facts.push(match other {
            Part::Heat => hot(&name, heat(app, here).unwrap_or(0.0)),
            _ => fact(&name, format!("{number}{unit}")),
        });
    }
    if let Some(load) = here.vitals.load {
        facts.push(fact("load", format!("{load:.1}")));
    }
    let what = if part == Part::Graphics {
        "Busiest card"
    } else {
        part.name()
    };
    let about = match flag(app) {
        Some(time) => {
            let ago = past.cursor.map_or(0, |at| (past.now - at) / 1000);
            format!("{what} at {time}, {} ago", short(ago))
        }
        None => format!("{what} on average"),
    };
    Head {
        number,
        unit,
        title: "History".into(),
        about,
        says: vec![
            (past.title(), HIGH),
            (format!(", {}", long(past.to - past.from)), TEXT),
        ],
        facts,
    }
}

/// How much time one sees, and the way to any date.
fn tools(app: &mut App, buf: &mut Buffer, row: Rect, mood: Rgb) {
    let mut x = row.x + 2;
    for (n, (name, _)) in RANGES.iter().enumerate() {
        let is_on = app.past.range == Some(n);
        let spot = button(buf, x, row.y, name, is_on, mood);
        if app.past.fits(n) {
            app.hit(spot, Hit::Range(n));
        } else if !is_on {
            // The archive is shorter than this.
            fill(buf, spot, mix(GROUND, mood, 0.14));
            put(buf, x + 1, row.y, 4, name, mix(FAINT, DIM, 0.4));
        }
        x = spot.right();
    }
    let is_wide = row.width >= 80;
    if app.has_agent() {
        let text = if is_wide { "c choose dates" } else { "c dates" };
        let is_on = app.past.calendar.is_open || app.past.range.is_none();
        let spot = button(buf, x + 1, row.y, text, is_on, mood);
        app.hit(spot, Hit::Key(KeyCode::Char('c')));
        x = spot.right();
    }
    if !app.past.follows() || app.past.cursor.is_some() {
        let text = if is_wide { "0 back to now" } else { "0 now" };
        let left = row.right().saturating_sub(width(text) + 4);
        if left > x {
            let spot = button(buf, left, row.y, text, false, mood);
            app.hit(spot, Hit::Key(KeyCode::Char('0')));
        }
    }
}

/// The part that the page is about, with the time below it.
fn large(app: &App, buf: &mut Buffer, area: Rect, scene: &Scene, part: Part, flag: Option<&str>) {
    let own = mood(app, Page::Now(part));
    let graph = Rect {
        height: area.height - 1,
        ..area
    };
    sky(buf, graph, mix(GROUND, own, 0.13), mix(GROUND, own, 0.04));
    if !matches!(part, Part::Graphics | Part::Heat) {
        let land = Land {
            part,
            scene,
            has_times: true,
            mood: own,
            has_scale: true,
        };
        land.draw(app, buf, area, flag);
        return;
    }
    let row = Rect {
        y: graph.bottom(),
        height: 1,
        ..area
    };
    land::times(buf, row, &scene.axis, flag, own);
    let text = without_programs(app, buf, graph, scene, part, own);
    over(buf, graph.x + 2, graph.y, &text, false);
}

/// Graphics or heat, which belong to no program. Returns the words of the scale.
fn without_programs(
    app: &App,
    buf: &mut Buffer,
    graph: Rect,
    scene: &Scene,
    part: Part,
    own: Rgb,
) -> String {
    land::marks(buf, graph, &scene.axis);
    let full = land::percent_full(scene.highest(cards));
    let of = |column: &Column| match part {
        Part::Graphics => Some(cards(column) / full),
        _ => heat(app, column).map(|heat| (heat - 20.0) / 80.0),
    };
    let values = scene.columns.iter();
    let values = values.map(|column| column.is_there.then(|| of(column)).flatten());
    land::plain(buf, graph, values, own);
    if part == Part::Graphics {
        format!("{full:.0}%")
    } else {
        "20 to 100°C".into()
    }
}

/// One of the others: its name, its number and its scale in one row, and a low graph below that.
fn lane(app: &App, buf: &mut Buffer, area: Rect, scene: &Scene, part: Part) {
    let own = mood(app, Page::Now(part));
    let has_title = area.height > 1;
    let graph = Rect {
        y: area.y + u16::from(has_title),
        height: area.height - u16::from(has_title),
        ..area
    };
    fill(buf, graph, mix(GROUND, own, 0.06));
    let scale = if matches!(part, Part::Graphics | Part::Heat) {
        without_programs(app, buf, graph, scene, part, own)
    } else {
        let full = land::lane(app, buf, graph, scene, part, own);
        format!("up to {}", land::amount(fields(part)[0], full))
    };
    let (number, unit) = value(app, &scene.here, part);
    let number = format!("{number}{unit}");
    let name = match part {
        Part::Heat => format!("Heat of the {}", bands::sensor(&heat_name(app)).0),
        _ => part.name().into(),
    };
    let (x, end) = (area.x + 2, area.right() - 2);
    let long = if has_title {
        area.width
    } else {
        width(&name) + width(&number) + 5
    };
    let title = Rect {
        width: long,
        height: 1,
        ..area
    };
    fill(buf, title, mix(GROUND, own, 0.15));
    let next = bold(buf, x, area.y, end - x, &name, mix(own, HIGH, 0.35)) + 1;
    let next = bold(buf, next, area.y, end - next, &number, HIGH) + 3;
    if !has_title {
        return;
    }
    if matches!(part, Part::Disk | Part::Network) {
        let both = if part == Part::Disk {
            "read and written"
        } else {
            "down and up"
        };
        let note = format!("{}, {both}", app.chosen_name(part));
        if next + width(&note) + width(&scale) + 3 < end {
            put(buf, next, area.y, end - next, &note, DIM);
        }
    }
    right(buf, end, area.y, &scale, DIM);
}

fn heat_name(app: &App) -> String {
    let mut sensors = app.model.sensors.iter();
    let own = sensors.find(|sensor| is_of_processor(sensor));
    own.or(app.model.sensors.first())
        .cloned()
        .unwrap_or_default()
}

/// A page without records says why.
fn silence(app: &App, buf: &mut Buffer, area: Rect, (top, bottom): (u16, u16), scene: &Scene) {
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
        put(buf, area.x + 3, top + 2, area.width - 5, &text, color);
    }
}

/// All records in a few rows, and in them the time that the page shows.
fn strip(app: &mut App, buf: &mut Buffer, area: Rect, color: Rgb) {
    let past = &app.past;
    let span = (past.now - past.oldest).max(1);
    let has_title = area.height > 3;
    let graph = Rect {
        y: area.y + u16::from(has_title),
        height: area.height - 1 - u16::from(has_title),
        ..area
    };
    fill(buf, area, shelf(color));
    let step = span as f64 / f64::from(graph.width);
    let axis = Axis::new(past.oldest, step, graph.width);
    let place = |time: i64| (time - past.oldest) as f64 / span as f64 * f64::from(graph.width);
    let first = (place(past.from) as u16).min(graph.width - 1);
    let last = (place(past.to).ceil() as u16).clamp(first + 1, graph.width);
    land::marks(buf, graph, &axis);
    let mut cpu = past.whole.series.iter();
    let cpu = cpu.find(|series| series.metric == "cpu.used_percent");
    let points = cpu.map_or(&[][..], |series| &series.points);
    let slots = slots(points, past.oldest, past.now, graph.width);
    for (n, slot) in (0..).zip(slots) {
        let is_shown = (first..last).contains(&n);
        let x = graph.x + n;
        if is_shown {
            ground(
                buf,
                Rect {
                    x,
                    width: 1,
                    ..graph
                },
                mix(color, HIGH, 0.2),
            );
        }
        // Halfway between both, so that short peaks are seen and long work is too.
        if let Some((mean, peak)) = slot {
            let height = (f64::midpoint(mean, peak) / 100.0).sqrt();
            let tone = if is_shown {
                HIGH
            } else {
                mix(GROUND, color, 0.55)
            };
            land::pile(buf, x, graph, &[(height, tone)], false);
        }
    }
    let row = Rect {
        y: graph.bottom(),
        height: 1,
        ..area
    };
    land::times(buf, row, &axis, None, color);
    ground(buf, row, mix(GROUND, color, 0.13));
    // Times with trouble have its color, so one sees where to go. What is everywhere shows nothing, so
    // then only the worst has it.
    let events = past
        .whole
        .events
        .iter()
        .map(|event| (event.time, event.trouble()));
    let bad: Vec<(i64, Trouble)> = events
        .filter(|event| event.1 == Trouble::Critical)
        .collect();
    for (time, how) in &bad {
        if let Some(at) = axis.cell(*time) {
            sign(buf, graph.x + at, graph.y, "▔", trouble(*how));
        }
    }
    if has_title {
        let text = format!(
            "{}, since {}. A click goes there",
            long(span),
            date(past.oldest)
        );
        heading(buf, area, area.y, "ALL RECORDS", &text, color);
    }
    app.hit(graph, Hit::Strip);
}

/// When something happened, below the graphs.
fn marks(app: &mut App, buf: &mut Buffer, row: Rect, axis: &Axis, color: Rgb) {
    fill(buf, row, mix(GROUND, color, 0.16));
    // The lines of the log are far too many to be marks.
    let entries = app.past.trail().filter(|entry| entry.is_event);
    let all: Vec<(i64, Trouble)> = entries.map(|entry| (entry.time, entry.trouble)).collect();
    land::events(buf, row, axis, &all, color);
    // The name stands at the first place without marks.
    let text = "events";
    let is_free = |x: &u16| {
        let mut cells = (*x - 1..=x + width(text)).map(|x| buf.cell((x, row.y)));
        cells.all(|cell| cell.is_some_and(|cell| cell.symbol() == " "))
    };
    if let Some(x) = (row.x + 2..row.right()).find(is_free) {
        put(buf, x, row.y, width(text), text, DIM);
    }
    app.hit(row, Hit::Chart);
}

/// What a program used, in the words of its row: over the whole time, or at the cursor.
fn cpu_of(scene: &Scene, ran: &Ran) -> String {
    if scene.axis.cursor.is_some() {
        percent(ran.used[CPU])
    } else {
        worked(ran.used[CPU])
    }
}

/// The programs of this time with their own graphs.
fn programs(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, ran: &[Ran], mood: Rgb) {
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
            let program = app.model.program(one.id);
            let runs = program.is_some_and(|one| !one.pids.is_empty());
            item.cells = vec![group.kind.word().into()];
            if !runs {
                item.cells[0].push_str(", ended");
            }
            item
        })
        .collect();
    let is_then = scene.axis.cursor.is_some();
    let table = Table {
        title: "PROGRAMS",
        note: if is_then {
            "at the cursor"
        } else {
            "of this time"
        },
        heads: &[TableHead::rest("kind")],
        items: &items,
        focus: Focus::Cpu,
        least: if area.width >= 100 { 16 } else { 0 },
        mood,
    };
    let order = items.iter().map(|item| item.pick.clone()).collect();
    app.scroll(order, usize::from(area.height - 1));
    let scenes = Places::new(area, &table)
        .graphs()
        .map(|wide| scene.narrow(wide));
    table::draw(app, buf, area, &table, &scenes, 1);
    if items.is_empty() {
        let text = if app.past.window.usage.is_empty() && app.past.window.series.is_empty() {
            "One moment, the archive is reading.".into()
        } else {
            app.past
                .missing
                .or(kit::Topic::Usage, "No programs are known from this time.")
        };
        put(buf, area.x + 2, area.y + 1, area.width - 4, &text, DIM);
    }
}

/// What happened in words, with a choice between everything and only problems.
fn trail(app: &mut App, buf: &mut Buffer, area: Rect, mood: Rgb) {
    if area.height < 2 {
        return;
    }
    fill(buf, area, shelf(mood));
    let head = Rect { height: 1, ..area };
    fill(buf, head, mix(GROUND, mood, 0.13));
    let (mut number, mut problems) = (0, 0);
    for entry in app.past.trail() {
        number += 1;
        problems += usize::from(entry.trouble != Trouble::None);
    }
    let title = if app.has_agent() {
        "WHAT HAPPENED"
    } else {
        "SYSTEM LOG"
    };
    let lines = count(number, "line", "lines");
    let text = if problems > 0 {
        format!("{lines}, {}", count(problems, "problem", "problems"))
    } else {
        lines
    };
    let only = app.past.only_problems;
    let word = if only {
        "o everything"
    } else {
        "o only problems"
    };
    let spot = button(
        buf,
        area.right().saturating_sub(width(word) + 4),
        area.y,
        word,
        only,
        mood,
    );
    app.hit(spot, Hit::Problems(!only));
    let room = Rect {
        width: spot.x - area.x,
        ..head
    };
    let text = if width(title) + width(&text) + 6 > room.width {
        String::new()
    } else {
        text
    };
    heading(buf, room, area.y, title, &text, mood);
    let rest = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    lines_of(app, buf, rest, mood);
}

/// Events and log lines, newest first, around the cursor or from the end of the time.
fn lines_of(app: &mut App, buf: &mut Buffer, area: Rect, mood: Rgb) {
    app.hit(area, Hit::Trail);
    let shown: Vec<kit::Entry> = app.past.trail().cloned().collect();
    if shown.is_empty() {
        nothing(app, buf, area, mood);
        app.order.clear();
        return;
    }
    let fits = usize::from(area.height);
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
    let source = if area.width >= 64 { 13 } else { 9 };
    let entries = shown.iter().enumerate().skip(first as usize).take(fits);
    for (y, (place, entry)) in (area.y..).zip(entries) {
        let (x, end) = (area.x + 2, area.right() - 2);
        let is_on = at == Some(place);
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        if is_on {
            fill(buf, line, mix(GROUND, mood, 0.3));
        }
        let (text, tone) = match entry.trouble {
            Trouble::None if entry.is_event || is_on => (HIGH, TEXT),
            // What the machine did stands out from what programs wrote.
            Trouble::None => (DIM, DIM),
            how => (trouble(how), trouble(how)),
        };
        put(buf, x, y, longest, &moment(entry.time, range), DIM);
        let x = x + longest + 1;
        put(buf, x, y, source, &entry.source, tone);
        let x = x + source + 1;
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
fn nothing(app: &App, buf: &mut Buffer, area: Rect, mood: Rgb) {
    let past = &app.past;
    let (x, room) = (area.x + 2, area.width - 4);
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
        let next = bold(buf, next, area.y + 1, 2, "e", key_color(mood));
        put(buf, next, area.y + 1, 12, " goes there.", DIM);
    }
}
