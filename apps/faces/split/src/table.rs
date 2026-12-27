//! The one table of all pages. Every row has a graph of its processor use and one of its memory, each
//! next to its number and below a plain heading. Disk and network are numbers.

use kit::rows::Key;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Sort};
use crate::graph::{self, Look, Pile};
use crate::model::{Column, Gid, Model, Use, What};
use crate::paint::*;
use crate::parts::*;

/// Whose use a row shows.
#[derive(Default)]
pub enum Of {
    #[default]
    Nothing,
    Program(Gid),
    /// One process, or several of them together.
    Processes(Vec<u32>),
}

pub struct Entry {
    pub key: Key,
    pub name: String,
    pub group: Option<Gid>,
    /// Branches of the tree, the step below a group, or the number of a port.
    pub before: String,
    /// Has something below it. True when that is folded.
    pub fold: Option<bool>,
    /// Stands behind the name.
    pub note: String,
    /// More lines for a high row, the most important one first.
    pub about: Vec<String>,
    pub now: Option<Use>,
    pub of: Of,
    pub is_strong: bool,
    /// Only there because something below it was found, or because it ended.
    pub is_faint: bool,
    /// Only words over the rows below, which cannot be picked.
    pub is_heading: bool,
    /// Stands where the graph would be.
    pub trouble: Option<String>,
    /// The same, when nothing is wrong.
    pub remark: String,
    pub more: Vec<String>,
    pub tall: u16,
}

impl Entry {
    pub fn new(key: Key, name: &str) -> Self {
        Self {
            key,
            name: name.into(),
            group: None,
            before: String::new(),
            fold: None,
            note: String::new(),
            about: Vec::new(),
            now: None,
            of: Of::Nothing,
            is_strong: false,
            is_faint: false,
            is_heading: false,
            trouble: None,
            remark: String::new(),
            more: Vec::new(),
            tall: 1,
        }
    }

    /// Rows without the empty one below a high entry.
    fn rows(&self) -> u16 {
        match self.tall {
            0..=2 => self.tall,
            tall => tall - 1,
        }
    }
}

/// A column that only some pages have. The last one takes the rest of the width when it is 0.
#[derive(Debug, Clone, Copy)]
pub struct More {
    pub head: &'static str,
    pub width: u16,
    pub is_left: bool,
}

/// Where everything stands in a row.
#[derive(Debug, Clone, Copy)]
pub struct Places {
    pub x: u16,
    pub end: u16,
    /// Width of the names.
    pub name: u16,
    /// Start of the graph, and end of the number.
    pub cpu: (u16, u16),
    pub memory: (u16, u16),
    /// Width of both graphs.
    pub graph: u16,
    pub disk: Option<u16>,
    pub network: Option<u16>,
    more: u16,
}

/// Cells for a number and the air before it.
const NUMBER: u16 = 6;

impl Places {
    pub fn new(area: Rect, more: &[More], has_network: bool) -> Self {
        let Rect { x, width, .. } = inside(area);
        let end = x + width;
        let name = match width {
            0..80 => 21,
            80..96 => 23,
            96..112 => 28,
            _ => 31,
        };
        let fixed: u16 = more.iter().map(|one| one.width).sum();
        let disk = if width < 80 { 0 } else { NUMBER };
        let network = match width {
            _ if !has_network => 0,
            0..80 => 0,
            80..96 => NUMBER + 2,
            _ => NUMBER + 3,
        };
        let used = name + NUMBER * 2 + 3 + disk + network + fixed;
        let left = width.saturating_sub(used);
        // A column of words takes half of what is left.
        let has_words = more.last().is_some_and(|one| one.width == 0);
        let graph = if has_words {
            (left * 11 / 40).max(10)
        } else {
            left / 2
        };
        let cpu = x + name + 1;
        let cpu_end = cpu + graph + NUMBER;
        let memory = cpu_end + 2;
        let memory_end = memory + graph + NUMBER;
        Self {
            x,
            end,
            name,
            cpu: (cpu, cpu_end),
            memory: (memory, memory_end),
            graph,
            disk: (disk > 0).then_some(memory_end + disk),
            network: (network > 0).then_some(memory_end + disk + network),
            more: memory_end + disk + network,
        }
    }

    /// The grounds of the graphs go on to the bottom of a table, so that they are columns.
    pub fn wells(&self, buf: &mut Buffer, rows: Rect, color: Rgb) {
        for (x, _) in [self.cpu, self.memory] {
            let width = self.graph;
            ground(buf, Rect { x, width, ..rows }, color);
        }
    }
}

/// The tops of the scales of both graphs. All rows share them, so that they can be compared.
pub fn tops(model: &Model, columns: &[Column]) -> [f64; 2] {
    let most = |kind: usize| {
        let all = columns.iter().flat_map(|column| &column.groups);
        all.map(|group| group.1[kind]).fold(0.0, f64::max)
    };
    let memory = model.now.memory.as_ref();
    let memory = memory.map_or(1.0, |memory| memory.total as f64);
    [most(0).max(4.0), most(1).max(memory / 32.0)]
}

/// The graph of one row. It never touches the row above it.
pub fn lane(
    buf: &mut Buffer,
    area: Rect,
    kind: usize,
    all: &[Use],
    top: f64,
    color: Rgb,
    is_live: bool,
) {
    let least = if kind == 0 { 0.04 } else { 64.0 * 1024.0 };
    let room = 1.0 - 2.0 / (f64::from(area.height.max(1)) * 8.0);
    let one = |used: &Use| {
        // A row has few steps, so small amounts are lifted.
        let part = (used[kind] / top).clamp(0.0, 1.0).powf(0.45) * room;
        if used[kind] > least { part } else { 0.0 }
    };
    let look = Look {
        fades: is_live,
        hangs: false,
    };
    let parts: Vec<f64> = all.iter().map(one).collect();
    if area.height > 2 {
        graph::shaded(buf, area, &parts, color, look);
    } else {
        let piles: Vec<Pile> = parts.iter().map(|part| vec![(color, *part)]).collect();
        graph::layers(buf, area, &piles, look);
    }
}

/// What stands for nothing.
pub const NONE: &str = "·";

pub fn number(kind: What, value: f64) -> String {
    match kind {
        What::Cpu if value >= 0.05 => percent(value),
        What::Cpu => NONE.into(),
        _ if value >= 1.0 => bytes(value),
        _ => NONE.into(),
    }
}

pub fn say(buf: &mut Buffer, end: u16, y: u16, text: &str, color: Rgb) {
    let faint = mix(DIM, PANEL, 0.35);
    right(buf, end, y, text, if text == NONE { faint } else { color });
}

/// The words over the rows. A click on one sorts by it.
fn heads(app: &mut App, buf: &mut Buffer, y: u16, places: &Places, minutes: &str, more: &[More]) {
    let is_sorted = |what: What| app.sort == Sort::By(what);
    let mut hits = Vec::new();
    for (what, (x, end)) in [(What::Cpu, places.cpu), (What::Memory, places.memory)] {
        let mark = if is_sorted(what) { " ▼" } else { "" };
        let title = format!("{}{mark}", what.title());
        let next = bold(buf, x, y, places.graph, &title, HIGH) + 1;
        let room = (x + places.graph).saturating_sub(next);
        if room >= width(minutes) {
            put(buf, next, y, room, minutes, DIM);
        }
        right(buf, end, y, "now", DIM);
        hits.push((Rect::new(x, y, end - x, 1), what));
    }
    for (what, end) in [(What::Disk, places.disk), (What::Network, places.network)] {
        let Some(end) = end else { continue };
        if is_sorted(what) {
            let short = if what == What::Disk {
                "▼disk"
            } else {
                "▼net"
            };
            right_bold(buf, end, y, short, HIGH);
        } else {
            right(buf, end, y, what.word(), DIM);
        }
        hits.push((Rect::new(end - NUMBER, y, NUMBER, 1), what));
    }
    for (spot, what) in hits {
        app.hit(spot, Hit::Sort(Sort::By(what)));
    }
    let mut x = places.more;
    for one in more {
        if one.is_left {
            put(buf, x + 2, y, 12, one.head, DIM);
        } else {
            right(buf, x + one.width, y, one.head, DIM);
        }
        x += one.width;
    }
}

/// The most rows for one entry. More would be a wall of color.
const TALLEST: u16 = 11;

/// Gives rows that would stay empty to the entries, so that a short list has large graphs.
pub fn stretch(app: &App, list: &mut [Entry], rows: u16) {
    let class = |entry: &Entry| match entry.group {
        _ if entry.is_heading => 3,
        _ if !entry.before.is_empty() => 2,
        Some(id) if app.model.groups[id].hue.is_some() => 0,
        _ => 1,
    };
    let has_steps = list.iter().any(|entry| !entry.before.is_empty());
    let mut counts = [0; 4];
    list.iter().for_each(|entry| counts[class(entry)] += 1);
    // The empty row below the last entry may be missing.
    let even = (3..=TALLEST)
        .rev()
        .map(|tall| ([tall, tall, tall, 2], rows + 1));
    // Below that, only groups may be higher than what is in them. Anything else looks like a mistake.
    let low = [[2, 2, 2, 1], [2, 2, 1, 1]].map(|sizes| (sizes, rows));
    let low = low.into_iter().take(if has_steps { 2 } else { 1 });
    let used = |sizes: &[u16; 4]| {
        let all = counts.iter().zip(sizes);
        all.map(|(count, size)| count * usize::from(*size)).sum()
    };
    let mut sizes = even.chain(low);
    let found = sizes.find(|(sizes, room)| used(sizes) <= usize::from(*room));
    let (sizes, room) = found.unwrap_or(([1; 4], rows));
    let mut left = usize::from(room).saturating_sub(used(&sizes));
    for entry in list {
        entry.tall = sizes[class(entry)];
        // What is left goes to the first ones, which are the most important ones.
        if (3..TALLEST).contains(&entry.tall) && left > 0 {
            entry.tall += 1;
            left -= 1;
        }
    }
}

/// Rows that a list needs, with the words over it.
pub fn rows_of(list: &[Entry]) -> u16 {
    let rows: usize = list.iter().map(|entry| usize::from(entry.tall)).sum();
    (rows + 1).min(usize::from(u16::MAX)) as u16
}

pub fn draw(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    title: &str,
    more: &[More],
    list: &[Entry],
) {
    fill(buf, area, PANEL);
    if area.height < 2 || area.width < 60 {
        return;
    }
    let places = Places::new(area, more, app.model.knows_network());
    let live = Live::new(&app.model, places.graph);
    let next = bold(buf, places.x, area.y, places.name, title, HIGH);
    let minutes = (live.step * i64::from(places.graph) + 30_000) / 60_000;
    heads(
        app,
        buf,
        area.y,
        &places,
        &format!("last {minutes} min"),
        more,
    );
    let body = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    places.wells(buf, body, WELL);
    if list.is_empty() {
        put(
            buf,
            places.x,
            body.y,
            places.name,
            "Nothing like that.",
            TEXT,
        );
        return;
    }
    let is_high = list.iter().any(|entry| entry.tall > 1);
    let fits = if is_high {
        list.len()
    } else {
        usize::from(body.height)
    };
    let picked = list.iter().position(|entry| app.is_picked(entry));
    app.scroll(picked, list.len(), fits);
    let row = Drawn {
        places,
        tops: tops(&app.model, &live.columns),
        live,
        more,
        has_folds: list
            .iter()
            .any(|entry| entry.fold.is_some() && entry.group.is_some()),
        list,
    };
    let mut y = body.y;
    for (at, entry) in list.iter().enumerate().skip(app.top) {
        let rows = entry.rows().min(body.bottom().saturating_sub(y));
        if rows == 0 {
            break;
        }
        let spot = Rect {
            y,
            height: rows,
            ..area
        };
        row.draw(app, buf, spot, entry);
        // What is below it belongs to it, so the mark goes on.
        let has_more = list.get(at + 1).is_some_and(|next| !next.before.is_empty());
        let hue_of = entry.group.and_then(|id| app.model.groups[id].hue);
        if rows < entry.tall && has_more && hue_of.is_some() && spot.bottom() < body.bottom() {
            put(buf, places.x, spot.bottom(), 1, "▌", hue(hue_of));
        }
        y += entry.tall;
    }
    // What does not fit is counted beside the title, so that nobody misses it.
    let (above, below) = (app.top, list.len().saturating_sub(app.top + fits));
    let mut end = places.x + places.name;
    for (count, sign, by) in [(below, '▼', 1), (above, '▲', -1)] {
        let text = match (above > 0 && below > 0, count) {
            (_, 0) => continue,
            (true, _) => format!("{sign} {count}"),
            _ => format!("{sign} {count} more"),
        };
        let long = width(&text) + 2;
        if end < next + 1 + long {
            break;
        }
        let spot = Rect::new(end - long, area.y, long, 1);
        chip(buf, spot, &text, false);
        app.hit(spot, Hit::Scroll(by * fits as isize));
        end = spot.x.saturating_sub(1);
    }
}

/// All that is the same for the rows of a table.
struct Drawn<'a> {
    places: Places,
    live: Live,
    tops: [f64; 2],
    more: &'a [More],
    has_folds: bool,
    list: &'a [Entry],
}

impl Drawn<'_> {
    fn draw(&self, app: &mut App, buf: &mut Buffer, spot: Rect, entry: &Entry) {
        let places = &self.places;
        let is_on = app.is_picked(entry);
        if is_on {
            ground(buf, spot, LIT);
            places.wells(buf, spot, mix(LIT, WELL, 0.6));
        }
        if entry.is_heading {
            let next = bold(buf, places.x, spot.y, places.name, &entry.name, TEXT) + 1;
            put(buf, next, spot.y, 8, &entry.note, DIM);
            return;
        }
        app.hit(spot, Hit::Pick(entry.key.clone()));
        let color = entry.group.and_then(|id| app.model.groups[id].hue);
        if color.is_some() {
            // The mark says who belongs together, also when a tree or a list parts them.
            for y in spot.top()..spot.bottom() {
                put(buf, places.x, y, 1, "▌", hue(color));
            }
        }
        self.name(app, buf, spot, entry, color);
        self.graphs(app, buf, spot, entry, color);
        self.numbers(app, buf, spot.y, entry, is_on);
    }

    fn name(
        &self,
        app: &mut App,
        buf: &mut Buffer,
        spot: Rect,
        entry: &Entry,
        color: Option<usize>,
    ) {
        let (y, end) = (spot.y, self.places.x + self.places.name);
        let is_on = app.is_picked(entry);
        let is_port = entry.before.contains(|c: char| c.is_ascii_digit());
        let start = self.places.x + 2;
        let tone = if is_port { HIGH } else { DIM };
        let mut x = put(buf, start, y, end - start, &entry.before, tone);
        if let Some(is_folded) = entry.fold {
            let ground = if is_on { mix(LIT, HIGH, 0.3) } else { LIT };
            let arrow = arrow(buf, x, y, is_folded, ground);
            app.hit(arrow, Hit::Fold(entry.key.clone()));
            x += ARROW + 1;
        } else if self.has_folds && entry.before.is_empty() {
            x += ARROW + 1;
        }
        let is_idle = entry.now.is_none_or(|now| now[0] < 0.05);
        let tone = match color {
            _ if entry.trouble.is_some() && entry.group.is_none() => WARN,
            _ if is_on => HIGH,
            _ if entry.is_faint => DIM,
            None if is_idle && !entry.is_strong => mix(DIM, TEXT, 0.45),
            _ if !entry.is_strong => TEXT,
            color => name_color(color),
        };
        let others = self.list.iter().map(|other| other.name.as_str());
        let title = apart(&entry.name, end.saturating_sub(x), others);
        let write = if entry.is_strong { bold } else { put };
        let next = write(buf, x, y, end.saturating_sub(x), &title, tone) + 1;
        if next + width(&entry.note).min(5) <= end {
            put(buf, next, y, end.saturating_sub(next), &entry.note, DIM);
        }
        for (y, line) in (y + 1..spot.bottom()).zip(&entry.about) {
            put(buf, x, y, end.saturating_sub(x), line, DIM);
        }
    }

    fn graphs(&self, app: &App, buf: &mut Buffer, spot: Rect, entry: &Entry, color: Option<usize>) {
        let places = &self.places;
        let (words, tone) = match &entry.trouble {
            Some(trouble) => (trouble, WARN),
            None => (&entry.remark, DIM),
        };
        if !words.is_empty() {
            put(
                buf,
                places.cpu.0 + 1,
                spot.y,
                places.graph + NUMBER,
                words,
                tone,
            );
            return;
        }
        let used = match &entry.of {
            Of::Nothing => return,
            Of::Program(id) => lane_of(&self.live.columns, *id),
            Of::Processes(pids) => app.model.lane(pids, &self.live.columns),
        };
        for (kind, (x, _)) in [places.cpu, places.memory].into_iter().enumerate() {
            let area = Rect {
                x,
                width: places.graph,
                ..spot
            };
            lane(buf, area, kind, &used, self.tops[kind], hue(color), true);
        }
    }

    /// Numbers stand in the line of the name, so that a high row still reads as one line.
    fn numbers(&self, app: &App, buf: &mut Buffer, y: u16, entry: &Entry, is_on: bool) {
        let places = &self.places;
        let ends = [
            Some(places.cpu.1),
            Some(places.memory.1),
            places.disk,
            places.network,
        ];
        if let Some(now) = entry.now {
            for (what, end) in What::ALL.into_iter().zip(ends) {
                let is_main = matches!(what, What::Cpu | What::Memory);
                let color = if is_main || app.sort == Sort::By(what) {
                    HIGH
                } else {
                    TEXT
                };
                if let Some(end) = end {
                    say(buf, end, y, &number(what, what.of(&now)), color);
                }
            }
        } else if entry.is_faint {
            right(buf, places.cpu.1, y, "ended", DIM);
        }
        let mut x = places.more;
        let color = if is_on { TEXT } else { DIM };
        for (one, text) in self.more.iter().zip(&entry.more) {
            if one.is_left {
                let end = if one.width == 0 {
                    places.end
                } else {
                    x + one.width
                };
                put(buf, x + 2, y, end.saturating_sub(x + 2), text, color);
            } else {
                right(buf, x + one.width, y, text, color);
            }
            x += one.width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_graphs_are_equal_and_everything_fits() {
        let pid = [More {
            head: "pid",
            width: 9,
            is_left: false,
        }];
        for width in [78, 91, 111, 124, 136] {
            for (more, has_network) in [(&pid[..], true), (&[], true), (&pid, false)] {
                let places = Places::new(Rect::new(1, 0, width, 9), more, has_network);
                assert!(places.graph >= 13, "{width}: {places:?}");
                let long = |(x, end): (u16, u16)| end - x;
                assert_eq!(long(places.cpu), long(places.memory));
                let used = places.more + more.iter().map(|one| one.width).sum::<u16>();
                assert!(
                    used <= places.end && places.end - used <= 1,
                    "{width}: {places:?}"
                );
            }
        }
    }
}
