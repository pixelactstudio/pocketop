//! The drives as vessels that fill up, and the network adapters with their own graphs.

use kit::Disk;
use kit::clock::DAY;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Part};
use crate::land::{self, round_up};
use crate::paint::*;
use crate::scene::Scene;
use crate::sheets;
use crate::stage::{Fact, aired, fact, heading, shelf};
use crate::words::{bytes, count, width};

/// Whether a drive needs a look: a rule says so, or hardly anything is left.
pub fn is_full(app: &App, disk: &Disk) -> bool {
    let full = disk.used as f64 / disk.total.max(1) as f64;
    sheets::worst_of(app, &disk.mount).is_some() || full >= 0.95
}

/// What the head says about the drives or adapters that are shown.
pub fn facts(app: &App, part: Part, chosen: Option<usize>) -> Vec<Fact> {
    let now = &app.model.now;
    let mut facts = Vec::new();
    if part == Part::Disk {
        let is_shown =
            |disk: &&Disk| chosen.is_none_or(|at| app.model.drives.get(at) == Some(&disk.mount));
        let shown: Vec<&Disk> = now.disks.iter().filter(is_shown).collect();
        let sum = |of: fn(&Disk) -> u64| shown.iter().map(|disk| of(disk)).sum::<u64>() as f64;
        let free = sum(|disk| disk.total.saturating_sub(disk.used));
        facts.push(fact(
            "free",
            format!("{} of {}", bytes(free), bytes(sum(|disk| disk.total))),
        ));
        let busy = shown.iter().filter_map(|disk| disk.busy).reduce(f32::max);
        if let Some(busy) = busy {
            facts.push(fact("busy", format!("{busy:.0}% of the time")));
        }
        return facts;
    }
    let is_shown = |network: &&kit::Network| match chosen {
        Some(at) => app
            .model
            .adapters
            .get(at)
            .is_some_and(|one| one.0 == network.name),
        None => network.physical,
    };
    let sum = |of: fn(&kit::Network) -> u64| {
        now.networks.iter().filter(is_shown).map(of).sum::<u64>() as f64
    };
    facts.push(fact(
        "down since the start",
        bytes(sum(|one| one.down_total)),
    ));
    facts.push(fact("up since then", bytes(sum(|one| one.up_total))));
    facts
}

/// One drive needs no more than this for all that is known about it.
const WIDEST: u16 = 60;

/// Drives beside each other, and the rows of each.
struct Shelf {
    across: u16,
    wide: u16,
    rows: u16,
    /// Rows of a vessel, or 0 when there is only room for one row for each drive.
    high: u16,
}

impl Shelf {
    fn new(number: u16, width: u16, room: u16) -> Self {
        let number = number.max(1);
        let least = if room < 8 { 17 } else { 14 };
        let fits = (width / least).max(1);
        let rows = (1..=number)
            .find(|rows| number.div_ceil(*rows) <= fits)
            .unwrap_or(1);
        let across = number.div_ceil(rows);
        let each = room / rows;
        // Name, vessel, what is free, what it does, and air.
        let high = if room < 8 || each < 5 {
            0
        } else {
            (each - 4).min(6)
        };
        Self {
            across,
            wide: (width / across).min(WIDEST),
            rows,
            high,
        }
    }

    fn each(&self) -> u16 {
        if self.high == 0 {
            1
        } else {
            self.high + 3 + u16::from(self.rows > 1)
        }
    }
}

pub fn drives_rows(app: &App, width: u16, room: u16) -> u16 {
    let most = if room < 24 {
        room * 3 / 10
    } else {
        room * 2 / 5
    };
    let shelf = Shelf::new(
        app.model.drives.len() as u16,
        width - 3,
        most.saturating_sub(3),
    );
    let air = u16::from(room >= 24) + u16::from(room > 28);
    (1 + air + shelf.rows * shelf.each()).min(most.max(3))
}

pub fn drives(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, mood: Rgb) {
    let names = app.model.drives.clone();
    let shelf = Shelf::new(names.len() as u16, area.width - 3, area.height - 1);
    let area = aired(area, if shelf.high == 0 { shelf.rows + 2 } else { 10 });
    let title = count(names.len(), "DRIVE", "DRIVES");
    let note = if names.len() > 1 {
        "how full, reads (r) and writes (w). A click shows one alone"
    } else {
        "how full it is, and what it does now"
    };
    heading(buf, area, area.y, &title, note, mood);
    let inner = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width - 3,
        height: area.height - 1,
    };
    let shelf = Shelf::new(names.len() as u16, inner.width, inner.height);
    for (n, (at, name)) in (0..).zip(names.iter().enumerate()) {
        let spot = Rect {
            x: inner.x + n % shelf.across * shelf.wide,
            y: inner.y + n / shelf.across * shelf.each(),
            width: shelf.wide,
            height: shelf.each(),
        };
        if spot.y >= area.bottom() {
            return;
        }
        let disk = app
            .model
            .now
            .disks
            .iter()
            .find(|disk| disk.mount == *name)
            .cloned();
        let one = Drive {
            name,
            flow: land::one_flow(&scene.here, Part::Disk, at),
            is_chosen: app.chosen(Part::Disk) == Some(at),
            color: match &disk {
                Some(disk) if is_full(app, disk) => {
                    sheets::worst_of(app, name).map_or(WARN, trouble)
                }
                _ => mood,
            },
            disk,
            trend: week(app, name),
        };
        if shelf.high == 0 {
            one.small(buf, spot, mood);
        } else {
            one.vessel(buf, spot, shelf.high, mood);
        }
        app.hit(spot, Hit::Choose(Part::Disk, at));
    }
}

/// How much fuller a drive got in the last day, in bytes.
fn week(app: &App, name: &str) -> Option<f64> {
    let mut all = app.extra().history.iter();
    let own = all.find(|one| one.metric == "disk.used_percent" && one.label == name)?;
    let (first, last) = (own.points.first()?, own.points.last()?);
    let disk = app.model.now.disks.iter().find(|disk| disk.mount == name)?;
    // Less than most of a day tells nothing about a day.
    let is_long = last.time - first.time > DAY * 3 / 4;
    is_long.then_some((last.average - first.average) / 100.0 * disk.total as f64)
}

struct Drive<'a> {
    name: &'a str,
    disk: Option<Disk>,
    flow: [f64; 2],
    is_chosen: bool,
    color: Rgb,
    trend: Option<f64>,
}

impl Drive<'_> {
    fn full(&self) -> f64 {
        let disk = self.disk.as_ref();
        disk.map_or(0.0, |disk| disk.used as f64 / disk.total.max(1) as f64)
    }

    fn free(&self) -> f64 {
        let disk = self.disk.as_ref();
        disk.map_or(0.0, |disk| disk.total.saturating_sub(disk.used) as f64)
    }

    fn is_quiet(&self) -> bool {
        self.flow[0] + self.flow[1] < 512.0
    }

    /// One row: the name over how full it is.
    fn small(&self, buf: &mut Buffer, spot: Rect, mood: Rgb) {
        let bar = Rect {
            width: spot.width - 1,
            height: 1,
            ..spot
        };
        fill(buf, bar, mix(shelf(mood), mood, 0.12));
        let full = Rect {
            width: share(bar.width, self.full()),
            ..bar
        };
        fill(buf, full, mix(self.color, GROUND, 0.45));
        let text = format!("{:.0}%", self.full() * 100.0);
        over(buf, bar.right() - 1 - width(&text), bar.y, &text, true);
        let room = bar.width.saturating_sub(7);
        let name = crate::words::fit(self.name, room).into_owned();
        over(buf, bar.x + 1, bar.y, &name, self.is_chosen);
    }

    fn vessel(&self, buf: &mut Buffer, spot: Rect, high: u16, mood: Rgb) {
        // One drive or two have room for words beside them.
        let is_wide = spot.width >= 34;
        let long = if is_wide { 18 } else { spot.width - 2 };
        let end = spot.right() - 1;
        let tone = if self.color == mood { TEXT } else { self.color };
        let tone = if self.is_chosen { HIGH } else { tone };
        let mark = if self.is_chosen { "▸" } else { "" };
        let x = put(buf, spot.x, spot.y, 2, mark, key_color(mood));
        bold(buf, x, spot.y, end - x, self.name, tone);
        let vessel = Rect {
            y: spot.y + 1,
            width: long,
            height: high,
            ..spot
        };
        let empty = mix(shelf(mood), mood, if self.is_chosen { 0.3 } else { 0.12 });
        fill(buf, vessel, empty);
        for x in vessel.left()..vessel.right() {
            land::pile(
                buf,
                x,
                vessel,
                &[(self.full(), mix(self.color, GROUND, 0.12))],
                false,
            );
        }
        let text = format!("{:.0}%", self.full() * 100.0);
        let middle = vessel.x + (vessel.width.saturating_sub(width(&text))) / 2;
        over(buf, middle, vessel.bottom() - 1, &text, true);
        let flow = self.flow.map(bytes);
        let quiet = self.is_quiet();
        if is_wide {
            let x = vessel.right() + 2;
            let disk = self.disk.as_ref();
            let mut lines = vec![
                (
                    "free",
                    format!(
                        "{} of {}",
                        bytes(self.free()),
                        bytes(disk.map_or(0.0, |disk| disk.total as f64))
                    ),
                ),
                (
                    "now",
                    if quiet {
                        "quiet".into()
                    } else {
                        format!("read {}/s, written {}/s", flow[0], flow[1])
                    },
                ),
            ];
            if let Some(trend) = self.trend.filter(|trend| trend.abs() > 1024.0 * 1024.0) {
                let word = if trend > 0.0 { "more" } else { "less" };
                lines.push(("a day", format!("{} {word}", bytes(trend.abs()))));
            }
            for (y, (word, text)) in (vessel.y..vessel.bottom()).zip(lines) {
                put(buf, x, y, 6, word, DIM);
                put(buf, x + 7, y, end.saturating_sub(x + 7), &text, TEXT);
            }
            return;
        }
        let free = format!("{} free", bytes(self.free()));
        put(
            buf,
            spot.x,
            vessel.bottom(),
            long,
            &free,
            if self.color == mood { TEXT } else { self.color },
        );
        let y = vessel.bottom() + 1;
        if quiet {
            put(buf, spot.x, y, long, "quiet", DIM);
        } else {
            let text = format!("r {} w {}", flow[0], flow[1]);
            let text = if width(&text) > long {
                text.replace("r ", "r").replace("w ", "w")
            } else {
                text
            };
            put(buf, spot.x, y, long, &text, DIM);
        }
    }
}

/// Adapters with graphs: the real ones, or all when there are no real ones. The others are one line.
fn split_adapters(app: &App) -> (Vec<usize>, Vec<usize>) {
    let real = app.model.adapters.iter().any(|one| one.1);
    let shown: Vec<usize> = app.adapters().collect();
    shown
        .into_iter()
        .partition(|at| !real || app.model.adapters[*at].1)
}

pub fn adapters_rows(app: &App, width: u16, room: u16) -> u16 {
    let (real, others) = split_adapters(app);
    let across = (width / 38).max(1);
    let rows = (real.len() as u16).div_ceil(across);
    let high = match room {
        0..24 => 1,
        24..46 => 3,
        _ => 6,
    };
    let has_others = app.model.adapters.len() > real.len();
    let lines = (others.len() as u16).div_ceil((width / 30).max(1)) + u16::from(has_others);
    let air = u16::from(room >= 24);
    (1 + rows * (high + 1 + air) + lines + air * 2).min(room / 2)
}

pub fn adapters(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, mood: Rgb) {
    let area = aired(area, 8);
    let (real, others) = split_adapters(app);
    let title = count(real.len(), "ADAPTER", "ADAPTERS");
    let note = if real.len() > 1 {
        "down above the line, up below. A click shows one alone"
    } else {
        "what comes down is above the line, what goes up below"
    };
    heading(buf, area, area.y, &title, note, mood);
    let has_others = app.model.adapters.len() > real.len();
    let across = (area.width / 38).max(1).min(real.len().max(1) as u16);
    let rows = (real.len() as u16).div_ceil(across).max(1);
    let below = u16::from(has_others) + (others.len() as u16).div_ceil((area.width / 30).max(1));
    let foot = u16::from(has_others && area.height > 6);
    let room = area.height.saturating_sub(1 + below + foot);
    let each = (room / rows).max(1);
    let wide = (area.width - 3) / across;
    let most = real.iter().map(|at| {
        scene.highest(|column| {
            let flow = land::one_flow(column, Part::Network, *at);
            flow[0].max(flow[1])
        })
    });
    let full = round_up(most.fold(64.0 * 1024.0, f64::max));
    for (n, at) in (0..).zip(&real) {
        let spot = Rect {
            x: area.x + 2 + n % across * wide,
            y: area.y + 1 + n / across * each,
            width: wide - 1,
            height: each,
        };
        if spot.bottom() <= area.bottom() {
            adapter(app, buf, spot, scene, *at, full, mood);
        }
    }
    if !has_others {
        return;
    }
    // The virtual ones, such as those of containers, only on demand.
    let y = area.bottom().saturating_sub(below + foot);
    let number = app.model.adapters.iter().filter(|one| !one.1).count();
    let text = if app.has_virtuals {
        "v hide the virtual ones".into()
    } else {
        format!("v show {}", count(number, "virtual one", "virtual ones"))
    };
    let spot = button(buf, area.x + 2, y, &text, false, mood);
    app.hit(spot, Hit::Virtuals);
    if !app.has_virtuals {
        let text = "for containers and tunnels, already counted above";
        put(
            buf,
            spot.right() + 2,
            y,
            (area.right() - 2).saturating_sub(spot.right() + 2),
            text,
            DIM,
        );
    }
    let per = (area.width / 30).max(1);
    let wide = (area.width - 3) / per;
    for (n, at) in (0..).zip(&others) {
        let (x, y) = (area.x + 2 + n % per * wide, y + 1 + n / per);
        if y >= area.bottom() {
            return;
        }
        let spot = Rect::new(x, y, wide - 1, 1);
        let is_on = app.chosen(Part::Network) == Some(*at);
        let flow = land::one_flow(&scene.here, Part::Network, *at);
        let text = format!("↓{} ↑{}", bytes(flow[0]), bytes(flow[1]));
        let room = spot.width.saturating_sub(width(&text) + 1);
        put(
            buf,
            x,
            y,
            room,
            &app.model.adapters[*at].0,
            if is_on { HIGH } else { TEXT },
        );
        right(buf, spot.right() - 1, y, &text, DIM);
        app.hit(spot, Hit::Choose(Part::Network, *at));
    }
}

fn adapter(
    app: &mut App,
    buf: &mut Buffer,
    spot: Rect,
    scene: &Scene,
    at: usize,
    full: f64,
    mood: Rgb,
) {
    let name = app.model.adapters[at].0.clone();
    let is_on = app.chosen(Part::Network) == Some(at);
    let flow = land::one_flow(&scene.here, Part::Network, at);
    let mark = if is_on { "▸" } else { "" };
    let x = put(buf, spot.x, spot.y, 2, mark, key_color(mood));
    let x = bold(
        buf,
        x,
        spot.y,
        spot.width / 2,
        &name,
        if is_on { HIGH } else { TEXT },
    ) + 2;
    let network = app.model.now.networks.iter().find(|one| one.name == name);
    let sums = network.map(|one| {
        format!(
            "{} down and {} up in all",
            bytes(one.down_total as f64),
            bytes(one.up_total as f64)
        )
    });
    let text = format!("↓ {}/s   ↑ {}/s", bytes(flow[0]), bytes(flow[1]));
    right_bold(buf, spot.right() - 1, spot.y, &text, HIGH);
    if let Some(sums) = sums
        && x + width(&sums) + width(&text) + 3 < spot.right()
    {
        put(buf, x, spot.y, spot.width, &sums, DIM);
    }
    app.hit(spot, Hit::Choose(Part::Network, at));
    let high = spot
        .height
        .saturating_sub(if spot.height > 2 { 2 } else { 1 });
    if high == 0 {
        return;
    }
    let graph = Rect {
        y: spot.y + 1,
        height: high,
        width: spot.width - 1,
        ..spot
    };
    fill(buf, graph, mix(shelf(mood), mood, 0.08));
    let up = high.div_ceil(2);
    let halves = [
        Rect {
            height: up,
            ..graph
        },
        Rect {
            y: graph.y + up,
            height: high - up,
            ..graph
        },
    ];
    let columns = scene.columns.len();
    let wide = usize::from(graph.width);
    for n in 0..wide {
        // The newest one is always among them.
        let at_end = ((n + 1) * columns / wide).saturating_sub(1);
        let Some(column) = scene.columns.get(at_end).filter(|one| one.is_there) else {
            continue;
        };
        let flow = land::one_flow(column, Part::Network, at);
        let x = graph.x + n as u16;
        land::pile(buf, x, halves[0], &[(flow[0] / full, mood)], false);
        if halves[1].height > 0 {
            land::pile(
                buf,
                x,
                halves[1],
                &[(flow[1] / full, mix(mood, HIGH, 0.45))],
                true,
            );
        }
    }
    if high >= 3 {
        over(
            buf,
            graph.x + 1,
            graph.y,
            &format!("{}/s", bytes(full)),
            false,
        );
    }
}
