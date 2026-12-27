//! Containers are boxes in a yard. A full one runs, an empty one is stopped.

use kit::Container;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::graph::{self, Axis, Live, amount, icon, shade, short};
use crate::model::{Use, What};
use crate::paint::{HIGH, bold, fill, mix, put, right, width};
use crate::shell::Size;
use crate::table::{self, Column, Line, Table};
use crate::tile::{Tone, across, below, beside, down, facts, inner, ring, surface};
use crate::words::{bytes, count, percent};

/// Those that run first.
fn sorted(app: &App) -> Vec<(usize, Container)> {
    let all = app.model.now.containers.iter().cloned();
    let mut all: Vec<(usize, Container)> = all.enumerate().collect();
    all.sort_by_key(|(_, one)| (!one.running, one.name.to_lowercase()));
    all
}

/// What it uses. Without rights to see its processes, what the container says about itself.
fn used(app: &App, one: &Container) -> Option<Use> {
    let group = app.model.by_name(&one.name);
    if let Some(row) = group.and_then(|id| app.model.row(id)) {
        return Some(row.now);
    }
    let memory = one.memory?;
    let mut used = Use::default();
    used[0] = f64::from(one.cpu.unwrap_or(0.0)) / app.model.cores.max(1) as f64;
    used[1] = memory as f64;
    Some(used)
}

/// One box: its name, and with more rows also where it comes from and how long it runs.
fn one_box(app: &App, buf: &mut Buffer, area: Rect, tone: Tone, one: &Container) {
    let group = app.model.by_name(&one.name);
    let color = group.map_or(tone.main, |id| shade(&app.model, id));
    let ground = match one.running {
        true => mix(tone.top, color, 0.26),
        // On the page they lie on the ground, and not on a tile.
        false if app.here.page == Page::Home => tone.well(),
        false => tone.bottom,
    };
    fill(buf, area, ground);
    let ink = if one.running { HIGH } else { tone.dim() };
    let mut x = area.x;
    if let Some(id) = group.filter(|_| one.running) {
        icon(buf, x, area.y, &app.model, id);
        x += 3;
    }
    let numbers = match used(app, one).filter(|_| one.running) {
        Some(used) if area.width >= 34 => format!("{}  {}", percent(used[0]), bytes(used[1])),
        Some(used) => bytes(used[1]),
        None if one.running => String::new(),
        None => "stopped".into(),
    };
    let end = area.right() - 1;
    let long = width(&numbers);
    let has_room = area.width >= 16 + long / 2;
    if has_room {
        right(buf, end, area.y, &numbers, ink);
    }
    let room = end.saturating_sub(x + 2 + if has_room { long } else { 0 });
    bold(buf, x + 1, area.y, room, &one.name, ink);
    if area.height >= 3 {
        let room = area.width - 2;
        put(buf, area.x + 1, area.y + 1, room, &one.image, tone.light);
        put(buf, area.x + 1, area.y + 2, room, &one.status, tone.dim());
    }
}

/// The boxes in rows, so that they all have the same size.
fn yard(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, wide: u16, tall: u16, gap: u16) {
    let all = sorted(app);
    let columns = (area.width / wide).max(1);
    let places = across(area, 1, &vec![1; usize::from(columns)]);
    let rows = ((area.height + gap) / (tall + gap)).max(1);
    let fits = usize::from(columns * rows);
    for (n, (at, one)) in all.iter().take(fits).enumerate() {
        let place = Rect {
            y: area.y + (n as u16 / columns) * (tall + gap),
            height: tall,
            ..places[n % places.len()]
        };
        one_box(app, buf, place, tone, one);
        if let Some(id) = app.group_of(Pick::Container(*at)) {
            app.hit(place, Hit::Look(Pick::Group(id)));
        }
    }
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Containers);
    let all = &app.model.now.containers;
    let run = all.iter().filter(|one| one.running).count();
    let text = match (all.len(), run) {
        (0, _) => "none here".into(),
        (all, run) if all == run || area.width < 20 => format!("{run} run"),
        (all, run) => format!("{run} run, {} stopped", all - run),
    };
    put(buf, area.x, area.y + 1, area.width, &text, tone.light);
    let rest = below(area, if area.height >= 6 { 3 } else { 2 });
    if rest.height > 0 {
        yard(
            app,
            buf,
            rest,
            tone,
            17.min(area.width),
            1,
            u16::from(rest.height >= 5),
        );
    }
}

const COLUMNS: [Column; 2] = [
    Column {
        head: "state",
        width: 18,
        is_right: false,
        from: 78,
    },
    Column {
        head: "image",
        width: 0,
        is_right: false,
        from: 130,
    },
];

/// The least rows of a card with graphs.
const CARD: u16 = 7;

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Containers);
    let mut all = sorted(app);
    if all.is_empty() {
        let text = "No container is here, or you are not allowed to see them. On Linux, that is \
                    what the group “docker” is for.";
        return crate::shell::missing(buf, body, tone, "No containers", &[text]);
    }
    all.retain(|(_, one)| app.is_wanted(&[&one.name, &one.image, &one.status]));
    let run = all.iter().filter(|one| one.1.running).count() as u16;
    let columns = (body.width / 36).max(1);
    let rows = (all.len() as u16 - run).div_ceil(columns);
    let gap = size.gap().1;
    let low = rows * (3 + gap);
    if size == Size::Tiny || run == 0 || run * (CARD + gap) + low > body.height + gap {
        return in_table(app, buf, body, tone, size, &all);
    }
    let picks: Vec<Pick> = all.iter().map(|one| Pick::Container(one.0)).collect();
    app.scroll(picks, all.len());
    let (own, others) = all.split_at(usize::from(run));
    let high = Rect {
        height: (body.height - low).min(run * (18 + gap)),
        ..body
    };
    let cards = down(high, gap, &vec![1; own.len()]);
    // All graphs have the same scale, so that one can compare them.
    let live = Live::new(
        &app.model,
        graph::room(graphs(inner(cards[0], size))[0]).width,
    );
    let highest = [What::Cpu, What::Memory].map(|what| {
        let ids = own.iter().filter_map(|one| app.model.by_name(&one.1.name));
        let all = ids.flat_map(|id| graph::of_group(&live.columns, what, id));
        graph::most(what, all)
    });
    let full = [graph::step(highest[0]), graph::round_up(highest[1])];
    for (place, (at, one)) in cards.iter().zip(own) {
        card(app, buf, *place, size, one, &live, full);
        app.hit(*place, Hit::Pick(Pick::Container(*at)));
    }
    let places = across(body, 2, &vec![1; usize::from(columns)]);
    for (n, (at, one)) in others.iter().enumerate() {
        let place = Rect {
            y: high.bottom() + gap + n as u16 / columns * (3 + gap),
            height: 3,
            ..places[n % places.len()]
        };
        one_box(app, buf, place, tone, one);
        app.hit(place, Hit::Pick(Pick::Container(*at)));
    }
    if let Some(Pick::Container(at)) = app.here.picked {
        let is_it = |hit: &&(Rect, Hit)| hit.1 == Hit::Pick(Pick::Container(at));
        if let Some((place, _)) = app.hits.iter().find(is_it) {
            ring(buf, *place);
        }
    }
}

/// The places of both graphs on a card.
fn graphs(area: Rect) -> Vec<Rect> {
    let side = beside(area, 30, 2).1;
    // Equally wide, because they share their columns.
    let side = Rect {
        width: side.width & !1,
        ..side
    };
    across(side, 2, &[1, 1])
}

/// A container that runs, in the color that it has in all graphs.
fn card(
    app: &App,
    buf: &mut Buffer,
    place: Rect,
    size: Size,
    one: &Container,
    live: &Live,
    full: [f64; 2],
) {
    let group = app.model.by_name(&one.name);
    let own = group.filter(|id| app.model.groups[*id].hue.is_some());
    let tone = own.map_or(Tone::of(Page::Containers), |id| {
        Tone::from(shade(&app.model, id))
    });
    surface(buf, place, tone);
    let area = inner(place, size);
    let (left, _) = beside(area, 30, 2);
    let mut x = left.x;
    if let Some(id) = group {
        icon(buf, x, left.y, &app.model, id);
        x += 4;
    }
    bold(
        buf,
        x,
        left.y,
        left.right().saturating_sub(x),
        &one.name,
        HIGH,
    );
    put(buf, left.x, left.y + 1, left.width, &one.status, tone.light);
    let mut all = Vec::new();
    let mut say = |word: &str, value: String| all.push((word.to_owned(), value, HIGH));
    if let Some(used) = used(app, one) {
        say("processor", percent(used[0]));
        say("memory", bytes(used[1]));
        say("disk", amount(What::Disk, What::Disk.of(&used)));
        if app.has_agent() {
            say("network", amount(What::Network, What::Network.of(&used)));
        }
    }
    let row = group.and_then(|id| app.model.row(id));
    if let Some(row) = row {
        say("processes", row.pids.len().to_string());
    }
    let is_high = left.height >= all.len() as u16 + 4;
    if is_high {
        put(buf, left.x, left.y + 2, left.width, &one.image, tone.dim());
    }
    facts(buf, below(left, if is_high { 4 } else { 2 }), tone, &all);
    let words = [(What::Cpu, "cpu"), (What::Memory, "memory")];
    for ((place, (what, word)), full) in graphs(area).into_iter().zip(words).zip(full) {
        let values = group.map(|id| graph::of_group(&live.columns, what, id));
        let parts = values.iter().flatten().map(|value| Some(value / full));
        let graph = graph::room(place);
        let piles = graph::hill(tone, graph.height, parts);
        graph::draw(buf, graph, tone, &piles);
        let (top, middle) = (amount(what, full), amount(what, full / 2.0));
        Axis::live(tone, live, short(&top), short(&middle)).draw(buf, graph);
        put(buf, place.x, place.y, 10, word, tone.light);
    }
}

/// Many containers, or little room.
fn in_table(
    app: &mut App,
    buf: &mut Buffer,
    body: Rect,
    tone: Tone,
    size: Size,
    all: &[(usize, Container)],
) {
    surface(buf, body, tone);
    let line = |(at, one): &(usize, Container)| {
        let group = app.model.by_name(&one.name);
        let row = group.and_then(|id| app.model.row(id));
        let mut line = Line::new(Pick::Container(*at), group, &one.name);
        line.used = used(app, one).filter(|_| one.running);
        line.pids = row.map(|row| row.pids.clone()).unwrap_or_default();
        let ink = (!one.running).then(|| tone.dim());
        line.cells = vec![(one.status.clone(), ink), (one.image.clone(), ink)];
        line
    };
    let word = count(all.len(), "container", "containers");
    let table = Table {
        word: &word,
        names: 30,
        lines: all.iter().map(line).collect(),
        columns: &COLUMNS,
        more: Vec::new(),
        empty: "No container has this name.",
    };
    table::draw(app, buf, inner(body, size), tone, table);
}
