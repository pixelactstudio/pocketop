//! The memory is a tank. The water stands as high as programs fill it, and its surface is the level of
//! the last minutes.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::draft::{columns, digits};
use crate::graph::{self, Axis, Live};
use crate::model::What;
use crate::paint::{HIGH, REST, Rgb, bold, ground_of, hue, ink_on, mix, put, right, width};
use crate::programs;
use crate::shell::Size;
use crate::tile::{Tone, above, below, beside, down, facts, inside, section, surface};
use crate::words::bytes;

/// Fills an area with water, from its left edge to its right one.
fn water(app: &App, buf: &mut Buffer, tank: Rect, tone: Tone) -> Option<Live> {
    let memory = app.model.now.memory.as_ref()?;
    let total = memory.total.max(1) as f64;
    let live = Live::new(&app.model, tank.width);
    let whole = tank.height * 8;
    let high = |used: f64| (used / total * f64::from(whole)).round() as u16;
    let level: Vec<u16> = live.columns.iter().map(|one| high(one.total[1])).collect();
    // Files that the system keeps there until a program needs the room.
    let kept = memory.cached.map_or(0, |cached| high(cached as f64));
    let (surface, deep) = (tone.main, mix(tone.main, tone.bottom, 0.66));
    let shallow = mix(tone.main, tone.bottom, 0.42);
    let foam = mix(tone.top, tone.main, 0.2);
    columns(buf, tank, |x, y| {
        let up = whole - y;
        let level = level[usize::from(x)];
        if level == 0 || up > level + kept {
            None
        } else if up > level {
            Some(foam)
        } else if up + 2 > level {
            Some(surface)
        } else {
            // One color for each row, so that no cell needs more than two.
            let depth = f64::from((level - up) / 8 * 8) / f64::from(whole);
            Some(mix(shallow, deep, depth * 3.0))
        }
    });
    Some(live)
}

/// How much it holds at some heights, along the right edge.
fn scale(app: &App, buf: &mut Buffer, tank: Rect, tone: Tone) {
    let total = app
        .model
        .now
        .memory
        .as_ref()
        .map_or(0, |memory| memory.total) as f64;
    let marks: &[u16] = if tank.height >= 16 { &[3, 2, 1] } else { &[2] };
    for quarter in marks {
        let y = tank.bottom() - (tank.height * quarter + 2) / 4;
        let text = format!("{} ▁", bytes(total * f64::from(*quarter) / 4.0));
        right(buf, tank.right() - 1, y, &text, tone.light);
    }
}

fn about(app: &App) -> Vec<(String, String, Rgb)> {
    let Some(memory) = &app.model.now.memory else {
        return Vec::new();
    };
    let amount = |n: u64| bytes(n as f64);
    let mut all = vec![
        (
            "used".to_owned(),
            format!("{} of {}", amount(memory.used), amount(memory.total)),
            HIGH,
        ),
        (
            "free".to_owned(),
            amount(memory.total.saturating_sub(memory.used)),
            HIGH,
        ),
    ];
    if let Some(cached) = memory.cached {
        all.push(("file cache".into(), amount(cached), HIGH));
    }
    if memory.swap_total > 0 {
        let swap = format!(
            "{} of {}",
            amount(memory.swap_used),
            amount(memory.swap_total)
        );
        all.push(("swap".into(), swap, HIGH));
    }
    all
}

fn number(app: &App) -> String {
    let memory = app.model.now.memory.as_ref();
    memory.map_or("–".into(), |memory| {
        format!(
            "{:.0}",
            memory.used as f64 / memory.total.max(1) as f64 * 100.0
        )
    })
}

/// `place` is the whole tile, which is the tank.
pub fn tile(app: &mut App, buf: &mut Buffer, place: Rect, area: Rect) {
    let tone = Tone::of(Page::Memory);
    let live = water(app, buf, place, tone);
    let text = number(app);
    if area.height < 6 || area.width < 38 {
        let x = area.x + 11;
        bold(buf, x, area.y, 5, &format!("{text}%"), HIGH);
        facts(buf, below(area, 1), tone, &about(app));
        return;
    }
    scale(app, buf, place, tone);
    // The scale stands at the right.
    let words = Rect {
        width: area.width.saturating_sub(8),
        ..area
    };
    if area.height >= 20 {
        let end = digits(buf, area.x, area.y + 2, 4, &text, HIGH);
        bold(buf, end + 1, area.y + 5, 1, "%", HIGH);
        let y = facts(buf, below(words, 7), tone, &about(app));
        let list = below(words, y + 1 - area.y);
        section(buf, list, tone, "Who has it", "");
        let list = above(below(list, 1), list.height.saturating_sub(3));
        for (spot, id) in graph::who(buf, list, &app.model, What::Memory, tone) {
            app.hit(spot, Hit::Look(Pick::Group(id)));
        }
    } else {
        let end = digits(buf, area.x, area.y + 1, 3, &text, HIGH);
        bold(buf, end + 1, area.y + 3, 1, "%", HIGH);
        let (_, side) = beside(words, end + 4 - area.x, 0);
        facts(buf, above(below(side, 1), 4), tone, &about(app));
        let list = above(below(words, 6), area.height.saturating_sub(7));
        for (spot, id) in graph::who(buf, list, &app.model, What::Memory, tone) {
            app.hit(spot, Hit::Look(Pick::Group(id)));
        }
    }
    if let Some(live) = live {
        times(buf, area, &live, tone);
    }
}

/// What the surface of the water means, in the last row.
fn times(buf: &mut Buffer, area: Rect, live: &Live, tone: Tone) {
    let y = area.bottom() - 1;
    let text = format!("level, last {}", live.long());
    put(buf, area.x, y, area.width, &text, tone.light);
    right(buf, area.right(), y, "now", tone.light);
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Memory);
    let rows = match size {
        Size::Full => down(body, 1, &[38, 31]),
        Size::Small => down(body, 1, &[24, 21]),
        Size::Tiny => down(body, 0, &[12, 10]),
    };
    surface(buf, rows[0], tone);
    let area = inside(rows[0]);
    let wide = if size == Size::Full { 34 } else { 22 };
    let (left, right) = beside(area, wide, 3);
    let text = number(app);
    let tall = match area.height {
        20.. => 7,
        11.. => 4,
        _ => 3,
    };
    let end = digits(buf, left.x, left.y, tall, &text, HIGH);
    bold(buf, end + 1, left.y + tall - 1, 1, "%", HIGH);
    let y = facts(buf, below(left, tall + 1), tone, &about(app));
    let legend = below(left, y + 1 - left.y);
    if legend.height >= 3 {
        section(buf, legend, tone, "What is in it", "");
        for (spot, id) in graph::who(buf, below(legend, 1), &app.model, What::Memory, tone) {
            app.hit(spot, Hit::Look(Pick::Group(id)));
        }
    }

    // The same tank, now with a layer for each program.
    section(buf, right, tone, "The tank", "each layer is a program");
    let graph = graph::room(below(right, 1));
    let live = Live::new(&app.model, graph.width);
    let piles = graph::stacked(&app.model, What::Memory, &live, graph.height);
    graph::draw(buf, graph, tone, &piles);
    let total = graph::full(&app.model, What::Memory, 0.0);
    Axis::live(tone, &live, bytes(total), bytes(total / 2.0)).draw(buf, graph);
    names(app, buf, graph, &live);
    app.hit(graph, Hit::Live(live.from, live.step));

    programs::list(app, buf, rows[1], tone);
}

/// The name of each layer that is high enough for one, at the right edge of the graph.
fn names(app: &App, buf: &mut Buffer, graph: Rect, live: &Live) {
    let model = &app.model;
    let Some(last) = live.columns.last() else {
        return;
    };
    let full = graph::full(model, What::Memory, 0.0);
    let heavy = graph::heavy(model, What::Memory, live, full, graph.height);
    let Some(heavy) = heavy.last() else { return };
    let pile = graph::pile(model, What::Memory, full, last, heavy);
    for color in pile.into_iter().map(|layer| layer.0) {
        let owner = model.groups.iter().find(|group| hue(group.hue) == color);
        let name = owner
            .filter(|group| group.hue.is_some())
            .map(|group| &*group.name);
        let name = name.unwrap_or(if color == REST {
            "all others"
        } else {
            "the system itself"
        });
        let start = graph.right().saturating_sub(width(name) + 1).max(graph.x);
        // Only where nothing but this layer is behind all of its letters.
        let is_free = |y: &u16| {
            let mut spots = (start..graph.right()).map(|x| (x, *y));
            spots.all(|(x, y)| ground_of(buf, x, y) == color && buf[(x, y)].symbol() == " ")
        };
        let rows: Vec<u16> = (graph.y..graph.bottom()).filter(is_free).collect();
        if let Some(y) = rows.get(rows.len() / 2) {
            bold(buf, start, *y, 30, name, ink_on(color));
        }
    }
}
