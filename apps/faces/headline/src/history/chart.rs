//! One reading of the past: its graph, its numbers, and who made it.

use kit::clock::{DAY, HOUR};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::Reading;
use super::picture::{Picture, Slot};
use crate::app::App;
use crate::graph::{Pile, crest, piles, rule, steady_bars, steady_mirror};
use crate::live::{self, Layers, height};
use crate::model::{Column, Gid, Use, What, add, count};
use crate::paint::{
    BAD, CURSOR, DIM, GROUND, HIGH, IN, OUT, PEAK, REST, Rgb, SYSTEM, TEXT, VOID, WORK, bold, fill,
    ground, hue, put, right, width,
};
use crate::words::{self, bytes, percent, rate, split_bytes};

/// Words of time in the row `words` over a graph, the lines below them, and the cursor.
pub fn axis(app: &App, buf: &mut Buffer, words: Option<u16>, graph: Rect, picture: &Picture) {
    let past = &app.history.past;
    let last = if past.follows() { "now" } else { "" };
    // The flag of the cursor lies over the words of the axis.
    let flag = picture.cursor.zip(past.cursor).map(|(column, time)| {
        let text = match picture.to - picture.from {
            long if long <= 6 * HOUR => words::hms(time),
            long if long <= DAY + HOUR => words::hm(time),
            _ => format!("{} {}", words::day(time), words::hm(time)),
        };
        let long = width(&text) + 2;
        let end = graph.right().saturating_sub(long).max(graph.x);
        let x = (graph.x + column as u16).saturating_sub(long / 2);
        (x.clamp(graph.x, end), long, text)
    });
    let is_free = |x: u16, long: u16| {
        let flag = flag.as_ref();
        flag.is_none_or(|(from, wide, _)| x + long < *from || x > from + wide)
    };
    let step = picture.live.step;
    for (time, text) in words::ticks(picture.from, picture.to, step * 10) {
        let x = graph.x + ((time - picture.from) / step) as u16;
        if x >= graph.right() {
            continue;
        }
        rule(buf, x, graph);
        let long = width(&text);
        let has_room = x + long + width(last) + 1 < graph.right() && is_free(x, long);
        if let Some(y) = words.filter(|_| has_room) {
            put(buf, x, y, long, &text, DIM);
        }
    }
    if let Some(y) = words.filter(|_| is_free(graph.right().saturating_sub(3), 3)) {
        right(buf, graph.right(), y, last, TEXT);
    }
    if let Some(column) = picture.cursor {
        let x = graph.x + column as u16;
        ground(
            buf,
            Rect {
                x,
                width: 1,
                ..graph
            },
            CURSOR,
        );
    }
    if let (Some(y), Some((x, long, text))) = (words, flag) {
        fill(buf, Rect::new(x, y, long, 1), HIGH);
        bold(buf, x + 1, y, long, &text, GROUND);
    }
}

/// In few rows a layer is about as high as one step, and small changes would look like a
/// checkerboard. So each one takes its share from the columns around it. The height stays exact.
fn calm(all: &[Pile], around: usize) -> Vec<Pile> {
    let one = |at: usize| -> Pile {
        let near = &all[at.saturating_sub(around)..(at + around + 1).min(all.len())];
        let usual = |color: Rgb| {
            let own = near.iter().flatten().filter(|layer| layer.0 == color);
            own.map(|layer| layer.1).sum::<f64>()
        };
        let sum: f64 = all[at].iter().map(|layer| usual(layer.0)).sum();
        let tall: f64 = all[at].iter().map(|layer| layer.1).sum();
        let part = |color| usual(color) / sum.max(1e-9) * tall;
        all[at]
            .iter()
            .map(|layer| (layer.0, part(layer.0)))
            .collect()
    };
    (0..all.len()).map(one).collect()
}

/// The highest values around each column, so that the line is calm and one can follow it.
fn highest(slots: &[Slot], part: impl Fn(f64) -> f64) -> Vec<Option<f64>> {
    let around = |at: usize| {
        let near = &slots[at.saturating_sub(2)..(at + 3).min(slots.len())];
        near.iter().flatten().map(|slot| slot.1).fold(0.0, f64::max)
    };
    let one = |at: usize| slots[at].map(|_| part(around(at)));
    (0..slots.len()).map(one).collect()
}

/// The colored part is the average. The thin line above it is the highest value. Returns the top of the
/// scale. At most `most` programs have a color of their own.
pub fn graph(
    app: &App,
    buf: &mut Buffer,
    area: Rect,
    picture: &Picture,
    reading: Reading,
    most: usize,
) -> f64 {
    let (known, full) = match reading {
        Reading::Of(what @ (What::Cpu | What::Memory)) => {
            programs(app, buf, area, picture, what, most)
        }
        Reading::Of(what) => {
            let (up, down) = if what == What::Disk {
                (&picture.read, &picture.written)
            } else {
                (&picture.down, &picture.up)
            };
            let all = up.iter().chain(down).flatten().map(|slot| slot.1);
            let full = live::full(&app.model, what, all.fold(0.0, f64::max));
            let part = |slot: &Slot| slot.map_or(0.0, |slot| height(what, slot.0, full));
            let both = up.iter().zip(down);
            let both: Vec<(f64, f64)> = both.map(|(a, b)| (part(a), part(b))).collect();
            steady_mirror(buf, area, &both);
            let half = area.height / 2;
            let top = Rect {
                height: half,
                ..area
            };
            let bottom = Rect {
                y: area.y + half,
                height: area.height - half,
                ..area
            };
            let line = |slots| highest(slots, |value| height(what, value, full));
            crest(buf, top, &line(up), PEAK, false);
            crest(buf, bottom, &line(down), PEAK, true);
            (up, full)
        }
        Reading::Heat | Reading::Cards | Reading::Battery => {
            let slots = match reading {
                Reading::Heat => &picture.heat,
                Reading::Cards => &picture.cards,
                _ => &picture.battery,
            };
            let part = |slot: &Slot| slot.map_or(0.0, |slot| slot.0 / 100.0);
            let all: Vec<f64> = slots.iter().map(part).collect();
            steady_bars(buf, area, &all, &WORK);
            if reading != Reading::Battery {
                let line = highest(slots, |value| (value / 100.0).clamp(0.0, 1.0));
                crest(buf, area, &line, PEAK, false);
            }
            (slots, 100.0)
        }
    };
    // Without records there is no surface.
    if !app.history.past.window.series.is_empty() {
        for (x, _) in (area.x..area.right())
            .zip(known)
            .filter(|(_, slot)| slot.is_none())
        {
            fill(
                buf,
                Rect {
                    x,
                    width: 1,
                    ..area
                },
                VOID,
            );
        }
    }
    full
}

fn programs<'a>(
    app: &App,
    buf: &mut Buffer,
    area: Rect,
    picture: &'a Picture,
    what: What,
    most: usize,
) -> (&'a Vec<Slot>, f64) {
    let slots = if what == What::Cpu {
        &picture.cpu
    } else {
        &picture.memory
    };
    let layers = Layers {
        model: &app.model,
        what,
        full: live::full(&app.model, what, 0.0),
        lit: app.lit(),
        rows: area.height,
    };
    let full = layers.full;
    let heavy = live::heavy(&app.model, what, &picture.live, full, area.height, most);
    let one = |(at, slot): (usize, &Slot)| {
        let Some((average, _)) = *slot else {
            return Pile::new();
        };
        let column = &picture.live.columns[at];
        if column.is_known && average > 0.0 {
            layers.pile(column, &heavy[at])
        } else {
            vec![(REST, height(what, average, full))]
        }
    };
    let mut all: Vec<Pile> = slots.iter().enumerate().map(one).collect();
    // Two dates in a column make a week jump up and down, although every week is the same.
    let around = match (area.height, picture.live.step) {
        (0..14, _) => 4,
        (_, step) if step > 12 * HOUR => 2,
        _ => 0,
    };
    if around > 0 {
        all = calm(&all, around);
    }
    piles(buf, area, &all);
    crest(
        buf,
        area,
        &highest(slots, |value| height(what, value, full)),
        PEAK,
        false,
    );
    (slots, full)
}

/// Title, number, and more numbers of a reading, at the cursor or over the whole time.
pub struct Said {
    pub title: &'static str,
    pub number: String,
    pub unit: String,
    pub more: Vec<(&'static str, String, Rgb)>,
}

pub fn said(app: &App, picture: &Picture, reading: Reading) -> Said {
    let is_whole = picture.cursor.is_none();
    let mut more: Vec<(&'static str, String, Rgb)> = Vec::new();
    let mut say = |word, value: Option<String>, color| {
        more.extend(value.map(|value| (word, value, color)));
    };
    let number = |slot: Slot| slot.map_or("–".into(), |slot| format!("{:.0}", slot.0));
    let degrees = |slot: Slot| {
        let one = |slot: (f64, f64)| if is_whole { slot.1 } else { slot.0 };
        slot.map(|slot| format!("{:.0}°", one(slot)))
    };
    let (title, number, unit) = match reading {
        Reading::Of(What::Cpu) => {
            let value = picture.read(&picture.cpu);
            let load = picture.read(&picture.load);
            say("highest", value.map(|value| percent(value.1)), HIGH);
            say("load", load.map(|load| format!("{:.1}", load.0)), HIGH);
            let word = if is_whole { "hottest" } else { "heat" };
            say(word, degrees(picture.read(&picture.heat)), HIGH);
            ("PROCESSOR", number(value), "%".into())
        }
        Reading::Of(What::Memory) => {
            let value = picture.read(&picture.memory);
            let part = live::full(&app.model, What::Memory, 0.0) / 100.0;
            let swap = picture.read(&picture.swap);
            say("highest", value.map(|value| percent(value.1 / part)), HIGH);
            say("used", value.map(|value| bytes(value.0)), HIGH);
            say("swap", swap.map(|swap| percent(swap.0)), HIGH);
            let value = value.map(|value| (value.0 / part, 0.0));
            ("MEMORY", number(value), "%".into())
        }
        Reading::Of(what) => {
            let is_disk = what == What::Disk;
            let (title, words, slots) = if is_disk {
                (
                    "DISK",
                    ["▲ read", "▼ written"],
                    [&picture.read, &picture.written],
                )
            } else {
                ("NETWORK", ["▲ down", "▼ up"], [&picture.down, &picture.up])
            };
            let [up, down] = slots.map(|slots| picture.read(slots));
            let highest = up.zip(down).map(|(up, down)| rate(up.1.max(down.1)));
            say(words[0], up.map(|value| rate(value.0)), IN[2]);
            say(words[1], down.map(|value| rate(value.0)), OUT[2]);
            say("highest", highest, HIGH);
            if let Some((mount, slots)) = picture.space.as_ref().filter(|_| is_disk) {
                let full = picture.read(slots);
                let full = full.map(|full| if is_whole { full.1 } else { full.0 });
                let is_bad = full.is_some_and(|full| full >= 90.0);
                let text = full.map(|full| format!("{full:.0}% {mount}"));
                say("fullest", text, if is_bad { BAD } else { HIGH });
            }
            let (number, unit) = match up.zip(down) {
                Some((up, down)) => split_bytes(up.0 + down.0),
                None => ("–".into(), ""),
            };
            (title, number, format!("{unit}/s"))
        }
        Reading::Heat => {
            let value = picture.read(&picture.heat);
            say(
                "hottest",
                value.map(|value| format!("{:.0}°", value.1)),
                HIGH,
            );
            ("TEMPERATURE", number(value), "°".into())
        }
        Reading::Cards => {
            let value = picture.read(&picture.cards);
            say(
                "highest",
                value.map(|value| percent(value.1.min(100.0))),
                HIGH,
            );
            ("GRAPHICS", number(value), "%".into())
        }
        Reading::Battery => {
            let known = picture.battery.iter().flatten().map(|slot| slot.0);
            let lowest = known.reduce(f64::min).filter(|_| is_whole);
            say("lowest", lowest.map(percent), HIGH);
            (
                "BATTERY",
                number(picture.read(&picture.battery)),
                "%".into(),
            )
        }
    };
    let is_known = number != "–";
    Said {
        title,
        number,
        unit: if is_known { unit } else { String::new() },
        more,
    }
}

/// The two words of the scale: its top, and what stands in the middle.
pub fn scale(reading: Reading, full: f64) -> (String, String) {
    match reading {
        Reading::Of(What::Cpu) => ("100%".into(), "25%".into()),
        Reading::Of(What::Memory) => (bytes(full), bytes(full / 2.0)),
        Reading::Of(_) => (bytes(full), "0".into()),
        Reading::Heat => ("100°".into(), "50°".into()),
        Reading::Cards | Reading::Battery => ("100%".into(), "50%".into()),
    }
}

/// Which color is whom, and how much it is of the machine, at the cursor or on average. As many
/// programs as the graph has.
pub fn legend(app: &App, buf: &mut Buffer, area: Rect, picture: &Picture, what: What, most: usize) {
    if area.height < 3 {
        return;
    }
    let columns: Vec<&Column> = match picture.cursor {
        Some(at) => vec![&picture.live.columns[at]],
        None => {
            let all = picture.live.columns.iter();
            all.filter(|column| column.seconds > 0 && column.is_known)
                .collect()
        }
    };
    let n = columns.len().max(1) as f64;
    let (mut sums, mut total): (Vec<(Gid, Use)>, Use) = (Vec::new(), Use::default());
    for column in &columns {
        add(&mut total, &column.total, 1.0 / n);
        for (id, used) in &column.groups {
            count(&mut sums, *id, &used.map(|used| used / n));
        }
    }
    let all: f64 = sums.iter().map(|sum| what.of(&sum.1)).sum();
    let groups = &app.model.groups;
    let mut own: Vec<(&str, Rgb, f64)> = sums
        .iter()
        .filter(|sum| groups[sum.0].hue.is_some())
        .map(|(id, used)| (&*groups[*id].name, hue(groups[*id].hue), what.of(used)))
        .collect();
    own.sort_by(|a, b| b.2.total_cmp(&a.2));
    own.truncate(most.min(usize::from(area.height) - 2));
    let others = all - own.iter().map(|one| one.2).sum::<f64>();
    own.push(("others", REST, others));
    own.push(("system", SYSTEM, (what.of(&total) - all).max(0.0)));
    for (y, (name, color, value)) in (area.y..).zip(own) {
        put(buf, area.x, y, 1, "█", color);
        put(buf, area.x + 2, y, area.width.saturating_sub(8), name, TEXT);
        let text = match what {
            What::Memory => bytes(value),
            _ => percent(value),
        };
        right(buf, area.right(), y, &text, HIGH);
    }
}
