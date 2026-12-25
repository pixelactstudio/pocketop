//! The stage: one part of the machine, very large. All parts are told in the same order: the number, the
//! last minutes, what it is made of, and which programs cause it.

use kit::rows::Sort;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Part};
use crate::bands;
use crate::cells;
use crate::devices;
use crate::land::{self, Land, amount, fields, split};
use crate::memory;
use crate::model::{CPU, DOWN, KERNEL, MEMORY, READ, UP, Use, WRITE, is_of_processor, totals};
use crate::paint::*;
use crate::processes;
use crate::scene::Scene;
use crate::sheets;
use crate::table::{self, Focus, Head as Column, Item, Table};
use crate::words::{battery, bytes, count, per_second, short, split_bytes, to_seconds, width};

/// From this width on, two parts with many words stand beside each other.
pub const BESIDE: u16 = 140;

/// The light that falls on the stage, for each entry of the list.
pub fn mood(app: &App, page: Page) -> Rgb {
    match page {
        Page::Now(Part::Cpu) => Rgb(86, 142, 255),
        Page::Now(Part::Memory) => Rgb(164, 122, 255),
        Page::Now(Part::Disk) => Rgb(42, 194, 196),
        Page::Now(Part::Network) => Rgb(82, 204, 130),
        Page::Now(Part::Graphics) => Rgb(232, 112, 208),
        Page::Now(Part::Heat) => Rgb(226, 210, 112),
        Page::Now(Part::Battery) => Rgb(160, 216, 96),
        Page::Processes => Rgb(128, 134, 255),
        Page::Services => Rgb(104, 170, 246),
        Page::Containers => Rgb(84, 188, 232),
        Page::Ports => Rgb(120, 186, 210),
        Page::History => Rgb(148, 160, 255),
        Page::Alerts => match sheets::worst(app) {
            kit::Trouble::None => Rgb(104, 170, 246),
            how => trouble(how),
        },
    }
}

/// The surface of the entry in the list and of the top of the stage, so that both are one.
pub fn lit(mood: Rgb) -> Rgb {
    mix(GROUND, mood, 0.2)
}

/// A number with its name.
pub struct Fact {
    pub word: String,
    pub value: String,
    pub color: Rgb,
}

pub fn fact(word: &str, value: impl Into<String>) -> Fact {
    Fact {
        word: word.into(),
        value: value.into(),
        color: HIGH,
    }
}

/// The top of the stage: what stands in the light.
pub struct Head {
    /// Large, with its unit.
    pub number: String,
    pub unit: &'static str,
    pub title: String,
    pub about: String,
    pub says: Vec<(String, Rgb)>,
    pub facts: Vec<Fact>,
}

/// Where the words of a head stand, for controls beside them.
pub struct Spots {
    /// After the title and what it is about.
    pub title: (u16, u16),
    pub end: u16,
}

/// How many rows the figures have in this area.
pub fn figure_rows(area: Rect, is_calm: bool) -> u16 {
    match area.height {
        0..34 => 3,
        34..60 => 5,
        _ if is_calm || area.width < 120 => 5,
        _ => 7,
    }
}

impl Head {
    /// Rows of a head, with the air around it.
    pub fn height(rows: u16) -> u16 {
        if rows > 3 { rows + 2 } else { rows }
    }

    pub fn draw(&self, buf: &mut Buffer, area: Rect, rows: u16, mood: Rgb) -> Spots {
        let is_roomy = rows > 3;
        let (x, y) = (area.x + 2, area.y + u16::from(is_roomy));
        let mut at = figures(buf, x, y, rows, &self.number, mood);
        // A small percent sign is a figure too. Other units are words.
        if self.unit == "%" {
            at = figures(buf, at, y, rows, self.unit, mood);
        } else {
            at = bold(buf, at, y + rows - 1, 5, self.unit, HIGH) + 1;
        }
        let x = at + if is_roomy { 3 } else { 1 };
        let end = area.right().saturating_sub(2);
        let room = |x: u16| end.saturating_sub(x);
        let y = y + if rows > 5 { 1 } else { 0 };
        let next = bold(buf, x, y, room(x), &self.title, mix(mood, HIGH, 0.25)) + 1;
        let mut title = next;
        if width(&self.about) + 1 < room(next) {
            title = put(buf, next + 1, y, room(next + 1), &self.about, DIM) + 1;
        }
        let spots = Spots {
            title: (title + 1, y),
            end,
        };
        if rows > 3 {
            say(buf, x, y + 1, end, &self.says);
        }
        let below = y + if rows > 3 { rows.min(6) - 2 } else { 1 };
        let mut x = x;
        for fact in &self.facts {
            let long = width(&fact.word).max(width(&fact.value));
            if x + long > end {
                break;
            }
            put(buf, x, below, long, &fact.word, DIM);
            bold(buf, x, below + 1, long, &fact.value, fact.color);
            x += long + if area.width >= 110 { 4 } else { 3 };
        }
        spots
    }
}

/// The first row of a part of the stage, with its name. Returns where the row goes on.
pub fn heading(buf: &mut Buffer, area: Rect, y: u16, title: &str, note: &str, mood: Rgb) -> u16 {
    let end = area.right().saturating_sub(2);
    let x = area.x + 2;
    let next = bold(buf, x, y, end - x, title, mix(mood, HIGH, 0.35)) + 2;
    if note.is_empty() || next >= end {
        return next;
    }
    put(buf, next, y, end - next, note, DIM) + 2
}

/// Leaves a row of air above the title when the area has at least so many rows.
pub fn aired(area: Rect, least: u16) -> Rect {
    if area.height < least {
        return area;
    }
    Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    }
}

/// The surface of what a part is made of.
pub fn shelf(mood: Rgb) -> Rgb {
    mix(GROUND, mood, 0.075)
}

/// Words about a choice, such as the drive, with an arrow to each side.
pub fn chooser(app: &mut App, buf: &mut Buffer, at: (u16, u16), part: Part, mood: Rgb) -> u16 {
    let (x, y) = at;
    let key = if part == Part::Disk { "d" } else { "n" };
    let text = format!("{key} ‹ {} ›", app.chosen_name(part));
    let spot = button(buf, x, y, &text, app.chosen(part).is_some(), mood);
    app.hit(spot, Hit::Turn(part, 1));
    app.hit(Rect { width: 5, ..spot }, Hit::Turn(part, -1));
    spot.right()
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, part: Part) {
    match part {
        Part::Graphics | Part::Heat => bands::draw(app, buf, area, part),
        Part::Battery => bands::batteries(app, buf, area),
        _ if app.has_cores => cells::all_cores(app, buf, area),
        _ => with_programs(app, buf, area, part),
    }
}

/// What only this moment tells, in the last row of the figures or beside the title.
pub fn then(app: &App) -> Option<String> {
    let at = app.cursor?;
    let ago = short((app.model.now.time - at) / 1000);
    Some(format!("as it was at {}, {ago} ago", to_seconds(at)))
}

/// Processor, memory, disk and network: all that has a cause.
fn with_programs(app: &mut App, buf: &mut Buffer, area: Rect, part: Part) {
    let mood = mood(app, Page::Now(part));
    let scene = Scene::live(&app.model, app.cursor, area.width);
    app.column = scene.axis.step as i64;
    let rows = figure_rows(area, false);
    let head = Head::height(rows);
    let plan = Plan::new(app, area, part, head);
    let sky_area = Rect {
        height: head + plan.land,
        ..area
    };
    sky(buf, sky_area, lit(mood), mix(GROUND, mood, 0.04));
    let words = words_of(app, &scene, part);
    let spots = words.draw(buf, area, rows, mood);
    let mut next = spots.title.0;
    if matches!(part, Part::Disk | Part::Network) {
        next = chooser(app, buf, spots.title, part, mood) + 1;
    }
    // At another time than now, the way back stands at the end of the row.
    if let Some(text) = then(app) {
        let y = spots.title.1;
        let back = "esc back to now";
        let x = spots.end.saturating_sub(width(back) + 2);
        if x > next {
            let spot = button(buf, x, y, back, false, mood);
            app.hit(spot, Hit::Key(KeyCode::Esc));
            if next + width(&text) + 2 < x {
                right_bold(buf, x - 2, y, &text, key_color(mood));
            }
        }
    }

    let graph = Rect {
        y: area.y + head,
        height: plan.land,
        ..area
    };
    let flag = app.cursor.map(to_seconds);
    let land = Land {
        part,
        scene: &scene,
        has_times: true,
        has_scale: true,
        mood,
    };
    land.draw(app, buf, graph, flag.as_deref());
    app.live_graph(
        Rect {
            height: graph.height - 1,
            ..graph
        },
        &scene.axis,
    );

    let parts = Rect {
        y: graph.bottom(),
        height: plan.parts,
        ..area
    };
    fill(buf, parts, shelf(mood));
    match part {
        Part::Cpu => cells::cores(app, buf, parts, &scene, mood),
        Part::Memory => memory::map(app, buf, parts, &scene, mood),
        Part::Disk => devices::drives(app, buf, parts, &scene, mood),
        _ => devices::adapters(app, buf, parts, &scene, mood),
    }

    let list = Rect {
        y: parts.bottom(),
        height: area.bottom().saturating_sub(parts.bottom()),
        ..area
    };
    programs(app, buf, list, &scene, part, mood);
}

/// How a stage divides its height.
struct Plan {
    /// With the row of its times.
    land: u16,
    parts: u16,
}

impl Plan {
    fn new(app: &App, area: Rect, part: Part, head: u16) -> Self {
        let room = area.height - head;
        let wants = match part {
            Part::Cpu => cells::cores_rows(app, area.width, room),
            Part::Memory => memory::map_rows(app, room),
            Part::Disk => devices::drives_rows(app, area.width, room),
            _ => devices::adapters_rows(app, area.width, room),
        };
        // The graph and the programs never leave.
        let parts = wants.min(room.saturating_sub(9));
        let left = room - parts;
        let programs = app.model.programs.len() as u16 + 3;
        let land = (left * 11 / 20)
            .max(left.saturating_sub(programs * 2))
            .clamp(5, 40);
        Self {
            land: land.min(left.saturating_sub(4)).max(2),
            parts,
        }
    }
}

/// The name of the program that does most of this, and its part of all.
fn most(app: &App, scene: &Scene, part: Part) -> Option<(String, Rgb, f64)> {
    let fields = fields(part);
    let size = |used: &Use| fields.iter().map(|field| used[*field]).sum::<f64>();
    let all = size(&scene.here.total);
    let groups = scene.here.groups.iter();
    let named = groups.filter(|one| &*app.model.groups[one.0].name != KERNEL);
    let most = named.max_by(|a, b| size(&a.1).total_cmp(&size(&b.1)))?;
    let group = &app.model.groups[most.0];
    let own = size(&most.1) / all.max(1e-9);
    (own > 0.05).then(|| (group.name.to_string(), name(group.hue), own))
}

/// The number, the sentence and the facts of a part.
fn words_of(app: &App, scene: &Scene, part: Part) -> Head {
    let model = &app.model;
    let now = &model.now;
    let here = &*scene.here;
    let mut says = Vec::new();
    let mut sentence = |mood: &str, before: &str, after: &str| {
        says.push((format!("{mood}. "), HIGH));
        if let Some((name, color, _)) = most(app, scene, part) {
            says.push((before.into(), TEXT));
            says.push((name, color));
            says.push((after.into(), TEXT));
        }
    };
    let mut facts: Vec<Fact> = Vec::new();
    let mut about = String::new();
    let (number, unit);
    let vitals = here.vitals;
    match part {
        Part::Cpu => {
            let used = here.total[CPU];
            let mood = match used {
                used if used > 90.0 => "At its limit",
                used if used > 40.0 => "Busy",
                used if used > 12.0 => "Working",
                _ => "Calm",
            };
            sentence(mood, "Most of the work comes from ", ".");
            (number, unit) = (format!("{used:.0}"), "%");
            about = model.processor();
            let most = scene.highest(|column| column.total[CPU]);
            facts.push(fact("highest", format!("{most:.0}%")));
            if let Some(heat) = vitals.heat {
                facts.push(hot("heat", heat));
            }
            if let Some(ghz) = vitals.ghz {
                facts.push(fact("clock", format!("{ghz:.1} GHz")));
            }
            if let Some(watts) = vitals.watts {
                facts.push(fact("power", format!("{watts:.0} W")));
            }
            if let Some(load) = now.cpu.as_ref().and_then(|cpu| cpu.load) {
                let load = load.map(|one| format!("{one:.1}")).join("  ");
                facts.push(fact("load, 1 5 15 min", load));
            }
            facts.push(fact("processes", now.processes.len().to_string()));
            facts.push(fact("up", short(now.uptime_secs as i64)));
        }
        Part::Memory => {
            let memory = now.memory.clone().unwrap_or_default();
            let used = here.total[MEMORY];
            let part = used / memory.total.max(1) as f64 * 100.0;
            let mood = match part {
                part if part > 92.0 => "Nearly full",
                part if part > 75.0 => "Quite full",
                part if part > 45.0 => "Half full",
                _ => "Much is free",
            };
            sentence(mood, "The largest is ", ".");
            (number, unit) = (format!("{part:.0}"), "%");
            facts.push(fact("used", bytes(used)));
            if let Some(free) = vitals.free {
                facts.push(fact("free", bytes(free)));
            }
            facts.push(fact("in all", bytes(memory.total as f64)));
            if let Some(cached) = vitals.cached {
                facts.push(fact("file cache", bytes(cached)));
            }
            if let Some(swap) = vitals.swap {
                let all = bytes(memory.swap_total as f64);
                facts.push(fact("swap", format!("{} of {all}", bytes(swap))));
            }
            let most = scene.highest(|column| column.total[MEMORY]);
            facts.push(fact("highest", bytes(most)));
        }
        _ => {
            let chosen = app.chosen(part);
            let of = |column: &crate::model::Column| match chosen {
                Some(at) => land::one_flow(column, part, at),
                None => fields(part).map(|field| column.total[field]),
            };
            let flow = of(here);
            let both = flow[0] + flow[1];
            let large = split_bytes(both);
            number = large.0;
            unit = match large.1 {
                "B" => "B/s",
                "K" => "K/s",
                "M" => "M/s",
                "G" => "G/s",
                _ => "T/s",
            };
            let is_quiet = both < 64.0 * 1024.0;
            let mood = if is_quiet { "Quiet" } else { "At work" };
            if chosen.is_none() && !is_quiet {
                sentence(mood, "Most of it is for ", ".");
            } else {
                says.push((format!("{mood}."), HIGH));
            }
            if part == Part::Network && !model.knows_network() {
                says.push((" Only the agent knows for whom.".into(), TEXT));
            }
            let words = if part == Part::Disk {
                ["read", "written"]
            } else {
                ["down", "up"]
            };
            for (word, value) in words.into_iter().zip(flow) {
                facts.push(fact(word, per_second(value)));
            }
            let most = scene.highest(|column| of(column).iter().sum());
            facts.push(fact("highest", per_second(most)));
            facts.extend(devices::facts(app, part, chosen));
        }
    }
    Head {
        number,
        unit,
        title: part.name().into(),
        about,
        says,
        facts,
    }
}

/// A temperature, in the color of trouble when it is one.
pub fn hot(word: &str, celsius: f64) -> Fact {
    let color = match celsius {
        heat if heat >= 95.0 => BAD,
        heat if heat >= 88.0 => WARN,
        _ => HIGH,
    };
    Fact {
        color,
        ..fact(word, format!("{celsius:.0}°C"))
    }
}

/// Which programs cause it, the heaviest first, with all colors of the graph.
pub fn programs(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, part: Part, mood: Rgb) {
    if area.height < 2 {
        app.scroll(Vec::new(), 1);
        return;
    }
    let (sort, focus, title) = match part {
        Part::Memory => (Sort::Memory, Focus::Memory, "WHO HAS IT"),
        Part::Disk => (Sort::Disk, Focus::Disk, "WHO USES IT"),
        Part::Network => (Sort::Network, Focus::Network, "WHO USES IT"),
        Part::Heat => (Sort::Cpu, Focus::Cpu, "WHO WORKS"),
        _ => (Sort::Cpu, Focus::Cpu, "WHO USES IT"),
    };
    let is_unknown = part == Part::Network && !app.model.knows_network();
    let title = if is_unknown { "PROGRAMS" } else { title };
    let items: Vec<Item> = processes::groups(app, sort)
        .iter()
        .map(|row| {
            let mut item = processes::item(app, row);
            // They are not open here, so there is nothing to fold.
            item.arrow = None;
            item.before = String::new();
            item
        })
        .collect();
    let note = if is_unknown {
        ""
    } else {
        "most in 4 minutes first"
    };
    let foot = u16::from(area.height >= 7);
    let list = Rect {
        height: area.height - foot,
        ..area
    };
    // Rows get higher when there are few of them.
    let each = if (list.height - 1) / 2 >= (items.len() as u16).min(8) {
        2
    } else {
        1
    };
    // The second row says what it is. With one row, a column at the end does.
    let heads = [Column::rest("what it is")];
    let table = Table {
        title,
        note,
        heads: if each == 1 { &heads } else { &[] },
        items: &items,
        focus,
        least: if area.width >= 150 && each == 1 {
            26
        } else {
            0
        },
        mood,
    };
    table::live(app, buf, list, &table, each);
    if foot > 0 {
        let row = Rect {
            y: list.bottom(),
            height: 1,
            ..area
        };
        rest(app, buf, row, scene, part);
    }
}

/// The colors of the graph that no single program has.
fn rest(app: &mut App, buf: &mut Buffer, row: Rect, scene: &Scene, part: Part) {
    let fields = fields(part);
    let layers = land::layers(&app.model, scene, fields);
    let is_split =
        app.chosen(part).is_none() && (part != Part::Network || app.model.knows_network());
    let mut x = row.x + 2;
    let end = row.right().saturating_sub(2);
    let mut others = 0.0;
    let mut system = 0.0;
    let single: &[_] = if fields[0] == fields[1] {
        &fields[..1]
    } else {
        &fields
    };
    for field in single {
        let (_, some, none) = split(&scene.here, &layers, *field);
        others += some;
        system += none;
    }
    let number = app.model.programs.len().saturating_sub(layers.len());
    let word = if part == Part::Memory {
        "the kernel and shared memory"
    } else {
        "the system itself"
    };
    if is_split {
        for (color, text, value) in [
            (OTHER, format!("{number} without a color"), others),
            (SYSTEM, word.into(), system),
        ] {
            let value = amount(fields[0], value);
            if x + width(&text) + width(&value) + 4 > end {
                return;
            }
            sign(buf, x, row.y, "■", mix(color, HIGH, 0.1));
            x = put(buf, x + 2, row.y, end - x, &text, DIM) + 1;
            x = bold(buf, x, row.y, end - x, &value, TEXT) + 4;
        }
    }
    let below = app.order.len().saturating_sub(app.top + app.fits);
    if below > 0 {
        let text = format!("↓ {below} more");
        if x + width(&text) < end {
            right(buf, end, row.y, &text, DIM);
        }
    }
}

/// The number at the side of the list, and how full the thing is where that makes sense.
pub struct Sign {
    pub number: String,
    /// What it says in a few words, for the row below its graph.
    pub note: String,
    pub color: Rgb,
}

/// What the list says about a part, from the last seconds.
pub fn sign_of(app: &App, part: Part) -> Sign {
    let model = &app.model;
    let now = &model.now;
    let recent = model.recent();
    let total = recent.total;
    let most = |sizes: [usize; 2]| {
        let size = |used: &Use| used[sizes[0]] + used[sizes[1]];
        let named = recent.groups.iter();
        let named = named.filter(|one| &*model.groups[one.0].name != KERNEL);
        let most = named.max_by(|a, b| size(&a.1).total_cmp(&size(&b.1)));
        most.filter(|one| size(&one.1) > 0.0)
            .map(|one| model.groups[one.0].name.to_string())
    };
    let mut color = DIM;
    let (number, note) = match part {
        Part::Cpu => {
            let who = most([CPU, CPU]).unwrap_or_default();
            (format!("{:.0}%", total[CPU]), who)
        }
        Part::Memory => {
            let all = now
                .memory
                .as_ref()
                .map_or(1.0, |memory| memory.total as f64);
            let part = total[MEMORY] / all * 100.0;
            if part > 92.0 {
                color = WARN;
            }
            let note = format!("{} of {}", bytes(total[MEMORY]), bytes(all));
            (format!("{part:.0}%"), note)
        }
        Part::Disk => {
            let number = per_second(totals(now)[READ] + totals(now)[WRITE]);
            let full = |disk: &kit::Disk| disk.used as f64 / disk.total.max(1) as f64;
            let disks = now.disks.iter().filter(|disk| disk.total > 0);
            let fullest = disks.max_by(|a, b| full(a).total_cmp(&full(b)));
            let note = fullest.map_or(String::new(), |disk| {
                if devices::is_full(app, disk) {
                    color = sheets::worst_of(app, &disk.mount).map_or(WARN, trouble);
                }
                format!("{} {:.0}% full", disk.mount, full(disk) * 100.0)
            });
            (number, note)
        }
        Part::Network => {
            let number = per_second(total[DOWN] + total[UP]);
            let note = format!("↓ {} ↑ {}", bytes(total[DOWN]), bytes(total[UP]));
            (number, note)
        }
        Part::Graphics => {
            let busiest = now.gpus.iter().filter_map(|gpu| gpu.usage).reduce(f32::max);
            let heat = now
                .gpus
                .iter()
                .filter_map(|gpu| gpu.celsius)
                .reduce(f32::max);
            let asleep = now.gpus.iter().filter(|gpu| gpu.asleep).count();
            let cards = count(now.gpus.len(), "card", "cards");
            let note = match heat {
                _ if asleep == now.gpus.len() => "asleep".into(),
                Some(heat) => format!("{cards}, {heat:.0}°C"),
                None => cards,
            };
            (
                busiest.map_or("·".into(), |most| format!("{most:.0}%")),
                note,
            )
        }
        Part::Heat => {
            let hottest = bands::hottest(app);
            if let Some((_, heat, limit)) = &hottest
                && *heat >= *limit - 5.0
            {
                color = WARN;
            }
            hottest.map_or(("·".into(), String::new()), |(label, heat, _)| {
                (format!("{heat:.0}°C"), bands::sensor(&label).0)
            })
        }
        Part::Battery => {
            let Some(first) = now.batteries.first() else {
                return Sign {
                    number: String::new(),
                    note: String::new(),
                    color,
                };
            };
            let (words, is_low) = battery(first);
            if is_low {
                color = WARN;
            }
            (format!("{:.0}%", first.percent), words)
        }
    };
    Sign {
        number,
        note,
        color,
    }
}

/// The heights of the small graph in the list, one for each cell.
pub fn small(app: &App, part: Part, width: u16) -> Vec<Option<f64>> {
    let model = &app.model;
    if part == Part::Battery {
        // Its charge hardly moves in some minutes, so this is a bar that is as full as the battery.
        let full = model
            .now
            .batteries
            .first()
            .map_or(0.0, |one| f64::from(one.percent) / 100.0);
        return (0..width)
            .map(|at| (at < share(width, full)).then_some(1.0))
            .collect();
    }
    let columns = model.columns(width);
    let is_real = |sensor: &str| is_of_processor(sensor);
    let has_real = model.sensors.iter().any(|sensor| is_real(sensor));
    let value = |column: &crate::model::Column| -> Option<f64> {
        let total = column.total;
        Some(match part {
            Part::Cpu => total[CPU] / 100.0,
            Part::Memory => {
                let all = model.now.memory.as_ref().map_or(1, |memory| memory.total);
                total[MEMORY] / all.max(1) as f64
            }
            Part::Disk => total[READ] + total[WRITE],
            Part::Network => total[DOWN] + total[UP],
            Part::Graphics => column.cards.iter().map(|card| card[0]).fold(0.0, f64::max) / 100.0,
            Part::Heat => {
                let heats = column.heats.iter().zip(&model.sensors);
                let own = heats.filter(|one| !has_real || is_real(one.1));
                let heat = own.filter_map(|one| *one.0).reduce(f64::max)?;
                (heat - 20.0) / 80.0
            }
            Part::Battery => return None,
        })
    };
    let values: Vec<Option<f64>> = columns
        .iter()
        .map(|column| column.is_there.then(|| value(column)).flatten())
        .collect();
    let least = match part {
        Part::Disk => 8.0 * 1024.0 * 1024.0,
        Part::Network => 256.0 * 1024.0,
        _ => return values,
    };
    let top = values.iter().flatten().copied().fold(least, f64::max) * 1.1;
    let part = |value: Option<f64>| value.map(|value| value / top);
    values.into_iter().map(part).collect()
}
