//! The panel of a resource, live and in the past: on the left what it is and who has it, in the middle
//! what it did, and on the right the readings.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::grid::Grid;
use crate::layers::{self, What};
use crate::model::{Column, Part, is_of_processor};
use crate::paint::*;
use crate::piles::{Stand, name_layer, piles};
use crate::scene::Scene;
use crate::words::{bytes, fit, per_second, short, split_bytes, width, wrap};

/// From here on a drive is nearly full, and a processor too hot.
const FULL_FROM: f64 = 0.9;
const HOT_FROM: f64 = 90.0;

/// A reading: a word, its value, and the color of the value.
struct Fact {
    word: String,
    value: String,
    color: Rgb,
    /// The color that it has in the graph.
    mark: Option<Rgb>,
}

fn fact(word: &str, value: String) -> Fact {
    Fact {
        word: word.into(),
        value,
        color: HIGH,
        mark: None,
    }
}

/// How full a drive is, and the color for it.
pub fn fullness(part: f64) -> (String, Rgb) {
    let color = if part >= FULL_FROM { BAD } else { HIGH };
    (format!("{:.0}%", part * 100.0), color)
}

pub fn draw(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    grid: Grid,
    scene: &Scene,
    what: What,
    has_times: bool,
) {
    let top = u16::from(has_times);
    let graph = grid.graph(Rect {
        y: area.y + top,
        height: area.height.saturating_sub(top),
        ..area
    });
    let one = app.chosen(what);
    let part = |column: &Column| -> Part {
        let all = if what == What::Disk {
            &column.drives
        } else {
            &column.adapters
        };
        one.and_then(|at| all.get(at)).copied().unwrap_or_default()
    };
    let total = |column: &Column| match one {
        Some(_) => part(column).flow.iter().sum(),
        None => what.of(&column.total),
    };
    let peak = |column: &Column| match one {
        Some(_) => part(column)
            .peak
            .iter()
            .copied()
            .fold(total(column), f64::max),
        None => what.peak(column),
    };
    let highest = scene.highest(peak);
    let full = what.full(&app.model, highest);
    // Nobody knows which programs used one drive, and without the agent also not who used the network.
    let is_unknown = what == What::Network && !scene.is_past && !app.model.knows_network();
    let is_plain = one.is_some() || is_unknown;

    let lit = app.lit();
    let all = if one.is_some() {
        layers::both_ways(what, scene, full, part)
    } else if is_plain {
        layers::both_ways(what, scene, full, |column| {
            let ways = what.fields();
            Part {
                flow: [column.total[ways[0]], column.total[ways[1]]],
                ..Part::default()
            }
        })
    } else {
        layers::layers(&app.model, what, scene, full, graph.height, lit)
    };
    scene.axis.lines(buf, graph);
    let stand = Stand {
        fades: !scene.is_past,
        is_picked: lit.is_some() && !is_plain,
        ..Stand::default()
    };
    let ends = piles(buf, graph, &all, stand);
    let who = if is_plain {
        Vec::new()
    } else {
        layers::who(&app.model, what, scene)
    };
    // The dull colors are named where they are, when they are a large part.
    if lit.is_none() {
        for (color, text, value) in who.iter().rev().take(2) {
            if [OTHER, SYSTEM].contains(color) && *value > what.of(&scene.here.total) * 0.25 {
                name_layer(buf, graph, &ends, *color, text);
            }
        }
    }
    scene.axis.cursor(buf, graph);
    if has_times {
        let flag = app.flag();
        scene.axis.times(buf, grid.chart, area.y, flag.as_deref());
    }
    scale(buf, grid, graph, what, full);
    let hit = if scene.is_past {
        Hit::Chart
    } else {
        Hit::Live(scene.axis.from, scene.axis.step as i64)
    };
    app.hit(graph, hit);

    let amount = scene.here.is_there.then(|| total(&scene.here));
    head(
        app,
        buf,
        area,
        grid,
        what,
        amount.map(|amount| amount / full),
        amount,
    );
    let is_slim = grid.left < 14;
    let rows = if is_slim { 0 } else { graph.height };
    let mut facts = facts(app, scene, what, one, highest, is_plain, rows);
    let readings = Rect {
        x: grid.right,
        y: graph.y,
        width: grid.end - grid.right,
        height: graph.height,
    };
    // Beside a slim number there is no room for names. Such a panel stands over a list that has them all.
    if is_slim {
        for fact in &mut facts {
            match fact.word.as_str() {
                "temperature" => fact.word = "heat".into(),
                "file cache" => fact.word = "cache".into(),
                _ => {}
            }
        }
        say(buf, readings, &facts);
        return;
    }
    say(buf, readings, &facts);
    // One row of air under the large number, when there is room.
    let from = if area.height > 9 { 5 } else { 4 };
    let below = Rect {
        x: grid.x,
        y: area.y + from,
        width: grid.left,
        height: area.height.saturating_sub(from),
    };
    match one {
        None if is_plain => {
            let text = "by program: only with the agent";
            for (y, line) in (below.top()..below.bottom()).zip(wrap(text, below.width)) {
                put(buf, below.x, y, below.width, &line, DIM);
            }
        }
        None => layers::names(buf, below, &who, what),
        Some(at) if what == What::Disk => about_drive(app, buf, below, scene, at),
        Some(at) => about_adapter(app, buf, below, at),
    }
}

/// The words of the scale, left of a graph.
pub fn scale(buf: &mut Buffer, grid: Grid, graph: Rect, what: What, full: f64) {
    if grid.chart < grid.x + grid.left + 3 {
        return;
    }
    let edge = grid.chart - 1;
    right(buf, edge, graph.y, &what.scale(full), DIM);
    if graph.height >= 6 {
        let part = if what == What::Memory { 0.5 } else { 0.25 };
        let y = graph.y + graph.height / 2;
        right(buf, edge, y, &what.scale(full * part), DIM);
    }
}

/// Title and large number: what it is, and how much of it. For a drive or an adapter also which one.
fn head(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    grid: Grid,
    what: What,
    part: Option<f64>,
    amount: Option<f64>,
) {
    let after = bold(buf, grid.x, area.y, grid.left, what.title(), HIGH);
    if matches!(what, What::Disk | What::Network) && grid.left >= 14 {
        let room = (grid.x + grid.left).saturating_sub(after + 1);
        switch(app, buf, after + 1, area.y, room, what);
    }
    let (number, unit) = match (what, amount) {
        (_, None) => ("-".into(), String::new()),
        (What::Cpu | What::Memory, _) => {
            let part = part.unwrap_or(0.0) * 100.0;
            (format!("{part:.0}"), "%".into())
        }
        (_, Some(amount)) => {
            let (number, unit) = split_bytes(amount);
            (number, format!("{unit}/s"))
        }
    };
    large(buf, area, grid, &number, &unit);
}

/// The large number under a title. In a low panel it is not large.
pub fn large(buf: &mut Buffer, area: Rect, grid: Grid, number: &str, unit: &str) {
    if area.height >= 4 {
        let x = figures(buf, grid.x, area.y + 1, number, HIGH);
        put(buf, x, area.y + 3, 5, unit, TEXT);
    } else if area.height >= 2 {
        let x = bold(buf, grid.x, area.y + 1, 6, number, HIGH);
        put(buf, x, area.y + 1, 5, unit, HIGH);
    } else {
        right_bold(
            buf,
            grid.x + grid.left,
            area.y,
            &format!("{number}{unit}"),
            HIGH,
        );
    }
}

/// Which drive or adapter it is. Its two arrows and its name can be pressed.
fn switch(app: &mut App, buf: &mut Buffer, x: u16, y: u16, room: u16, what: What) {
    let name = app.chosen_name(what);
    let is_long = width(&name) + 4 > room;
    // In a narrow panel the first word says enough: all.
    let name = match app.chosen(what) {
        None if is_long => "all".into(),
        _ if is_long => end_of_path(&name, room.saturating_sub(4)),
        _ => name,
    };
    let spot = Rect::new(x, y, width(&name) + 4, 1);
    fill(buf, spot, LIT);
    dot(buf, spot.x, y, "‹", TEXT);
    bold(buf, spot.x + 2, y, spot.width, &name, HIGH);
    dot(buf, spot.right() - 1, y, "›", TEXT);
    let by = |by: i32| match what {
        What::Disk => Hit::Drive(by),
        _ => Hit::Adapter(by),
    };
    app.hit(spot, by(1));
    app.hit(Rect { width: 2, ..spot }, by(-1));
}

/// `/srv/data/bulk` as `…/bulk`: the end of a path says which one it is.
pub fn end_of_path(path: &str, room: u16) -> String {
    if width(path) <= room {
        return path.into();
    }
    let last = path.rsplit('/').next().unwrap_or(path);
    fit(&format!("…/{last}"), room).into_owned()
}

fn say(buf: &mut Buffer, area: Rect, facts: &[Fact]) {
    for (y, one) in (area.top()..area.bottom()).zip(facts) {
        let mut x = area.x;
        if let Some(color) = one.mark {
            dot(buf, x, y, "■", color);
            x += 2;
        }
        said(buf, x, area.right(), y, &one.word, &one.value, one.color);
    }
}

fn facts(
    app: &App,
    scene: &Scene,
    what: What,
    one: Option<usize>,
    highest: f64,
    is_plain: bool,
    rows: u16,
) -> Vec<Fact> {
    let most = scene
        .here
        .is_there
        .then(|| fact("highest", what.amount(highest)));
    match what {
        What::Cpu => of_processor(app, scene, most, rows > 9),
        What::Memory => of_memory(app, scene, most),
        _ => of_flow(app, scene, what, one, most, is_plain),
    }
}

fn of_processor(app: &App, scene: &Scene, most: Option<Fact>, is_tall: bool) -> Vec<Fact> {
    let vitals = scene.here.vitals;
    let mut facts = Vec::new();
    if let Some(heat) = vitals.heat {
        let color = if heat >= HOT_FROM { BAD } else { HIGH };
        let value = format!("{heat:.0}°C");
        facts.push(Fact {
            color,
            ..fact("temperature", value)
        });
    }
    facts.extend(
        vitals
            .watts
            .map(|watts| fact("power", format!("{watts:.0}W"))),
    );
    facts.extend(vitals.ghz.map(|ghz| fact("clock", format!("{ghz:.1}GHz"))));
    let live = app.model.now.cpu.as_ref().and_then(|cpu| cpu.load);
    if let Some(load) = live.filter(|_| is_tall && !scene.is_past) {
        let words = ["load, 1 min", "load, 5 min", "load, 15 min"];
        let loads = words.into_iter().zip(load);
        facts.extend(loads.map(|(word, load)| fact(word, format!("{load:.1}"))));
    } else {
        facts.extend(vitals.load.map(|load| fact("load", format!("{load:.1}"))));
    }
    facts.extend(most);
    if scene.is_past {
        return facts;
    }
    let mean = scene.average(|column| What::Cpu.of(&column.total));
    facts.push(fact("average", What::Cpu.amount(mean)));
    let model = &app.model;
    facts.push(fact("processes", model.now.processes.len().to_string()));
    // Sensors that sit somewhere else: the hottest one of each device.
    let mut sensors: Vec<_> = model.now.temperatures.iter().collect();
    sensors.retain(|sensor| !is_of_processor(&sensor.label));
    sensors.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
    for sensor in sensors {
        let device = sensor.label.split(' ').next().unwrap_or_default();
        if facts.iter().all(|fact| fact.word != device) {
            let is_hot = sensor.critical.is_some_and(|most| sensor.celsius >= most);
            facts.push(Fact {
                color: if is_hot { BAD } else { HIGH },
                ..fact(device, format!("{:.0}°C", sensor.celsius))
            });
        }
    }
    facts
}

fn of_memory(app: &App, scene: &Scene, most: Option<Fact>) -> Vec<Fact> {
    let (here, vitals) = (&scene.here, scene.here.vitals);
    let mut facts = Vec::new();
    if here.is_there {
        facts.push(fact("used", bytes(What::Memory.of(&here.total))));
    }
    if scene.is_past {
        facts.extend(most);
        facts.extend(vitals.swap.map(|swap| fact("swap", bytes(swap))));
        return facts;
    }
    facts.extend(vitals.free.map(|free| fact("free", bytes(free))));
    facts.extend(vitals.swap.map(|swap| fact("swap", bytes(swap))));
    facts.extend(
        vitals
            .cached
            .map(|cached| fact("file cache", bytes(cached))),
    );
    facts.extend(most);
    let mean = scene.average(|column| What::Memory.of(&column.total));
    facts.push(fact("average", bytes(mean)));
    let whole = app.model.now.memory.as_ref().map(|memory| memory.total);
    facts.extend(whole.map(|whole| fact("in all", bytes(whole as f64))));
    facts
}

fn of_flow(
    app: &App,
    scene: &Scene,
    what: What,
    one: Option<usize>,
    most: Option<Fact>,
    is_plain: bool,
) -> Vec<Fact> {
    let (model, here) = (&app.model, &scene.here);
    let (all, words) = if what == What::Disk {
        (&here.drives, ["read", "written"])
    } else {
        (&here.adapters, ["down", "up"])
    };
    let ways = what.fields();
    let ways = match one {
        Some(at) => all.get(at).copied().unwrap_or_default().flow,
        None => [here.total[ways[0]], here.total[ways[1]]],
    };
    let mut facts: Vec<Fact> = (0..2)
        .map(|n| Fact {
            mark: is_plain.then_some([IN, OUT][n]),
            ..fact(words[n], per_second(ways[n]))
        })
        .collect();
    facts.extend(most);
    if !scene.is_past {
        let mean = scene.average(|column| match one {
            Some(at) if what == What::Disk => flow_of(&column.drives, at),
            Some(at) => flow_of(&column.adapters, at),
            None => what.of(&column.total),
        });
        facts.push(fact("average", per_second(mean)));
    }
    // On the live page every drive has a place of its own, which says how full it is.
    if what == What::Disk && one.is_none() && scene.is_past {
        // The fullest drive first, because that is what one has to know.
        let drives = model.drives.iter().zip(&here.drives);
        let mut full: Vec<_> = drives
            .filter_map(|(name, drive)| Some((name, drive.full?)))
            .collect();
        full.sort_by(|a, b| b.1.total_cmp(&a.1));
        facts.extend(full.iter().map(|(name, part)| {
            let (text, color) = fullness(*part);
            Fact {
                color,
                ..fact(&end_of_path(name, 9), format!("{text} full"))
            }
        }));
    }
    if what == What::Network && !scene.is_past && one.is_none() {
        let real = model.now.networks.iter().filter(|network| network.physical);
        let (down, up) = real.fold((0, 0), |sum, network| {
            (sum.0 + network.down_total, sum.1 + network.up_total)
        });
        facts.push(fact("down in all", bytes(down as f64)));
        facts.push(fact("up in all", bytes(up as f64)));
    }
    facts
}

fn flow_of(all: &[Part], at: usize) -> f64 {
    all.get(at).map_or(0.0, |part| part.flow.iter().sum())
}

fn about_drive(app: &App, buf: &mut Buffer, area: Rect, scene: &Scene, at: usize) {
    let full = scene.here.drives.get(at).and_then(|drive| drive.full);
    let Some(part) = full.filter(|_| area.height > 0) else {
        return;
    };
    let (text, color) = fullness(part);
    let paint = if color == BAD { BAD } else { FULL };
    bar(buf, area.x, area.y, area.width, part, paint);
    let mut lines = vec![("full", text, color)];
    let name = app.model.drives.get(at);
    let disk = app
        .model
        .now
        .disks
        .iter()
        .find(|disk| Some(&disk.mount) == name);
    if let Some(disk) = disk.filter(|_| !scene.is_past) {
        let free = disk.total.saturating_sub(disk.used);
        lines.push(("free", bytes(free as f64), HIGH));
        lines.push(("size", bytes(disk.total as f64), HIGH));
        let busy = disk.busy.map(|busy| format!("{busy:.0}%"));
        lines.extend(busy.map(|busy| ("at work", busy, HIGH)));
    }
    for (y, (word, value, color)) in (area.y + 1..area.bottom()).zip(lines) {
        said(buf, area.x, area.right(), y, word, &value, color);
    }
}

fn about_adapter(app: &App, buf: &mut Buffer, area: Rect, at: usize) {
    let model = &app.model;
    let Some((name, is_real)) = model.adapters.get(at) else {
        return;
    };
    let mut lines = Vec::new();
    if let Some(network) = model.now.networks.iter().find(|one| one.name == *name) {
        lines.push(("down in all", bytes(network.down_total as f64)));
        lines.push(("up in all", bytes(network.up_total as f64)));
        lines.push(("since", short(model.now.uptime_secs as i64)));
    }
    if !is_real {
        lines.push(("virtual", "yes".into()));
    }
    for (y, (word, value)) in (area.top()..area.bottom()).zip(lines) {
        said(buf, area.x, area.right(), y, word, &value, HIGH);
    }
}
