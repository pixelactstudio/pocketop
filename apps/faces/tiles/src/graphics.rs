//! Every graphics card has two light sliders: how busy it is, and how full its memory is.

use kit::Gpu;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Page};
use crate::draft::columns;
use crate::graph::{self, Axis, Live};
use crate::paint::{HIGH, Rgb, bold, center, put, words};
use crate::shell::Size;
use crate::tile::{Tone, above, across, below, beside, down, facts, inner, section, surface};
use crate::words::{bytes, percent};

fn full(card: &Gpu) -> Option<f64> {
    let total = card.memory_total.filter(|total| *total > 0)?;
    Some(card.memory_used? as f64 / total as f64)
}

/// A slider that is lit from its foot up to this part.
fn slider(buf: &mut Buffer, area: Rect, part: Option<f64>, color: Rgb, empty: Rgb) {
    let whole = f64::from(area.height) * 8.0;
    let dark = (whole * (1.0 - part.unwrap_or(0.0).clamp(0.0, 1.0))).round() as u16;
    columns(buf, area, |_, y| {
        Some(if y >= dark { color } else { empty })
    });
}

/// Two sliders for one card with their percents, and its number below them.
fn card(buf: &mut Buffer, area: Rect, tone: Tone, at: usize, card: &Gpu, wide: u16) {
    let tall = above(area, area.height.saturating_sub(2));
    let parts = [
        (card.usage.map(|usage| f64::from(usage) / 100.0), tone.main),
        (full(card), tone.second()),
    ];
    for (n, (part, color)) in parts.into_iter().enumerate() {
        let place = Rect {
            x: area.x + n as u16 * (wide + 1),
            width: wide,
            ..tall
        };
        slider(buf, place, part, color, tone.empty());
        let text = part.map_or("–".into(), |part| format!("{:.0}%", part * 100.0));
        let text = if text == "100%" && wide < 4 {
            "100".into()
        } else {
            text
        };
        center(buf, place.x, tall.bottom(), wide.max(3), &text, HIGH);
    }
    let text = if card.asleep {
        "asleep".into()
    } else {
        format!("card {}", at + 1)
    };
    center(
        buf,
        area.x,
        tall.bottom() + 1,
        2 * wide + 1,
        &text,
        tone.dim(),
    );
}

/// What all cards do together.
fn about(app: &App) -> Vec<(String, String, Rgb)> {
    let cards = &app.model.now.gpus;
    let sum = |of: fn(&Gpu) -> Option<u64>| cards.iter().filter_map(of).sum::<u64>() as f64;
    let mut all = Vec::new();
    let mut say = |word: &str, value: String| all.push((word.to_owned(), value, HIGH));
    if let Some(busy) = mean(cards) {
        say("busy", percent(busy));
    }
    let total = sum(|card| card.memory_total);
    if total > 0.0 {
        let used = sum(|card| card.memory_used);
        say("memory", format!("{} of {}", bytes(used), bytes(total)));
    }
    let watts: Vec<f32> = cards.iter().filter_map(|card| card.watts).collect();
    if !watts.is_empty() {
        say("power", format!("{:.0} W", watts.iter().sum::<f32>()));
    }
    let hottest = cards
        .iter()
        .filter_map(|card| card.celsius)
        .reduce(f32::max);
    if let Some(heat) = hottest {
        say(
            if cards.len() > 1 { "hottest" } else { "heat" },
            format!("{heat:.0}°"),
        );
    }
    all
}

fn mean(cards: &[Gpu]) -> Option<f64> {
    let known: Vec<f32> = cards.iter().filter_map(|card| card.usage).collect();
    let sum: f32 = known.iter().sum();
    (!known.is_empty()).then(|| f64::from(sum) / known.len() as f64)
}

/// How busy the cards were, on average or only one of them.
fn over_time(app: &App, buf: &mut Buffer, graph: Rect, tone: Tone, only: Option<usize>) -> Live {
    let live = Live::new(&app.model, graph.width);
    let part = |column: &crate::model::Column| {
        let own: Vec<f32> = match only {
            Some(at) => column
                .cards
                .get(at)
                .map(|card| card.0)
                .into_iter()
                .collect(),
            None => column.cards.iter().map(|card| card.0).collect(),
        };
        let sum: f32 = own.iter().sum();
        (!own.is_empty()).then(|| f64::from(sum) / own.len() as f64 / 100.0)
    };
    let piles = graph::hill(tone, graph.height, live.columns.iter().map(part));
    graph::draw(buf, graph, tone, &piles);
    live
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Graphics);
    let cards = app.model.now.gpus.clone();
    let busy = mean(&cards).map_or("–".into(), percent);
    if area.height < 8 {
        if area.width < 20 {
            put(buf, area.x, area.y + 1, area.width, &busy, HIGH);
            return;
        }
        // One bar for each card, as many as there is room for.
        let x = bold(buf, area.x + 10, area.y, 6, &busy, HIGH) + 1;
        put(
            buf,
            x,
            area.y,
            area.right().saturating_sub(x + 2),
            "busy",
            tone.dim(),
        );
        for (y, (at, card)) in (area.y + 1..area.bottom()).zip(cards.iter().enumerate()) {
            put(buf, area.x, y, 2, &(at + 1).to_string(), tone.dim());
            let busy = f64::from(card.usage.unwrap_or(0.0));
            let long = area.width.saturating_sub(14);
            graph::bar(
                buf,
                area.x + 2,
                y,
                long,
                busy / 100.0,
                tone.main,
                tone.empty(),
            );
            let x = area.x + 2 + long;
            crate::paint::right(buf, x + 5, y, &percent(busy), HIGH);
            let heat = card
                .celsius
                .map_or(String::new(), |heat| format!("{heat:.0}°"));
            crate::paint::right(buf, area.right(), y, &heat, tone.light);
        }
        return;
    }
    words(
        buf,
        area.x + 10,
        area.y,
        area.right() - 2,
        &[
            ("■ ", tone.main),
            ("busy  ", tone.dim()),
            ("■ ", tone.second()),
            ("memory", tone.dim()),
        ],
    );
    let count = cards.len().min(6) as u16;
    let wide = if count <= 2 { 5 } else { 3 };
    let each = 2 * wide + 3;
    let (left, side) = beside(below(area, 2), each * count, 1);
    for (at, one) in cards.iter().take(usize::from(count)).enumerate() {
        let place = Rect {
            x: left.x + at as u16 * each,
            width: each,
            ..left
        };
        card(buf, place, tone, at, one, wide);
    }
    if side.width < 14 {
        return;
    }
    let all = about(app);
    let rows = all.len() as u16;
    let graph = above(side, side.height.saturating_sub(rows + 1));
    if graph.height >= 3 {
        let live = over_time(app, buf, graph, tone, None);
        let text = format!("last {}", live.long());
        put(buf, graph.x, graph.y - 1, graph.width, &text, tone.dim());
    }
    facts(
        buf,
        below(side, side.height.saturating_sub(rows)),
        tone,
        &all,
    );
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Graphics);
    let cards = app.model.now.gpus.clone();
    if cards.is_empty() {
        let text = "This machine has no graphics card that says how it is.";
        return crate::shell::missing(buf, body, tone, "No graphics card", &[text]);
    }
    let gap = size.gap().1;
    let count = cards.len() as u16;
    let high = match size {
        Size::Full => 20,
        Size::Small => 14,
        Size::Tiny => 9,
    };
    let rows = down(body, gap, &[high, body.height.saturating_sub(high + gap)]);
    surface(buf, rows[0], tone);
    let area = inner(rows[0], size);
    let (left, right) = beside(area, if size == Size::Full { 30 } else { 24 }, 4);
    section(buf, left, tone, "All together", "");
    facts(buf, below(left, 1 + gap), tone, &about(app));
    let each = (right.width / count).clamp(9, 48);
    let wide = (each.saturating_sub(4) / 2).clamp(3, 12);
    let legend = [
        ("■ ", tone.main),
        ("how busy   ", tone.light),
        ("■ ", tone.second()),
        ("how full its memory is", tone.light),
    ];
    words(buf, right.x, right.y, right.right(), &legend);
    let sliders = below(right, 1 + gap);
    for (at, one) in cards.iter().enumerate() {
        let place = Rect {
            x: right.x + at as u16 * each,
            width: each,
            ..sliders
        };
        if place.right() <= right.right() {
            card(buf, place, tone, at, one, wide);
        }
    }

    // Below, every card has its own graph, as wide as possible.
    let least = if size == Size::Tiny { 3 } else { 6 };
    let lines = |columns: &u16| count.div_ceil(*columns);
    let fits = |columns: &u16| lines(columns) * (least + gap) <= rows[1].height + gap;
    let columns = (1..=3).find(fits).unwrap_or(3);
    let lines = lines(&columns)
        .min((rows[1].height + gap) / (least + gap))
        .max(1);
    let places = down(rows[1], gap, &vec![1; usize::from(lines)]);
    let places = places
        .into_iter()
        .flat_map(|line| across(line, 2, &vec![1; usize::from(columns)]));
    for (place, (at, one)) in places.zip(cards.iter().enumerate()) {
        closely(app, buf, place, size, at, one);
    }
}

fn closely(app: &App, buf: &mut Buffer, place: Rect, size: Size, at: usize, card: &Gpu) {
    let tone = Tone::of(Page::Graphics);
    surface(buf, place, tone);
    let area = inner(place, size);
    let (left, right) = beside(area, 26, 2);
    section(buf, left, tone, &format!("{}  {}", at + 1, card.name), "");
    let mut all: Vec<(String, String, Rgb)> = Vec::new();
    let mut say = |word: &str, value: Option<String>| {
        all.extend(value.map(|value| (word.to_owned(), value, HIGH)));
    };
    say("busy", card.usage.map(|usage| percent(f64::from(usage))));
    let memory = card.memory_used.zip(card.memory_total);
    say(
        "memory",
        memory.map(|(used, total)| format!("{} of {}", bytes(used as f64), bytes(total as f64))),
    );
    say("heat", card.celsius.map(|heat| format!("{heat:.0}°")));
    say("power", card.watts.map(|watts| format!("{watts:.0} W")));
    facts(buf, below(left, 1), tone, &all);
    let graph = graph::room(right);
    if graph.height > 0 {
        let live = over_time(app, buf, graph, tone, Some(at));
        Axis::live(tone, &live, "100%".into(), "50%".into()).draw(buf, graph);
    }
}
