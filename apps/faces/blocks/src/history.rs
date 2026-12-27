//! Any time of the past: who worked, what was in use, and the map as it was then.

use std::rc::Rc;

use kit::clock::DAY;
use kit::rows::Sort;
use kit::{RANGES, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph;
use crate::land::share;
use crate::map::{self, Measure, Town, pick_of};
use crate::model::{CPU, DOWN, Field, Gid, MEMORY, READ, UP, Use, WRITE, Who};
use crate::paint::*;
use crate::records::{Scene, slots};
use crate::table::{Line, Source, Table};
use crate::words::{
    bytes, count, long, moment, per_second, percent, ticks, to_minutes, weekday, width, worked,
};
use crate::{calendar, home, parts, shell};

/// Cells for the scale at the left of a graph.
const SCALE: u16 = 6;

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.blocks.clear();
    let mut y = ranges(app, buf, area);
    if !app.has_agent() {
        without_agent(app, buf, area, y);
        return;
    }
    if area.height >= 30 {
        whole(
            app,
            buf,
            Rect {
                y,
                height: 3,
                ..area
            },
        );
        y += 4;
    }
    let body = Rect {
        y,
        height: area.bottom() - y,
        ..area
    };
    if body.width >= home::WIDE {
        wide(app, buf, body);
    } else {
        narrow(app, buf, body);
    }
    if app.past.calendar.is_open {
        calendar::draw(app, buf, area);
    }
}

/// The graphs at the left and the map at the right, programs and events below them.
fn wide(app: &mut App, buf: &mut Buffer, area: Rect) {
    let left = area.width * 3 / 5;
    let scene = scene(app, left - SCALE - 1);
    let upper = Rect {
        height: area.height * 57 / 100,
        ..area
    };
    // Few events leave their room to the map. It only changes in steps, so that the map stays calm.
    let rows = area.height - upper.height - 1;
    let events = match app.past.trail().count() {
        0 => rows,
        number => rows.min((number.next_multiple_of(6) + 1).try_into().unwrap_or(rows)),
    };
    let graphs_area = Rect {
        width: left,
        ..upper
    };
    graphs(app, buf, graphs_area, &scene);
    let town = Rect {
        x: area.x + left + 1,
        width: area.width - left - 1,
        height: area.height - events - 1,
        ..upper
    };
    the_map(app, buf, town, &scene);
    let y = upper.bottom() + 1;
    let lower = Rect {
        y,
        height: area.bottom() - y,
        ..area
    };
    programs(
        app,
        buf,
        Rect {
            width: left,
            ..lower
        },
        &scene,
    );
    let events = Rect {
        y: town.bottom() + 1,
        height: events,
        ..town
    };
    trail(app, buf, events);
}

fn narrow(app: &mut App, buf: &mut Buffer, area: Rect) {
    let scene = scene(app, area.width - SCALE - 1);
    if area.height < 30 {
        // Only the graphs, and the programs of that time.
        let rows = area.height * 3 / 5;
        graphs(
            app,
            buf,
            Rect {
                height: rows,
                ..area
            },
            &scene,
        );
        let place = Rect {
            y: area.y + rows,
            height: area.height - rows,
            ..area
        };
        programs(app, buf, place, &scene);
        return;
    }
    let rows = share(area.height - 2, &[(14, 60, 18), (6, 30, 9), (8, 24, 12)]);
    let mut y = area.y;
    let mut next = |rows: u16| {
        let place = Rect {
            y,
            height: rows,
            ..area
        };
        y += rows + 1;
        place
    };
    let places = [next(rows[0]), next(rows[1]), next(rows[2])];
    graphs(app, buf, places[0], &scene);
    programs(app, buf, places[1], &scene);
    let half = area.width * 11 / 20;
    let town = Rect {
        width: half,
        ..places[2]
    };
    the_map(app, buf, town, &scene);
    let events = Rect {
        x: area.x + half + 1,
        width: area.width - half - 1,
        ..places[2]
    };
    trail(app, buf, events);
}

fn scene(app: &mut App, lane: u16) -> Rc<Scene> {
    app.past.need(lane.into());
    app.records.scene(&mut app.model, &app.past, lane)
}

/// The ranges, the calendar, and exactly what the page shows. Returns the row after them.
fn ranges(app: &mut App, buf: &mut Buffer, area: Rect) -> u16 {
    let y = area.y;
    fill(buf, Rect { height: 2, ..area }, HEAD);
    let mut x = area.x + 1;
    for (n, (name, _)) in RANGES.iter().enumerate() {
        let is_on = app.past.range == Some(n);
        // A range that is longer than the archive would show nothing more.
        if app.past.fits(n) {
            let spot = button(buf, x, y, name, is_on);
            app.hit(spot, Hit::Range(n));
        } else {
            put(buf, x + 1, y, width(name), name, DIM);
        }
        x += width(name) + 2;
    }
    let mut keys = vec![("c  choose dates", 'c')];
    if area.width >= 110 {
        keys.extend([("[  earlier", '['), ("]  later", ']')]);
    }
    x += 1;
    for (text, key) in keys {
        if x + width(text) + 2 <= area.right() {
            let spot = button(buf, x, y, text, false);
            app.hit(spot, Hit::Key(KeyCode::Char(key)));
            x = spot.right() + 1;
        }
    }
    let legend = home::scale_width(area.width >= home::WIDE);
    if x + legend <= area.right() && app.has_agent() {
        home::scale(buf, area.right() - legend, y, area.width >= home::WIDE);
    }
    let past = &app.past;
    let x = bold(buf, area.x + 1, y + 1, area.width - 2, &past.title(), HIGH);
    let mut x = put(
        buf,
        x,
        y + 1,
        30,
        &format!(", {}", long(past.to - past.from)),
        TEXT,
    ) + 3;
    if let Some(at) = past.cursor {
        let text = format!("at {}", moment(at, (past.to - past.from).min(DAY)));
        fill(buf, Rect::new(x, y + 1, width(&text) + 2, 1), HIGH);
        x = bold(buf, x + 1, y + 1, 30, &text, GROUND) + 3;
        if x + 12 < area.right() {
            let spot = button(buf, x, y + 1, "esc  all of it", false);
            app.hit(spot, Hit::Key(KeyCode::Esc));
            x = spot.right() + 1;
        }
    }
    if let Some(why) = app.past.failure.clone().filter(|_| app.has_agent()) {
        put(
            buf,
            x,
            y + 1,
            area.right().saturating_sub(x + 1),
            &why,
            WARN,
        );
    }
    y + 3
}

/// All records in one strip, and which part of them the page shows.
fn whole(app: &mut App, buf: &mut Buffer, area: Rect) {
    fill(buf, area, LAND);
    let past = &app.past;
    let (from, to) = (past.oldest, past.now);
    let names = if area.width >= home::WIDE { 24 } else { 17 };
    let strip = Rect {
        x: area.x + names,
        width: area.width - names - 1,
        ..area
    };
    bold(buf, area.x + 1, area.y, names - 2, "all records", TEXT);
    put(
        buf,
        area.x + 1,
        area.y + 1,
        names - 2,
        &long(to - from),
        DIM,
    );
    put(
        buf,
        area.x + 1,
        area.y + 2,
        names - 2,
        "go with a click",
        DIM,
    );
    let mut series = past.whole.series.iter();
    let cpu = series.find(|series| series.metric == "cpu.used_percent");
    let points = cpu.map_or(&[][..], |series| &series.points);
    let trace = slots(points, from, to, strip.width);
    let trace = trace.into_iter().map(|slot| slot.map(|slot| slot.0));
    let trace: Vec<Option<f64>> = trace.collect();
    let top = graph::highest(&trace) * 1.1;
    let bars = Rect { height: 2, ..strip };
    graph::bars(buf, bars, &trace, top, |value, _| work(value));
    let part = |time: i64| {
        let part = (time - from) as f64 / (to - from).max(1) as f64;
        (part * f64::from(strip.width)) as u16
    };
    let marks: Vec<(u16, String)> = ticks(from, to, (to - from) * 14 / i64::from(strip.width))
        .into_iter()
        .map(|(time, text)| (part(time), text))
        .collect();
    graph::times(buf, strip, strip.y + 2, &marks, "now");
    // What the page shows has a bright line above it.
    let (left, right) = (part(past.from), part(past.to).max(part(past.from) + 1));
    for x in left..right.min(strip.width) {
        half(buf, strip.x + x, strip.y * 2, HIGH);
        half(buf, strip.x + x, strip.y * 2 + 1, HIGH);
    }
    app.hit(strip, Hit::Strip);
}

/// The highest of everything, one below the other, on the same time.
fn graphs(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene) {
    let has_cards = !app.model.now.gpus.is_empty() && area.height >= 34;
    let rows = if area.height >= 14 {
        let cards = u16::from(has_cards) * 4;
        share(
            area.height - 1,
            &[
                (5, 60, 15),
                (3, 40, 9),
                (3, 40, 7),
                (3, 40, 7),
                (cards, cards * 2, 4),
            ],
        )
    } else {
        share(
            area.height - 1,
            &[(5, 60, 10), (3, 40, 6), (0, 0, 0), (0, 0, 0), (0, 0, 0)],
        )
    };
    let marks = graph::marks(scene.from, scene.to, scene.width(), 14);
    fill(buf, area, GROUND);
    let mut y = area.y;
    for (n, rows) in rows.into_iter().enumerate() {
        if rows < 2 {
            continue;
        }
        let place = Rect {
            y,
            height: rows,
            ..area
        };
        y += rows;
        fill(buf, place, LAND);
        let inner = Rect {
            x: area.x + SCALE,
            y: place.y + 1,
            width: scene.width(),
            height: rows - 1,
        };
        graph::ground(buf, inner, &marks);
        match n {
            0 => by_program(app, buf, place, inner, scene, CPU),
            1 => by_program(app, buf, place, inner, scene, MEMORY),
            2 => flow(app, buf, place, inner, scene, true),
            3 => flow(app, buf, place, inner, scene, false),
            _ => cards(app, buf, place, inner, scene),
        }
        if let Some(at) = scene.cursor {
            for y in inner.top()..inner.bottom() {
                dot(buf, inner.x + at, y, "│", HIGH);
            }
        }
        app.hit(inner, Hit::Chart);
    }
    let inner = Rect {
        x: area.x + SCALE,
        width: scene.width(),
        ..area
    };
    fill(
        buf,
        Rect {
            y,
            height: 1,
            ..area
        },
        LAND,
    );
    let end = if app.past.follows() {
        "now".into()
    } else {
        to_minutes(scene.to)
    };
    graph::times(buf, inner, y, &marks, &end);
}

/// The scale at the left of a graph.
fn scale(buf: &mut Buffer, inner: Rect, texts: [&str; 3]) {
    let end = inner.x - 1;
    right(buf, end, inner.y, texts[0], DIM);
    if inner.height >= 5 {
        right(buf, end, inner.y + (inner.height - 1) / 2, texts[1], DIM);
    }
    if inner.height >= 3 {
        right(buf, end, inner.bottom() - 1, texts[2], DIM);
    }
}

/// Notes at the end of a title, as many as fit.
fn facts(buf: &mut Buffer, from: u16, area: Rect, texts: &[(&str, String)]) {
    let mut end = area.right() - 1;
    for (word, text) in texts.iter().rev() {
        let wide = width(word) + 1 + width(text);
        if from + 3 + wide > end {
            return;
        }
        right_bold(buf, end, area.y, text, HIGH);
        right(buf, end - width(text) - 1, area.y, word, DIM);
        end = end.saturating_sub(wide + 3);
    }
}

/// Work or memory, made of the programs that had it. Each has a color and its name on its highest place.
fn by_program(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    inner: Rect,
    scene: &Scene,
    field: Field,
) {
    let is_cpu = field == CPU;
    let model = &app.model;
    let highest = scene.highest(|column| column.total[field]);
    let top = if is_cpu {
        graph::top_percent(highest)
    } else {
        graph::top_amount(highest).min(model.memory_total())
    };
    let mut hues: Vec<(usize, Gid)> = Vec::new();
    for (id, _) in scene.columns.iter().flat_map(|column| &column.groups) {
        if let Some(hue) = model.groups[*id].hue
            && !hues.iter().any(|one| one.1 == *id)
        {
            hues.push((hue, *id));
        }
    }
    hues.sort_unstable();
    let piles: Vec<Vec<(Rgb, f64)>> = scene
        .columns
        .iter()
        .map(|column| {
            let mut left = column.total[field];
            let mut pile = Vec::with_capacity(hues.len() + 2);
            for (hue, id) in &hues {
                // Shared memory is counted twice, so the sum can be more than there is.
                let own = column.group(*id)[field].min(left);
                left -= own;
                pile.push((CHALK[*hue], own / top));
            }
            let named: f64 = column.groups.iter().map(|one| one.1[field]).sum();
            let known: f64 = hues.iter().map(|(_, id)| column.group(*id)[field]).sum();
            let others = (named - known).clamp(0.0, left);
            pile.push((OTHER, others / top));
            pile.push((SYSTEM, (left - others) / top));
            pile
        })
        .collect();
    graph::piles(buf, inner, &piles);
    names(buf, inner, &piles, &hues, |id| &model.groups[id].name);

    let here = &scene.here;
    let vitals = here.vitals;
    let (name, value) = if is_cpu {
        ("cpu", percent(here.total[CPU]))
    } else {
        (
            "memory",
            percent(100.0 * here.total[MEMORY] / model.memory_total()),
        )
    };
    let next = parts::title(buf, area, name, &value);
    let mut texts = Vec::new();
    if is_cpu {
        texts.push(("highest", percent(highest_of(scene, CPU))));
        texts.extend(vitals.heat.map(|heat| ("heat", format!("{heat:.0}°C"))));
        texts.extend(vitals.load.map(|load| ("load", format!("{load:.1}"))));
        let text = format!("{top:.0}%");
        scale(buf, inner, [&text, &format!("{:.0}%", top / 2.0), "0"]);
    } else {
        texts.push(("used", bytes(here.total[MEMORY])));
        texts.push(("highest", bytes(highest_of(scene, MEMORY))));
        texts.extend(vitals.swap.map(|swap| ("swap", bytes(swap))));
        scale(buf, inner, [&bytes(top), &bytes(top / 2.0), "0"]);
    }
    let words = if scene.cursor.is_some() {
        "at the cursor"
    } else {
        "on average"
    };
    let next = put(buf, next + 1, area.y, 14, words, DIM);
    let mut x = next + 3;
    let first = texts
        .iter()
        .map(|one| width(one.0) + width(&one.1) + 4)
        .sum::<u16>();
    let end = area.right().saturating_sub(first + 2);
    // The colors that have no name in the graph.
    for (color, text) in [(OTHER, "other programs"), (SYSTEM, "the system")] {
        if x + width(text) + 3 <= end {
            fill(buf, Rect::new(x, area.y, 1, 1), color);
            x = put(buf, x + 2, area.y, 20, text, DIM) + 2;
        }
    }
    facts(buf, x, area, &texts);
}

fn highest_of(scene: &Scene, field: Field) -> f64 {
    match scene.cursor {
        Some(_) => scene.here.peak[field],
        None => scene.highest(|column| column.peak[field]),
    }
}

/// Writes each name on its layer, where that is highest. A layer that is too thin for words has its name
/// above it, in its own color.
fn names<'a>(
    buf: &mut Buffer,
    area: Rect,
    piles: &[Vec<(Rgb, f64)>],
    hues: &[(usize, Gid)],
    name: impl Fn(Gid) -> &'a str,
) {
    let rows = f64::from(area.height);
    let mut taken: Vec<Rect> = Vec::new();
    let mut late = Vec::new();
    for (n, (hue, id)) in hues.iter().enumerate() {
        let name = name(*id);
        let wide = usize::from(width(name) + 2);
        let layer = |pile: &Vec<(Rgb, f64)>| {
            let below: f64 = pile[..n].iter().map(|one| one.1).sum();
            (below * rows, (below + pile[n].1) * rows)
        };
        // The place where the layer is highest over the whole length of the name.
        let best = (0..piles.len().saturating_sub(wide))
            .map(|x| {
                let mut both = (0.0_f64, f64::MAX);
                for pile in &piles[x..x + wide] {
                    let (from, to) = layer(pile);
                    both = (both.0.max(from), both.1.min(to));
                }
                (both.1 - both.0, x, both)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((high, x, (from, to))) = best else {
            continue;
        };
        if high < 0.9 {
            late.push((*hue, name, n));
            continue;
        }
        let row = ((f64::midpoint(from, to) - 0.5).round() as u16).min(area.height - 1);
        let spot = Rect::new(
            area.x + x as u16 + 1,
            area.bottom() - 1 - row,
            width(name),
            1,
        );
        fill(buf, spot, CHALK[*hue]);
        bold(buf, spot.x, spot.y, spot.width, name, on(CHALK[*hue]));
        taken.push(spot);
    }
    for (hue, name, n) in late {
        let own = piles.iter().map(|pile| pile[n].1).enumerate();
        let Some((x, most)) = own.max_by(|a, b| a.1.total_cmp(&b.1)) else {
            continue;
        };
        // What nobody can see needs no name.
        if most * rows < 0.3 {
            continue;
        }
        let wide = width(name);
        let left = (x as u16)
            .saturating_sub(wide / 2)
            .min(area.width.saturating_sub(wide));
        let under = &piles[usize::from(left)..usize::from(left + wide).min(piles.len())];
        let top = under
            .iter()
            .map(|pile| pile.iter().map(|one| one.1).sum::<f64>());
        let top = (top.fold(0.0, f64::max) * rows).ceil() as u16;
        let mut spot = Rect::new(area.x + left, 0, wide, 1);
        // Above all that is there, and above the names that are already there.
        for row in top..area.height {
            spot.y = area.bottom() - 1 - row;
            if taken.iter().all(|other| !other.intersects(spot)) {
                bold(buf, spot.x, spot.y, wide, name, CHALK[hue]);
                taken.push(spot);
                break;
            }
        }
    }
}

/// Drives or adapters, both directions.
fn flow(app: &mut App, buf: &mut Buffer, area: Rect, inner: Rect, scene: &Scene, is_disk: bool) {
    let (name, fields, words) = if is_disk {
        ("disk", [READ, WRITE], ["read", "written"])
    } else {
        ("network", [DOWN, UP], ["down", "up"])
    };
    let chosen = if is_disk {
        app.chosen_drive()
    } else {
        app.chosen_adapter()
    };
    let of = |column: &crate::model::Column, side: usize| {
        let parts = if is_disk {
            &column.drives
        } else {
            &column.adapters
        };
        match chosen {
            Some(at) => parts.get(at).map_or(0.0, |part| part.flow[side]),
            None => column.total[fields[side]],
        }
    };
    let traces = [0, 1].map(|side| scene.trace(|column| of(column, side)));
    let most = graph::highest(&traces[0]).max(graph::highest(&traces[1]));
    let top = graph::top_bytes(most);
    graph::flows(buf, inner, &traces[0], &traces[1], top, [AMOUNT, BACK]);
    let text = bytes(top);
    scale(buf, inner, [&text, "0", &text]);
    let next = parts::title(buf, area, name, "");
    let next = parts::choose(app, buf, (next + 1, area.y), is_disk);
    let now = [0, 1].map(|side| format!("{} {}", words[side], per_second(of(&scene.here, side))));
    parts::notes(
        buf,
        next,
        area,
        &[(now[0].clone(), AMOUNT), (now[1].clone(), BACK)],
    );
}

/// The graphics cards beside each other, each with its own graph.
fn cards(app: &mut App, buf: &mut Buffer, area: Rect, inner: Rect, scene: &Scene) {
    let cards = app.model.now.gpus.clone();
    let mean = |scene: &Scene| {
        let all: f64 = scene.here.cards.iter().map(|card| card[0]).sum();
        all / scene.here.cards.len().max(1) as f64
    };
    let next = parts::title(buf, area, "graphics", &percent(mean(scene)));
    let name = cards.first().map_or("", |card| &card.name);
    put(
        buf,
        next + 2,
        area.y,
        40,
        &format!("{} × {name}, all together", cards.len()),
        DIM,
    );
    let trace = scene.trace(|column| {
        let all: f64 = column.cards.iter().map(|card| card[0]).sum();
        all / column.cards.len().max(1) as f64
    });
    let top = graph::top_percent(graph::highest(&trace));
    graph::bars(buf, inner, &trace, top, |_, level| work(level));
    scale(buf, inner, [&format!("{top:.0}%"), "", "0"]);
}

/// The map as it was: on average over the time, or at the cursor.
fn the_map(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene) {
    let head = Rect { height: 1, ..area };
    fill(buf, head, HEAD);
    let when = match app.past.cursor {
        Some(at) => format!(
            "the map at {}",
            moment(at, (scene.to - scene.from).min(DAY))
        ),
        None => format!("the map of these {}", long(scene.to - scene.from)),
    };
    let next = bold(buf, area.x + 1, area.y, area.width - 2, &when, HIGH);
    let text = "area: memory on average, color: cpu";
    let legend = home::scale_width(false);
    if app.past.cursor.is_none() && area.width >= 80 {
        right(buf, area.right() - 1, area.y, text, DIM);
    } else if next + 2 + legend <= area.right() {
        home::scale(buf, area.right() - legend, area.y, false);
    }
    let place = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    if scene.here.is_known {
        map::draw(app, buf, place, Town::Past(Measure::Memory), Some(scene));
        return;
    }
    fill(buf, place, LAND);
    let text = if app.past.window.series.is_empty() {
        "Reading the archive.".into()
    } else {
        let missing = &app.past.missing;
        missing.or(
            kit::Topic::Usage,
            "Nothing is known about the programs of this time.",
        )
    };
    put(buf, place.x + 2, place.y + 1, place.width - 3, &text, TEXT);
}

/// The programs that ran then, with what they used in all of the time.
fn programs(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene) {
    let mut ran = scene.ran.clone();
    let size = |used: &Use| match app.rows.sort {
        Sort::Cpu | Sort::Name => used[CPU],
        Sort::Memory => used[MEMORY],
        Sort::Disk => used[READ] + used[WRITE],
        Sort::Network => used[DOWN] + used[UP],
    };
    ran.sort_by(|a, b| size(&b.used).total_cmp(&size(&a.used)));
    if app.rows.sort == Sort::Name {
        let name = |id: Gid| app.model.groups[id].name.to_lowercase();
        ran.sort_by_key(|one| name(one.id));
    }
    let is_rate = scene.cursor.is_some();
    let few = |amount: f64| {
        if amount < 1024.0 {
            "·".into()
        } else {
            bytes(amount)
        }
    };
    let lines: Vec<Line> = ran
        .iter()
        .map(|one| {
            let group = &app.model.groups[one.id];
            let mut line = Line::new(Some(pick_of(app, Who::Group(one.id))), &group.name);
            line.work = scene.here.group(one.id)[CPU];
            line.hue = group.hue.map(|hue| CHALK[hue]);
            line.source = Source::Past(one.id);
            line.below = group.kind.word().into();
            let cpu = match one.used[CPU] {
                used if !is_rate => worked(used),
                0.0..0.05 => "·".into(),
                used => percent(used),
            };
            line.numbers = [
                cpu,
                bytes(one.used[MEMORY]),
                few(one.used[READ] + one.used[WRITE]),
                few(one.used[DOWN] + one.used[UP]),
            ];
            line
        })
        .collect();
    fill(buf, area, LAND);
    let title = count(lines.len(), "program", "programs");
    Table::new(area, &lines, &[], Some(scene)).draw(app, buf, &title, &lines, 2);
    if lines.is_empty() {
        let text = if app.past.window.series.is_empty() {
            "Reading the archive.".into()
        } else {
            let missing = &app.past.missing;
            missing.or(kit::Topic::Usage, "No program was recorded in this time.")
        };
        put(buf, area.x + 2, area.y + 2, area.width - 3, &text, TEXT);
    }
}

/// Events and the log of the system, newest first.
fn trail(app: &mut App, buf: &mut Buffer, area: Rect) {
    if area.height < 2 {
        return;
    }
    fill(buf, area, LAND);
    let next = parts::title(buf, area, "what happened", "");
    let only = app.past.only_problems;
    let mut x = next + 2;
    for (text, is_on) in [("everything", !only), ("o  only problems", only)] {
        let spot = button(buf, x, area.y, text, is_on);
        if !is_on {
            app.hit(spot, Hit::Key(KeyCode::Char('o')));
        }
        x = spot.right();
    }
    let all: Vec<_> = app.past.trail().cloned().collect();
    // A wide page has several columns of them.
    let across = (area.width / 100).max(1);
    let high = usize::from(area.height - 1);
    let rows = high * usize::from(across);
    // The cursor brings the list to its time.
    let at = app.past.cursor.map_or(0, |cursor| {
        let after = all.iter().position(|entry| entry.time <= cursor);
        after.unwrap_or(all.len()).saturating_sub(rows / 2)
    });
    let last = all.len().saturating_sub(rows);
    let from = at.saturating_add_signed(app.scrolled).min(last);
    app.scrolled = from as isize - at as isize;
    let problems = all
        .iter()
        .filter(|entry| entry.trouble != Trouble::None)
        .count();
    let words = [
        count(all.len(), "line", "lines"),
        count(problems, "problem", "problems"),
    ];
    let color = if problems > 0 { WARN } else { DIM };
    parts::notes(
        buf,
        x,
        area,
        &[(words[1].clone(), color), (words[0].clone(), DIM)],
    );
    app.hit(
        Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        },
        Hit::Trail,
    );
    let is_long = app.past.to - app.past.from > DAY + kit::clock::HOUR;
    let wide = if is_long { 17 } else { 9 };
    let sources = if area.width >= 72 { 18 } else { 12 };
    let whole = area;
    for (n, entry) in all.iter().enumerate().skip(from).take(rows) {
        let (column, row) = ((n - from) / high, (n - from) % high);
        let each = whole.width / across;
        let area = Rect {
            x: whole.x + column as u16 * each,
            width: each,
            ..whole
        };
        let y = area.y + 1 + row as u16;
        let time = if is_long {
            format!("{} {}", weekday(entry.time), to_minutes(entry.time))
        } else {
            crate::words::to_seconds(entry.time)
        };
        put(buf, area.x + 1, y, wide, &time, DIM);
        let x = area.x + wide + 2;
        let color = if entry.is_event { HIGH } else { TEXT };
        put(buf, x, y, sources - 1, &entry.source, color);
        let x = x + sources;
        let color = trouble(entry.trouble);
        let next = put(
            buf,
            x,
            y,
            area.right().saturating_sub(x + 1),
            &entry.text,
            color,
        );
        if entry.times > 1 {
            let room = area.right().saturating_sub(next + 2);
            put(
                buf,
                next + 2,
                y,
                room,
                &format!("{} times", entry.times),
                HIGH,
            );
        }
        app.hit(
            Rect {
                y,
                height: 1,
                ..area
            },
            Hit::Pick(Pick::Event(n)),
        );
    }
    if all.is_empty() {
        put(
            buf,
            area.x + 1,
            area.y + 1,
            area.width - 2,
            "Nothing.",
            TEXT,
        );
    }
}

/// Without an agent there is only the log of the system.
fn without_agent(app: &mut App, buf: &mut Buffer, area: Rect, y: u16) {
    app.scroll(Vec::new(), 1);
    app.past.need(100);
    let place = Rect {
        y,
        height: area.bottom() - y,
        ..area
    };
    let text = "Without the agent, nothing is written down.";
    let y = shell::no_agent(app, buf, place, text);
    let rest = Rect {
        y,
        height: area.bottom().saturating_sub(y),
        ..area
    };
    trail(app, buf, rest);
}
