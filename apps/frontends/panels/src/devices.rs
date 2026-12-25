//! The parts of the machine as rows with the same three parts as a panel: drives, network adapters,
//! graphics cards, sensors and batteries. In a narrow window drives and adapters are chips.

use kit::Battery;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::grid::Grid;
use crate::layers::What;
use crate::model::Part;
use crate::paint::*;
use crate::piles::{Pile, Stand, piles};
use crate::resource::{end_of_path, fullness, large};
use crate::scene::Scene;
use crate::words::{bytes, count, short, width};

/// Cells of a chip.
const CHIP: u16 = 17;

const LIVE: Stand = Stand {
    fades: true,
    glows: false,
    is_picked: false,
};

/// The adapters in sight: the real ones, and the others when they were asked for. `None` is the row that
/// shows and hides these.
pub fn adapters(app: &App) -> Vec<Option<usize>> {
    let all = &app.model.adapters;
    let of = |is_real: bool| {
        let own = (0..all.len()).filter(move |at| all[*at].1 == is_real);
        own.map(Some)
    };
    let mut shown: Vec<Option<usize>> = of(true).collect();
    if of(false).next().is_some() {
        shown.push(None);
        if app.has_virtuals {
            shown.extend(of(false));
        }
    }
    shown
}

fn virtuals(app: &App) -> String {
    let number = app.model.adapters.iter().filter(|one| !one.1).count();
    let sign = if app.has_virtuals { "▾" } else { "▸" };
    format!("{sign} {}", count(number, "virtual", "virtuals"))
}

/// A rate in a column. Nothing is a dot.
fn rate(buf: &mut Buffer, end: u16, y: u16, value: f64) {
    if value < 1.0 {
        right(buf, end, y, "·", DIM);
    } else {
        right(buf, end, y, &bytes(value), HIGH);
    }
}

/// The row of something that can be chosen.
fn choice(buf: &mut Buffer, area: Rect, y: u16, is_on: bool) -> Rect {
    let line = Rect {
        y,
        height: 1,
        ..area
    };
    if is_on {
        ground(buf, line, LIT);
    }
    line
}

/// The first of so many rows, so that the chosen one is in sight.
fn first(chosen: Option<usize>, fits: usize) -> usize {
    chosen.map_or(0, |at| (at + 1).saturating_sub(fits))
}

/// Every drive: its name, how full it is, and what it reads and writes. The first row says what is what.
pub fn drives(app: &mut App, buf: &mut Buffer, area: Rect, grid: Grid, scene: &Scene) {
    if area.height < 2 {
        return;
    }
    let y = area.y;
    put(buf, grid.x, y, grid.left, "drives", DIM);
    put(buf, grid.chart, y, grid.width, "how full", DIM);
    right(buf, grid.end - 7, y, "read", DIM);
    right(buf, grid.end, y, "write", DIM);
    let chosen = app.chosen(What::Disk);
    let names = app.model.drives.clone();
    let fits = usize::from(area.height - 1);
    let first = first(chosen, fits);
    let hidden = names.len().saturating_sub(fits);
    for (n, name) in names.iter().enumerate().skip(first).take(fits) {
        let y = area.y + 1 + (n - first) as u16;
        let is_on = chosen == Some(n);
        let line = choice(buf, area, y, is_on);
        app.hit(line, Hit::DriveAt(n));
        let color = if is_on { HIGH } else { TEXT };
        let room = grid.left + 3;
        put(buf, grid.x, y, room, &end_of_path(name, room), color);
        let part = scene.here.drives.get(n).copied().unwrap_or_default();
        if let Some(full) = part.full {
            let (text, color) = fullness(full);
            let paint = if color == BAD { BAD } else { FULL };
            bar(buf, grid.chart, y, grid.width, full, paint);
            put(buf, grid.right, y, 5, &text, color);
        }
        rate(buf, grid.end - 7, y, part.flow[0]);
        rate(buf, grid.end, y, part.flow[1]);
    }
    if hidden > 0 {
        let text = format!("drives, {hidden} more with d");
        put(buf, grid.x, area.y, grid.left + 6, &text, DIM);
    }
}

/// Every adapter: its name, what it did, and what comes and goes now.
pub fn networks(app: &mut App, buf: &mut Buffer, area: Rect, grid: Grid, scene: &Scene) {
    if area.height < 2 {
        return;
    }
    let y = area.y;
    put(buf, grid.x, y, grid.left, "adapters", DIM);
    put(buf, grid.chart, y, grid.width, "what each did", DIM);
    right(buf, grid.end - 7, y, "down", DIM);
    right(buf, grid.end, y, "up", DIM);
    let chosen = app.chosen(What::Network);
    let all = adapters(app);
    let place = all.iter().position(|one| one.is_some() && *one == chosen);
    let fits = usize::from(area.height - 1);
    let first = first(place, fits);
    let sum = |part: &Part| part.flow[0] + part.flow[1];
    let most = scene.highest(|column| column.adapters.iter().map(sum).fold(0.0, f64::max));
    for (n, one) in all.iter().enumerate().skip(first).take(fits) {
        let y = area.y + 1 + (n - first) as u16;
        let Some(at) = *one else {
            let line = choice(buf, area, y, false);
            app.hit(line, Hit::Virtuals);
            put(buf, grid.x, y, grid.left, &virtuals(app), DIM);
            let text = if app.has_virtuals {
                "v  hides them"
            } else {
                "v  shows them"
            };
            put(buf, grid.chart, y, grid.width, text, DIM);
            continue;
        };
        let is_on = chosen == *one;
        let line = choice(buf, area, y, is_on);
        app.hit(line, Hit::AdapterAt(at));
        let name = &app.model.adapters[at].0;
        let color = if is_on { HIGH } else { TEXT };
        put(buf, grid.x, y, grid.left + 5, name, color);
        let graph = grid.graph(line);
        let pile = |column: &std::rc::Rc<crate::model::Column>| {
            let part = column.adapters.get(at).filter(|_| column.is_there);
            let amount = part.map_or(0.0, sum);
            if amount < 1.0 {
                return Pile::new();
            }
            vec![(IN, (amount / most.max(1.0)).powf(0.4) * 0.92)]
        };
        let lane: Vec<Pile> = scene.columns.iter().map(pile).collect();
        piles(buf, graph, &lane, LIVE);
        let part = scene.here.adapters.get(at).copied().unwrap_or_default();
        rate(buf, grid.end - 7, y, part.flow[0]);
        rate(buf, grid.end, y, part.flow[1]);
    }
}

/// How many rows the chips need.
pub fn chip_rows(app: &App, width: u16, what: What) -> u16 {
    let count = match what {
        What::Disk => app.model.drives.len(),
        _ => adapters(app).len(),
    };
    (count as u16).div_ceil((width / CHIP).max(1))
}

/// All drives or adapters, small enough for a narrow window.
pub fn chips(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, what: What) {
    let all = match what {
        What::Disk => (0..app.model.drives.len()).map(Some).collect(),
        _ => adapters(app),
    };
    let per = (area.width / CHIP).max(1);
    // Few of them get more room, but do not stretch over the whole window.
    let each = (area.width / per.min(all.len().max(1) as u16)).min(CHIP * 3 / 2);
    let chosen = app.chosen(what);
    for (n, one) in (0..).zip(all) {
        let spot = Rect {
            x: area.x + n % per * each,
            y: area.y + n / per,
            width: each - 1,
            height: 1,
        };
        if spot.y >= area.bottom() {
            return;
        }
        let Some(at) = one else {
            fill(buf, spot, HEAD);
            put(buf, spot.x + 1, spot.y, spot.width, &virtuals(app), TEXT);
            app.hit(spot, Hit::Virtuals);
            continue;
        };
        if what == What::Disk {
            let part = scene.here.drives.get(at).copied().unwrap_or_default();
            let full = part.full.unwrap_or(0.0);
            let (text, color) = fullness(full);
            let room = spot.width.saturating_sub(width(&text) + 3);
            let name = end_of_path(&app.model.drives[at], room);
            let paint = if color == BAD {
                mix(BAD, PANEL, 0.3)
            } else {
                mix(FULL, PANEL, 0.5)
            };
            gauge(buf, spot, full, paint, [&name, &text]);
            app.hit(spot, Hit::DriveAt(at));
        } else {
            fill(buf, spot, HEAD);
            let part = scene.here.adapters.get(at).copied().unwrap_or_default();
            let sum = part.flow[0] + part.flow[1];
            let end = spot.right() - 1;
            if sum < 1.0 {
                right(buf, end, spot.y, "quiet", DIM);
            } else {
                right(buf, end, spot.y, &format!("{}/s", bytes(sum)), HIGH);
            }
            let room = spot.width.saturating_sub(9);
            put(
                buf,
                spot.x + 1,
                spot.y,
                room,
                &app.model.adapters[at].0,
                TEXT,
            );
            app.hit(spot, Hit::AdapterAt(at));
        }
        if chosen == Some(at) {
            dot(buf, spot.x, spot.y, "▌", HIGH);
        }
    }
}

/// The graphics cards: a row for each.
pub fn cards(app: &App, buf: &mut Buffer, area: Rect, grid: Grid, scene: &Scene) {
    let gpus = &app.model.now.gpus;
    let here = &scene.here.cards;
    if usize::from(area.height) < gpus.len() {
        cards_in_line(app, buf, area, grid, scene);
        return;
    }
    let is_wide = grid.left >= 14;
    bold(buf, grid.x, area.y, grid.left, "GRAPHICS", HIGH);
    let end = grid.end;
    if area.height > gpus.len() as u16 {
        put(buf, grid.chart, area.y, grid.width, "how busy", DIM);
        if is_wide {
            right(buf, end - 5, area.y, "memory", DIM);
            right(buf, end, area.y, "heat", DIM);
        }
    }
    let first = u16::from(area.height > gpus.len() as u16);
    let each = ((area.height - first) / gpus.len().max(1) as u16).max(1);
    for (n, gpu) in gpus.iter().enumerate() {
        let graph = grid.graph(Rect {
            y: area.y + first + n as u16 * each,
            height: each,
            ..area
        });
        if graph.bottom() > area.bottom() {
            return;
        }
        let y = graph.bottom() - 1;
        let pile = |column: &std::rc::Rc<crate::model::Column>| {
            let busy = column.cards.get(n).filter(|_| column.is_there);
            busy.map_or(Pile::new(), |card| {
                let part = card[0] / 100.0;
                vec![(glow(part), (part.sqrt() * 0.92).max(2e-5))]
            })
        };
        let lane: Vec<Pile> = scene.columns.iter().map(pile).collect();
        piles(buf, graph, &lane, LIVE);
        // The title stands in the first row when there is no row for the heads.
        let from = if first == 0 && n == 0 {
            grid.x + 10
        } else {
            grid.x
        };
        let room = (grid.x + grid.left + 4).saturating_sub(from);
        put(buf, from, y, room, &gpu.name, TEXT);
        let busy = here.get(n).map_or(0.0, |card| card[0]);
        let text = match gpu.usage {
            _ if gpu.asleep => "asleep".into(),
            None => "-".into(),
            _ => format!("{busy:.0}%"),
        };
        put(buf, grid.right, y, 6, &text, HIGH);
        let used = gpu.memory_used.map(|used| bytes(used as f64));
        right(buf, end - 5, y, &used.unwrap_or_default(), TEXT);
        let heat = gpu.celsius.map(|heat| format!("{heat:.0}°"));
        right(buf, end, y, &heat.unwrap_or_default(), TEXT);
    }
}

/// One chip for each card, in a low window.
fn cards_in_line(app: &App, buf: &mut Buffer, area: Rect, grid: Grid, scene: &Scene) {
    bold(buf, grid.x, area.y, grid.left, "GRAPHICS", HIGH);
    let gpus = &app.model.now.gpus;
    let from = grid.x + grid.left + 1;
    let room = grid.end + 1 - from;
    let number = gpus.len() as u16;
    for (n, gpu) in (0..).zip(gpus) {
        let (x, to) = (from + n * room / number, from + (n + 1) * room / number);
        let spot = Rect::new(x, area.y, (to - x).saturating_sub(1), 1);
        let busy = scene.here.cards.get(usize::from(n));
        let part = busy.map_or(0.0, |card| card[0] / 100.0);
        let text = match gpu.usage {
            _ if gpu.asleep => "asleep".into(),
            None => "-".into(),
            _ => format!("{:.0}%", part * 100.0),
        };
        gauge(buf, spot, part, glow(part), [&gpu.name, &text]);
    }
}

/// A battery in words, and whether it is nearly empty.
pub fn in_words(battery: &Battery) -> (String, bool) {
    let left = battery.seconds_left.map(|left| short(left as i64));
    let state = match (battery.state.as_str(), left) {
        ("charging", Some(left)) => format!("full in {left}"),
        ("discharging", Some(left)) => format!("{left} left"),
        ("discharging", None) => "in use".into(),
        ("idle", _) => "plugged in".into(),
        (state, _) => state.into(),
    };
    let is_low = battery.percent < 10.0 && battery.state == "discharging";
    (state, is_low)
}

/// Rows for the batteries.
pub fn batteries(app: &App, buf: &mut Buffer, area: Rect, grid: Grid) {
    let all = &app.model.now.batteries;
    let each = (area.height / all.len().max(1) as u16).max(1);
    for (y, battery) in (area.top()..area.bottom()).step_by(each.into()).zip(all) {
        let (state, is_low) = in_words(battery);
        let color = if is_low { BAD } else { HIGH };
        let own = Rect {
            y,
            height: each,
            ..area
        };
        bold(buf, grid.x, y, grid.left, "BATTERY", HIGH);
        large(buf, own, grid, &format!("{:.0}", battery.percent), "%");
        let paint = if is_low { BAD } else { FULL };
        let part = f64::from(battery.percent) / 100.0;
        bar(buf, grid.chart, y + (each - 1) / 2, grid.width, part, paint);
        put(buf, grid.right, y, grid.end - grid.right, &state, color);
        if let Some(watts) = battery.watts.filter(|_| each > 1) {
            said(
                buf,
                grid.right,
                grid.end,
                y + 1,
                "power",
                &format!("{watts:.1}W"),
                HIGH,
            );
        }
    }
}
