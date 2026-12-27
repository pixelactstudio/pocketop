//! Every drive is a disc. The bright part is taken.

use kit::Disk;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::choice::drives;
use crate::draft::{Draft, digits};
use crate::graph::{self, Axis, Live, bar, mirror};
use crate::model::What;
use crate::paint::{BAD, HIGH, Rgb, apart, bold, center, ground, mix, put, right, width};
use crate::programs;
use crate::shell::{Size, turner};
use crate::tile::{Tone, above, below, beside, down, facts, inner, inside, section, surface};
use crate::words::{bytes, percent, rate};

/// A drive needs a person when it is this full, like the rule that the agent starts with.
const FULL: f64 = 0.9;

fn part(disk: &Disk) -> f64 {
    disk.used as f64 / disk.total.max(1) as f64
}

fn color(tone: Tone, part: f64) -> Rgb {
    if part >= FULL { BAD } else { tone.main }
}

/// The last word of a path is the name that people use.
fn short(mount: &str) -> &str {
    let last = mount.trim_end_matches(['/', '\\']).rsplit('/').next();
    last.filter(|name| !name.is_empty()).unwrap_or(mount)
}

/// A disc as large as the area allows, in its middle.
fn disc(buf: &mut Buffer, area: Rect, part: f64, tone: Tone, is_dim: bool) {
    let size = f64::from(area.width.min(area.height * 2));
    let (x, y) = (f64::from(area.width) / 2.0, f64::from(area.height));
    let radius = size / 2.0;
    let hole = radius * 0.36;
    let ground = mix(tone.top, tone.bottom, 0.5);
    let own = color(tone, part);
    let taken = if is_dim { mix(own, ground, 0.45) } else { own };
    let free = tone.empty();
    let mut draft = Draft::new(buf, area);
    draft.shape(|px, py| {
        let (dx, dy) = (px - x, py - y);
        let away = dx.hypot(dy);
        if away > radius || away < hole {
            return None;
        }
        // From the top and with the clock.
        let turn = (dx.atan2(-dy) / std::f64::consts::TAU).rem_euclid(1.0);
        Some(if turn < part { taken } else { free })
    });
    draft.show(buf);
}

/// All drives beside each other, as large as they can be. With too many of them, a list of bars.
fn shelf(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) {
    let now = app.model.now.clone();
    let all = drives(&now);
    let count = all.len() as u16;
    if count == 0 {
        put(
            buf,
            area.x,
            area.y,
            area.width,
            "no drive to show",
            tone.dim(),
        );
        return;
    }
    const WORDS: u16 = 2;
    // Large discs, and full rows, because a hole looks like a drive that is missing.
    let size = |across: u16| {
        let rows = count.div_ceil(across);
        let wide = (area.width / across).saturating_sub(1);
        let tall = (area.height / rows).saturating_sub(WORDS);
        let wide = wide.min(tall * 2).min(30);
        let is_full = count.is_multiple_of(across);
        (wide >= 5, wide + if is_full { 3 } else { 0 }, wide, across)
    };
    let best = (1..=count).map(size).max();
    let (_, _, wide, across) = best.unwrap_or((false, 0, 0, 1));
    if wide < 5 {
        return list(app, buf, area, tone, &all);
    }
    let shown = app.choice.shown(What::Disk, &now);
    let rows = count.div_ceil(across);
    let (each, tall) = (area.width / across, area.height / rows);
    for (at, disk) in all.iter().enumerate() {
        let (column, row) = (at as u16 % across, at as u16 / across);
        let place = Rect {
            x: area.x + column * each,
            y: area.y + row * tall,
            width: each.saturating_sub(u16::from(across > 1)),
            height: wide.div_ceil(2) + WORDS,
        };
        let is_chosen = shown.one.as_deref() == Some(&disk.mount);
        let is_other = shown.one.is_some() && !is_chosen;
        disc(
            buf,
            above(place, place.height - WORDS),
            part(disk),
            tone,
            is_other,
        );
        let others = all.iter().map(|one| short(&one.mount));
        let name = apart(short(&disk.mount), place.width, others);
        let y = place.bottom() - WORDS;
        let ink = if is_other { tone.dim() } else { tone.light };
        center(buf, place.x, y, place.width, &name, ink);
        let full = part(disk);
        let ink = if full >= FULL { BAD } else { HIGH };
        let text = percent(full * 100.0);
        let start = place.x + place.width.saturating_sub(width(&text)) / 2;
        bold(buf, start, y + 1, 5, &text, ink);
        app.hit(place, Hit::Choose(What::Disk, at));
    }
}

fn list(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, all: &[&Disk]) {
    // In two columns when they do not fit below each other.
    const GAP: u16 = 3;
    let columns = if all.len() > usize::from(area.height) && area.width >= 30 {
        2
    } else {
        1
    };
    let wide = (area.width + GAP) / columns - GAP;
    let fits = usize::from(area.height * columns);
    // The fullest ones matter most when there is no room for all.
    let mut order: Vec<usize> = (0..all.len()).collect();
    if all.len() > fits {
        order.sort_by(|a, b| part(all[*b]).total_cmp(&part(all[*a])));
        order.truncate(fits.saturating_sub(1));
        let text = format!("and {} more", all.len() - order.len());
        let x = area.x + (columns - 1) * (wide + GAP);
        put(
            buf,
            x,
            area.bottom().saturating_sub(1),
            wide,
            &text,
            tone.dim(),
        );
    }
    let places = order.iter().enumerate();
    for (n, at) in places {
        let (disk, n) = (all[*at], n as u16);
        let (x, y) = (
            area.x + n / area.height * (wide + GAP),
            area.y + n % area.height,
        );
        let full = part(disk);
        let name = (wide / 3).max(6);
        let ink = if full >= FULL { BAD } else { tone.light };
        put(buf, x, y, name, short(&disk.mount), ink);
        let text = percent(full * 100.0);
        right(
            buf,
            x + wide,
            y,
            &text,
            if full >= FULL { BAD } else { HIGH },
        );
        let long = wide.saturating_sub(name + 6);
        bar(
            buf,
            x + name + 1,
            y,
            long,
            full,
            color(tone, full),
            tone.empty(),
        );
        app.hit(Rect::new(x, y, wide, 1), Hit::Choose(What::Disk, *at));
    }
}

/// How full the shown drives are together, and what they do.
struct Sum {
    used: f64,
    total: f64,
    read: f64,
    written: f64,
}

fn sum(app: &App) -> Sum {
    let now = &app.model.now;
    let shown = app.choice.shown(What::Disk, now).names;
    let own = now.disks.iter().filter(|disk| shown.contains(&disk.mount));
    let start = Sum {
        used: 0.0,
        total: 0.0,
        read: 0.0,
        written: 0.0,
    };
    own.fold(start, |sum, disk| Sum {
        used: sum.used + disk.used as f64,
        total: sum.total + disk.total as f64,
        read: sum.read + disk.read_rate,
        written: sum.written + disk.write_rate,
    })
}

/// Read above and written below, over the last minutes.
fn over_time(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) {
    let graph = graph::even(graph::room(area));
    if graph.height < 2 {
        return;
    }
    let live = Live::new(&app.model, graph.width);
    let shown = app.choice.shown(What::Disk, &app.model.now).names;
    let flow = app.model.flow(What::Disk, &shown, &live.columns);
    let highest = flow.iter().map(|two| two.0.max(two.1)).fold(0.0, f64::max);
    let full = graph::full(&app.model, What::Disk, highest);
    let parts: Vec<_> = flow
        .iter()
        .map(|two| (two.0 / full, two.1 / full))
        .collect();
    mirror(buf, graph, tone, &parts);
    Axis::live(tone, &live, bytes(full), "0".into()).draw(buf, graph);
    right(
        buf,
        graph.x - 1,
        graph.bottom() - 1,
        &bytes(full),
        tone.dim(),
    );
    if app.here.page != Page::Home {
        app.hit(graph, Hit::Live(live.from, live.step));
    }
}

/// The two colors of the graph with their names and how much it is now.
fn legend(buf: &mut Buffer, x: u16, y: u16, end: u16, tone: Tone, sum: &Sum) {
    let (read, written) = (rate(sum.read), rate(sum.written));
    crate::paint::words(
        buf,
        x,
        y,
        end,
        &[
            ("■ ", tone.main),
            ("read ", tone.dim()),
            (&read, HIGH),
            ("  ■ ", tone.second()),
            ("written ", tone.dim()),
            (&written, HIGH),
        ],
    );
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Storage);
    let sum = sum(app);
    let full = format!("{:.0}", sum.used / sum.total.max(1.0) * 100.0);
    let space = format!("{} of {}", bytes(sum.used), bytes(sum.total));
    if area.height < 9 {
        bold(buf, area.x + 11, area.y, 5, &format!("{full}%"), HIGH);
        let y = area.y + 1;
        legend(buf, area.x, y, area.right(), tone, &sum);
        shelf(app, buf, below(area, 2), tone);
        return;
    }
    if area.height < 20 {
        shelf(app, buf, above(below(area, 1), area.height - 7), tone);
        let rest = below(area, area.height - 6);
        legend(buf, area.x, rest.y, area.right(), tone, &sum);
        over_time(app, buf, below(rest, 1), tone);
        return;
    }
    let end = digits(buf, area.x, area.y + 2, 3, &full, HIGH);
    bold(buf, end + 1, area.y + 4, 6, "% full", HIGH);
    let (_, side) = beside(area, end + 10 - area.x, 0);
    let side = Rect {
        width: side.width.min(20),
        ..side
    };
    let all = [
        ("used".to_owned(), space, HIGH),
        ("free".to_owned(), bytes(sum.total - sum.used), HIGH),
    ];
    facts(buf, above(below(side, 2), 3), tone, &all);
    let rest_rows = (area.height * 32 / 100).max(8);
    let middle = below(area, 6);
    let count = app.model.now.disks.len();
    shelf(app, buf, above(middle, middle.height - rest_rows - 1), tone);
    let rest = below(area, area.height - rest_rows);
    let (graph, who) = beside(rest, area.width.saturating_sub(21), 2);
    legend(buf, graph.x, graph.y, graph.right(), tone, &sum);
    over_time(app, buf, below(graph, 1), tone);
    let title = if count == 1 {
        "Who uses it"
    } else {
        "Who uses them"
    };
    section(buf, who, tone, title, "");
    for (spot, id) in graph::who(buf, below(who, 2), &app.model, What::Disk, tone) {
        app.hit(spot, Hit::Look(Pick::Group(id)));
    }
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Storage);
    let gap = 2 * size.gap().1;
    let count = app.model.now.disks.len() as u16;
    let table = (count + 1 + gap).min(body.height / 3);
    let rows = match size {
        Size::Full => down(body, 1, &[24, table, 68 - 24 - table]),
        Size::Small => down(body, 1, &[16, table.max(6), 44 - 16 - table.max(6)]),
        Size::Tiny => down(body, 0, &[8, 7, 7]),
    };
    surface(buf, rows[0], tone);
    let area = inside(rows[0]);
    let end = turner(app, buf, (area.x, area.y), area.width, What::Disk);
    let sum = sum(app);
    let tall = above(below(area, 2), area.height - 2);
    let space = format!(
        "{} of {} used, {} free",
        bytes(sum.used),
        bytes(sum.total),
        bytes(sum.total - sum.used)
    );
    let x = put(buf, end + 2, area.y, 50, &space, tone.light) + 4;
    if x + 40 < area.right() {
        legend(buf, x, area.y, area.right(), tone, &sum);
    }
    // One large disc with its number in it, and what it did beside it.
    let wide = (tall.height * 2).min(area.width / 3);
    let (left, side) = beside(tall, wide, 3);
    let full = sum.used / sum.total.max(1.0);
    disc(buf, left, full, tone, false);
    if left.width >= 18 {
        let text = percent(full * 100.0);
        let start = left.x + (left.width - width(&text)) / 2;
        bold(buf, start, left.y + left.height / 2, 5, &text, HIGH);
    }
    over_time(app, buf, side, tone);

    surface(buf, rows[1], tone);
    drives_table(app, buf, inner(rows[1], size), tone);
    programs::list(app, buf, rows[2], tone);
}

/// Every drive in numbers, and what it did in the last minutes.
fn drives_table(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) {
    let now = app.model.now.clone();
    let all = drives(&now);
    let has_load = all.iter().any(|disk| disk.busy.is_some());
    let mut heads = vec![("full", 6), ("used", 7), ("of", 7), ("free", 7)];
    heads.extend([("read", 9), ("written", 9)]);
    if has_load {
        heads.push(("busy", 6));
    }
    let numbers: u16 = heads.iter().map(|head| head.1).sum();
    let names = (area.width / 6).clamp(12, 34);
    let left = area.width.saturating_sub(numbers + names + 2);
    // A bar, and with more room also a graph.
    let (space, past) = if left >= 60 {
        (left / 2 - 2, left / 2)
    } else {
        (left, 0)
    };
    let title = format!("{} drives", all.len());
    let title = if all.len() == 1 {
        "One drive".to_owned()
    } else {
        title
    };
    bold(buf, area.x, area.y, names, &title, tone.light);
    let bars = area.x + names + 1;
    put(buf, bars, area.y, space, "how full", tone.dim());
    let mut x = bars + space;
    for (head, wide) in &heads {
        x += wide;
        right(buf, x, area.y, head, tone.dim());
    }
    let live = Live::new(&app.model, past.max(1));
    if past > 0 {
        let text = format!("read and written, last {}", live.long());
        put(buf, x + 3, area.y, past, &text, tone.dim());
    }
    let shown = app.choice.shown(What::Disk, &now);
    let fits = usize::from(area.height.saturating_sub(1));
    // The chosen one stays in sight.
    let chosen = all
        .iter()
        .position(|disk| shown.one.as_deref() == Some(&disk.mount));
    let first = (chosen.unwrap_or(0) + 1).saturating_sub(fits);
    let flows: Vec<Vec<(f64, f64)>> = all
        .iter()
        .map(|disk| {
            let own = std::slice::from_ref(&disk.mount);
            app.model.flow(What::Disk, own, &live.columns)
        })
        .collect();
    let highest = flows.iter().flatten().map(|two| two.0 + two.1);
    let most = graph::full(&app.model, What::Disk, highest.fold(0.0, f64::max));
    for (y, (at, disk)) in (area.y + 1..area.bottom()).zip(all.iter().enumerate().skip(first)) {
        let row = Rect::new(area.x, y, area.width, 1);
        if chosen == Some(at) && all.len() > 1 {
            ground(buf, row, tone.raised());
        }
        let full = part(disk);
        let ink = if full >= FULL { BAD } else { HIGH };
        put(buf, area.x, y, names, &disk.mount, ink);
        bar(buf, bars, y, space, full, color(tone, full), tone.empty());
        let mut x = bars + space;
        let used = [
            percent(full * 100.0),
            bytes(disk.used as f64),
            bytes(disk.total as f64),
            bytes(disk.total.saturating_sub(disk.used) as f64),
            graph::amount(What::Disk, disk.read_rate),
            graph::amount(What::Disk, disk.write_rate),
            disk.busy
                .map_or("–".into(), |busy| percent(f64::from(busy))),
        ];
        for ((_, wide), text) in heads.iter().zip(used) {
            x += wide;
            right(buf, x, y, &text, ink);
        }
        if past > 0 {
            let values: Vec<f64> = flows[at].iter().map(|two| two.0 + two.1).collect();
            let place = Rect::new(x + 3, y, area.right().saturating_sub(x + 3), 1);
            graph::small(buf, place, tone, tone.main, &values, most);
        }
        app.hit(row, Hit::Choose(What::Disk, at));
    }
}
