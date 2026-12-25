//! The network is two rivers: what comes in, and what goes out. They flow through the last minutes, and
//! are as wide as they are fast.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::choice::adapters;
use crate::draft::{columns, digits};
use crate::graph::{self, Axis, Live};
use crate::model::What;
use crate::paint::{HIGH, Rgb, bold, fill, ground, mix, put, right, width};
use crate::programs;
use crate::shell::{Size, turner};
use crate::tile::{Tone, below, beside, down, facts, inner, inside, section, surface};
use crate::words::{bytes, rate, split_bytes};

/// What the shown adapters do now and did in the last minutes.
struct Flow {
    down: f64,
    up: f64,
    live: Live,
    past: Vec<(f64, f64)>,
    /// How much a river carries that is as wide as its bed.
    full: f64,
}

impl Flow {
    fn new(app: &App, wide: u16) -> Self {
        let now = &app.model.now;
        let shown = app.choice.shown(What::Network, now).names;
        let live = Live::new(&app.model, wide);
        let past = app.model.flow(What::Network, &shown, &live.columns);
        let highest = past.iter().map(|two| two.0.max(two.1)).fold(0.0, f64::max);
        let own = now.networks.iter().filter(|one| shown.contains(&one.name));
        let (down, up) = own.fold((0.0, 0.0), |sum, one| {
            (sum.0 + one.down_rate, sum.1 + one.up_rate)
        });
        Self {
            down,
            up,
            full: graph::full(&app.model, What::Network, highest),
            live,
            past,
        }
    }
}

/// One river in its bed. `values` are parts of the full width.
fn river(buf: &mut Buffer, bed: Rect, tone: Tone, color: Rgb, values: &[f64]) {
    fill(buf, bed, tone.well());
    let steps = i32::from(bed.height) * 8;
    let wide = |part: f64| {
        let least = if part > 0.0 { 2 } else { 0 };
        ((part.min(1.0) * f64::from(steps)).round() as i32).max(least)
    };
    let wide: Vec<i32> = values.iter().map(|part| wide(*part)).collect();
    // Bright in the middle, where the water is fast. One color for each row, as a cell has no room for
    // three.
    let light = |rows: i32| {
        let part = f64::from(rows) / f64::from(steps / 16).max(1.0);
        mix(color, tone.bottom, part * 0.5)
    };
    columns(buf, bed, |x, y| {
        let wide = wide.get(usize::from(x)).copied().unwrap_or(0);
        // How far from the middle, twice, so that there are no halves.
        let away = (i32::from(y) * 2 + 1 - steps).abs();
        (away <= wide).then(|| light(away / 16))
    });
}

/// Both rivers with their scales. The words of time stand above the first one.
fn rivers(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, flow: &Flow, has_scale: bool) {
    let bed = if has_scale { graph::room(area) } else { area };
    if bed.height < 2 {
        return;
    }
    let gap = u16::from(bed.height >= 5);
    let beds: Vec<Rect> = down(bed, gap, &[1, 1])
        .into_iter()
        .map(graph::even)
        .collect();
    for (n, (bed, color)) in beds.iter().zip([tone.main, tone.second()]).enumerate() {
        let of = |two: &(f64, f64)| if n == 0 { two.0 } else { two.1 };
        let values: Vec<f64> = flow.past.iter().map(|two| of(two) / flow.full).collect();
        river(buf, *bed, tone, color, &values);
        if has_scale {
            let axis = Axis::live(tone, &flow.live, String::new(), String::new());
            axis.times(buf, *bed, n == 0);
            measure(buf, *bed, tone, &bytes(flow.full));
        }
        if app.here.page != Page::Home {
            app.hit(*bed, Hit::Live(flow.live.from, flow.live.step));
        }
    }
}

/// A line that is as long as the bed is wide, with how much that is.
fn measure(buf: &mut Buffer, bed: Rect, tone: Tone, text: &str) {
    let x = bed.x - 1;
    for y in bed.y..bed.bottom() {
        let letter = match y {
            _ if bed.height == 1 => "│",
            y if y == bed.y => "┬",
            y if y == bed.bottom() - 1 => "┴",
            _ => "│",
        };
        put(buf, x, y, 1, letter, tone.dim());
    }
    let y = bed.y + (bed.height - 1) / 2;
    right(buf, x, y, text, tone.dim());
}

/// A large number with its unit, and what it is.
fn speed(buf: &mut Buffer, area: Rect, tone: Tone, color: Rgb, word: &str, n: f64) {
    let (number, unit) = split_bytes(n);
    let end = digits(buf, area.x, area.y, 3, &number, HIGH);
    bold(buf, end + 1, area.y + 2, 4, &format!("{unit}/s"), HIGH);
    if area.height > 3 {
        let x = put(buf, area.x, area.y + 3, 2, "■ ", color);
        put(buf, x, area.y + 3, area.width - 2, word, tone.light);
    }
}

fn legend(buf: &mut Buffer, x: u16, y: u16, end: u16, tone: Tone, flow: &Flow) -> u16 {
    crate::paint::words(
        buf,
        x,
        y,
        end,
        &[
            ("■ ", tone.main),
            ("in ", tone.dim()),
            (&rate(flow.down), HIGH),
            ("  ■ ", tone.second()),
            ("out ", tone.dim()),
            (&rate(flow.up), HIGH),
        ],
    )
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Network);
    if area.width < 60 || area.height < 10 {
        let y = area.y + 1;
        let rest = below(area, 2);
        let has_scale = rest.height >= 5;
        let wide = area.width - if has_scale { graph::SCALE } else { 0 };
        let flow = Flow::new(app, wide);
        legend(buf, area.x, y, area.right(), tone, &flow);
        rivers(app, buf, rest, tone, &flow, has_scale);
        return;
    }
    let area = below(area, 1);
    let (left, rest) = beside(area, 17, 1);
    let (middle, side) = beside(rest, rest.width.saturating_sub(29), 3);
    let flow = Flow::new(app, middle.width.saturating_sub(graph::SCALE));
    rivers(app, buf, middle, tone, &flow, true);
    let sides = down(below(left, 1), 1, &[1, 1]);
    speed(buf, sides[0], tone, tone.main, "comes in", flow.down);
    speed(buf, sides[1], tone, tone.second(), "goes out", flow.up);
    // Real adapters, and then who uses them.
    let real: Vec<_> = adapters(&app.model.now)
        .into_iter()
        .enumerate()
        .filter(|(_, one)| one.physical)
        .map(|(at, one)| (at, one.name.clone(), one.down_rate, one.up_rate))
        .collect();
    let rows = (real.len() as u16).min(side.height / 3);
    let shown = app.choice.shown(What::Network, &app.model.now);
    for (y, (at, name, down, up)) in (side.y..side.y + rows).zip(real) {
        let row = Rect::new(side.x, y, side.width, 1);
        if shown.one.as_ref() == Some(&name) {
            ground(buf, row, tone.raised());
        }
        put(buf, side.x, y, side.width.saturating_sub(14), &name, HIGH);
        let text = format!("↓{:>5} ↑{:>5}", bytes(down), bytes(up));
        right(buf, side.right(), y, &text, tone.light);
        app.hit(row, Hit::Choose(What::Network, at));
    }
    let who = below(side, rows + 1);
    if app.has_agent() {
        section(buf, who, tone, "Who uses it", "");
        for (spot, id) in graph::who(buf, below(who, 1), &app.model, What::Network, tone) {
            app.hit(spot, Hit::Look(Pick::Group(id)));
        }
    } else {
        unknown(buf, who, tone);
    }
}

/// Without the agent, nobody knows which program uses the network.
fn unknown(buf: &mut Buffer, area: Rect, tone: Tone) {
    let text = "Which program uses it is not known without the agent.";
    for (y, line) in (area.y..area.bottom()).zip(crate::paint::wrap(text, area.width)) {
        put(buf, area.x, y, area.width, &line, tone.dim());
    }
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Network);
    let count = rows_of(app) as u16;
    let table = (count + 1 + 2 * size.gap().1).min(body.height / 3);
    let rows = match size {
        // Without the agent there is only a sentence instead of the list.
        Size::Full | Size::Small if !app.has_agent() => {
            down(body, 1, &[body.height - table - 6, table, 4])
        }
        Size::Full => down(body, 1, &[28, table, 68 - 28 - table]),
        Size::Small => down(body, 1, &[18, table, 44 - 18 - table]),
        Size::Tiny => down(body, 0, &[9, 6, 7]),
    };
    surface(buf, rows[0], tone);
    let area = inside(rows[0]);
    let end = turner(app, buf, (area.x, area.y), area.width, What::Network);
    let below_head = below(area, 1);
    if area.height >= 13 {
        let (left, middle) = beside(below_head, 24, 2);
        let flow = Flow::new(app, middle.width.saturating_sub(graph::SCALE));
        let text = "A river is as wide as the network is fast.";
        put(
            buf,
            end + 2,
            area.y,
            area.right().saturating_sub(end + 2),
            text,
            tone.dim(),
        );
        rivers(app, buf, middle, tone, &flow, true);
        let sides = down(below(left, 1), 1, &[1, 1]);
        for (side, color, word, n, of) in [
            (sides[0], tone.main, "comes in", flow.down, 0),
            (sides[1], tone.second(), "goes out", flow.up, 1),
        ] {
            speed(buf, side, tone, color, word, n);
            let own = |two: &(f64, f64)| if of == 0 { two.0 } else { two.1 };
            let highest = flow.past.iter().map(own).fold(0.0, f64::max);
            let mean = flow.past.iter().map(own).sum::<f64>() / flow.past.len().max(1) as f64;
            let all = [
                ("highest".to_owned(), rate(highest), HIGH),
                ("average".to_owned(), rate(mean), HIGH),
            ];
            facts(buf, below(side, 5), tone, &all);
        }
    } else {
        let flow = Flow::new(app, area.width.saturating_sub(graph::SCALE));
        legend(buf, end + 2, area.y, area.right(), tone, &flow);
        rivers(app, buf, below_head, tone, &flow, true);
    }

    surface(buf, rows[1], tone);
    adapters_table(app, buf, inner(rows[1], size), tone);
    programs::list(app, buf, rows[2], tone);
}

fn rows_of(app: &App) -> usize {
    let all = &app.model.now.networks;
    let real = all.iter().filter(|one| one.physical).count();
    if app.has_virtual || real == all.len() {
        all.len()
    } else {
        real + 1
    }
}

fn adapters_table(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) {
    let now = app.model.now.clone();
    let all = adapters(&now);
    let real = all.iter().filter(|one| one.physical).count();
    let heads = [
        ("in", 9),
        ("out", 9),
        ("in all, in", 12),
        ("in all, out", 13),
    ];
    let numbers: u16 = heads.iter().map(|head| head.1).sum();
    let names = (area.width / 5).clamp(14, 34);
    let past = area.width.saturating_sub(numbers + names + 4);
    let title = format!("{real} adapters");
    let title = if real == 1 {
        "One adapter".to_owned()
    } else {
        title
    };
    bold(buf, area.x, area.y, names, &title, tone.light);
    let live = Live::new(&app.model, past.max(1));
    let text = format!("in and out, last {}", live.long());
    put(buf, area.x + names + 1, area.y, past, &text, tone.dim());
    let start = area.x + names + past + 4;
    let mut x = start;
    for (head, wide) in heads {
        x += wide;
        right(buf, x, area.y, head, tone.dim());
    }
    let shown = app.choice.shown(What::Network, &now);
    let virtuals = all.len() - real;
    let count = if app.has_virtual { all.len() } else { real };
    let flows: Vec<Vec<f64>> = all
        .iter()
        .take(count)
        .map(|one| {
            let own = std::slice::from_ref(&one.name);
            let flow = app.model.flow(What::Network, own, &live.columns);
            flow.iter().map(|two| two.0 + two.1).collect()
        })
        .collect();
    let highest = flows.iter().flatten().copied().fold(0.0, f64::max);
    let most = graph::full(&app.model, What::Network, highest);
    let mut y = area.y + 1;
    for (at, one) in all.iter().take(count).enumerate() {
        if y >= area.bottom() {
            return;
        }
        let row = Rect::new(area.x, y, area.width, 1);
        if shown.one.as_deref() == Some(&one.name) && all.len() > 1 {
            ground(buf, row, tone.raised());
        }
        let ink = if one.physical { HIGH } else { tone.light };
        let end = put(buf, area.x, y, names - 1, &one.name, ink);
        if !one.physical && end + 9 < area.x + names {
            put(buf, end + 1, y, 8, "virtual", tone.dim());
        }
        let place = Rect::new(area.x + names + 1, y, past, 1);
        graph::small(buf, place, tone, tone.main, &flows[at], most);
        let numbers = [
            graph::amount(What::Network, one.down_rate),
            graph::amount(What::Network, one.up_rate),
            bytes(one.down_total as f64),
            bytes(one.up_total as f64),
        ];
        let mut x = start;
        for ((_, wide), text) in heads.iter().zip(numbers) {
            x += wide;
            right(buf, x, y, &text, ink);
        }
        app.hit(row, Hit::Choose(What::Network, at));
        y += 1;
    }
    if virtuals > 0 && !app.has_virtual && y < area.bottom() {
        let text = format!("▸ {virtuals} virtual ones, such as those of containers");
        put(buf, area.x, y, area.width, &text, tone.dim());
        app.hit(
            Rect::new(area.x, y, area.width.min(width(&text)), 1),
            Hit::Virtual,
        );
    }
}
