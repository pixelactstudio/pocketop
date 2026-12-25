//! What belongs to no program: graphics cards, temperatures and batteries. Each of them has a graph over
//! the whole width.

use kit::Gpu;
use kit::clock::DAY;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Part};
use crate::land;
use crate::model::is_of_processor;
use crate::paint::*;
use crate::records::slots;
use crate::scene::{Axis, Scene};
use crate::stage::{self, Fact, Head, fact, figure_rows, hot, lit, mood, then};
use crate::words::{battery, bytes, count, to_seconds, width};

/// A graph with its name and its numbers.
struct Band {
    name: String,
    /// What its owner calls it.
    note: String,
    number: String,
    color: Rgb,
    facts: Vec<(String, Rgb)>,
    values: Vec<Option<f64>>,
    /// A line at this height, with its name.
    limit: Option<(f64, String)>,
    memory: Option<Memory>,
    scale: String,
}

/// The memory of a graphics card.
struct Memory {
    full: f64,
    text: String,
    total: String,
    /// For a graph beside the first one.
    values: Vec<Option<f64>>,
}

/// A sensor in words, and what the system calls it.
pub fn sensor(label: &str) -> (String, String) {
    let chip = label.split(' ').next().unwrap_or(label).to_lowercase();
    let is = |names: &[&str]| names.iter().any(|name| chip.starts_with(name));
    let word = if is_of_processor(label) {
        "processor"
    } else if is(&["nouveau", "amdgpu", "nvidia", "radeon", "i915", "xe"]) {
        "graphics card"
    } else if is(&["nvme", "drivetemp"]) {
        "drive"
    } else if is(&["nct", "it8", "acpitz", "asus", "gigabyte"]) {
        "mainboard"
    } else if is(&["r8169", "igb", "ixgbe", "enp", "e1000"]) {
        "network card"
    } else if is(&["iwlwifi", "ath", "mt7"]) {
        "wi-fi"
    } else {
        return (label.into(), String::new());
    };
    (word.into(), label.into())
}

/// What a sensor can stand. Some name no limit, or one that nobody can reach.
fn limit_of(label: &str, critical: Option<f32>) -> f64 {
    let usual = if is_of_processor(label) { 95.0 } else { 100.0 };
    critical.map_or(usual, |limit| f64::from(limit).clamp(40.0, 110.0))
}

/// The hottest sensor, with its limit.
pub fn hottest(app: &App) -> Option<(String, f64, f64)> {
    let all = app.model.now.temperatures.iter();
    // A broken sensor says something impossible.
    let real = all.filter(|one| one.celsius > 1.0 && one.celsius < 150.0);
    let most = real.max_by(|a, b| a.celsius.total_cmp(&b.celsius))?;
    let limit = limit_of(&most.label, most.critical);
    Some((most.label.clone(), f64::from(most.celsius), limit))
}

/// Cards of the same kind have the same name, so they get numbers.
fn card_name(app: &App, at: usize) -> String {
    let name = |gpu: &Gpu| {
        let words = ["NVIDIA", "GeForce", "AMD", "Radeon", "Corporation", "Intel"];
        let own: Vec<&str> = gpu
            .name
            .split_whitespace()
            .filter(|word| !words.contains(word))
            .collect();
        if own.is_empty() {
            gpu.name.clone()
        } else {
            own.join(" ")
        }
    };
    let gpus = &app.model.now.gpus;
    let own = name(&gpus[at]);
    // The service may have given numbers to all of them but the first.
    let second = format!("{own} 2");
    let is_twin = gpus.iter().enumerate().any(|(other, gpu)| {
        let other_name = name(gpu);
        other != at && (other_name == own || other_name == second)
    });
    if is_twin {
        format!("{own} {}", at + 1)
    } else {
        own
    }
}

/// The cards, with the scene of their work and the one of their memory.
fn cards(app: &App, scene: &Scene, beside: &Scene, mood: Rgb) -> Vec<Band> {
    let of = |column: &crate::model::Column, at: usize| {
        column.cards.get(at).copied().unwrap_or_default()
    };
    let most = scene.highest(|column| column.cards.iter().map(|card| card[0]).fold(0.0, f64::max));
    // One scale for all of them, so that they can be compared.
    let top = land::percent_full(most);
    let all = app.model.now.gpus.iter().enumerate();
    all.map(|(at, gpu)| {
        let of = |column: &crate::model::Column| of(column, at);
        let here = of(&scene.here);
        let mut facts = Vec::new();
        if let Some(heat) = gpu.celsius {
            let heat = hot("", heat.into());
            facts.push((heat.value, heat.color));
        }
        if let Some(watts) = gpu.watts {
            facts.push((format!("{watts:.0} W"), TEXT));
        }
        let memory = gpu.memory_total.filter(|total| *total > 0).map(|total| {
            let used = here[1] / 100.0 * total as f64;
            Memory {
                full: here[1] / 100.0,
                text: format!("{} of {}", bytes(used), bytes(total as f64)),
                total: bytes(total as f64),
                values: beside
                    .columns
                    .iter()
                    .map(|column| column.is_there.then(|| of(column)[1] / 100.0))
                    .collect(),
            }
        });
        let is_known = gpu.usage.is_some();
        Band {
            name: card_name(app, at),
            note: if gpu.asleep {
                "asleep".into()
            } else {
                String::new()
            },
            number: if is_known {
                format!("{:.0}%", here[0])
            } else {
                "·".into()
            },
            color: mood,
            facts,
            values: scene
                .columns
                .iter()
                .map(|column| (column.is_there && is_known).then(|| of(column)[0] / top))
                .collect(),
            limit: None,
            memory,
            scale: format!("{top:.0}%"),
        }
    })
    .collect()
}

fn sensors(app: &App, scene: &Scene, mood: Rgb) -> Vec<Band> {
    let model = &app.model;
    let all = model.sensors.iter().enumerate();
    all.map(|(at, label)| {
        let own = model
            .now
            .temperatures
            .iter()
            .find(|one| one.label == *label);
        let limit = limit_of(label, own.and_then(|one| one.critical));
        let of = |column: &crate::model::Column| column.heats.get(at).copied().flatten();
        let here = of(&scene.here);
        let height = |heat: f64| ((heat - 20.0) / 90.0).clamp(0.0, 1.0);
        let (name, note) = sensor(label);
        let number = hot("", here.unwrap_or(0.0));
        Band {
            name,
            note,
            number: here.map_or("·".into(), |_| number.value),
            color: if number.color == HIGH {
                mood
            } else {
                number.color
            },
            facts: Vec::new(),
            values: scene
                .columns
                .iter()
                .map(|column| of(column).map(height))
                .collect(),
            limit: Some((height(limit), format!("{limit:.0}°C"))),
            memory: None,
            scale: "20 to 110°C".into(),
        }
    })
    .collect()
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, part: Part) {
    let mood = mood(app, Page::Now(part));
    let scene = Scene::live(&app.model, app.cursor, area.width);
    app.column = scene.axis.step as i64;
    app.scroll(Vec::new(), 1);
    let rows = figure_rows(area, false);
    let high = Head::height(rows);
    sky(
        buf,
        Rect {
            height: high,
            ..area
        },
        lit(mood),
        mix(GROUND, mood, 0.12),
    );
    // Beside the work of each card stands its memory.
    let wide = if part == Part::Graphics && area.width >= 80 {
        area.width * 3 / 5
    } else {
        area.width
    };
    let own = Scene::live(&app.model, app.cursor, wide);
    let beside = Scene::live(
        &app.model,
        app.cursor,
        area.width.saturating_sub(wide + 1).max(1),
    );
    let bands = if part == Part::Graphics {
        cards(app, &own, &beside, mood)
    } else {
        sensors(app, &scene, mood)
    };
    let head = head(app, &scene, part);
    let spots = head.draw(buf, area, rows, mood);
    back(app, buf, spots.title, spots.end, mood);

    // With one band or two, there is room for what keeps the machine warm.
    let left = area.height - high;
    let needs = bands.len() as u16 * 13 + 1;
    let list = if left > needs + 12 && part == Part::Heat {
        (left - needs).min(left / 2)
    } else if part == Part::Heat && left > bands.len() as u16 * 5 + 12 {
        left - bands.len() as u16 * 5 - 1
    } else {
        0
    };
    let rest = Rect {
        y: area.y + high,
        height: left - list,
        ..area
    };
    lanes(app, buf, rest, (&own, &beside), &bands, mood);
    if list > 0 {
        let area = Rect {
            y: rest.bottom(),
            height: list,
            ..area
        };
        stage::programs(app, buf, area, &scene, Part::Heat, mood);
    }
}

/// The way back from another time.
fn back(app: &mut App, buf: &mut Buffer, at: (u16, u16), end: u16, mood: Rgb) {
    let Some(text) = then(app) else { return };
    let word = "esc back to now";
    let x = end.saturating_sub(width(word) + 2);
    if x > at.0 {
        let spot = button(buf, x, at.1, word, false, mood);
        app.hit(spot, Hit::Key(KeyCode::Esc));
        if at.0 + width(&text) + 2 < x {
            right_bold(buf, x - 2, at.1, &text, key_color(mood));
        }
    }
}

fn head(app: &App, scene: &Scene, part: Part) -> Head {
    let now = &app.model.now;
    let mut facts: Vec<Fact> = Vec::new();
    if part == Part::Heat {
        let label = hottest(app).map_or(String::new(), |one| one.0);
        let at = app.model.sensors.iter().position(|sensor| *sensor == label);
        let heat_of = |column: &crate::model::Column| {
            at.and_then(|at| column.heats.get(at).copied().flatten())
        };
        let heat = heat_of(&scene.here).unwrap_or(0.0);
        let limit = hottest(app).map_or(95.0, |one| one.2);
        let mood = match heat {
            heat if heat >= limit - 3.0 => "Too hot",
            heat if heat >= 75.0 => "Hot",
            heat if heat >= 55.0 => "Warm",
            _ => "Cool",
        };
        let (name, note) = sensor(&label);
        facts.push(fact("hottest", name));
        facts.push(fact("limit", format!("{limit:.0}°C")));
        let most = scene.highest(|column| heat_of(column).unwrap_or(0.0));
        facts.push(fact("highest in 4 minutes", format!("{most:.0}°C")));
        if let Some(watts) = scene.here.vitals.watts {
            facts.push(fact("power", format!("{watts:.0} W")));
        }
        return Head {
            number: format!("{heat:.0}"),
            unit: "°C",
            title: "Heat".into(),
            about: note,
            says: vec![(format!("{mood}."), HIGH)],
            facts,
        };
    }
    let cards = &scene.here.cards;
    let busiest = cards.iter().map(|card| card[0]).fold(0.0, f64::max);
    let mood = match busiest {
        busy if busy > 90.0 => "At its limit",
        busy if busy > 40.0 => "Busy",
        busy if busy > 5.0 => "Working",
        _ => "Calm",
    };
    let sum = |of: &dyn Fn(&Gpu) -> Option<u64>| now.gpus.iter().filter_map(of).sum::<u64>() as f64;
    let total = sum(&|gpu| gpu.memory_total);
    if total > 0.0 {
        let used = sum(&|gpu| gpu.memory_used);
        facts.push(fact(
            "memory",
            format!("{} of {}", bytes(used), bytes(total)),
        ));
    }
    let watts: f32 = now.gpus.iter().filter_map(|gpu| gpu.watts).sum();
    if watts > 0.0 {
        facts.push(fact("power", format!("{watts:.0} W")));
    }
    if let Some(heat) = now
        .gpus
        .iter()
        .filter_map(|gpu| gpu.celsius)
        .reduce(f32::max)
    {
        facts.push(hot("hottest", heat.into()));
    }
    let asleep = now.gpus.iter().filter(|gpu| gpu.asleep).count();
    if asleep > 0 {
        facts.push(fact("asleep", asleep.to_string()));
    }
    let is_one = now.gpus.len() == 1;
    let says = if is_one {
        format!("{mood}.")
    } else {
        format!("{mood}. This is the busiest one of them.")
    };
    Head {
        number: format!("{busiest:.0}"),
        unit: "%",
        title: "Graphics".into(),
        about: count(now.gpus.len(), "card", "cards"),
        says: vec![(says, HIGH)],
        facts,
    }
}

/// The bands below each other, with one time for all of them.
fn lanes(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    scenes: (&Scene, &Scene),
    bands: &[Band],
    mood: Rgb,
) {
    let (scene, beside) = scenes;
    let number = (bands.len() as u16).max(1);
    let room = area.height.saturating_sub(1);
    // The first sensor is the one of the processor, and tells the most. Cards are all the same.
    let first = if app.page == Page::Now(Part::Heat) && number > 1 {
        2
    } else {
        1
    };
    let each = (room / (number + first - 1)).max(2);
    let fits = (room / each).min(number);
    // What is left over goes to the first one, so that no hole stays.
    let more = room - each * fits;
    let mut y = area.y;
    let own = Rect {
        width: scene.axis.width,
        ..area
    };
    let other = Rect {
        x: own.right() + 1,
        width: beside.axis.width,
        ..area
    };
    let is_split = other.right() <= area.right();
    for (n, band) in bands.iter().take(fits.into()).enumerate() {
        let high = each + if n == 0 { more } else { 0 };
        let spot = Rect {
            y,
            height: high,
            ..own
        };
        y += high;
        lane(buf, spot, scene, band, mood, is_split);
        let below = |spot: Rect| Rect {
            y: spot.y + 1,
            height: high - 1,
            ..spot
        };
        app.live_graph(below(spot), &scene.axis);
        if is_split {
            let spot = Rect {
                x: other.x,
                width: other.width,
                ..spot
            };
            memory(buf, spot, beside, band, mood);
            app.live_graph(below(spot), &beside.axis);
        }
    }
    let flag = app.cursor.map(to_seconds);
    land::times(
        buf,
        Rect {
            y,
            height: 1,
            ..own
        },
        &scene.axis,
        flag.as_deref(),
        mood,
    );
    if is_split {
        land::times(
            buf,
            Rect {
                y,
                height: 1,
                ..other
            },
            &beside.axis,
            None,
            mood,
        );
    }
}

/// How full the memory of a card is, beside its work.
fn memory(buf: &mut Buffer, spot: Rect, scene: &Scene, band: &Band, mood: Rgb) {
    let title = Rect { height: 1, ..spot };
    fill(buf, title, mix(GROUND, mood, 0.13));
    let graph = Rect {
        y: spot.y + 1,
        height: spot.height - 1,
        ..spot
    };
    fill(buf, graph, mix(GROUND, mood, 0.06));
    land::marks(buf, graph, &scene.axis);
    let (x, end) = (spot.x + 2, spot.right() - 2);
    let next = put(buf, x, spot.y, 8, "memory", DIM) + 2;
    let Some(memory) = &band.memory else {
        put(buf, next, spot.y, end - next, "not known", DIM);
        return;
    };
    put(buf, next, spot.y, end - next, &memory.text, TEXT);
    right_bold(
        buf,
        end,
        spot.y,
        &format!("{:.0}%", memory.full * 100.0),
        HIGH,
    );
    land::plain(
        buf,
        graph,
        memory.values.iter().copied(),
        mix(mood, HIGH, 0.35),
    );
    if graph.height >= 3 {
        over(buf, x, graph.y, &memory.total, false);
    }
}

fn lane(buf: &mut Buffer, spot: Rect, scene: &Scene, band: &Band, mood: Rgb, has_memory: bool) {
    let title = Rect { height: 1, ..spot };
    fill(buf, title, mix(GROUND, mood, 0.13));
    let (x, end) = (spot.x + 2, spot.right() - 2);
    let y = spot.y;
    let next = bold(buf, x, y, 30, &band.name, HIGH) + 2;
    let next = put(buf, next, y, 26, &band.note, DIM) + 2;
    // Numbers stand in columns of their own, so that the bands can be compared.
    let mut at = end;
    right_bold(
        buf,
        at,
        y,
        &band.number,
        if band.color == mood { HIGH } else { band.color },
    );
    at = at.saturating_sub(8);
    for (text, color) in &band.facts {
        if at < next + width(text) {
            break;
        }
        right(buf, at, y, text, *color);
        at = at.saturating_sub(width(text).max(5) + 3);
    }
    // Without a graph of its own, the memory is a line.
    if let Some(Memory { full, text, .. }) = band.memory.as_ref().filter(|_| !has_memory) {
        let words = format!("memory {text}");
        let line = at.saturating_sub(next + width(&words) + 3).min(24);
        if at > next + width(&words) {
            right(buf, at, y, &words, TEXT);
            if line > 5 {
                meter(
                    buf,
                    at - width(&words) - 1 - line,
                    y,
                    line,
                    *full,
                    band.color,
                );
            }
        }
    }
    let graph = Rect {
        y: y + 1,
        height: spot.height - 1,
        ..spot
    };
    fill(buf, graph, mix(GROUND, mood, 0.06));
    land::marks(buf, graph, &scene.axis);
    land::plain(buf, graph, band.values.iter().copied(), band.color);
    if let Some((height, text)) = &band.limit
        && graph.height >= 3
    {
        let row = (height * f64::from(graph.height)) as u16;
        let y = graph.bottom() - 1 - row.min(graph.height - 1);
        for x in graph.left()..graph.right() {
            if buf.cell((x, y)).is_some_and(|cell| cell.symbol() == " ") {
                sign(buf, x, y, "╌", FAINT);
            }
        }
        over(buf, x, y, &format!("limit {text}"), false);
    } else if graph.height >= 3 {
        over(buf, x, graph.y, &band.scale, false);
    }
}

/// The charge of the batteries: now, in the last day, and what takes it.
pub fn batteries(app: &mut App, buf: &mut Buffer, area: Rect) {
    let mood = mood(app, Page::Now(Part::Battery));
    let rows = figure_rows(area, false);
    let high = Head::height(rows);
    let all = app.model.now.batteries.clone();
    let Some(first) = all.first() else {
        app.scroll(Vec::new(), 1);
        put(
            buf,
            area.x + 2,
            area.y + 1,
            area.width - 4,
            "There is no battery any more.",
            TEXT,
        );
        return;
    };
    let (state, is_low) = battery(first);
    let color = if is_low { WARN } else { mood };
    let left = area.height - high;
    let now = app.model.now.time;
    let mut history = app.extra().history.iter();
    let series = history.find(|one| one.metric == "battery.percent" && one.points.len() > 1);
    let series = series.cloned();
    // Without records there is only one bar, which needs few rows.
    let graph = match series {
        Some(_) => left - (left / 2).min(app.model.programs.len() as u16 * 2 + 2),
        None => (left / 3).clamp(4, 8),
    };
    let sky_area = Rect {
        height: high + graph,
        ..area
    };
    sky(buf, sky_area, lit(mood), mix(GROUND, mood, 0.04));
    let mut facts = vec![fact("state", first.state.clone())];
    if let Some(watts) = first.watts.filter(|watts| *watts > 0.0) {
        facts.push(fact("power", format!("{watts:.1} W")));
    }
    for (n, other) in all.iter().enumerate().skip(1) {
        facts.push(fact(
            &format!("battery {}", n + 1),
            format!("{:.0}%", other.percent),
        ));
    }
    let head = Head {
        number: format!("{:.0}", first.percent),
        unit: "%",
        title: "Battery".into(),
        about: String::new(),
        says: vec![(format!("{state}."), if is_low { WARN } else { HIGH })],
        facts,
    };
    head.draw(buf, area, rows, mood);

    let area_of = Rect {
        y: area.y + high,
        height: graph - 1,
        ..area
    };
    let row = Rect {
        y: area_of.bottom(),
        height: 1,
        ..area
    };
    if let Some(series) = series {
        let from = now - DAY;
        let axis = Axis::new(from, DAY as f64 / f64::from(area.width), area.width);
        land::marks(buf, area_of, &axis);
        let slots = slots(&series.points, from, now, area.width);
        let values = slots.iter().map(|slot| slot.map(|slot| slot.0 / 100.0));
        land::plain(buf, area_of, values, color);
        land::times(buf, row, &axis, None, mood);
        over(buf, area.x + 2, area_of.y, "100%", false);
    } else {
        // Without records there is only this moment, as a vessel that lies on its side.
        let bar = Rect {
            x: area.x + 2,
            width: area.width - 4,
            y: area_of.y + 1,
            height: area_of.height.saturating_sub(2).max(1),
        };
        fill(buf, bar, mix(GROUND, mood, 0.14));
        let part = f64::from(first.percent) / 100.0;
        let full = Rect {
            width: share(bar.width, part),
            ..bar
        };
        fill(buf, full, mix(color, GROUND, 0.3));
        let text = format!("{:.0}% now", first.percent);
        over(buf, bar.x + 2, bar.y + bar.height / 2, &text, true);
        fill(buf, row, mix(GROUND, mood, 0.13));
        let text = "Only the agent remembers how it was before.";
        put(buf, row.x + 2, row.y, row.width - 4, text, DIM);
    }
    let rest = Rect {
        y: row.bottom(),
        height: area.bottom() - row.bottom(),
        ..area
    };
    fill(buf, rest, GROUND);
    let scene = Scene::live(&app.model, app.cursor, area.width);
    app.column = scene.axis.step as i64;
    if rest.height > 2 {
        stage::programs(app, buf, rest, &scene, Part::Heat, mood);
    }
}
