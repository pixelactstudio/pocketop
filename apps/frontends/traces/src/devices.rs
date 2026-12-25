//! Single drives, network adapters, graphics cards and sensors.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Part, Pick};
use crate::paint::*;
use crate::parts::{self, End, Place, ends, rule, say};
use crate::plot::{Ink, height};
use crate::scene::{Cols, Scene};
use crate::words::{bytes, per_second, percent, width};

/// From here on something is too hot, and a drive nearly full.
pub const HOT: f64 = 90.0;
const NEARLY_FULL: f64 = 0.9;
/// The scale of temperatures, in degrees.
const COLD: f64 = 20.0;
const WARM: f64 = 100.0;

fn fullness(part: f64) -> Rgb {
    if part >= NEARLY_FULL { BAD } else { FULL }
}

/// More about what comes in and what goes out: the highest value, and what was moved since the start.
pub fn total(
    app: &App,
    scene: &Scene,
    part: Part,
    chosen: Option<usize>,
    highest: f64,
) -> [String; 2] {
    let highest = format!("highest {}", per_second(highest));
    let now = &app.model.now;
    if part == Part::Disk {
        let name = chosen.map(|at| &app.model.drives[at]);
        let drive = now.disks.iter().find(|disk| Some(&disk.mount) == name);
        let busy = drive.and_then(|disk| disk.busy);
        return [
            highest,
            busy.map_or(String::new(), |busy| format!("busy {busy:.0}% of the time")),
        ];
    }
    if scene.is_past {
        return [highest, String::new()];
    }
    let name = chosen.map(|at| &app.model.adapters[at].0);
    let own = now.networks.iter().filter(|one| match name {
        Some(name) => one.name == *name,
        None => one.physical,
    });
    own.fold([0.0; 2], |sum, one| {
        [sum[0] + one.down_total as f64, sum[1] + one.up_total as f64]
    })
    .map(|sum| format!("{} since start", bytes(sum)))
}

/// How many rows the drives or adapters need beside each other, up to `most`.
pub fn shelf_rows(app: &App, wide: u16, part: Part, most: u16) -> u16 {
    let number = match part {
        Part::Disk => app.model.drives.len(),
        // A single one is named in the title, and has the lines for itself.
        Part::Network => app.adapters().count().saturating_sub(1),
        _ => return 0,
    } as u16;
    let number = if part == Part::Network && number > 0 {
        number + 1
    } else {
        number
    };
    if number == 0 || most == 0 {
        return 0;
    }
    let (least, good) = cell(part);
    // As many as fit with all their words, or else in as many rows as there are.
    let of = |cell: u16| number.div_ceil((wide / cell).max(1));
    if of(good) <= most {
        of(good)
    } else {
        of(least).min(most)
    }
}

/// The cells that one of them needs at least, and with all its words.
fn cell(part: Part) -> (u16, u16) {
    if part == Part::Disk {
        (18, 34)
    } else {
        (26, 34)
    }
}

/// So many beside each other, in so many rows.
fn across(wide: u16, number: u16, rows: u16, part: Part) -> u16 {
    let most = (wide / cell(part).0).max(1);
    number.div_ceil(rows.max(1)).clamp(1, most)
}

fn has_virtuals(app: &App) -> bool {
    let all = &app.model.adapters;
    all.iter().any(|one| one.1) && all.iter().any(|one| !one.1)
}

/// All drives, or all adapters, beside each other. A click chooses one.
pub fn shelf(app: &mut App, buf: &mut Buffer, cols: Cols, area: Rect, part: Part, scene: &Scene) {
    if area.height == 0 {
        return;
    }
    let chosen = app.chosen(part);
    let all: Vec<usize> = match part {
        Part::Disk => (0..app.model.drives.len()).collect(),
        _ => app.adapters().collect(),
    };
    let number = all.len();
    if let ([only], Part::Disk) = (&all[..], part) {
        alone(app, buf, cols, area.y, *only, scene);
        app.hit(area, Hit::DriveAt(*only));
        return;
    }
    let across = across(area.width, number as u16, area.height, part);
    let each = area.width / across;
    let fits = usize::from(across * area.height);
    let spot = |n: usize| {
        let (column, row) = (n as u16 % across, n as u16 / across);
        Rect::new(area.x + column * each, area.y + row, each - 1, 1)
    };
    for (n, at) in all.iter().enumerate().take(fits) {
        let spot = spot(n);
        if n + 1 == fits && number > fits {
            let text = format!("and {} more", number - n);
            put(buf, spot.x, spot.y, spot.width, &text, TEXT);
            app.hit(spot, Hit::Pick(Pick::Part(part)));
            return;
        }
        let is_on = chosen == Some(*at);
        if is_on {
            ground(buf, spot, LIT);
        }
        if part == Part::Disk {
            drive(app, buf, spot, *at, scene, is_on);
            app.hit(spot, Hit::DriveAt(*at));
        } else {
            adapter(app, buf, spot, *at, scene, is_on);
            app.hit(spot, Hit::AdapterAt(*at));
        }
    }
}

/// The button for virtual adapters, on the ruled line of the network. Returns where it is free again.
pub fn virtuals(app: &mut App, buf: &mut Buffer, x: u16, y: u16, part: Part) -> u16 {
    if part != Part::Network || !has_virtuals(app) {
        return x;
    }
    let text = if app.has_virtuals {
        "v hide virtual ones".into()
    } else {
        let hidden = app.model.adapters.iter().filter(|one| !one.1).count();
        format!("v show {hidden} virtual ones")
    };
    let spot = button(buf, x + 1, y, &text, false);
    app.hit(spot, Hit::Virtuals);
    sign(buf, spot.right(), y, " ", TEXT);
    spot.right() + 1
}

/// The only drive, as a line as long as all others.
fn alone(app: &App, buf: &mut Buffer, cols: Cols, y: u16, at: usize, scene: &Scene) {
    let one = scene.here.drives.get(at).copied().unwrap_or_default();
    let part = one.full.unwrap_or(0.0);
    put(buf, cols.x, y, cols.chart - cols.x - 1, "space", DIM);
    meter(buf, cols.chart, y, cols.width, part, fullness(part));
    let disk = app
        .model
        .now
        .disks
        .iter()
        .find(|disk| disk.mount == app.model.drives[at]);
    let left = disk.map(|disk| bytes(disk.total.saturating_sub(disk.used) as f64));
    let end = End {
        at: 1.0,
        color: Some(fullness(part)),
        number: format!("{:.0}%", part * 100.0),
        name: "full".into(),
        tone: TEXT,
        note: left.map_or(String::new(), |left| format!("{left} free")),
    };
    ends(buf, cols.ends(y, 1), vec![end], 6);
}

fn drive(app: &App, buf: &mut Buffer, spot: Rect, at: usize, scene: &Scene, is_on: bool) {
    let one = scene.here.drives.get(at).copied().unwrap_or_default();
    let part = one.full.unwrap_or(0.0);
    let end = spot.right();
    let tone = if is_on { HIGH } else { TEXT };
    let share = format!("{:.0}%", part * 100.0);
    let color = if part >= NEARLY_FULL { BAD } else { HIGH };
    // With room, also how much is left.
    let disk = app
        .model
        .now
        .disks
        .iter()
        .find(|disk| disk.mount == app.model.drives[at]);
    let left = disk.map(|disk| bytes(disk.total.saturating_sub(disk.used) as f64));
    let left = left.filter(|_| spot.width >= 30 && !scene.is_past);
    let left = left.map_or(String::new(), |left| format!("{left} free"));
    let end = if left.is_empty() { end - 1 } else { end - 11 };
    right(buf, spot.right() - 1, spot.y, &left, DIM);
    right_bold(buf, end, spot.y, &share, color);
    let longest = app
        .model
        .drives
        .iter()
        .map(|name| width(name))
        .max()
        .unwrap_or(0);
    let name = longest.min((end - spot.x).saturating_sub(9)).min(24);
    put(buf, spot.x, spot.y, name, &app.model.drives[at], tone);
    let from = spot.x + name + 1;
    let long = (end - 4).saturating_sub(from + u16::from(share.len() > 3));
    meter(buf, from, spot.y, long, part, fullness(part));
}

fn adapter(app: &App, buf: &mut Buffer, spot: Rect, at: usize, scene: &Scene, is_on: bool) {
    let one = scene.here.adapters.get(at).copied().unwrap_or_default();
    let tone = if is_on { HIGH } else { TEXT };
    let (up, down) = (bytes(one.flow[0]), bytes(one.flow[1]));
    let room = spot.width.saturating_sub(15);
    put(
        buf,
        spot.x,
        spot.y,
        room.min(16),
        &app.model.adapters[at].0,
        tone,
    );
    let x = spot.x + room.min(17);
    sign(buf, x, spot.y, "↓", IN);
    right(buf, x + 6, spot.y, &down, HIGH);
    sign(buf, x + 8, spot.y, "↑", OUT);
    right(buf, x + 14, spot.y, &up, HIGH);
}

/// One line for each drive or adapter, when their part has the whole page.
pub fn rows(app: &mut App, buf: &mut Buffer, cols: Cols, area: Rect, part: Part, scene: &Scene) {
    let all: Vec<usize> = match part {
        Part::Disk => (0..app.model.drives.len()).collect(),
        _ => app.adapters().collect(),
    };
    if all.is_empty() || area.height < 2 {
        return;
    }
    let rows = area.height - 1;
    let each = (rows / all.len() as u16).clamp(1, 3);
    let of = |column: &crate::model::Column, at: usize| {
        let parts = if part == Part::Disk {
            &column.drives
        } else {
            &column.adapters
        };
        let one = parts.get(at).copied().unwrap_or_default();
        if part == Part::Disk {
            one.flow
        } else {
            [one.flow[1], one.flow[0]]
        }
    };
    let highest = scene.highest(|column| {
        let sizes = all.iter().flat_map(|at| of(column, *at));
        sizes.fold(0.0, f64::max)
    });
    let top = parts::round_up(highest.max(1024.0 * 1024.0));
    let words = if part == Part::Disk {
        "each drive"
    } else {
        "each adapter"
    };
    let text = format!("{words} by itself, up to {}", per_second(top));
    put(buf, cols.chart, area.y, cols.width, &text, DIM);
    for (n, at) in (0..rows / each).zip(all) {
        let graph = cols.chart(area.y + 1 + n * each, each);
        scene.axis.plate(buf, graph);
        for (side, color) in [(1, OUT), (0, IN)] {
            let trace = scene.trace(|column| Some(height(of(column, at)[side] / top)));
            parts::small(buf, graph, trace, Ink::Plain(color));
        }
        let side = cols.ends(graph.y, 1);
        if part == Part::Disk {
            drive(app, buf, side, at, scene, app.chosen(part) == Some(at));
            app.hit(
                Rect {
                    height: each,
                    ..side
                },
                Hit::DriveAt(at),
            );
        } else {
            adapter(app, buf, side, at, scene, app.chosen(part) == Some(at));
            app.hit(
                Rect {
                    height: each,
                    ..side
                },
                Hit::AdapterAt(at),
            );
        }
    }
}

/// One line for each graphics card. Returns where the ruled line is free.
pub fn cards(
    app: &mut App,
    buf: &mut Buffer,
    cols: Cols,
    y: u16,
    place: Place,
    scene: &Scene,
) -> u16 {
    let is_on = app.picked == Some(Pick::Part(Part::Cards));
    let x = rule(buf, cols, y, "GRAPHICS", Some(&scene.axis), is_on);
    let gpus = app.model.now.gpus.clone();
    let name = gpus
        .first()
        .map_or("", |gpu| gpu.name.trim_start_matches("NVIDIA "));
    let name = match gpus.len() {
        1 => name.to_owned(),
        number => format!("{number} × {name}"),
    };
    let x = say(buf, x, y, cols.end, &name, DIM);
    if usize::from(place.rows) < gpus.len() {
        beside_each_other(
            app,
            buf,
            Rect::new(cols.x, y + 1, cols.end - cols.x, place.rows),
            scene,
        );
        return x;
    }
    let each = (place.rows / gpus.len().max(1) as u16).clamp(1, 6);
    for (n, gpu) in (0..place.rows / each).zip(&gpus) {
        let at = usize::from(n);
        let graph = cols.chart(y + 1 + n * each, each);
        scene.axis.plate(buf, graph);
        let trace = scene.trace(|column| Some(height(column.cards.get(at)?[0] / 100.0)));
        parts::small(
            buf,
            graph,
            trace,
            Ink::Height(|height| ramp(height * height)),
        );
        scene.axis.light(buf, graph);
        let [used, memory] = scene.here.cards.get(at).copied().unwrap_or_default();
        let mut notes = Vec::new();
        if let Some(total) = gpu.memory_total.filter(|total| *total > 0) {
            let used = total as f64 * memory / 100.0;
            notes.push(if cols.end - cols.ends >= 40 {
                format!("{} of {}", bytes(used), bytes(total as f64))
            } else {
                bytes(used)
            });
        }
        // These are only known now.
        if !scene.is_past && scene.axis.cursor.is_none() {
            notes.extend(gpu.celsius.map(|heat| format!("{heat:.0}°C")));
            notes.extend(gpu.watts.map(|watts| format!("{watts:.0}W")));
        }
        let (number, note) = if gpu.asleep {
            ("0%".into(), "asleep".into())
        } else {
            (percent(used), notes.join(" "))
        };
        let end = End {
            at: height(used / 100.0),
            color: Some(ramp(used / 100.0)),
            number,
            name: if gpus.len() > 1 {
                format!("card {}", n + 1)
            } else {
                "busy".into()
            },
            tone: TEXT,
            note,
        };
        ends(buf, cols.ends(graph.y, each), vec![end], 5);
        app.live_graph(graph, &scene.axis);
    }
    x
}

/// Many cards in few rows.
fn beside_each_other(app: &App, buf: &mut Buffer, area: Rect, scene: &Scene) {
    let gpus = &app.model.now.gpus;
    let across = (gpus.len() as u16)
        .div_ceil(area.height)
        .min(area.width / 20)
        .max(1);
    let each = (area.width + 3) / across;
    let small = Scene::narrow(scene, each.saturating_sub(20));
    for (n, (gpu, [used, memory])) in
        (0..across * area.height).zip(gpus.iter().zip(&scene.here.cards))
    {
        let (x, y) = (area.x + n % across * each, area.y + n / across);
        right(buf, x + 2, y, &(n + 1).to_string(), DIM);
        let graph = Rect::new(x + 3, y, each.saturating_sub(20), 1);
        fill(buf, graph, PLATE);
        let at = usize::from(n);
        let trace = small.trace(|column| Some(height(column.cards.get(at)?[0] / 100.0)));
        parts::small(
            buf,
            graph,
            trace,
            Ink::Height(|height| ramp(height * height)),
        );
        let end = graph.right() + 5;
        right_bold(buf, end, y, &percent(*used), HIGH);
        let total = gpu.memory_total.unwrap_or(0) as f64;
        if total > 0.0 {
            put(buf, end + 1, y, 8, &format!("mem {memory:.0}%"), DIM);
        }
    }
}

/// One line for each sensor, from cold to the point where it is too hot.
pub fn heat(
    app: &mut App,
    buf: &mut Buffer,
    cols: Cols,
    y: u16,
    place: Place,
    scene: &Scene,
) -> u16 {
    let is_on = app.picked == Some(Pick::Part(Part::Heat));
    let x = rule(buf, cols, y, "TEMPERATURES", Some(&scene.axis), is_on);
    let text = format!("each line from {COLD:.0} to {WARM:.0}°C");
    let x = say(buf, x, y, cols.end, &text, DIM);
    // The hottest ones first, when there is not enough room for all.
    let mut all: Vec<usize> = (0..app.model.sensors.len()).collect();
    let now = |at: &usize| scene.here.heats.get(*at).copied().flatten().unwrap_or(0.0);
    if all.len() > usize::from(place.rows) {
        all.sort_by(|a, b| now(b).total_cmp(&now(a)));
    }
    let each = (place.rows / all.len().max(1) as u16).clamp(1, 4);
    let part = |heat: f64| ((heat - COLD) / (WARM - COLD)).clamp(0.0, 1.0);
    for (n, at) in (0..place.rows / each).zip(all) {
        let graph = cols.chart(y + 1 + n * each, each);
        scene.axis.plate(buf, graph);
        let trace = scene.trace(|column| Some(part((*column.heats.get(at)?)?)));
        let ink = |height| {
            if height >= part_of_hot() {
                BAD
            } else {
                ramp(height)
            }
        };
        parts::small(buf, graph, trace, Ink::Height(ink));
        scene.axis.light(buf, graph);
        let heat = now(&at);
        let label = &app.model.sensors[at];
        let end = End {
            at: part(heat),
            color: Some(ink(part(heat))),
            number: format!("{heat:.0}°C"),
            name: sensor(label),
            tone: TEXT,
            note: if sensor(label) == *label {
                String::new()
            } else {
                label.clone()
            },
        };
        ends(buf, cols.ends(graph.y, each), vec![end], 5);
        app.live_graph(graph, &scene.axis);
    }
    x
}

fn part_of_hot() -> f64 {
    (HOT - COLD) / (WARM - COLD)
}

/// Plain words for sensors that are named after their driver.
pub fn sensor(label: &str) -> String {
    let (driver, part) = label.split_once(' ').unwrap_or((label, ""));
    match (driver, part) {
        ("k10temp" | "zenpower", "Tctl" | "Tdie") | ("coretemp", "Package id 0") => {
            "processor".into()
        }
        ("k10temp", part) if part.starts_with("Tccd") => {
            format!("processor die {}", part.trim_start_matches("Tccd"))
        }
        ("coretemp", part) if part.starts_with("Core ") => {
            format!("processor {}", part.to_lowercase())
        }
        ("nouveau", _) | ("amdgpu", "edge") => "graphics card".into(),
        ("nvme", "Composite" | "") => "solid state drive".into(),
        ("r8169" | "igb" | "e1000e" | "igc", _) => "network card".into(),
        ("acpitz", _) => "mainboard".into(),
        _ => label.into(),
    }
}

/// The battery in one line: how full it is, and for how long.
pub fn battery(app: &App, buf: &mut Buffer, cols: Cols, y: u16) {
    rule(buf, cols, y, "BATTERY", None, false);
    for (y, battery) in (y + 1..).zip(&app.model.now.batteries) {
        let part = f64::from(battery.percent) / 100.0;
        let (words, is_low) = crate::words::battery(battery);
        let color = if is_low { WARN } else { IN };
        meter(buf, cols.chart, y, cols.width, part, color);
        let spot = cols.ends(y, 1);
        sign(buf, spot.x, y, "●", color);
        right_bold(buf, spot.x + 7, y, &percent(part * 100.0), HIGH);
        let next = put(buf, spot.x + 8, y, spot.width - 8, &words, TEXT);
        if let Some(watts) = battery.watts.filter(|watts| *watts > 0.05) {
            put(
                buf,
                next + 2,
                y,
                spot.right().saturating_sub(next + 2),
                &format!("{watts:.0}W"),
                DIM,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensors_have_names_for_people() {
        assert_eq!(sensor("k10temp Tctl"), "processor");
        assert_eq!(sensor("k10temp Tccd2"), "processor die 2");
        assert_eq!(sensor("nct6798 SYSTIN"), "nct6798 SYSTIN");
    }

    #[test]
    fn drives_stand_in_full_rows() {
        assert_eq!(across(111, 12, 2, Part::Disk), 6);
        assert_eq!(across(218, 12, 2, Part::Disk), 6);
        assert_eq!(across(80, 1, 1, Part::Disk), 1);
        assert_eq!(
            across(78, 12, 1, Part::Disk),
            4,
            "the others are counted at the end"
        );
    }
}
