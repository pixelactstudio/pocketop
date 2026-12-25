//! The side of the computer: processor with its cores, memory, disk, network and graphics cards, all
//! below each other on one axis of time.

use kit::{Disk, Gpu};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::cores::{self, Cores};
use crate::graph::{self, Look};
use crate::model::{Column, Gid, Row, What, totals};
use crate::paint::*;
use crate::parts::*;

/// Rows of each part. A part without a graph is not there.
#[derive(Debug, Clone, Copy, Default)]
pub struct Plan {
    graphs: [u16; 4],
    cores: u16,
    drives: u16,
    adapters: u16,
    cards: u16,
    /// A window with room for a few rows only.
    is_tiny: bool,
    /// Every core is only a bar, because there is no room for more.
    has_bars: bool,
}

impl Plan {
    /// Rows for everything, with one row of time on top and one between the parts.
    pub fn rows(&self) -> u16 {
        let singles = self.cores + self.drives + self.adapters + self.cards;
        let parts = self.graphs.iter().chain([&self.cards]);
        let count = parts.filter(|rows| **rows > 0).count() as u16;
        1 + self.graphs.iter().sum::<u16>() + singles + count.saturating_sub(1)
    }

    /// `rows` is the room for the computer. `is_roomy` lets every core and card have a larger graph.
    pub fn new(app: &App, width: u16, rows: u16, is_roomy: bool) -> Self {
        // What has no room gets shorter: first the graphs of single things, then the cards.
        let ways = [(true, true), (true, false), (false, true), (false, false)];
        let ways = ways.into_iter().filter(|way| is_roomy || !way.0);
        let mut plans = ways.map(|way| Self::least(app, width, way.0, way.1));
        let found = plans.find(|plan| plan.rows() <= rows);
        let mut plan = found.unwrap_or_else(|| {
            let mut plan = Self::least(app, width, false, false);
            plan.cores = cores::bar_rows(app.model.cores(), width - words_width(width));
            plan.has_bars = true;
            plan
        });
        if rows < 22 || plan.rows() > rows {
            return Self::tiny(app, width, rows);
        }
        let left = rows - plan.rows();
        // The processor gets the most, then the part that is chosen.
        let mut parts = if is_roomy {
            [30, 22, 24, 24]
        } else {
            [40, 20, 20, 20]
        };
        if let Some(what) = app.focus.filter(|_| !is_roomy) {
            parts[what as usize] += 40;
        }
        let all: u16 = parts.iter().sum();
        for (rows, part) in plan.graphs.iter_mut().zip(parts) {
            *rows += left * part / all;
        }
        plan.graphs[0] += rows - plan.rows();
        plan
    }

    /// The fewest rows with a graph for every part and every core by itself.
    pub fn least_rows(app: &App, width: u16) -> u16 {
        Self::least(app, width, false, false).rows()
    }

    fn least(app: &App, width: u16, is_roomy: bool, has_cards: bool) -> Self {
        let strip = width.saturating_sub(words_width(width) + 2);
        let mut plan = Self {
            graphs: [5, 4, 4, 4],
            cores: Cores::new(app.model.cores(), strip, is_roomy).rows,
            drives: cells(app.model.drives.len(), strip).1,
            adapters: cells(shown_adapters(app).len(), strip).1,
            ..Self::default()
        };
        let cards = cards(app).count() as u16;
        if cards > 0 && has_cards {
            plan.cards = if is_roomy {
                cards.clamp(3, 8)
            } else {
                cards.div_ceil(2).max(2)
            };
        }
        if is_roomy {
            // A row of air between a graph and the single parts below it.
            for rows in [&mut plan.cores, &mut plan.drives, &mut plan.adapters] {
                *rows += 1;
            }
        } else if app.focus != Some(What::Disk) {
            // In a small window only the part that is chosen shows all that it has.
            plan.drives = plan.drives.min(1);
        }
        plan
    }

    /// Everything has a few rows, and a part that is chosen has all of them.
    fn tiny(app: &App, width: u16, rows: u16) -> Self {
        let strip = width.saturating_sub(words_width(width) + 2);
        let count = app.model.cores();
        let mut plan = Self {
            is_tiny: true,
            ..Self::default()
        };
        let Some(what) = app.focus else {
            plan.graphs = [2, 2, 2, 2];
            plan.cores = cores::bar_rows(count, strip);
            plan.has_bars = true;
            plan.drives = 1;
            for what in [What::Network, What::Disk, What::Memory] {
                if plan.rows() > rows {
                    plan.graphs[what as usize] = 0;
                    plan.drives *= u16::from(what == What::Network);
                }
            }
            plan.graphs[0] += rows.saturating_sub(plan.rows());
            return plan;
        };
        match what {
            What::Cpu => {
                let grid = Cores::new(count, width, false).rows + 1;
                plan.cores = grid.min(rows.saturating_sub(3));
            }
            What::Memory => {}
            What::Disk => {
                let drives = cells(app.model.drives.len(), strip).1;
                plan.drives = drives.min(rows.saturating_sub(4));
            }
            What::Network => {
                let adapters = cells(shown_adapters(app).len(), strip).1;
                plan.adapters = adapters.min(rows.saturating_sub(4));
            }
        }
        plan.graphs[what as usize] = 1;
        plan.graphs[what as usize] += rows.saturating_sub(plan.rows());
        plan
    }
}

/// The graphics cards that say how busy they are, and those that sleep.
fn cards(app: &App) -> impl Iterator<Item = &Gpu> {
    let all = app.model.now.gpus.iter();
    all.filter(|card| card.usage.is_some() || card.asleep)
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, plan: &Plan) {
    let mut left = area;
    let live = Live::new(&app.model, columns_of(area.width));
    // The words of the axis stand over the first part.
    let mut top = 1;
    for what in What::ALL {
        let graph = plan.graphs[what as usize];
        if graph == 0 {
            continue;
        }
        let strip = match what {
            What::Cpu => plan.cores,
            What::Memory => 0,
            What::Disk => plan.drives,
            What::Network => plan.adapters,
        };
        let area = take(&mut left, top + graph + strip);
        let part = Part {
            live: &live,
            area,
            strip,
            has_time: top > 0,
            plan,
        };
        match what {
            What::Cpu => part.processor(app, buf),
            What::Memory => part.memory(app, buf),
            _ => part.devices(app, buf, what),
        }
        top = 0;
    }
    if plan.cards > 0 {
        graphics(app, buf, left, &live);
    }
}

/// Who uses the most of it, as the legend of a graph: the picked program first, then the heaviest ones
/// with their colors, then all smaller ones, and what is left for the system.
pub fn who_uses(app: &App, rows: &[Row], what: What, total: f64, room: usize) -> Vec<Said> {
    if room == 0 {
        return Vec::new();
    }
    let text = |amount: f64| match what {
        What::Cpu => percent(amount),
        What::Memory => bytes(amount),
        _ => rate(amount),
    };
    let lit = app.lit();
    let least = if what == What::Cpu { 0.05 } else { 1.0 };
    let mut named: Vec<(Gid, f64)> = rows
        .iter()
        .filter(|row| app.model.groups[row.id].hue.is_some() && lit != Some(row.id))
        .map(|row| (row.id, what.of(&row.now)))
        .filter(|one| one.1 >= least)
        .collect();
    named.sort_by(|a, b| b.1.total_cmp(&a.1));
    if let Some(id) = lit {
        let own = rows.iter().find(|row| row.id == id);
        named.insert(0, (id, own.map_or(0.0, |row| what.of(&row.now))));
    }
    named.truncate(if room > 2 { room - 2 } else { room });
    let line = |(id, amount): &(Gid, f64)| {
        let group = &app.model.groups[*id];
        said(&group.name, text(*amount))
            .marked(PROGRAM, hue(group.hue))
            .tone(if lit == Some(*id) { HIGH } else { TEXT })
    };
    let mut out: Vec<Said> = named.iter().map(line).collect();
    if room > 2 {
        let all: f64 = rows.iter().map(|row| what.of(&row.now)).sum();
        let small = all - named.iter().map(|one| one.1).sum::<f64>();
        let rest = [
            ("other programs", small, REST),
            ("the system", total - all, SYSTEM),
        ];
        // What programs read can come from memory, so what is left of a drive says nothing.
        let count = if matches!(what, What::Cpu | What::Memory) {
            2
        } else {
            1
        };
        for (word, amount, color) in rest.into_iter().take(count) {
            if amount >= least {
                out.push(said(word, text(amount)).marked(PROGRAM, color).tone(TEXT));
            }
        }
    }
    out
}

/// Rows of the words that are still free after the title and so many readings.
fn room(area: Rect, list: &[Said]) -> usize {
    let used = if is_airy(area) {
        list.len().max(3)
    } else {
        list.len()
    };
    usize::from(area.height).saturating_sub(1 + used)
}

/// One part of the computer, with a strip for its single things below the graph.
struct Part<'a> {
    live: &'a Live,
    area: Rect,
    strip: u16,
    has_time: bool,
    plan: &'a Plan,
}

impl Part<'_> {
    /// The surface with its words, and the graph with its lines of time.
    fn ground(&self, buf: &mut Buffer) -> (Rect, Rect) {
        let (left, picture) = surface(buf, self.area, self.strip);
        let top = u16::from(self.has_time);
        let graph = graph_of(Rect {
            y: picture.y + top,
            height: picture.height.saturating_sub(top),
            ..picture
        });
        let row = self.has_time.then_some(self.area.y);
        axis(buf, graph, self.live.from, self.live.step, row);
        (left, graph)
    }

    /// The words beside the graph, without those beside the strip.
    fn upper(&self, left: Rect) -> Rect {
        Rect {
            height: left.height - self.strip,
            ..left
        }
    }

    fn picture(&self, app: &App, full: f64) -> Picture<'_> {
        Picture {
            columns: &self.live.columns,
            is_live: true,
            full,
            lit: app.lit(),
        }
    }

    fn processor(&self, app: &mut App, buf: &mut Buffer) {
        let (left, graph) = self.ground(buf);
        let picture = self.picture(app, 100.0);
        picture.stacked(&app.model, buf, graph, What::Cpu);
        scale(buf, graph, What::Cpu, 100.0);
        let known = self.live.columns.iter().filter(|column| column.count > 0);
        if known.count() * 3 < self.live.columns.len() {
            let free = Rect {
                width: graph.width / 2,
                ..graph
            };
            empty(buf, free, "it fills from now on");
        }
        let now = &app.model.now;
        let used = totals(now)[0];
        let mut list = Vec::new();
        if let Some(heat) = app.model.heat() {
            let tone = if heat >= 90.0 { BAD } else { HIGH };
            list.push(said("heat", format!("{heat:.0}°C")).tone(tone));
        }
        if let Some(cpu) = &now.cpu {
            if let Some(watts) = cpu.watts {
                list.push(said("power", format!("{watts:.0} W")));
            }
            if let Some(mhz) = cpu.mhz.as_ref().filter(|all| !all.is_empty()) {
                let sum: f64 = mhz.iter().copied().map(f64::from).sum();
                let mean = sum / mhz.len() as f64 / 1000.0;
                list.push(said("clock", format!("{mean:.1} GHz")));
            }
            if let Some(load) = cpu.load {
                list.push(said("load", format!("{:.1}", load[0])));
            }
        }
        if self.plan.cards == 0 && cards(app).next().is_some() {
            let busy = said("graphics", format!("{:.0}%", mean_card(app)));
            list.insert(list.len().min(1), busy);
        }
        let upper = self.upper(left);
        let room = room(upper, &list);
        list.extend(who_uses(app, &app.model.rows, What::Cpu, used, room));
        let is_chosen = app.focus == Some(What::Cpu);
        let figure = format!("{used:.0}");
        words(buf, upper, "CPU", is_chosen, Some((&figure, "%")), &list);
        app.hit(left, Hit::Focus(What::Cpu));
        app.hit(graph, self.live.hit());
        if self.strip > 0 {
            self.cores(app, buf, left);
        }
    }

    fn cores(&self, app: &mut App, buf: &mut Buffer, left: Rect) {
        let count = app.model.cores();
        let title = format!("{count} CORES");
        let x = aside(left).x;
        if self.plan.has_bars {
            let strip = strip_of(self.area, self.strip);
            let next = bold(buf, x, strip.y, 20, &title, HIGH) + 1;
            let end = left.right() - 1;
            if count > 8 && next + 7 <= end {
                right(buf, end, strip.y, "c each", DIM);
            }
            let next = cores::bars(&app.model, buf, strip);
            if let Some((core, load)) = cores::busiest(&app.model).filter(|_| count > 8) {
                let text = format!("busiest {core}  {load:.0}%");
                if next + width(&text) < strip.right() {
                    right(buf, strip.right(), strip.bottom() - 1, &text, DIM);
                }
            }
            return;
        }
        if self.plan.is_tiny {
            // The grid takes the whole width, below a heading of its own.
            let below = Rect {
                y: self.area.bottom() - self.strip,
                height: self.strip,
                ..inside(self.area)
            };
            let layout = Cores::new(count, below.width, false);
            let next = bold(buf, below.x, below.y, 20, &title, HIGH) + 2;
            put(buf, next, below.y, below.width, "how busy each one is", DIM);
            let names = if layout.is_dense() { 11 } else { 0 };
            let grid = Rect {
                x: below.x + names,
                y: below.y + 1,
                width: below.width - names,
                height: below.height - 1,
            };
            for (row, name) in layout
                .names()
                .filter(|name| names > 0 && name.0 < grid.height)
            {
                put(buf, below.x, grid.y + row, names, &name, DIM);
            }
            layout.draw(&app.model, buf, grid);
            return;
        }
        let strip = strip_of(self.area, self.strip);
        let layout = Cores::fitting(count, strip.width, self.strip);
        let strip = strip_of(self.area, layout.rows);
        let next = bold(buf, x, strip.y, 20, &title, HIGH) + 1;
        if layout.is_dense() {
            put(buf, x, strip.y + 1, 9, "how busy", DIM);
            for (row, name) in layout.names().filter(|name| name.0 < strip.height) {
                right(buf, left.right() - 1, strip.y + row, &name, DIM);
            }
        } else if layout.rows > 1 {
            let end = aside(left).right();
            put(buf, x, strip.y + 1, end - x, "how busy each one is", DIM);
            if let Some((core, load)) = cores::busiest(&app.model).filter(|_| layout.rows > 2) {
                put(buf, x, strip.y + 2, end - x, "busiest", DIM);
                let text = format!("core {core}  {load:.0}%");
                right(buf, end, strip.y + 2, &text, TEXT);
            }
        } else {
            put(buf, next, strip.y, 14, "each by itself", DIM);
        }
        layout.draw(&app.model, buf, strip);
    }

    fn memory(&self, app: &mut App, buf: &mut Buffer) {
        let (left, graph) = self.ground(buf);
        let model = &app.model;
        let used = totals(&model.now)[1];
        let columns = self.live.columns.iter();
        let highest = columns.map(|column| column.total[1]).fold(used, f64::max);
        let full = full(model, What::Memory, highest);
        let picture = self.picture(app, full);
        picture.stacked(model, buf, graph, What::Memory);
        scale(buf, graph, What::Memory, full);
        let mut list = Vec::new();
        let mut part = 0.0;
        if let Some(memory) = &model.now.memory {
            let free = memory.available;
            let free = free.unwrap_or(memory.total.saturating_sub(memory.used));
            part = used / memory.total.max(1) as f64 * 100.0;
            list.push(said("used", bytes(used)));
            list.push(said("free", bytes(free as f64)));
            list.push(said("of", bytes(memory.total as f64)));
            // The readings that matter less stand at the end, when there is room for programs too.
            let mut last = Vec::new();
            if memory.swap_total > 0 {
                last.push(said("swapped to disk", bytes(memory.swap_used as f64)));
            }
            if let Some(cached) = memory.cached {
                last.push(said("files kept ready", bytes(cached as f64)));
            }
            last.truncate(room(left, &list).saturating_sub(5) / 2);
            list.extend(last);
            let room = room(left, &list);
            list.extend(who_uses(app, &model.rows, What::Memory, used, room));
        }
        let is_chosen = app.focus == Some(What::Memory);
        let figure = format!("{part:.0}");
        words(buf, left, "MEMORY", is_chosen, Some((&figure, "%")), &list);
        app.hit(left, Hit::Focus(What::Memory));
        app.hit(graph, self.live.hit());
    }

    /// Disk or network: one graph with two directions, and all drives or adapters below it.
    fn devices(&self, app: &mut App, buf: &mut Buffer, what: What) {
        let (left, graph) = self.ground(buf);
        let one = values(app, &self.live.columns, what);
        let kinds = directions(what);
        let highest = match &one {
            Some(values) => values.iter().flatten().copied().fold(0.0, f64::max),
            None => {
                let columns = self.live.columns.iter();
                let all = columns.flat_map(|column| kinds.map(|kind| column.total[kind]));
                all.fold(0.0, f64::max)
            }
        };
        let full = full(&app.model, what, highest);
        let picture = self.picture(app, full);
        picture.mirrored(&app.model, buf, graph, what, one.as_deref());
        scales(buf, graph, what, full);
        if highest < 1.0 && graph.width > 50 && graph.height > 2 {
            let text = match what {
                What::Disk => "nothing read or written in these minutes",
                _ => "nothing sent or received in these minutes",
            };
            empty(buf, graph, text);
        }
        let upper = self.upper(left);
        let mut list = if what == What::Disk {
            read_disk(app)
        } else {
            read_network(app)
        };
        // Nobody knows which programs used one drive or one adapter.
        if one.is_none() {
            let total = what.of(&totals(&app.model.now));
            let is_known = what == What::Disk || app.model.knows_network();
            if !is_known && room(upper, &list) > 0 {
                let why = if app.model.extra.source.agent {
                    "by program: not measured"
                } else {
                    "by program: needs agent"
                };
                list.push(said(why, String::new()));
            } else if upper.height > 7 {
                let room = room(upper, &list);
                list.extend(who_uses(app, &app.model.rows, what, total, room));
            } else if app.lit().is_some() {
                list.truncate(2);
                list.extend(who_uses(app, &app.model.rows, what, total, 1));
            }
        }
        let is_chosen = app.focus == Some(what);
        words(buf, upper, what.title(), is_chosen, None, &list);
        app.hit(upper, Hit::Focus(what));
        app.hit(graph, self.live.hit());
        switcher(app, buf, left, what);
        if self.strip > 0 {
            self.singles(app, buf, left, what);
        }
    }

    /// All drives or adapters in a strip, with the choice of all of them together on its left.
    fn singles(&self, app: &mut App, buf: &mut Buffer, left: Rect, what: What) {
        let model = &app.model;
        let (count, real, chosen) = if what == What::Disk {
            let count = model.drives.len();
            (count, count, app.drive)
        } else {
            let real = model.adapters.iter().filter(|one| one.1).count();
            (shown_adapters(app).len(), real, app.adapter)
        };
        let wide = strip_of(self.area, self.strip).width;
        let rows = cells(count, wide).1.min(self.strip);
        let strip = strip_of(self.area, rows);
        let x = aside(left).x;
        let text = match (what, real) {
            (What::Disk, 1) => "the only drive".into(),
            (What::Disk, _) => format!("all {real} drives"),
            (_, 0 | 1) => "all adapters".into(),
            _ => format!("all {real} adapters"),
        };
        let spot = Rect::new(x, strip.y, width(&text) + 2, 1);
        chip(buf, spot, &text, chosen.is_none());
        app.hit(spot, Hit::Device(what, None));
        let (key, at) = (if what == What::Disk { "d" } else { "n" }, left.right() - 8);
        if spot.right() < at && count > 1 {
            bold(buf, at, strip.y, 1, key, HIGH);
            put(buf, at + 2, strip.y, 5, "next", DIM);
            app.hit(Rect::new(at, strip.y, 7, 1), Hit::Switch(what, 1));
        }
        if strip.height > 1 {
            let text = match what {
                What::Disk if left.width < 24 => "▲ read  ▼ write",
                What::Disk => "▲ read  ▼ written now",
                _ => "▲ up  ▼ down  now",
            };
            put(buf, x, strip.y + 1, left.width - 3, text, DIM);
        }
        if what == What::Disk && self.plan.is_tiny && app.focus.is_none() {
            fullest_drives(app, buf, strip);
        } else if what == What::Disk {
            drives(app, buf, strip);
        } else {
            adapters(app, buf, strip);
        }
    }
}

/// The readings of the drive in the graph, or of all.
fn read_disk(app: &App) -> Vec<Said> {
    let now = &app.model.now;
    let mount = app.drive.map(|at| &app.model.drives[at]);
    let disk = mount.and_then(|mount| now.disks.iter().find(|disk| disk.mount == *mount));
    let total = totals(now);
    let [read, written] = disk.map_or([total[2], total[3]], |d| [d.read_rate, d.write_rate]);
    let mut list = vec![
        said("read", rate(read)).marked("▲", AQUA),
        said("written", rate(written)).marked("▼", ICE),
    ];
    let tone = |part: f64| if part >= NEARLY { BAD } else { HIGH };
    if let Some(disk) = disk {
        let part = part_of(disk);
        let free = disk.total.saturating_sub(disk.used) as f64;
        list.push(said("full", format!("{:.0}%", part * 100.0)).tone(tone(part)));
        list.push(said("free", bytes(free)).tone(tone(part)));
        list.push(said("used", bytes(disk.used as f64)));
        if let Some(busy) = disk.busy {
            list.push(said("busy", percent(f64::from(busy))));
        }
    } else if let Some(disk) = fullest(&now.disks) {
        let part = part_of(disk);
        let text = format!("{} {:.0}%", fit(&disk.mount, 12), part * 100.0);
        list.push(said("fullest", text).tone(tone(part)));
    }
    list
}

fn fullest(disks: &[Disk]) -> Option<&Disk> {
    disks
        .iter()
        .max_by(|a, b| part_of(a).total_cmp(&part_of(b)))
}

fn read_network(app: &App) -> Vec<Said> {
    let now = &app.model.now;
    let name = app.adapter.map(|at| &app.model.adapters[at].0);
    let one = name.and_then(|name| now.networks.iter().find(|one| one.name == *name));
    let shown = now.networks.iter().filter(|network| match one {
        Some(one) => one.name == network.name,
        None => network.physical,
    });
    let (mut rates, mut sums) = ([0.0; 2], [0.0; 2]);
    for network in shown {
        rates[0] += network.up_rate;
        rates[1] += network.down_rate;
        sums[0] += network.up_total as f64;
        sums[1] += network.down_total as f64;
    }
    vec![
        said("up", rate(rates[0])).marked("▲", AQUA),
        said("down", rate(rates[1])).marked("▼", ICE),
        said("up since the start", bytes(sums[0])),
        said("down since then", bytes(sums[1])),
    ]
}

/// How many cells for single things stand side by side, and how many rows they need.
fn cells(count: usize, width: u16) -> (u16, u16) {
    let count = count.min(999) as u16;
    let across = match width {
        0..56 => 1,
        56..80 => 2,
        _ if count <= 3 || width < 104 => 3,
        _ => 4,
    };
    (across, count.div_ceil(across))
}

/// Where each cell of a strip is.
fn cell(strip: Rect, count: usize, i: u16) -> Rect {
    let (across, _) = cells(count, strip.width);
    let wide = (strip.width + 2) / across;
    Rect {
        x: strip.x + (i % across) * wide,
        y: strip.y + i / across,
        width: wide - 2,
        height: 1,
    }
}

/// The adapters that the list names: all real ones, and the others when one of them is chosen. Nothing
/// stands for all that are hidden.
fn shown_adapters(app: &App) -> Vec<Option<usize>> {
    let all = &app.model.adapters;
    let of = |is_real: bool| {
        let own = (0..all.len()).filter(move |at| all[*at].1 == is_real);
        own.map(Some)
    };
    let mut out: Vec<Option<usize>> = of(true).collect();
    if app.virtuals || app.adapter.is_some_and(|at| !all[at].1) {
        out.extend(of(false));
    } else if of(false).next().is_some() {
        out.push(None);
    }
    out
}

/// The name of what the graph shows, between two arrows that switch it.
pub fn switcher(app: &mut App, buf: &mut Buffer, words: Rect, what: What) {
    let inner = aside(words);
    let start = inner.x + width(what.title()) + 1;
    let end = inner.right();
    let mut name = app.device_name(what);
    if start + width(&name) + 4 > end && name.starts_with("all ") {
        name = "all".into();
    }
    let long = (width(&name) + 4).min(end - start);
    let spot = Rect::new(end - long, words.y, long, 1);
    fill(buf, spot, LIT);
    put(buf, spot.x, spot.y, 1, "◄", TEXT);
    bold(buf, spot.x + 2, spot.y, long - 4, &name, HIGH);
    put(buf, spot.right() - 1, spot.y, 1, "►", TEXT);
    let half = long / 2;
    let before = Rect {
        width: half,
        ..spot
    };
    let after = Rect {
        x: spot.x + half,
        width: long - half,
        ..spot
    };
    app.hit(before, Hit::Switch(what, -1));
    app.hit(after, Hit::Switch(what, 1));
}

/// Of the chosen drive or adapter, what came in and went out in each column.
fn values(app: &App, columns: &[Column], what: What) -> Option<Vec<[f64; 2]>> {
    let at = if what == What::Disk {
        app.drive
    } else {
        app.adapter
    }?;
    let of = |column: &Column| {
        let list = if what == What::Disk {
            &column.drives
        } else {
            &column.adapters
        };
        list.get(at).copied().unwrap_or_default()
    };
    Some(columns.iter().map(of).collect())
}

fn part_of(disk: &Disk) -> f64 {
    disk.used as f64 / disk.total.max(1) as f64
}

/// Two rates with their directions, as far as something moves.
fn rates(buf: &mut Buffer, end: u16, y: u16, up: f64, down: f64) {
    for (amount, end, sign, color) in [(up, end - 6, "▲", AQUA), (down, end, "▼", ICE)] {
        let is_quiet = amount < 1.0;
        let text = if is_quiet { "·".into() } else { bytes(amount) };
        right(buf, end, y, &text, if is_quiet { DIM } else { TEXT });
        put(buf, end - 5, y, 1, sign, if is_quiet { DIM } else { color });
    }
}

/// Cells for two rates and the air before them.
const RATES: u16 = 13;

fn drives(app: &mut App, buf: &mut Buffer, strip: Rect) {
    let count = app.model.drives.len();
    let room = usize::from(cells(count, strip.width).0 * strip.height);
    let all: Vec<(usize, Option<Disk>)> = (0..count)
        .map(|at| {
            let now = app.model.now.disks.iter();
            let mut own = now.filter(|disk| disk.mount == app.model.drives[at]);
            (at, own.next().cloned())
        })
        .collect();
    let mut shown: Vec<_> = all.iter().collect();
    if room < count {
        // Not all fit: the chosen one, the full ones and the busiest stay. The last cell counts the rest.
        let weight = |(at, disk): &(usize, Option<Disk>)| match disk {
            _ if app.drive == Some(*at) => f64::MAX,
            Some(disk) => {
                let part = part_of(disk);
                let is_full = if part >= NEARLY { 1e20 } else { 0.0 };
                is_full + disk.read_rate + disk.write_rate + part
            }
            None => 0.0,
        };
        shown.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
        shown.truncate(room.saturating_sub(1));
        shown.sort_by_key(|one| one.0);
    }
    let names = shown.iter().map(|one| width(&app.model.drives[one.0]) + 2);
    let longest = names.max().unwrap_or(0);
    for (n, (at, disk)) in (0..).zip(&shown) {
        let spot = cell(strip, count, n);
        let is_on = app.drive == Some(*at);
        let name = app.model.drives[*at].clone();
        app.hit(spot, Hit::Device(What::Disk, Some(*at)));
        let Some(disk) = disk else {
            label(buf, spot, spot.width, &name, is_on, DIM);
            continue;
        };
        let bar = Rect {
            width: spot.width.saturating_sub(RATES),
            ..spot
        };
        if bar.width < longest + 7 {
            // No room for a bar beside the name, so the name stands on it.
            brimming(buf, bar, &name, part_of(disk), is_on);
        } else {
            label(buf, spot, longest, &name, is_on, TEXT);
            let bar = Rect {
                x: bar.x + longest,
                width: bar.width - longest,
                ..bar
            };
            fullness(buf, bar, part_of(disk));
        }
        rates(buf, spot.right(), spot.y, disk.read_rate, disk.write_rate);
    }
    if room < count {
        let spot = cell(strip, count, room as u16 - 1);
        more(buf, spot, &format!("{} more", count - shown.len()));
        app.hit(spot, Hit::Focus(What::Disk));
    }
}

/// For a small window: the drives that are nearly full, then the busiest ones, without their rates.
fn fullest_drives(app: &mut App, buf: &mut Buffer, strip: Rect) {
    const ACROSS: usize = 3;
    let mut all: Vec<(usize, Disk)> = Vec::new();
    for disk in &app.model.now.disks {
        let mut names = app.model.drives.iter();
        all.extend(
            names
                .position(|name| *name == disk.mount)
                .map(|at| (at, disk.clone())),
        );
    }
    let weight = |disk: &Disk| {
        let part = part_of(disk);
        let is_full = if part >= NEARLY { 1e20 } else { 0.0 };
        is_full + disk.read_rate + disk.write_rate + part
    };
    all.sort_by(|a, b| weight(&b.1).total_cmp(&weight(&a.1)));
    let count = all.len();
    if count > ACROSS {
        all.truncate(ACROSS - 1);
    }
    let wide = (strip.width + 2) / ACROSS as u16;
    let cell = |n: usize| Rect {
        x: strip.x + n as u16 * wide,
        width: wide - 2,
        ..strip
    };
    for (n, (at, disk)) in all.iter().enumerate() {
        brimming(
            buf,
            cell(n),
            &disk.mount,
            part_of(disk),
            app.drive == Some(*at),
        );
        app.hit(cell(n), Hit::Device(What::Disk, Some(*at)));
    }
    if count > ACROSS {
        let spot = cell(ACROSS - 1);
        let text = format!("{} more ►", count - all.len());
        put(buf, spot.x + 1, spot.y, spot.width, &text, DIM);
        app.hit(spot, Hit::Focus(What::Disk));
    }
}

/// A cell that stands for things without room, and shows them.
fn more(buf: &mut Buffer, spot: Rect, text: &str) {
    let next = put(buf, spot.x + 1, spot.y, spot.width, text, TEXT) + 1;
    let room = spot.right().saturating_sub(next);
    put(buf, next, spot.y, room, "► show them", DIM);
}

/// A name that is chosen looks like a page that is chosen.
fn label(buf: &mut Buffer, spot: Rect, room: u16, name: &str, is_on: bool, color: Rgb) {
    let name = fit(name, room.saturating_sub(2));
    if is_on {
        let width = width(&name) + 2;
        chip(buf, Rect { width, ..spot }, &name, true);
    } else {
        put(buf, spot.x + 1, spot.y, room, &name, color);
    }
}

/// A name on a bar that shows how full it is. The chosen one is white.
fn brimming(buf: &mut Buffer, spot: Rect, name: &str, part: f64, is_on: bool) {
    let (color, track) = if is_on {
        let track = mix(HIGH, WELL, 0.62);
        (
            if part >= NEARLY {
                full_color(part)
            } else {
                HIGH
            },
            track,
        )
    } else {
        (full_color(part), WELL)
    };
    meter(buf, spot, part, color, track);
    let text = format!("{:.0}%", part * 100.0);
    let room = spot.width.saturating_sub(width(&text) + 2);
    over(buf, spot.x + 1, spot.y, &fit(name, room), is_on);
    let x = spot.right().saturating_sub(width(&text));
    over(buf, x, spot.y, &text, true);
}

fn adapters(app: &mut App, buf: &mut Buffer, strip: Rect) {
    let list = shown_adapters(app);
    for (n, one) in (0..).zip(&list) {
        let spot = cell(strip, list.len(), n);
        if spot.y >= strip.bottom() {
            return;
        }
        let Some(at) = *one else {
            let count = app.model.adapters.iter().filter(|one| !one.1).count();
            more(buf, spot, &format!("{count} virtual"));
            app.hit(spot, Hit::Virtual);
            continue;
        };
        let (name, is_real) = &app.model.adapters[at];
        let color = if *is_real { TEXT } else { DIM };
        let room = spot.width.saturating_sub(RATES);
        label(buf, spot, room, name, app.adapter == Some(at), color);
        let networks = app.model.now.networks.iter();
        let now = networks.clone().find(|network| network.name == *name);
        let [up, down] = now.map_or([0.0; 2], |now| [now.up_rate, now.down_rate]);
        rates(buf, spot.right(), spot.y, up, down);
        app.hit(spot, Hit::Device(What::Network, Some(at)));
    }
}

fn mean_card(app: &App) -> f64 {
    let sum: f32 = cards(app).filter_map(|card| card.usage).sum();
    f64::from(sum) / cards(app).count().max(1) as f64
}

/// Every graphics card by itself: how busy it is over time, how full its memory is, and its heat.
fn graphics(app: &App, buf: &mut Buffer, area: Rect, live: &Live) {
    fill(buf, area, PANEL);
    let strip = strip_of(area, area.height);
    let left = Rect {
        width: words_width(area.width),
        ..area
    };
    let all: Vec<(usize, &Gpu)> = app
        .model
        .now
        .gpus
        .iter()
        .enumerate()
        .filter(|(_, card)| card.usage.is_some() || card.asleep)
        .collect();
    let sum = |of: fn(&Gpu) -> Option<u64>| {
        let all = all.iter().filter_map(|(_, card)| of(card));
        all.sum::<u64>() as f64
    };
    let (used, total) = (sum(|card| card.memory_used), sum(|card| card.memory_total));
    let mut list = Vec::new();
    let watts: f32 = all.iter().filter_map(|(_, card)| card.watts).sum();
    if watts > 0.0 {
        list.push(said("power", format!("{watts:.0} W")));
    }
    if total > 0.0 {
        list.push(said("memory", bytes(used)));
        list.push(said("of", bytes(total)));
    }
    let figure = format!("{:.0}", mean_card(app));
    words(buf, left, "GRAPHICS", false, Some((&figure, "%")), &list);
    if let Some((_, first)) = all.first().filter(|_| area.height >= 4) {
        let short = first.name.trim_start_matches("NVIDIA ");
        let short = short.trim_start_matches("AMD ");
        let place = aside(left);
        // A free cell after the title.
        let room = place.width.saturating_sub(9);
        let text = format!("{} × {short}", all.len());
        let text = if width(&text) > room {
            text.replace("× ", "")
        } else {
            text
        };
        right(buf, place.right(), left.y, &fit(&text, room), DIM);
    }
    let across = if usize::from(area.height) >= all.len() {
        1
    } else {
        2
    };
    let cell = (strip.width + 2) / across;
    let bar = if across == 1 { 22 } else { 11 };
    for (n, (at, card)) in (0..).zip(all) {
        let (x, y) = (strip.x + (n % across) * cell, strip.y + n / across);
        if y >= strip.bottom() {
            break;
        }
        put(buf, x, y, 2, &(n + 1).to_string(), TEXT);
        // From the right: heat, memory, percentage. The graph takes what is left.
        let mut end = x + cell - 2;
        if let Some(heat) = card.celsius {
            right(buf, end, y, &format!("{heat:.0}°C"), TEXT);
            end -= 5;
        }
        if let (Some(used), Some(total)) = (card.memory_used, card.memory_total) {
            let part = used as f64 / total.max(1) as f64;
            let spot = Rect::new(end - bar, y, bar, 1);
            meter(buf, spot, part, DEEP, WELL);
            let text = if across == 1 {
                format!("memory {} of {}", bytes(used as f64), bytes(total as f64))
            } else {
                format!("mem {:.0}%", part * 100.0)
            };
            over(buf, spot.x + 1, y, &text, false);
            end = spot.x - 1;
        }
        let busy = if card.asleep { None } else { card.usage };
        let busy = busy.map_or("asleep".into(), |usage| format!("{usage:.0}%"));
        right_bold(buf, end, y, &busy, HIGH);
        let long = width(&busy).max(4) + 1;
        let graph = Rect {
            x: x + 2,
            y,
            width: end.saturating_sub(long + x + 2),
            height: 1,
        };
        fill(buf, graph, WELL);
        let own;
        let live = if usize::from(graph.width) == live.columns.len() {
            live
        } else {
            own = Live::new(&app.model, graph.width);
            &own
        };
        let one = |column: &Column| {
            let part = column.cards.get(at).copied().unwrap_or(0.0);
            let part = f64::from(part) / 100.0;
            vec![(glow(part), part.powf(0.7) * 0.9)]
        };
        let piles: Vec<_> = live.columns.iter().map(one).collect();
        graph::layers(buf, graph, &piles, Look::default());
    }
}
