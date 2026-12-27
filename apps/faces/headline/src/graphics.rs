//! Graphics cards: as a card beside the other companions, or as one flat strip.

use kit::Gpu;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::cards::{Entry, List, Said, corner, halves, head, list, parts, wants};
use crate::graph::{bars, piles, track};
use crate::grid::inside;
use crate::lead::facts;
use crate::live::{Live, lines};
use crate::model::Column;
use crate::paint::{BAD, BAR, DIM, HIGH, PANEL, TEXT, WORK, bold, mix, put, right};
use crate::words::{bytes, count};

/// Those that say how busy they are.
pub fn are_known(app: &App) -> bool {
    app.model.now.gpus.iter().any(|card| card.usage.is_some())
}

/// All cards together.
struct All {
    /// Percent on average.
    busy: f32,
    used: u64,
    total: u64,
    watts: Option<f32>,
}

impl All {
    fn of(cards: &[Gpu]) -> Self {
        let watts = cards.iter().filter_map(|card| card.watts);
        let busy: f32 = cards.iter().filter_map(|card| card.usage).sum();
        Self {
            busy: busy / cards.len().max(1) as f32,
            used: cards.iter().filter_map(|card| card.memory_used).sum(),
            total: cards.iter().filter_map(|card| card.memory_total).sum(),
            watts: watts.reduce(|sum, watts| sum + watts),
        }
    }

    fn memory(&self) -> String {
        format!(
            "{} of {}",
            bytes(self.used as f64),
            bytes(self.total as f64)
        )
    }
}

/// How busy all cards are together, and each of them, then the same for their memory.
pub fn graphics(app: &mut App, buf: &mut Buffer, area: Rect) {
    let cards = app.model.now.gpus.clone();
    let all = All::of(&cards);
    let mut said = Vec::new();
    if all.total > 0 {
        said.push(Said::new("memory", all.memory()));
    }
    if let Some(watts) = all.watts {
        said.push(Said::new("power", format!("{watts:.0} W")));
    }
    said.push(match &cards[..] {
        [one] => Said::new("card", short(&one.name)),
        _ => Said::new(
            "shown",
            format!("all {}", count(cards.len(), "card", "cards")),
        ),
    });
    let number = format!("{:.0}", all.busy);
    let rest = head(app, buf, area, "GRAPHICS", None, (&number, "%"), &said);
    let (graph, below) = parts(rest, wants(app));
    let live = Live::new(&app.model, graph.width);
    lines(buf, graph, &live);
    let mean = |column: &Column, of: fn(&(f32, f32)) -> f32| {
        let sum: f32 = column.cards.iter().map(of).sum();
        f64::from(sum) / column.cards.len().max(1) as f64 / 100.0
    };
    let busy = live
        .columns
        .iter()
        .map(|column| mean(column, |card| card.0));
    let busy: Vec<f64> = busy.map(f64::sqrt).collect();
    bars(buf, graph, &busy, &WORK);
    corner(buf, graph, "100%");
    app.hit(graph, Hit::Live(live.from, live.step));

    let named = |n: usize, card: &Gpu| format!("{} {}", n + 1, short(&card.name));
    let entry = |(n, card): (usize, &Gpu)| {
        let state = if card.asleep { "asleep" } else { "–" };
        Entry {
            name: named(n, card),
            bar: Some((
                f64::from(card.usage.unwrap_or(0.0)) / 100.0,
                BAR,
                card.usage
                    .map_or(state.into(), |busy| format!("{busy:.0}%")),
            )),
            values: vec![
                card.watts
                    .map_or("–".into(), |watts| format!("{watts:.0} W")),
                card.celsius
                    .map_or("–".into(), |heat| format!("{heat:.0}°")),
            ],
            is_on: false,
            is_faint: false,
            hit: None,
        }
    };
    let entries: Vec<Entry> = cards.iter().enumerate().map(entry).collect();
    let (first, second) = halves(below, entries.len());
    let own = List {
        title: "card",
        bars: "busy",
        columns: &[("power", 8), ("heat", 6)],
        entries,
        more: "",
    };
    list(app, buf, first, own);

    let entry = |(n, card): (usize, &Gpu)| {
        let (used, total) = card.memory_used.zip(card.memory_total)?;
        let part = used as f64 / total.max(1) as f64;
        let color = if part >= 0.95 {
            mix(BAD, PANEL, 0.4)
        } else {
            BAR
        };
        Some(Entry {
            name: named(n, card),
            bar: Some((part, color, format!("{:.0}%", part * 100.0))),
            values: vec![bytes(used as f64), bytes(total as f64)],
            is_on: false,
            is_faint: false,
            hit: None,
        })
    };
    let entries: Vec<Entry> = cards.iter().enumerate().filter_map(entry).collect();
    let (second, last) = halves(second, entries.len());
    let own = List {
        title: "its memory",
        bars: "full",
        columns: &[("used", 8), ("of", 6)],
        entries,
        more: "",
    };
    list(app, buf, second, own);
    if last.height < 2 {
        return;
    }
    // The rows that are left show how full it was.
    put(buf, last.x, last.y, last.width, "memory, last 4 min", DIM);
    right(buf, last.right(), last.y, &bytes(all.total as f64), DIM);
    let graph = Rect {
        y: last.y + 1,
        height: last.height - 1,
        ..last
    };
    track(buf, graph);
    let full = live
        .columns
        .iter()
        .map(|column| mean(column, |card| card.1));
    let full: Vec<_> = full.map(|part| vec![(BAR, part)]).collect();
    piles(buf, graph, &full);
}

/// `NVIDIA RTX A6000 2` without the maker and the number that the list has anyway.
fn short(card: &str) -> String {
    let words: Vec<&str> = card.split_whitespace().collect();
    let has_number = words
        .last()
        .is_some_and(|word| word.len() == 1 && words.len() > 2);
    let end = words.len() - usize::from(has_number);
    let has_maker = words
        .first()
        .is_some_and(|word| ["NVIDIA", "AMD", "Intel"].contains(word));
    words[usize::from(has_maker).min(end)..end].join(" ")
}

/// Rows of the strip, with its title.
pub fn rows(app: &App) -> u16 {
    1 + (app.model.now.gpus.len() as u16).div_ceil(4).min(2)
}

/// All graphics cards in one flat strip, for windows without room for a fourth card.
pub fn strip(app: &mut App, buf: &mut Buffer, area: Rect) {
    let area = inside(area);
    let cards = &app.model.now.gpus;
    let all = All::of(cards);
    let x = bold(buf, area.x, area.y, 10, "GRAPHICS", HIGH) + 3;
    if let Some(first) = cards.first() {
        let text = match cards.len() {
            1 => short(&first.name),
            n => format!("{n} × {}", short(&first.name)),
        };
        put(buf, x, area.y, 30, &text, DIM);
    }
    let mut parts = vec![("busy", format!("{:.0}%", all.busy), HIGH)];
    if all.total > 0 {
        parts.push(("memory", all.memory(), HIGH));
    }
    parts.extend(
        all.watts
            .map(|watts| ("power", format!("{watts:.0} W"), HIGH)),
    );
    facts(buf, area, x + 32, &parts);

    const NUMBERS: u16 = 16;
    let columns = cards.len().clamp(1, 4) as u16;
    let wide = (area.width + 2) / columns - 2;
    let graph = wide.saturating_sub(NUMBERS);
    let live = Live::new(&app.model, graph);
    for (n, card) in cards.iter().enumerate() {
        let column = n as u16 % columns;
        let x = area.x + (area.width + 2) * column / columns;
        let y = area.y + 1 + n as u16 / columns;
        if y >= area.bottom() {
            break;
        }
        put(buf, x, y, 1, &(n + 1).to_string(), DIM);
        let spot = Rect::new(x + 2, y, graph, 1);
        track(buf, spot);
        let part = |column: &Column| {
            let busy = column.cards.get(n).map_or(0.0, |card| card.0);
            f64::from(busy / 100.0).sqrt() * 0.9
        };
        let all: Vec<f64> = live.columns.iter().map(part).collect();
        bars(buf, spot, &all, &WORK);
        let end = x + wide;
        let busy = match card.usage {
            Some(busy) => format!("{busy:.0}%"),
            None if card.asleep => "off".into(),
            None => "–".into(),
        };
        right(buf, end - 9, y, &busy, HIGH);
        if let Some(used) = card.memory_used {
            right(buf, end - 4, y, &bytes(used as f64), TEXT);
        }
        if let Some(heat) = card.celsius {
            right(buf, end, y, &format!("{heat:.0}°"), TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_have_short_names() {
        assert_eq!(short("NVIDIA RTX A6000 2"), "RTX A6000");
        assert_eq!(short("NVIDIA RTX A6000"), "RTX A6000");
        assert_eq!(short("Intel"), "");
        assert_eq!(short(""), "");
        assert_eq!(short("Radeon 7"), "Radeon 7");
    }
}
