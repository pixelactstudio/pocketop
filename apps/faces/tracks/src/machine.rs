//! The tracks of the machine: processor, cores, memory, disk, network and graphics cards. The live
//! page and History draw the same ones.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Size, Track};
use crate::model::{CPU, Column, MEMORY, Part, is_of_processor};
use crate::paint::*;
use crate::piles::{Pile, Stand, mark, name_layer, piles};
use crate::scene::{Cols, Scene};
use crate::track::{self, amount, said};
use crate::words::{bytes, count, fit, per_second, percent, short, width, wrap};

/// The dotted line of the highest values.
const PEAK: Rgb = Rgb(138, 148, 184);
/// From here on a drive is nearly full, and a processor too hot.
const FULL_FROM: f64 = 0.9;
const HOT_FROM: f64 = 90.0;

/// A word, its value, and the color of the value.
type Fact = (String, String, Rgb);

fn fact(word: &str, value: String) -> Fact {
    (word.into(), value, HIGH)
}

/// A percentage of how full a drive is.
fn fullness(part: f64) -> (String, Rgb) {
    let color = if part >= FULL_FROM { BAD } else { HIGH };
    (format!("{:.0}%", part * 100.0), color)
}

/// The highest values as a dotted line over the averages, which then keep their colors.
fn peaks(
    buf: &mut Buffer,
    graph: Rect,
    scene: &Scene,
    is_down: bool,
    height: impl Fn(&Column) -> Option<f64>,
) {
    if !scene.is_past {
        return;
    }
    for (n, column) in (0..graph.width).zip(&scene.columns) {
        if let Some(part) = height(column).filter(|_| column.is_there) {
            mark(buf, graph, n, part, is_down, PEAK);
        }
    }
}

/// Processor or memory: the programs as layers.
pub fn stacked(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, scene: &Scene, of: Track) {
    let field = if of == Track::Cpu { CPU } else { MEMORY };
    let graph = cols.chart(area);
    let full = track::full(&app.model, field, 0.0);
    let lit = app.lit();
    let all = track::layers(&app.model, field, scene, full, graph.height, lit);
    let stand = Stand {
        fades: !scene.is_past,
        is_picked: lit.is_some(),
        ..Stand::default()
    };
    let ends = piles(buf, graph, &all, stand);
    let here = &*scene.here;
    let list = track::who(&app.model, field, here);
    // The dull colors are named where they are, when they are a large part.
    for (color, text, value) in list.iter().rev().take(2).filter(|_| lit.is_none()) {
        if [OTHER, SYSTEM].contains(color) && *value > here.total[field] * 0.3 {
            let text = format!("{text} {}", amount(field, *value));
            name_layer(buf, graph, &ends, *color, &text);
        }
    }
    let is_line = app.size(of) == Size::Line;
    if !is_line {
        peaks(buf, graph, scene, false, |column| {
            let peak = column.peak[field];
            (peak > track::least(field)).then(|| track::height(field, peak, full))
        });
        track::scale(buf, cols, graph, field, full, false);
        if cols.who == 0 && field == MEMORY {
            track::legend(buf, Rect { height: 1, ..graph }, &list, &ends);
        }
    }
    scene.axis.cursor(buf, graph);
    if let Some(spot) = who_spot(cols, area) {
        track::names(buf, spot, &list, field);
    }

    let (x, end) = cols.words();
    let text = if field == CPU { "CPU" } else { "MEMORY" };
    track::title(app, buf, cols, area.y, of, text);
    let part = |value: f64| format!("{:.0}", value / full * 100.0);
    let number = if here.is_there {
        part(here.total[field])
    } else {
        "-".into()
    };
    if is_line || area.height < 4 {
        right_bold(buf, end, area.y, &format!("{number}%"), HIGH);
    }
    let facts = stacked_facts(app, scene, field, &part);
    let rows = (area.y + 1..area.bottom()).zip(&facts);
    if is_line {
        return;
    }
    if area.height < 4 {
        for (y, (word, value, color)) in rows {
            said(buf, x + 2, end, y, word, value, *color);
        }
        return;
    }
    // The large number, and the readings that belong to it right beside it.
    let after = figures(buf, x + 2, area.y + 1, &number, HIGH);
    if here.is_there {
        put(buf, after, area.y + 3, 1, "%", TEXT);
    }
    let left = (x + 14).max(after + 2);
    let bottom = area.bottom() - 1;
    let has_name = field == CPU && area.height >= 6 && !scene.is_past;
    for (n, (y, (word, value, color))) in rows.enumerate() {
        if has_name && y == bottom {
            break;
        }
        let from = if n < 3 { left } else { x + 2 };
        said(buf, from, end, y, word, value, *color);
    }
    if has_name {
        put(buf, x + 2, bottom, end - x - 2, &app.model.processor(), DIM);
    }
}

fn stacked_facts(
    app: &App,
    scene: &Scene,
    field: usize,
    part: &impl Fn(f64) -> String,
) -> Vec<Fact> {
    let here = &*scene.here;
    let vitals = here.vitals;
    let mut facts = Vec::new();
    let mut say = |word: &str, value: Option<String>| {
        facts.extend(value.map(|value| fact(word, value)));
    };
    let highest = scene.highest(|column| column.peak[field]);
    let highest = here.is_there.then(|| format!("{}%", part(highest)));
    if scene.is_past {
        say("highest", highest.clone());
    }
    if field == MEMORY {
        say("used", Some(bytes(here.total[MEMORY])));
        say("free", vitals.free.map(bytes));
        say("swap", vitals.swap.map(bytes));
        say("file cache", vitals.cached.map(bytes));
        say("highest", highest.filter(|_| !scene.is_past));
        return facts;
    }
    say("heat", vitals.heat.map(|heat| format!("{heat:.0}°C")));
    say("power", vitals.watts.map(|watts| format!("{watts:.0}W")));
    say("clock", vitals.ghz.map(|ghz| format!("{ghz:.1}GHz")));
    say("load", vitals.load.map(|load| format!("{load:.1}")));
    if vitals.heat.is_some_and(|heat| heat >= HOT_FROM) {
        let heat = facts.iter_mut().find(|fact| fact.0 == "heat");
        heat.into_iter().for_each(|fact| fact.2 = BAD);
    }
    if !scene.is_past {
        facts.extend(highest.map(|highest| fact("highest", highest)));
        // Sensors that sit somewhere else: the hottest one of each device.
        let mut sensors: Vec<_> = app.model.now.temperatures.iter().collect();
        sensors.retain(|sensor| !is_of_processor(&sensor.label));
        sensors.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        for sensor in sensors {
            let device = sensor.label.split(' ').next().unwrap_or_default();
            if facts.iter().all(|fact| fact.0 != device) {
                let is_hot = sensor.critical.is_some_and(|most| sensor.celsius >= most);
                let color = if is_hot { BAD } else { HIGH };
                facts.push((device.into(), format!("{:.0}°C", sensor.celsius), color));
            }
        }
    }
    facts
}

/// The place for who it was, at the end of a track.
fn who_spot(cols: Cols, area: Rect) -> Option<Rect> {
    (cols.who > 0).then(|| Rect {
        x: cols.right() + 1,
        width: cols.who - 2,
        ..area
    })
}

/// Disk or network: one way above the line, the other below it.
pub fn flow(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, scene: &Scene, of: Track) {
    let graph = cols.chart(area);
    let one = app.chosen(of);
    let sides = track::sides(of);
    let parts = |column: &Column| {
        let all = if of == Track::Disk {
            &column.drives
        } else {
            &column.adapters
        };
        one.and_then(|at| all.get(at)).copied().unwrap_or_default()
    };
    let flows = |column: &Column| match one {
        Some(_) => parts(column).flow,
        None => sides.map(|side| column.total[side.0]),
    };
    let most = |column: &Column| match one {
        Some(_) => parts(column).peak,
        None => sides.map(|side| column.peak[side.0]),
    };
    let highest = scene.highest(|column| most(column)[0].max(most(column)[1]));
    let full = track::full(&app.model, sides[0].0, highest);
    let is_line = app.size(of) == Size::Line;
    // Nobody knows which program used one drive, and without the agent also not who used the network.
    let is_plain =
        one.is_some() || of == Track::Network && !scene.is_past && !app.model.knows_network();
    if is_line {
        let sums = scene.columns.iter().map(|column| {
            let flows = flows(column);
            column.is_there.then_some(flows[0] + flows[1])
        });
        let all = track::plain(sides[0].0, sums, full, ABOVE);
        let fades = !scene.is_past;
        piles(
            buf,
            graph,
            &all,
            Stand {
                fades,
                ..Stand::default()
            },
        );
    } else {
        for (side, spot) in track::halves(graph).into_iter().enumerate() {
            let field = sides[side].0;
            let lit = app.lit();
            let stand = Stand {
                is_down: side == 1,
                fades: !scene.is_past,
                glows: is_plain,
                is_picked: lit.is_some() && !is_plain,
            };
            let all = if is_plain {
                let values = scene
                    .columns
                    .iter()
                    .map(|column| column.is_there.then(|| flows(column)[side]));
                track::plain(field, values, full, [ABOVE, BELOW][side])
            } else {
                track::layers(&app.model, field, scene, full, spot.height, lit)
            };
            piles(buf, spot, &all, stand);
            peaks(buf, spot, scene, side == 1, |column| {
                let peak = most(column)[side];
                (peak > track::least(field)).then(|| track::height(field, peak, full))
            });
        }
        track::scale(buf, cols, graph, sides[0].0, full, true);
    }
    scene.axis.cursor(buf, graph);

    let (x, end) = cols.words();
    let text = if of == Track::Disk { "DISK" } else { "NETWORK" };
    let next = track::title(app, buf, cols, area.y, of, text);
    let here = flows(&scene.here);
    if is_line {
        right(buf, end, area.y, &per_second(here[0] + here[1]), HIGH);
        return;
    }
    let by: fn(i32) -> Hit = if of == Track::Disk {
        Hit::Drive
    } else {
        Hit::Adapter
    };
    let name = app.chosen_name(of);
    track::switch(app, buf, end, area.y, end - next - 1, (&name, by));
    let colors = if is_plain { [ABOVE, BELOW] } else { [TEXT; 2] };
    let words = sides.map(|side| side.1);
    track::two_ways(buf, area, (x + 2, end), words, here, colors);
    let mut facts = flow_facts(app, scene, of, one, highest);
    if let Some(spot) = who_spot(cols, area) {
        if one.is_some() {
            // The end of the track says all of it.
            chosen(buf, spot, &name, &facts, parts(&scene.here).full);
            facts.clear();
            facts.push(fact("highest", per_second(highest)));
        } else if is_plain {
            let text = "Which program it is, only the agent can tell.";
            for (y, line) in (spot.top()..spot.bottom()).zip(wrap(text, spot.width)) {
                put(buf, spot.x, y, spot.width, &line, DIM);
            }
        } else {
            let who = track::who_each_way(&app.model, of, &scene.here);
            for (side, spot) in track::halves(spot).into_iter().enumerate() {
                track::names(buf, spot, &who[side], sides[side].0);
            }
        }
    }
    for (y, (word, value, color)) in (area.y + 3..area.bottom()).zip(&facts) {
        said(buf, x + 2, end, y, word, value, *color);
    }
}

/// What else is known of a drive or an adapter, or of all of them.
fn flow_facts(app: &App, scene: &Scene, of: Track, one: Option<usize>, highest: f64) -> Vec<Fact> {
    let (model, now) = (&app.model, &app.model.now);
    let mut facts = Vec::new();
    if of == Track::Disk {
        if let Some(at) = one {
            let full = scene.here.drives.get(at).and_then(|drive| drive.full);
            if let Some((text, color)) = full.map(fullness) {
                facts.push(("full".into(), text, color));
            }
            let disk = now.disks.iter().find(|disk| disk.mount == model.drives[at]);
            if let Some(disk) = disk.filter(|_| !scene.is_past) {
                let free = disk.total.saturating_sub(disk.used);
                facts.push(fact("free", bytes(free as f64)));
                facts.push(fact("size", bytes(disk.total as f64)));
                let busy = disk.busy.map(|busy| format!("{busy:.0}% of the time"));
                facts.extend(busy.map(|busy| fact("at work", busy)));
            }
        } else {
            let drives = model.drives.iter().zip(&scene.here.drives);
            let known = drives.filter_map(|(name, drive)| Some((name, drive.full?)));
            if let Some((name, part)) = known.max_by(|a, b| a.1.total_cmp(&b.1)) {
                let (text, color) = fullness(part);
                facts.push((format!("{name} is"), format!("{text} full"), color));
            }
        }
    } else if !scene.is_past {
        let is_meant = |name: &str, is_real: bool| match one {
            Some(at) => model.adapters[at].0 == name,
            None => is_real,
        };
        let meant = now
            .networks
            .iter()
            .filter(|network| is_meant(&network.name, network.physical));
        let (up, down) = meant.fold((0.0, 0.0), |sum, network| {
            (
                sum.0 + network.up_total as f64,
                sum.1 + network.down_total as f64,
            )
        });
        if one.is_some() {
            facts.push(fact("sent since the start", bytes(up)));
            facts.push(fact("received", bytes(down)));
        } else {
            facts.push(fact("since start", bytes(up + down)));
        }
    }
    facts.push(fact("highest", per_second(highest)));
    facts
}

/// On a full screen, the end of the track tells about the drive or the adapter that is chosen.
fn chosen(buf: &mut Buffer, spot: Rect, name: &str, facts: &[Fact], full: Option<f64>) {
    bold(buf, spot.x, spot.y, spot.width, name, HIGH);
    let mut y = spot.y + 1;
    if let Some(part) = full.filter(|_| spot.height > 2) {
        let color = if part >= FULL_FROM { BAD } else { FULL };
        bar(buf, spot.x, y, spot.width, part, color);
        y += 1;
    }
    for (y, (word, value, color)) in (y..spot.bottom()).zip(facts) {
        said(buf, spot.x, spot.right(), y, word, value, *color);
    }
}

/// Chips with drives or adapters next to each other.
fn per_row(width: u16, count: usize) -> u16 {
    (width / 36).clamp(1, count.clamp(1, 32) as u16)
}

/// The rows below a disk or a network that show all drives or adapters.
pub fn shelf_rows(app: &App, width: u16, of: Track) -> u16 {
    let count = match of {
        Track::Disk => app.model.drives.len(),
        Track::Network => adapters(app).len(),
        _ => 0,
    };
    (count as u16).div_ceil(per_row(width, count))
}

/// The adapters in sight: the real ones, and the others when they were asked for. `None` is the chip that
/// shows and hides these.
pub fn adapters(app: &App) -> Vec<Option<usize>> {
    let all = &app.model.adapters;
    let of = |is_real: bool| {
        (0..all.len())
            .filter(move |at| all[*at].1 == is_real)
            .map(Some)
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

/// Something on a shelf that can be chosen.
fn chip(buf: &mut Buffer, shelf: Rect, n: usize, count: usize, is_on: bool) -> Rect {
    let per = per_row(shelf.width, count);
    let each = shelf.width / per;
    let (at, row) = (n as u16 % per, n as u16 / per);
    // The last one of a row ends with the track.
    let width = if at + 1 == per {
        shelf.width - at * each
    } else {
        each - 1
    };
    let spot = Rect::new(shelf.x + at * each, shelf.y + row, width, 1);
    if row < shelf.height {
        fill(buf, spot, if is_on { LIT } else { CHIP });
        if is_on {
            dot(buf, spot.x, spot.y, "▌", HIGH);
        }
    }
    spot
}

/// What goes both ways, in a fixed place at the end of a chip.
fn both(buf: &mut Buffer, end: u16, y: u16, flow: [f64; 2]) {
    if flow[0] < 1.0 && flow[1] < 1.0 {
        right(buf, end, y, "quiet", DIM);
        return;
    }
    for (side, x) in [(0, end - 6), (1, end)] {
        let is_quiet = flow[side] < 1.0;
        let text = if is_quiet {
            "·".into()
        } else {
            bytes(flow[side])
        };
        right(buf, x, y, &text, if is_quiet { DIM } else { HIGH });
        let color = if is_quiet { DIM } else { [ABOVE, BELOW][side] };
        dot(buf, x - 5, y, ["↑", "↓"][side], color);
    }
}

/// All drives or adapters below their track.
pub fn shelf(app: &mut App, buf: &mut Buffer, shelf: Rect, scene: &Scene, of: Track) {
    fill(buf, shelf, GROUND);
    match of {
        Track::Disk => drives(app, buf, shelf, &scene.here.drives),
        Track::Network => networks(app, buf, shelf, &scene.here.adapters),
        _ => {}
    }
}

/// Every drive: how full it is, and what it reads and writes.
fn drives(app: &mut App, buf: &mut Buffer, shelf: Rect, parts: &[Part]) {
    let chosen = app.chosen(Track::Disk);
    let names = app.model.drives.clone();
    let long = names.iter().map(|name| width(name)).max().unwrap_or(0);
    for (n, name) in names.iter().enumerate() {
        let is_on = chosen == Some(n);
        let spot = chip(buf, shelf, n, names.len(), is_on);
        if spot.y >= shelf.bottom() {
            return;
        }
        let part = parts.get(n).copied().unwrap_or_default();
        let end = spot.right() - 1;
        // The name gets what it needs, and the bar the rest.
        let bar_long = spot.width.saturating_sub(long.min(20) + 22).clamp(5, 30);
        let bar_x = end.saturating_sub(11 + 6 + bar_long);
        let room = bar_x.saturating_sub(spot.x + 2);
        let color = if is_on { HIGH } else { TEXT };
        put(
            buf,
            spot.x + 1,
            spot.y,
            room,
            &end_of_path(name, room),
            color,
        );
        if let Some(full) = part.full {
            let (text, color) = fullness(full);
            let paint = if color == BAD { BAD } else { FULL };
            bar(buf, bar_x, spot.y, bar_long, full, paint);
            let color = if color == BAD { BAD } else { TEXT };
            right(buf, end - 12, spot.y, &text, color);
        }
        both(buf, end, spot.y, part.flow);
        app.hit(spot, Hit::DriveAt(n));
    }
}

/// `/srv/data/bulk` as `…/bulk`: the end of a path says which one it is.
fn end_of_path(path: &str, room: u16) -> String {
    if width(path) <= room {
        return path.into();
    }
    let last = path.rsplit('/').next().unwrap_or(path);
    fit(&format!("…/{last}"), room).into_owned()
}

/// The real adapters, and one chip for the virtual ones.
fn networks(app: &mut App, buf: &mut Buffer, shelf: Rect, parts: &[Part]) {
    let chosen = app.chosen(Track::Network);
    let all = adapters(app);
    for (n, one) in all.iter().enumerate() {
        let spot = chip(buf, shelf, n, all.len(), one.is_some() && chosen == *one);
        if spot.y >= shelf.bottom() {
            return;
        }
        let Some(at) = *one else {
            let number = app.model.adapters.iter().filter(|one| !one.1).count();
            let sign = if app.has_virtuals { "▼" } else { "▶" };
            let text = format!("{sign} {}", count(number, "virtual one", "virtual ones"));
            put(buf, spot.x + 1, spot.y, spot.width - 2, &text, TEXT);
            right(buf, spot.right() - 1, spot.y, "v", KEY);
            app.hit(spot, Hit::Virtuals);
            continue;
        };
        let (name, is_real) = &app.model.adapters[at];
        let color = match (chosen == *one, is_real) {
            (true, _) => HIGH,
            (_, true) => TEXT,
            _ => DIM,
        };
        let room = spot.width.saturating_sub(15);
        put(buf, spot.x + 1, spot.y, room, name, color);
        let flow = parts.get(at).map_or([0.0; 2], |part| part.flow);
        both(buf, spot.right() - 1, spot.y, flow);
        app.hit(spot, Hit::AdapterAt(at));
    }
}

/// How the cores stand, so that each has a number and a percentage in any window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cores {
    /// Each has a line of its own over the common time.
    Lanes {
        each: u16,
    },
    /// In a grid, with a small graph each, as a bar, or only as a number on a color.
    Graphs {
        per: u16,
    },
    Bars {
        per: u16,
    },
    Numbers {
        per: u16,
    },
}

impl Cores {
    /// `is_big` when there is much room on the page, and `is_tall` when a person wants to see more.
    pub fn new(count: usize, width: u16, is_big: bool, is_tall: bool) -> Self {
        let (big, tall) = (u16::from(is_big), u16::from(is_tall));
        if count <= 8 {
            return Self::Lanes {
                each: (1 + big) * (1 + tall),
            };
        }
        let most = if count > 64 { 8 } else { 4 } * (1 + usize::from(is_tall));
        let fits = |per: &u16| count.div_ceil((*per).into()) <= most && width / per >= 8;
        match [4, 6, 8, 12, 16, 24, 32].into_iter().find(fits) {
            Some(per) if width / per >= 15 && (is_big || is_tall) => Self::Graphs { per },
            Some(per) => Self::Bars { per },
            None => {
                let fits = |per: &u16| width.saturating_sub(5) / per >= 4;
                let per = [32, 16, 8].into_iter().find(fits).unwrap_or(4);
                Self::Numbers { per }
            }
        }
    }

    fn per(self) -> u16 {
        match self {
            Self::Lanes { .. } => 1,
            Self::Graphs { per } | Self::Bars { per } | Self::Numbers { per } => per,
        }
    }

    pub fn rows(self, count: usize) -> u16 {
        let each = match self {
            Self::Lanes { each } => each,
            Self::Graphs { .. } => 2,
            Self::Bars { .. } | Self::Numbers { .. } => 1,
        };
        (count as u16).div_ceil(self.per()) * each
    }
}

/// The part of a track that a grid of cores can use: the scale too, because they have none.
pub fn cores_width(cols: Cols) -> u16 {
    cols.right() - cols.well() - 1
}

/// How busy a core is, from 0 to 1.
fn level(here: &Column, core: usize) -> f64 {
    f64::from(here.cores.get(core).copied().unwrap_or(0.0)) / 100.0
}

fn core_lane(scene: &Scene, core: usize, last: u16) -> Vec<Pile> {
    let from = scene.columns.len().saturating_sub(last.into());
    let pile = |column: &std::rc::Rc<Column>| match column.cores.get(core) {
        Some(used) if *used >= 0.5 => {
            let part = f64::from(*used) / 100.0;
            vec![(ramp(part), part.sqrt() * 0.94)]
        }
        Some(_) => track::zero(),
        None => Pile::new(),
    };
    scene.columns[from..].iter().map(pile).collect()
}

fn live_stand() -> Stand {
    Stand {
        fades: true,
        ..Stand::default()
    }
}

/// Every core by itself.
pub fn cores(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, scene: &Scene, kind: Cores) {
    let number = scene.here.cores.len();
    if number == 0 {
        track::title(app, buf, cols, area.y, Track::Cores, "CORES");
        return;
    }
    if app.size(Track::Cores) == Size::Line || area.height < kind.rows(number).min(3) {
        cores_in_line(app, buf, area, cols, &scene.here);
    } else if let Cores::Lanes { each } = kind {
        core_lanes(app, buf, area, cols, scene, each);
    } else {
        core_grid(app, buf, area, cols, scene, kind);
    }
}

fn say(part: f64) -> String {
    format!("{:.0}%", part * 100.0)
}

fn busiest(here: &Column) -> usize {
    let all = 0..here.cores.len();
    all.max_by(|a, b| level(here, *a).total_cmp(&level(here, *b)).then(b.cmp(a)))
        .unwrap_or(0)
}

fn cores_in_line(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, here: &Column) {
    let (number, end) = (here.cores.len(), cols.words().1);
    let title = count(number, "CORE", "CORES");
    track::title(app, buf, cols, area.y, Track::Cores, &title);
    let top = say(level(here, busiest(here)));
    let text = if cols.head < 26 {
        top
    } else {
        format!("busiest {top}")
    };
    right(buf, end, area.y, &text, HIGH);
    let room = cores_width(cols);
    let each = (room / number as u16).max(1);
    for core in 0..number.min(room.into()) {
        let x = cols.well() + 1 + core as u16 * each;
        let spot = Rect::new(x, area.y, each.saturating_sub(1).max(1), 1);
        let part = level(here, core);
        if each >= 8 {
            let words = [(core + 1).to_string(), say(part)];
            gauge(buf, spot, part, ramp(part), [&words[0], &words[1]]);
        } else {
            let all = vec![vec![(ramp(part), part.max(0.02))]; spot.width.into()];
            piles(buf, spot, &all, Stand::default());
        }
    }
}

fn core_lanes(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, scene: &Scene, each: u16) {
    let (x, end) = cols.words();
    let rows = (area.y..area.bottom()).step_by(each.into());
    for (core, y) in (0..scene.here.cores.len()).zip(rows) {
        let part = level(&scene.here, core);
        let graph = Rect {
            y,
            height: each.min(area.bottom() - y),
            ..cols.chart(area)
        };
        piles(
            buf,
            graph,
            &core_lane(scene, core, cols.width),
            live_stand(),
        );
        scene.axis.cursor(buf, graph);
        app.live_graph(graph, &scene.axis);
        let name = format!("core {}", core + 1);
        if core == 0 {
            track::title(app, buf, cols, y, Track::Cores, &name);
        } else {
            put(buf, x + 2, y, 8, &name, TEXT);
        }
        bar(buf, x + 10, y, end - x - 15, part, ramp(part));
        right_bold(buf, end, y, &say(part), HIGH);
        let all = scene
            .columns
            .iter()
            .filter_map(|column| column.cores.get(core));
        let highest = all.clone().fold(0.0, |most: f32, one| most.max(*one));
        if graph.height > 1 {
            said(
                buf,
                x + 2,
                end,
                y + 1,
                "highest",
                &format!("{highest:.0}%"),
                TEXT,
            );
        }
        let Some(spot) = who_spot(cols, graph) else {
            continue;
        };
        let mean = all.clone().sum::<f32>() / all.count().max(1) as f32;
        let mean = ("average of 4 minutes", format!("{mean:.0}%"));
        let clock = clock_of(app, core).map(|clock| ("clock", clock));
        for (y, (word, value)) in (spot.top()..spot.bottom()).zip(clock.into_iter().chain([mean])) {
            said(buf, spot.x, spot.right(), y, word, &value, HIGH);
        }
    }
}

fn clock_of(app: &App, core: usize) -> Option<String> {
    let all = app.model.now.cpu.as_ref()?.mhz.as_ref()?;
    let mhz = all.get(core)?;
    Some(format!("{:.1} GHz", f64::from(*mhz) / 1000.0))
}

fn core_grid(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, scene: &Scene, kind: Cores) {
    let here = &*scene.here;
    let (number, per) = (here.cores.len(), kind.per());
    let (x, end) = cols.words();
    let title = count(number, "CORE", "CORES");
    track::title(app, buf, cols, area.y, Track::Cores, &title);
    let mut well = Rect {
        x: cols.well() + 1,
        width: cores_width(cols),
        ..area
    };
    if let Cores::Numbers { .. } = kind {
        // These cells have no room for the number of the core, so each row starts with it.
        well = cols.chart(area);
        for (row, y) in (0..).zip(area.top()..area.bottom()) {
            let first = format!("{}", row * per + 1);
            right(buf, cols.chart - 1, y, &first, DIM);
        }
    }
    let each = (well.width / per).saturating_sub(1);
    let mean = (0..number).map(|core| level(here, core)).sum::<f64>() / number as f64;
    let top = busiest(here);
    let mut words = vec![
        (format!("busiest, core {}", top + 1), say(level(here, top))),
        ("average".into(), say(mean)),
        (String::new(), String::new()),
    ];
    if let Cores::Graphs { .. } = kind {
        let time = f64::from(each.saturating_sub(5)) * scene.axis.step / 1000.0;
        words.push((
            "each graph".into(),
            format!("the last {}", short(time as i64)),
        ));
    } else if let Cores::Numbers { .. } = kind {
        words.push(("each number".into(), "a core, %".into()));
    }
    for (y, (word, value)) in (area.y + 1..area.bottom()).zip(&words) {
        if word.is_empty() {
            // What the colors mean.
            let from = put(buf, x + 2, y, 5, "idle", DIM) + 1;
            let to = end - 5;
            for at in from..to {
                let part = f64::from(at - from) / f64::from(to - from - 1);
                fill(buf, Rect::new(at, y, 1, 1), ramp(part));
            }
            right(buf, end, y, "busy", DIM);
        } else {
            said(buf, x + 2, end, y, word, value, HIGH);
        }
    }
    // The cells have their own small times, so the lines of the common time stop here.
    fill(buf, well, WELL);
    for core in 0..number {
        let (at, row) = (core as u16 % per, core as u16 / per);
        // The space that does not divide evenly is spread over the columns.
        let from = well.x + at * well.width / per;
        let width = (well.x + (at + 1) * well.width / per).saturating_sub(from + 1);
        let part = level(here, core);
        // Every other row is a little darker, so that the rows do not run into each other.
        let shade = mix(ramp(part), GROUND, if row % 2 == 1 { 0.2 } else { 0.0 });
        let (name, value) = ((core + 1).to_string(), say(part));
        if let Cores::Graphs { .. } = kind {
            let y = area.y + row * 2;
            if y + 1 >= area.bottom() {
                break;
            }
            right(buf, from + 3, y, &name, DIM);
            right_bold(buf, from + 4, y + 1, &value, HIGH);
            let spot = Rect::new(from + 5, y, width.saturating_sub(5), 2);
            let mut all = core_lane(scene, core, spot.width);
            // Air below the row above.
            for layer in all.iter_mut().flatten() {
                layer.1 *= 0.85;
            }
            piles(buf, spot, &all, live_stand());
            continue;
        }
        let spot = Rect::new(from, area.y + row, width, 1);
        if spot.y >= area.bottom() {
            break;
        }
        if let Cores::Bars { .. } = kind {
            gauge(buf, spot, part, shade, [&name, &value]);
        } else {
            let value = value.trim_end_matches('%');
            gauge(buf, spot, 1.0, shade, ["", value]);
        }
    }
    let Some(spot) = who_spot(cols, area) else {
        return;
    };
    let mut all: Vec<usize> = (0..number).collect();
    all.sort_by(|a, b| level(here, *b).total_cmp(&level(here, *a)));
    for (y, core) in (spot.top()..spot.bottom()).zip(all) {
        let part = level(here, core);
        dot(buf, spot.x, y, "■", ramp(part));
        put(buf, spot.x + 2, y, 9, &format!("core {}", core + 1), TEXT);
        if let Some(clock) = clock_of(app, core) {
            right(buf, spot.right() - 7, y, &clock, DIM);
        }
        right(buf, spot.right(), y, &say(part), HIGH);
    }
}

/// The graphics cards: a line for each, or all in one line.
pub fn cards(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, scene: &Scene) {
    let (x, end) = cols.words();
    let gpus = app.model.now.gpus.clone();
    let here = &scene.here.cards;
    if usize::from(area.height) < gpus.len() {
        cards_in_line(app, buf, area, cols, here);
        return;
    }
    let each = (area.height / gpus.len().max(1) as u16).max(1);
    for (n, (gpu, y)) in gpus.iter().zip((area.y..).step_by(each.into())).enumerate() {
        let graph = Rect {
            y,
            height: each,
            ..cols.chart(area)
        };
        let all = scene.columns.iter().map(|column| {
            let part = column.cards.get(n).map(|card| card[0] / 100.0);
            part.filter(|_| column.is_there)
                .map_or(Pile::new(), |part| {
                    vec![(ramp(part), (part * 0.94).max(2e-5))]
                })
        });
        let stand = Stand {
            fades: !scene.is_past,
            ..Stand::default()
        };
        piles(buf, graph, &all.collect::<Vec<_>>(), stand);
        scene.axis.cursor(buf, graph);
        right(buf, cols.chart - 1, y, "100%", DIM);
        let name = if gpus.len() == 1 {
            "GRAPHICS".into()
        } else {
            format!("GRAPHICS {}", n + 1)
        };
        if n == 0 {
            track::title(app, buf, cols, y, Track::Cards, &name);
        } else {
            put(buf, x + 2, y, 12, &name, TEXT);
        }
        let [busy, memory] = here.get(n).copied().unwrap_or_default();
        let text = match gpu.usage {
            _ if gpu.asleep && !scene.is_past => "asleep".into(),
            None if !scene.is_past => "-".into(),
            _ => format!("{busy:.0}%"),
        };
        right_bold(buf, x + 18, y, &text, HIGH);
        // Its memory is a bar: a second graph would hide the first one.
        let whole = gpu.memory_total.map(|total| total as f64);
        let used = whole.map(|whole| bytes(whole * memory / 100.0));
        let Some(spot) = who_spot(cols, graph) else {
            let used = used.map_or(String::new(), |used| format!("{used} mem"));
            right(buf, end, y, &used, TEXT);
            continue;
        };
        if let (Some(used), Some(whole)) = (used, whole) {
            put(buf, spot.x, y, 7, "memory", DIM);
            bar(buf, spot.x + 7, y, 8, memory / 100.0, FULL);
            let text = format!("{used} of {}", bytes(whole));
            put(buf, spot.x + 16, y, 12, &text, TEXT);
        }
        if !scene.is_past {
            let heat = gpu.celsius.map(|heat| format!("{heat:.0}°C"));
            right(buf, end, y, &heat.unwrap_or_default(), HIGH);
            let watts = gpu.watts.map(|watts| format!("{watts:.0}W"));
            right(buf, spot.right(), y, &watts.unwrap_or_default(), HIGH);
        }
    }
}

fn cards_in_line(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, here: &[[f64; 2]]) {
    track::title(app, buf, cols, area.y, Track::Cards, "GRAPHICS");
    let number = here.len().max(1) as u16;
    let mean = here.iter().map(|card| card[0]).sum::<f64>() / f64::from(number);
    let text = if here.is_empty() {
        "-".into()
    } else {
        percent(mean)
    };
    right_bold(buf, cols.words().1, area.y, &text, HIGH);
    let (from, room) = (cols.well() + 1, cores_width(cols));
    for (n, [busy, _]) in (0..).zip(here) {
        let (a, b) = (from + n * room / number, from + (n + 1) * room / number);
        let spot = Rect::new(a, area.y, (b - a).saturating_sub(1), 1);
        let name = format!("card {}", n + 1);
        let part = busy / 100.0;
        gauge(buf, spot, part, ramp(part), [&name, &say(part)]);
    }
}
