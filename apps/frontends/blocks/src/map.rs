//! The map: who has a block, how large it is, and what is written on it.

use kit::rows::Key;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph;
use crate::land::Block;
use crate::model::{CPU, DOWN, Field, Gid, MEMORY, READ, Trace, UP, Use, WRITE, Who};
use crate::paint::*;
use crate::records::Scene;
use crate::words::{bytes, fit, per_second, percent, width};

/// What the area of the blocks means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Measure {
    Memory,
    Cpu,
    Disk,
    Network,
}

pub const MEASURES: [(Measure, &str); 4] = [
    (Measure::Memory, "memory"),
    (Measure::Cpu, "cpu"),
    (Measure::Disk, "disk"),
    (Measure::Network, "network"),
];

impl Measure {
    pub fn next(self, by: usize) -> Self {
        let at = MEASURES.iter().position(|one| one.0 == self).unwrap_or(0);
        MEASURES[(at + by) % MEASURES.len()].0
    }

    pub fn of(self, used: &Use) -> f64 {
        match self {
            Self::Memory => used[MEMORY],
            Self::Cpu => used[CPU],
            Self::Disk => used[READ] + used[WRITE],
            Self::Network => used[DOWN] + used[UP],
        }
    }

    pub fn text(self, amount: f64) -> String {
        match self {
            Self::Memory => bytes(amount),
            Self::Cpu => percent(amount),
            _ => per_second(amount),
        }
    }

    /// How much a block changes before it moves. Work goes up and down all the time.
    fn calm(self) -> f64 {
        if self == Self::Memory { 0.1 } else { 0.3 }
    }
}

/// Which map it is. Each one keeps its own plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Town {
    All(Measure),
    /// Only the programs that share one block on the large map.
    Small(Measure),
    /// The processes of one program.
    Inside(Gid, Measure),
    /// A time in the past.
    Past(Measure),
}

impl Town {
    fn measure(self) -> Measure {
        match self {
            Self::All(it) | Self::Small(it) | Self::Inside(_, it) | Self::Past(it) => it,
        }
    }
}

/// One program or process.
struct Item {
    who: Who,
    name: String,
    /// What it is, in a few words.
    note: String,
    /// For the area.
    size: f64,
    used: Use,
    /// Its color in the graphs of the past.
    hue: Option<usize>,
}

/// The town and how much of it belongs to no program.
struct Census {
    items: Vec<Item>,
    rest: f64,
    /// What the rest used of the processor.
    rest_cpu: f64,
}

/// Work goes up and down, so the area is that of the last minute.
fn calm(app: &App, measure: Measure) -> crate::model::Column {
    if measure == Measure::Memory {
        app.model.here.clone()
    } else {
        app.model.calm(60)
    }
}

fn census(app: &App, town: Town, scene: Option<&Scene>) -> Census {
    let model = &app.model;
    let measure = town.measure();
    let program = |id: Gid, size: f64, used: Use| {
        let group = &model.groups[id];
        let number = model.program(id).map_or(0, |one| one.pids.len());
        let count = if number > 1 && scene.is_none() {
            format!(" ×{number}")
        } else {
            String::new()
        };
        Item {
            who: Who::Group(id),
            name: format!("{}{count}", group.name),
            note: crate::home::kind(app, id),
            size,
            used,
            hue: group.hue,
        }
    };
    let long = scene.map_or_else(|| calm(app, measure), |scene| scene.here.clone());
    let here = scene.map_or(&model.here, |scene| &scene.here);
    let items: Vec<Item> = match town {
        Town::All(_) | Town::Past(_) => long
            .groups
            .iter()
            .map(|(id, used)| program(*id, measure.of(used), here.group(*id)))
            .collect(),
        Town::Small(_) => {
            let small = app
                .plans
                .get(&Town::All(measure))
                .map_or(&[][..], |plan| &plan.small);
            let known = small.iter().filter_map(|who| match who {
                Who::Group(id) => Some(*id),
                Who::Process(_) => None,
            });
            known
                .map(|id| program(id, measure.of(&long.group(id)), here.group(id)))
                .collect()
        }
        Town::Inside(id, _) => {
            let pids = model.program(id).map_or(&[][..], |one| &one.pids);
            let known = pids.iter().filter_map(|pid| model.process(*pid));
            known
                .map(|process| Item {
                    who: Who::Process(process.pid),
                    name: process.name.clone(),
                    note: format!("{} {}", process.pid, arguments(&process.command)),
                    size: measure.of(&long.process(process.pid)),
                    used: here.process(process.pid),
                    hue: None,
                })
                .collect()
        }
    };
    let is_whole = matches!(town, Town::All(_) | Town::Past(_));
    let named: f64 = items.iter().map(|item| item.size).sum();
    let worked: f64 = items.iter().map(|item| item.used[CPU]).sum();
    let rest = measure.of(&long.total) - named;
    Census {
        items,
        rest: if is_whole { rest.max(0.0) } else { 0.0 },
        rest_cpu: (here.total[CPU] - worked).max(0.0),
    }
}

/// What a program was told, without its own path.
pub fn arguments(command: &str) -> &str {
    command
        .split_once(' ')
        .map_or(command, |(_, arguments)| arguments)
}

/// Draws a map, and keeps where its blocks are for the arrows and the mouse. `scene` is for the past.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, town: Town, scene: Option<&Scene>) {
    fill(buf, area, GROUND);
    let census = census(app, town, scene);
    let sizes: Vec<(Who, f64)> = census
        .items
        .iter()
        .map(|item| (item.who, item.size))
        .collect();
    let mut plan = app.plans.remove(&town).unwrap_or_default();
    plan.keep(area, &sizes, census.rest, town.measure().calm());
    let places = plan.places(area);
    let paper = Paper {
        app,
        scene,
        measure: town.measure(),
        total: measure_of_all(&census),
    };
    let mut blocks = Vec::new();
    for (block, spot) in &places {
        let (pick, color) = match block {
            Block::Own(who) => {
                let Some(item) = census.items.iter().find(|item| item.who == *who) else {
                    continue;
                };
                let color = work(item.used[CPU]);
                crate::paint::block(buf, *spot, color);
                paper.write(buf, *spot, item, color);
                (pick_of(app, *who), color)
            }
            Block::Small => {
                let small: Vec<&Item> = plan
                    .small
                    .iter()
                    .filter_map(|who| census.items.iter().find(|item| item.who == *who))
                    .collect();
                paper.small(buf, *spot, &small);
                (Pick::Small, WORK[0])
            }
            Block::Rest => {
                paper.rest(buf, *spot, &census);
                (Pick::System, SYSTEM)
            }
        };
        blocks.push((spot.around(), pick, color, *spot));
    }
    for (area, pick, _, spot) in &blocks {
        app.hit(*area, Hit::Pick(pick.clone()));
        if app.picked.as_ref() == Some(pick) {
            frame(buf, *spot, HIGH);
        }
    }
    app.blocks = blocks.into_iter().map(|one| (one.0, one.1)).collect();
    if places.is_empty() {
        let text = match town.measure() {
            Measure::Memory => "Nothing is known about the memory yet.",
            Measure::Cpu => "No program works now.",
            Measure::Disk => "No program reads or writes now.",
            Measure::Network if !app.has_agent() => {
                "Only the agent knows which program uses the network."
            }
            Measure::Network => "No program uses the network now.",
        };
        put(
            buf,
            area.x + 2,
            area.y + 1,
            area.width.saturating_sub(2),
            text,
            TEXT,
        );
    }
    app.plans.insert(town, plan);
}

fn measure_of_all(census: &Census) -> f64 {
    census.items.iter().map(|item| item.size).sum::<f64>() + census.rest
}

pub fn pick_of(app: &App, who: Who) -> Pick {
    Pick::Row(match who {
        Who::Group(id) => Key::Group(app.model.groups[id].name.to_string()),
        Who::Process(pid) => Key::Process(pid),
    })
}

/// Disk and network of a program in few words. Nothing for one that uses neither.
pub fn traffic(used: &Use) -> Vec<String> {
    let part = |name: &str, amount: f64| {
        (amount >= 1024.0).then(|| format!("{name} {}", per_second(amount)))
    };
    let parts = [
        part("disk", used[READ] + used[WRITE]),
        part("net", used[DOWN] + used[UP]),
    ];
    parts.into_iter().flatten().collect()
}

/// What all blocks of a map have in common.
struct Paper<'a> {
    app: &'a App,
    scene: Option<&'a Scene>,
    measure: Measure,
    total: f64,
}

impl Paper<'_> {
    fn trace(&self, who: Who, width: u16, field: Field) -> Trace {
        match (self.scene, who) {
            (Some(scene), Who::Group(id)) => scene.trace_of(id, width, field),
            _ => self.app.model.trace_of(who, width, field),
        }
    }

    /// The more room, the more it says: the name, its numbers, and then its last minutes.
    fn write(&self, buf: &mut Buffer, spot: Spot, item: &Item, color: Rgb) {
        let inside = spot.inside();
        let ink = on(color);
        let side = if inside.width >= 18 { 2 } else { 1 };
        let room = inside.width.saturating_sub(side * 2);
        if inside.height == 0 || room < 3 {
            return;
        }
        let (x, end) = (inside.x + side, inside.x + side + room);
        let is_large = inside.height >= 9 && room >= 24;
        let mut y = inside.y + u16::from(inside.height >= 8);
        let cpu = percent(item.used[CPU]);
        let is_past = self.scene.is_some();
        // The name counts most, so the number beside it gives way.
        let (size, amount) = (self.measure.text(item.size), bytes(item.used[MEMORY]));
        let chalked = item.hue.filter(|_| is_past);
        let mut start = x;
        if let Some(hue) = chalked {
            fill(buf, Rect::new(x, y, 1, 1), CHALK[hue]);
            start += 2;
        }
        let aside = match (inside.height, is_large) {
            // On a single row, the size is all that fits.
            (1, _) => size.clone(),
            _ => format!("{cpu} cpu"),
        };
        let has_aside = width(&item.name) + width(&aside) + 2 + (start - x) <= room;
        let name = if has_aside {
            end - start - width(&aside) - 2
        } else {
            end - start
        };
        bold(buf, start, y, name, &item.name, ink);
        if has_aside {
            bold(buf, end - width(&aside), y, width(&aside), &aside, ink);
        }
        y += 1;
        if y >= inside.bottom() {
            return;
        }
        let part = percent(100.0 * item.size / self.total.max(1e-9));
        let mut lines = Vec::new();
        let word = if self.measure == Measure::Memory {
            ""
        } else {
            " memory"
        };
        if self.measure == Measure::Memory {
            lines.push([format!("{amount} memory"), amount.clone()]);
        } else {
            lines.push([format!("{size} on average"), size]);
            lines.push([format!("{amount}{word}"), amount.clone()]);
        }
        if !has_aside {
            lines.push([format!("{cpu} cpu"), cpu.clone()]);
        }
        let parts = traffic(&item.used);
        let flows = parts.join("  ");
        if is_large {
            // Two lines are enough, so that the graphs have the rest.
            let first: Vec<&str> = lines.iter().map(|line| line[0].as_str()).collect();
            let next = put(buf, x, y, room, &first.join(", "), ink);
            let has_both = next + width(&flows) + 2 <= end;
            let of = format!("{part} of the map");
            if has_both {
                right(buf, end, y, &flows, ink);
            } else if next + width(&of) + 2 <= end {
                right(buf, end, y, &of, ink);
            }
            y += 1;
            let words = if has_both {
                item.note.as_str()
            } else {
                flows.as_str()
            };
            let next = put(buf, x, y, room, words, ink);
            if has_both && next + width(&of) + 2 <= end {
                right(buf, end, y, &of, ink);
            }
            y += 2;
            let area = Rect::new(x, y, room, inside.bottom().saturating_sub(y + 1));
            self.graphs(buf, area, item, color);
            return;
        }
        if width(&flows) <= room && !flows.is_empty() {
            lines.push([flows.clone(), flows]);
        } else {
            lines.extend(parts.into_iter().map(|part| [part.clone(), part]));
        }
        if matches!(item.who, Who::Process(_)) {
            lines.push([item.note.clone(), item.note.clone()]);
        }
        let bottom = inside.bottom() - u16::from(inside.height >= 8);
        for [long, short] in lines {
            if y >= bottom {
                return;
            }
            let text = if width(&long) <= room { long } else { short };
            put(buf, x, y, room, &fit(&text, room), ink);
            y += 1;
        }
        // What is left can still hold a small graph.
        if y + 2 < bottom && room >= 10 {
            let area = Rect::new(x, y, room, bottom - y);
            self.graph(buf, area, item, CPU, color);
        }
    }

    /// Both graphs, beside each other or one below the other.
    fn graphs(&self, buf: &mut Buffer, area: Rect, item: &Item, color: Rgb) {
        if area.height < 3 {
            return;
        }
        if area.width >= 52 && area.width > area.height * 3 {
            let each = (area.width - 3) / 2;
            let left = Rect {
                width: each,
                ..area
            };
            let right = Rect {
                x: area.right() - each,
                ..left
            };
            self.graph(buf, left, item, CPU, color);
            self.graph(buf, right, item, MEMORY, color);
        } else if area.height >= 10 {
            let each = (area.height - 1) / 2;
            let upper = Rect {
                height: area.height - each - 1,
                ..area
            };
            let lower = Rect {
                y: area.bottom() - each,
                height: each,
                ..area
            };
            self.graph(buf, upper, item, CPU, color);
            self.graph(buf, lower, item, MEMORY, color);
        } else {
            self.graph(buf, area, item, CPU, color);
        }
    }

    /// A graph with its name and the end of its scale above it.
    fn graph(&self, buf: &mut Buffer, area: Rect, item: &Item, field: Field, color: Rgb) {
        let trace = self.trace(item.who, area.width, field);
        let most = graph::highest(&trace);
        let ink = on(color);
        let time = match self.scene {
            Some(_) => "",
            None if area.width >= 34 => ", last 4 minutes",
            None => ", 4 min",
        };
        let (name, top, high) = if field == CPU {
            let top = graph::top_percent(most);
            (format!("cpu{time}"), top, format!("{top:.0}%"))
        } else {
            let top = graph::top_amount(most);
            (format!("memory{time}"), top, bytes(top))
        };
        let next = put(buf, area.x, area.y, area.width, &name, ink);
        let scale = format!("up to {high}");
        let end = area.right();
        if next + width(&scale) < end {
            right(buf, end, area.y, &scale, ink);
        }
        let mut place = Spot::of(area);
        place.top += 2;
        graph::soft(buf, place, &trace, top, color);
    }

    /// All small programs in one block, as a list with the color of each.
    fn small(&self, buf: &mut Buffer, spot: Spot, small: &[&Item]) {
        block(buf, spot, LAND);
        let inside = spot.inside();
        let side = if inside.width >= 18 { 2 } else { 1 };
        let room = inside.width.saturating_sub(side * 2);
        if inside.height == 0 || room < 3 {
            return;
        }
        let (x, end) = (inside.x + side, inside.x + side + room);
        let y = inside.y + u16::from(inside.height >= 6);
        let sum: f64 = small.iter().map(|item| item.size).sum();
        let all = [
            format!("{} small programs", small.len()),
            format!("{} small", small.len()),
        ];
        let name = all.iter().find(|name| width(name) <= room);
        let next = bold(buf, x, y, room, name.unwrap_or(&all[1]), HIGH);
        let sum = self.measure.text(sum);
        if next + width(&sum) + 2 <= end {
            right_bold(buf, end, y, &sum, HIGH);
        }
        let list = Rect::new(x, y + 1, room, (inside.bottom()).saturating_sub(y + 1));
        let per = (room / 22).max(1);
        let wide = (room + 2) / per;
        let fits = usize::from(per * list.height);
        // The number of them stands above already.
        if fits == 1 && small.len() > 1 {
            return;
        }
        for (n, item) in small.iter().take(fits).enumerate() {
            let (column, row) = (n as u16 % per, n as u16 / per);
            let (x, y) = (list.x + column * wide, list.y + row);
            let room = wide - 2;
            if n + 1 == fits && small.len() > fits {
                put(buf, x, y, room, &format!("+{} more", small.len() - n), DIM);
                return;
            }
            fill(buf, Rect::new(x, y, 2, 1), work(item.used[CPU]));
            let size = self.measure.text(item.size);
            // The name counts more than the number.
            let long = if room >= width(&size) + 9 {
                width(&size) + 1
            } else {
                0
            };
            put(
                buf,
                x + 3,
                y,
                room.saturating_sub(long + 3),
                &item.name,
                TEXT,
            );
            if long > 0 {
                right(buf, x + room, y, &size, DIM);
            }
        }
    }

    /// What belongs to no program.
    fn rest(&self, buf: &mut Buffer, spot: Spot, census: &Census) {
        block(buf, spot, SYSTEM);
        let inside = spot.inside();
        let side = if inside.width >= 18 { 2 } else { 1 };
        let room = inside.width.saturating_sub(side * 2);
        let (x, end) = (inside.x + side, inside.x + side + room);
        let y = inside.y + u16::from(inside.height >= 6);
        if inside.height == 0 {
            return;
        }
        let name = if room >= 17 {
            "the system itself"
        } else {
            "system"
        };
        let next = bold(buf, x, y, room, name, HIGH);
        let size = self.measure.text(census.rest);
        let is_beside = next + width(&size) + 2 <= end;
        if is_beside {
            right_bold(buf, end, y, &size, HIGH);
        }
        let mut lines = Vec::new();
        if !is_beside {
            lines.push(size);
        }
        let now = &self.app.model.now;
        match self.measure {
            Measure::Memory => {
                lines.push("kernel, drivers, shared memory".into());
                if let Some(memory) = now.memory.as_ref().filter(|_| self.scene.is_none()) {
                    if let Some(cached) = memory.cached {
                        lines.push(format!(
                            "and {} of files, given back when needed",
                            bytes(cached as f64)
                        ));
                    }
                    if memory.swap_total > 0 {
                        let (used, of) = (memory.swap_used as f64, memory.swap_total as f64);
                        lines.push(format!("swap {} of {}", bytes(used), bytes(of)));
                    }
                }
            }
            Measure::Cpu => lines.push("kernel, and programs that ran only briefly".into()),
            _ => lines.push("what no program accounts for".into()),
        }
        if self.measure != Measure::Cpu {
            lines.push(format!("{} cpu", percent(census.rest_cpu)));
        }
        let bottom = inside.bottom() - u16::from(inside.height >= 6);
        let mut y = y + 1;
        for line in &lines {
            let parts = crate::words::wrap(line, room);
            // Half a sentence says nothing.
            if usize::from(bottom.saturating_sub(y)) < parts.len() {
                continue;
            }
            for part in parts {
                put(buf, x, y, room, &part, TEXT);
                y += 1;
            }
        }
        if self.measure == Measure::Memory && self.scene.is_none() && y + 4 < bottom && room >= 20 {
            self.rest_graph(buf, Rect::new(x, y + 1, room, bottom - y - 1));
        }
    }

    fn rest_graph(&self, buf: &mut Buffer, area: Rect) {
        let trace = self.app.model.trace(area.width, |column| {
            let named: f64 = column.groups.iter().map(|one| one.1[MEMORY]).sum();
            column
                .is_known
                .then(|| (column.total[MEMORY] - named).max(0.0))
        });
        let top = graph::top_amount(graph::highest(&trace));
        put(buf, area.x, area.y, area.width, "memory, 4 min", TEXT);
        if area.width > 30 {
            right(
                buf,
                area.right(),
                area.y,
                &format!("up to {}", bytes(top)),
                TEXT,
            );
        }
        let mut place = Spot::of(area);
        place.top += 2;
        graph::soft(buf, place, &trace, top, SYSTEM);
    }
}
