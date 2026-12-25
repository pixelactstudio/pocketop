//! What the page of the past looks like.

use kit::clock::{DAY, HOUR};
use kit::{RANGES, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::picture::{Picture, Slot};
use super::{READING, dates, is_reading, trail};
use crate::app::{App, Hit, Page, Pick};
use crate::draft::digits;
use crate::graph::{self, Axis, Pile, SCALE, amount, icon, mirror, shade};
use crate::model::{Column, Gid, Use, What, add, count};
use crate::paint::{
    BAD, GROUND, HIGH, REST, WARN, bold, fill, ground, mix, put, right, width, wrap,
};
use crate::shell::{Size, choice, no_agent, turner};
use crate::tile::{Tone, below, beside, down, inner, section, surface};
use crate::words::{self, bytes, percent, rate, worked};

/// Cells for the names and numbers before each graph.
const NAMES: u16 = 30;

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::History);
    let graph = inner(body, size).width.saturating_sub(names(size) + SCALE);
    app.history.past.need(usize::from(graph));
    if app.has_agent() {
        app.history.loose.need(&app.api, &app.history.past);
    }
    let gap = size.gap().1;
    // What has arrived stays, also when the rest could not be read.
    let past = &app.history.past;
    if !app.has_agent() || (past.failure.is_some() && past.window.series.is_empty()) {
        return alone(app, buf, body, tone, gap);
    }
    let lanes = lanes(app);
    let (head, first, each) = match size {
        // As many rows as the programs with a color need.
        Size::Full if body.height >= 68 => (11, 18, 5),
        Size::Full => (11, 14, 3),
        Size::Small => (9, 12, 2),
        Size::Tiny => (2, 8, 2),
    };
    let lanes: Vec<Lane> = lanes
        .into_iter()
        .take(if size == Size::Tiny { 3 } else { 6 })
        .collect();
    let middle = lanes.len() as u16 * each;
    let used = head + first + middle + 3 * gap;
    let last = body.height.saturating_sub(used).max(1);
    let rows = down(body, gap, &[head, first, middle, last]);

    surface(buf, rows[0], tone);
    top(
        app,
        buf,
        // The calendar needs all rows of a small window.
        if size == Size::Full {
            inner(rows[0], size)
        } else {
            flat(rows[0], size)
        },
        tone,
        size,
    );
    let picture = Picture::new(app, graph);
    processor(app, buf, rows[1], &picture, size);
    for (place, lane) in down(rows[2], 0, &vec![1; lanes.len()])
        .into_iter()
        .zip(lanes)
    {
        one_lane(app, buf, place, &picture, lane, size);
    }
    if size == Size::Tiny {
        surface(buf, rows[3], tone);
        trail::draw(app, buf, flat(rows[3], size), tone);
        return;
    }
    let (left, right) = beside(rows[3], rows[3].width / 2 - 1, 2);
    surface(buf, left, tone);
    programs(app, buf, inner(left, size), tone, &picture);
    surface(buf, right, tone);
    trail::draw(app, buf, inner(right, size), tone);
}

/// Without free rows above and below.
fn flat(place: Rect, size: Size) -> Rect {
    let own = inner(place, size);
    Rect {
        x: own.x,
        width: own.width,
        ..place
    }
}

fn names(size: Size) -> u16 {
    match size {
        Size::Full => NAMES,
        Size::Small => 24,
        Size::Tiny => 20,
    }
}

/// Without records there is still the log of the system.
fn alone(app: &mut App, buf: &mut Buffer, body: Rect, tone: Tone, gap: u16) {
    let (title, why) = match &app.history.past.failure {
        Some(why) if app.has_agent() => ("The records cannot be read", why.clone()),
        _ => ("No history yet", no_agent(app, "nothing is kept")),
    };
    let more = "With it, this page has a calendar of all that was recorded, what every program used \
                at any time, and everything that happened. The log of the system is there also \
                without it.";
    let rows = down(body, gap, &[9, body.height.saturating_sub(9 + gap).max(1)]);
    crate::shell::missing(buf, rows[0], tone, title, &[&why, more]);
    surface(buf, rows[1], tone);
    trail::draw(app, buf, inner(rows[1], Size::Small), tone);
}

/// The ranges, the way to other times, and the calendar of all that was recorded.
fn top(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, size: Size) {
    let own = app.history.past.range;
    let ranges: Vec<(&str, bool, Hit)> = RANGES
        .iter()
        .enumerate()
        .filter(|(at, _)| app.history.past.fits(*at) || *at + 1 == RANGES.len())
        .map(|(at, range)| (range.0, own == Some(at), Hit::Range(at)))
        .collect();
    let x = choice(app, buf, area.x, area.y, tone, &ranges) + 1;
    let is_wide = size == Size::Full;
    let ways = [
        (
            if is_wide { "[ earlier" } else { "[" },
            false,
            Hit::Shift(-1),
        ),
        (if is_wide { "] later" } else { "]" }, false, Hit::Shift(1)),
        (
            if is_wide { "c calendar" } else { "c" },
            false,
            Hit::Calendar,
        ),
    ];
    let x = choice(app, buf, x, area.y, tone, &ways) + 1;
    // In a small window, the title goes below the buttons.
    let title_row = area.y + u16::from(size == Size::Tiny);
    let start = dates::title(app, buf, area.right(), title_row, tone);
    if !app.history.past.follows() && (x + 7 < start || size == Size::Tiny) {
        choice(app, buf, x, area.y, tone, &[("0 now", false, Hit::Now)]);
    }
    if size == Size::Tiny {
        return;
    }
    let calendar = below(area, 1);
    let wide = dates::draw(app, buf, calendar, tone);
    let (_, side) = beside(calendar, wide + 2, 1);
    if side.width >= 100 {
        let (left, side) = beside(side, 40, 4);
        dates::legend(app, buf, below(left, 1), tone);
        dates::list(app, buf, side, tone);
    } else if side.width >= 24 {
        dates::legend(app, buf, below(side, 1), tone);
    }
}

/// How the processor was used and by whom, which is what one asks first.
fn processor(app: &mut App, buf: &mut Buffer, place: Rect, picture: &Picture, size: Size) {
    let tone = Tone::of(Page::Processor);
    surface(buf, place, tone);
    let area = if size == Size::Full {
        inner(place, size)
    } else {
        flat(place, size)
    };
    let (left, right_side) = beside(area, names(size), 0);
    let value = picture.read(&picture.cpu);
    let text = value.map_or("–".into(), |value| format!("{:.0}", value.0));
    let word = if picture.cursor.is_some() {
        "then"
    } else {
        "on average"
    };
    let mut y = left.y;
    if size == Size::Full {
        put(buf, left.x, y, 20, "Processor", tone.light);
        let end = digits(buf, left.x, y + 1, 4, &text, HIGH);
        bold(buf, end + 1, y + 4, 2, "%", HIGH);
        put(buf, end + 3, y + 4, 12, word, tone.dim());
        if let Some(value) = value {
            let x = put(buf, end + 1, y + 2, 9, "─ highest", tone.dim()) + 1;
            put(buf, x, y + 2, 5, &percent(value.1), HIGH);
        }
        y += 6;
    } else {
        let x = put(buf, left.x, y, 11, "Processor ", tone.light);
        bold(buf, x, y, 6, &format!("{text}%"), HIGH);
        if let Some(value) = value {
            put(buf, left.x, y + 1, 14, "─ highest", tone.dim());
            right(buf, left.right() - 3, y + 1, &percent(value.1), HIGH);
        }
        y += 2;
    }
    let list = Rect {
        y,
        width: left.width.saturating_sub(3),
        height: left.bottom().saturating_sub(y),
        ..left
    };
    let graph = graph::room(right_side);
    let heavy = graph::heavy(&app.model, What::Cpu, &picture.live, 100.0, graph.height);
    let piles: Vec<Pile> = picture
        .cpu
        .iter()
        .zip(picture.live.columns.iter())
        .zip(&heavy)
        .map(|((slot, column), heavy)| match slot {
            Some(_) => graph::pile(&app.model, What::Cpu, 100.0, column, heavy),
            None => Pile::new(),
        })
        .collect();
    graph::draw(buf, graph, tone, &piles);
    peaks(buf, graph, tone, &picture.cpu, 100.0);
    legend(app, buf, list, tone, picture, &heavy);
    let axis = Axis {
        tone,
        from: picture.from,
        step: picture.live.step,
        last: if app.history.past.follows() {
            "now"
        } else {
            ""
        },
        top: "100%".into(),
        middle: "50%".into(),
    };
    axis.draw(buf, graph);
    silence(buf, graph, &picture.cpu, tone);
    cursor(app, buf, graph, picture, true);
    events(app, buf, graph, picture);
    app.hit(graph, Hit::Chart);
    if is_reading(app) {
        let y = graph.y + graph.height / 2;
        crate::paint::center(buf, graph.x, y, graph.width, READING, tone.light);
    }
}

/// A thin line at the highest value of each column. The colored part is the average.
fn peaks(buf: &mut Buffer, graph: Rect, tone: Tone, slots: &[Slot], full: f64) {
    let steps = f64::from(graph.height);
    for (x, slot) in (graph.x..graph.right()).zip(slots) {
        let Some((average, peak)) = slot else {
            continue;
        };
        let row = |value: f64| ((value / full).clamp(0.0, 1.0) * steps) as u16;
        let (low, high) = (row(*average), row(*peak).min(graph.height - 1));
        if high > low {
            let y = graph.bottom() - 1 - high;
            put(buf, x, y, 1, "─", mix(tone.well(), tone.light, 0.5));
        }
    }
}

/// Where nothing was recorded, there is no ground.
fn silence(buf: &mut Buffer, graph: Rect, slots: &[Slot], tone: Tone) {
    if slots.iter().all(Option::is_none) {
        return;
    }
    for (x, slot) in (graph.x..graph.right()).zip(slots) {
        if slot.is_none() {
            let column = Rect {
                x,
                width: 1,
                ..graph
            };
            fill(buf, column, mix(tone.bottom, GROUND, 0.1));
        }
    }
}

/// The moment that one looks at, with its time above the graph.
fn cursor(app: &App, buf: &mut Buffer, graph: Rect, picture: &Picture, has_flag: bool) {
    let past = &app.history.past;
    let Some((column, time)) = picture.cursor.zip(past.cursor) else {
        return;
    };
    let x = graph.x + column as u16;
    for y in graph.y..graph.bottom() {
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_symbol("┃").set_fg(HIGH.into());
        }
    }
    if !has_flag || graph.y == 0 {
        return;
    }
    let text = match picture.to - picture.from {
        long if long <= 6 * HOUR => words::hms(time),
        long if long <= DAY + HOUR => words::hm(time),
        _ => format!("{} {}", words::day(time), words::hm(time)),
    };
    let long = width(&text) + 2;
    let end = graph.right().saturating_sub(long).max(graph.x);
    let start = x.saturating_sub(long / 2).clamp(graph.x, end);
    // No half words of the axis beside it.
    let row = graph.y - 1;
    let is_word = |x: &u16| buf[(*x, row)].symbol() != " ";
    let before = (graph.x..start).rev().take_while(is_word);
    let after = (start + long..graph.right()).take_while(is_word);
    let half: Vec<u16> = before.chain(after).collect();
    for x in half {
        buf[(x, row)].set_symbol(" ");
    }
    fill(buf, Rect::new(start, row, long, 1), HIGH);
    bold(buf, start + 1, row, long, &text, GROUND);
}

/// Trouble in this time, on the upper edge of the graph.
fn events(app: &mut App, buf: &mut Buffer, graph: Rect, picture: &Picture) {
    let past = &app.history.past;
    let mut spots: Vec<(u16, i64, Trouble)> = Vec::new();
    for event in &past.window.events {
        let trouble = event.trouble();
        if trouble == Trouble::None {
            continue;
        }
        if let Some(column) = past.column(event.time, picture.width as u16) {
            spots.push((graph.x + column, event.time, trouble));
        }
    }
    for (x, time, trouble) in spots {
        let ink = if trouble == Trouble::Critical {
            BAD
        } else {
            WARN
        };
        put(buf, x, graph.y, 1, "●", ink);
        app.hit(Rect::new(x, graph.y, 1, 1), Hit::Time(time));
    }
}

/// Which color is whom, and how much it used: at the cursor, or on average.
fn legend(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    tone: Tone,
    picture: &Picture,
    heavy: &[Vec<Gid>],
) {
    let sums = sums(picture);
    let is_seen = |id: &Gid| match picture.cursor {
        Some(at) => heavy[at].contains(id),
        None => heavy.iter().any(|heavy| heavy.contains(id)),
    };
    let mut own: Vec<(Gid, f64)> = sums
        .iter()
        .filter(|sum| is_seen(&sum.0))
        .map(|(id, used)| (*id, used[0]))
        .collect();
    // Whoever has a peak in the graph is in the list, also when it was short.
    own.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total = picture.read(&picture.cpu).map_or(0.0, |value| value.0);
    let fits = usize::from(area.height);
    let rest = total
        - own
            .iter()
            .take(fits.saturating_sub(1))
            .map(|one| one.1)
            .sum::<f64>();
    let mut y = area.y;
    for (id, used) in own.into_iter().take(fits.saturating_sub(1)) {
        icon(buf, area.x, y, &app.model, id);
        let name = app.model.groups[id].name.to_string();
        put(
            buf,
            area.x + 4,
            y,
            area.width.saturating_sub(10),
            &name,
            HIGH,
        );
        right(buf, area.right(), y, &percent(used), tone.light);
        app.hit(
            Rect::new(area.x, y, area.width, 1),
            Hit::Look(Pick::Group(id)),
        );
        y += 1;
    }
    if y < area.bottom() && total > 0.0 {
        put(buf, area.x, y, 3, "▐█▌", REST);
        let word = if picture.is_loading(app) {
            "still reading"
        } else {
            "others"
        };
        put(buf, area.x + 4, y, area.width - 4, word, tone.light);
        right(buf, area.right(), y, &percent(rest.max(0.0)), tone.light);
    }
}

/// What each group used per second, at the cursor or on average over all columns with records.
fn sums(picture: &Picture) -> Vec<(Gid, Use)> {
    let columns: Vec<&Column> = match picture.cursor {
        Some(at) => vec![&picture.live.columns[at]],
        None => {
            let all = picture.live.columns.iter();
            all.filter(|column| column.seconds > 0 && column.is_known)
                .collect()
        }
    };
    let n = columns.len().max(1) as f64;
    let mut sums: Vec<(Gid, Use)> = Vec::new();
    for (id, used) in columns.iter().flat_map(|column| &column.groups) {
        count(&mut sums, *id, &used.map(|used| used / n));
    }
    sums
}

/// The other readings, each on a strip in its own color and on the same axis.
#[derive(Clone, Copy, PartialEq)]
enum Lane {
    Memory,
    Storage,
    Network,
    Heat,
    Graphics,
    Battery,
}

/// Those that this archive has.
fn lanes(app: &App) -> Vec<Lane> {
    let series = &app.history.past.window.series;
    let has = |metric: &str| series.iter().any(|one| one.metric == metric);
    let mut all = vec![Lane::Memory, Lane::Storage, Lane::Network];
    for (lane, metric) in [
        (Lane::Heat, "temperature.celsius"),
        (Lane::Graphics, "gpu.used_percent"),
        (Lane::Battery, "battery.percent"),
    ] {
        if has(metric) {
            all.push(lane);
        }
    }
    all
}

fn one_lane(
    app: &mut App,
    buf: &mut Buffer,
    place: Rect,
    picture: &Picture,
    lane: Lane,
    size: Size,
) {
    let page = match lane {
        Lane::Memory => Page::Memory,
        Lane::Storage => Page::Storage,
        Lane::Network => Page::Network,
        Lane::Heat => Page::Heat,
        Lane::Graphics => Page::Graphics,
        Lane::Battery => Page::Battery,
    };
    let tone = Tone::of(page);
    // Flat, so that the strips are one block.
    fill(buf, place, mix(tone.top, tone.bottom, 0.4));
    let area = flat(place, size);
    let (left, right_side) = beside(area, names(size), 0);
    let graph = Rect {
        x: right_side.x + SCALE,
        width: right_side.width.saturating_sub(SCALE),
        // A free row between the strips, where there is room.
        height: place.height - u16::from(place.height >= 3),
        ..place
    };
    let total = graph::full(&app.model, What::Memory, 0.0);
    let one = |slots: &[Slot], full: f64| -> Vec<Pile> {
        let parts = slots.iter().map(|slot| slot.map(|slot| slot.0 / full));
        graph::hill(tone, graph.height, parts)
    };
    let value = |slots: &[Slot]| picture.read(slots);
    let mut facts: Vec<(&str, String)> = Vec::new();
    let (slots, full, text): (&[Slot], String, String) = match lane {
        Lane::Memory => {
            graph::draw(buf, graph, tone, &one(&picture.memory, total));
            let value = value(&picture.memory);
            facts.extend(value.map(|value| ("highest", bytes(value.1))));
            let text = value.map_or("–".into(), |value| bytes(value.0));
            (&picture.memory, bytes(total), text)
        }
        Lane::Storage | Lane::Network => {
            let (what, a, b) = if lane == Lane::Storage {
                (What::Disk, &picture.read, &picture.written)
            } else {
                (What::Network, &picture.down, &picture.up)
            };
            let highest = a
                .iter()
                .chain(b)
                .flatten()
                .map(|slot| slot.0)
                .fold(0.0, f64::max);
            let full = graph::full(&app.model, what, highest);
            let part = |slot: &Slot| slot.map_or(0.0, |slot| slot.0 / full);
            let both: Vec<(f64, f64)> = a.iter().zip(b).map(|(a, b)| (part(a), part(b))).collect();
            mirror(buf, graph, tone, &both);
            let (a, b) = (value(a), value(b));
            let words = if lane == Lane::Storage {
                ["read", "written"]
            } else {
                ["in", "out"]
            };
            facts.extend(a.map(|value| (words[0], rate(value.0))));
            facts.extend(b.map(|value| (words[1], rate(value.0))));
            let sum = a.zip(b).map(|(a, b)| a.0 + b.0);
            let slots = if lane == Lane::Storage {
                &picture.read
            } else {
                &picture.down
            };
            (slots, bytes(full), sum.map_or("–".into(), rate))
        }
        Lane::Heat | Lane::Graphics | Lane::Battery => {
            let slots = match lane {
                Lane::Heat => &picture.heat,
                Lane::Graphics => &picture.cards,
                _ => &picture.battery,
            };
            graph::draw(buf, graph, tone, &one(slots, 100.0));
            let value = value(slots);
            let unit = if lane == Lane::Heat { "°" } else { "%" };
            let word = |n: f64| format!("{n:.0}{unit}");
            if lane != Lane::Battery {
                facts.extend(value.map(|value| ("highest", word(value.1.min(120.0)))));
            }
            (
                slots,
                format!("100{unit}"),
                value.map_or("–".into(), |value| word(value.0)),
            )
        }
    };
    silence(buf, graph, slots, tone);
    let axis = Axis {
        tone,
        from: picture.from,
        step: picture.live.step,
        last: "",
        top: String::new(),
        middle: String::new(),
    };
    axis.times(buf, graph, false);
    cursor(app, buf, graph, picture, false);
    app.hit(graph, Hit::Chart);
    right(buf, graph.x - 1, graph.y, &full, tone.dim());
    let end = left.right() - 3;
    bold(buf, left.x, left.y, 12, page.name(), tone.light);
    right(buf, end, left.y, &text, HIGH);
    let mut rows = left.y + 1..place.bottom();
    let turned = page
        .what()
        .filter(|what| matches!(what, What::Disk | What::Network));
    if let Some(what) = turned
        && let Some(y) = rows.next()
    {
        turner(app, buf, (left.x, y), names(size) - 3, what);
    }
    if place.height >= 3 {
        for (y, (word, text)) in rows.zip(facts) {
            put(buf, left.x, y, 10, word, tone.dim());
            right(buf, end, y, &text, tone.light);
        }
    }
}

/// The programs of this time, or of the moment under the cursor.
fn programs(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, picture: &Picture) {
    if area.height < 3 {
        return;
    }
    let is_then = picture.cursor.is_some();
    let note = match app.history.past.cursor {
        Some(time) => format!("at {}", words::date_and_time(time)),
        None => "in all of this time".into(),
    };
    section(buf, area, tone, "Programs", &note);
    let area = below(area, 1);
    let columns = [("disk", 8), ("network", 8)];
    let names = (area.width / 4).clamp(14, 24);
    let numbers = [7, 7];
    let fixed: u16 = columns.iter().map(|column| column.1).sum::<u16>() + numbers[0] + numbers[1];
    let each = area.width.saturating_sub(names + fixed) / 2;
    let each = if each < 6 { 0 } else { each - 1 };
    let mut all = sums(picture);
    let want = app.history.past.filter.to_lowercase();
    all.retain(|(id, _)| app.model.groups[*id].name.to_lowercase().contains(&want));
    all.sort_by(|a, b| b.1[0].total_cmp(&a.1[0]).then(b.1[1].total_cmp(&a.1[1])));
    let fits = usize::from(area.height) - 1;
    all.truncate(fits);
    // Fewer columns than the large graphs: each is an average of several.
    let step = (picture.width / usize::from(each.max(1))).max(1);
    let lane = |id: Gid, what: What| -> Vec<f64> {
        let own = graph::of_group(&picture.live.columns, what, id);
        let mean = |at: usize| {
            let from = at * own.len() / usize::from(each.max(1));
            let part = &own[from..(from + step).min(own.len())];
            part.iter().sum::<f64>() / part.len().max(1) as f64
        };
        (0..usize::from(each)).map(mean).collect()
    };
    let lanes: Vec<[Vec<f64>; 2]> = all
        .iter()
        .map(|(id, _)| [What::Cpu, What::Memory].map(|what| lane(*id, what)))
        .collect();
    let most = [0, 1].map(|at| {
        let all = lanes.iter().flat_map(|lane| lane[at].iter().copied());
        graph::most([What::Cpu, What::Memory][at], all)
    });
    let start = area.x + names;
    let place = |at: u16| start + at * (each + 1 + numbers[0]);
    let head = area.y;
    let words = [if is_then { "cpu" } else { "cpu time" }, "memory"];
    for (at, what) in [What::Cpu, What::Memory].into_iter().enumerate() {
        let x = place(at as u16);
        if each >= 14 {
            let text = format!("up to {}", amount(what, most[at]));
            put(buf, x, head, each, &text, tone.dim());
        }
        right(buf, x + each + numbers[at], head, words[at], tone.dim());
    }
    let mut x = place(2) - 1;
    for (word, wide) in columns {
        x += wide;
        right(buf, x, head, word, tone.dim());
    }
    if all.is_empty() {
        let text = match &app.history.past.failure {
            Some(why) => format!("Who it was cannot be read. {why}"),
            None if is_reading(app) || picture.is_loading(app) => READING.into(),
            None => {
                let missing = &app.history.past.missing;
                missing.or(kit::Topic::Usage, "Nobody is known for this time.")
            }
        };
        for (y, line) in (area.y + 1..area.bottom()).zip(wrap(&text, area.width)) {
            put(buf, area.x, y, area.width, &line, tone.light);
        }
    }
    let seconds = (picture.to - picture.from) as f64 / 1000.0;
    let known = picture
        .live
        .columns
        .iter()
        .filter(|column| column.is_known)
        .count();
    let seconds = seconds * known as f64 / picture.width.max(1) as f64;
    for ((y, (id, used)), lanes) in (area.y + 1..area.bottom()).zip(all).zip(&lanes) {
        let row = Rect::new(area.x, y, area.width, 1);
        if app.here.picked == Some(Pick::Group(id)) {
            ground(buf, row, tone.raised());
        }
        icon(buf, area.x, y, &app.model, id);
        let name = app.model.groups[id].name.to_string();
        put(buf, area.x + 4, y, names - 5, &name, HIGH);
        let color = shade(&app.model, id);
        for at in 0..2 {
            let spot = Rect::new(place(at as u16), y, each, 1);
            graph::small(buf, spot, tone, color, &lanes[at], most[at]);
        }
        let mut sum = Use::default();
        add(&mut sum, &used, if is_then { 1.0 } else { seconds });
        let flow = |n: f64| match n {
            n if n < 1024.0 => "–".into(),
            n if is_then => rate(n),
            n => bytes(n),
        };
        let cpu = if is_then {
            percent(used[0])
        } else {
            worked(sum[0] * 10.0 * app.model.cores as f64)
        };
        let texts = [cpu, bytes(used[1])];
        for (at, text) in texts.iter().enumerate() {
            right(buf, place(at as u16) + each + numbers[at], y, text, HIGH);
        }
        let mut x = place(2) - 1;
        for (what, (_, wide)) in [What::Disk, What::Network].into_iter().zip(columns) {
            x += wide;
            right(buf, x, y, &flow(what.of(&sum)), tone.light);
        }
        app.hit(row, Hit::Look(Pick::Group(id)));
    }
}
