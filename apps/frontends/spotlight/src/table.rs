//! The rows of all lists: a name, then the processor and the memory, each as a graph with its number,
//! then disk and network as numbers. What the page is about stands first and has more room.

use kit::rows::Sort;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::land;
use crate::model::{CPU, Column, DOWN, Field, Gid, MEMORY, READ, UP, Use, WRITE, add};
use crate::paint::*;
use crate::scene::Scene;
use crate::stage::{heading, shelf};
use crate::words::{apart, bytes, long, percent, width};

/// What a page is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Cpu,
    Memory,
    Disk,
    Network,
    /// Both graphs are equally wide.
    Both,
}

/// Whose graphs a row has.
#[derive(Debug, Clone, PartialEq)]
pub enum Of {
    Group(Gid),
    Processes(Vec<u32>),
    /// The row belongs to the program above it.
    Above,
    Nothing,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub pick: Pick,
    pub group: Option<Gid>,
    /// Branches of the tree, or the step of a group.
    pub before: String,
    /// Folded or not, for a row that has others inside.
    pub arrow: Option<bool>,
    pub name: String,
    pub note: String,
    /// What it is, for a second row.
    pub about: String,
    pub used: Option<Use>,
    /// Another number than the use of the processor.
    pub cpu: Option<String>,
    pub of: Of,
    /// Words in place of the graphs, when there is trouble.
    pub instead: Option<String>,
    /// The words of the last columns.
    pub cells: Vec<String>,
    /// The name of a group, or one that stands alone.
    pub is_head: bool,
    pub is_faint: bool,
}

impl Item {
    pub fn new(pick: Pick, name: &str) -> Self {
        Self {
            pick,
            group: None,
            before: String::new(),
            arrow: None,
            name: name.into(),
            note: String::new(),
            about: String::new(),
            used: None,
            cpu: None,
            of: Of::Nothing,
            instead: None,
            cells: Vec::new(),
            is_head: true,
            is_faint: false,
        }
    }
}

/// A column of words after the numbers. With width 0 it gets the rest.
pub struct Head {
    pub text: &'static str,
    pub width: u16,
    pub is_right: bool,
}

impl Head {
    pub const fn new(text: &'static str, width: u16) -> Self {
        Self {
            text,
            width,
            is_right: true,
        }
    }

    pub const fn left(text: &'static str, width: u16) -> Self {
        Self {
            text,
            width,
            is_right: false,
        }
    }

    /// The last one gets all that is left.
    pub const fn rest(text: &'static str) -> Self {
        Self::left(text, 0)
    }
}

pub struct Table<'a> {
    pub title: &'a str,
    pub note: &'a str,
    pub heads: &'a [Head],
    pub items: &'a [Item],
    pub focus: Focus,
    /// Cells that the last columns need at least.
    pub least: u16,
    pub mood: Rgb,
}

/// A number, and where it ends.
struct Number {
    text: &'static str,
    fields: &'static [Field],
    sort: Sort,
    end: u16,
    is_strong: bool,
}

/// The places of the columns.
pub struct Places {
    x: u16,
    name: u16,
    cpu: Rect,
    memory: Rect,
    number: u16,
    numbers: Vec<Number>,
    rest: u16,
    end: u16,
}

impl Places {
    pub fn new(area: Rect, table: &Table) -> Self {
        Self::of(area, table.focus, table.least)
    }

    pub fn of(area: Rect, focus: Focus, least: u16) -> Self {
        let (name, number, flow) = match area.width {
            0..70 => (17, 5, 6),
            70..100 => (22, 6, 7),
            100..150 => (28, 6, 8),
            _ => (32, 7, 9),
        };
        let (x, end) = (area.x + 2, area.right() - 2);
        let is_flow = matches!(focus, Focus::Disk | Focus::Network);
        // The words at the end never leave too little for the graphs.
        let least = least.min((end - x) / 3);
        let count = if is_flow { 3 } else { 2 };
        let gap = if is_flow { 4 } else { 2 };
        let fixed = name + number * 2 + gap + flow * count + least;
        let wide = (end - x).saturating_sub(fixed).clamp(12, 150);
        // Who the page is about has three fifths.
        let first = match focus {
            Focus::Cpu => wide * 3 / 5,
            Focus::Memory => wide * 2 / 5,
            _ => wide / 2,
        };
        let mut at = x + name;
        let mut numbers = Vec::new();
        let mut number_at = |fields, text, sort, end, is_strong| {
            numbers.push(Number {
                text,
                fields,
                sort,
                end,
                is_strong,
            });
        };
        if is_flow {
            let (words, one, other, sort): ([&str; 2], &[Field], &[Field], Sort) =
                if focus == Focus::Disk {
                    (["read", "wrote"], &[READ], &[WRITE], Sort::Disk)
                } else {
                    (["down", "up"], &[DOWN], &[UP], Sort::Network)
                };
            number_at(one, words[0], sort, at + flow, true);
            number_at(other, words[1], sort, at + flow * 2, true);
            at += flow * 2 + 2;
        }
        let cpu = Rect {
            x: at,
            width: first,
            ..area
        };
        let memory = Rect {
            x: cpu.right() + number + 2,
            width: wide - first,
            ..area
        };
        let mut last = memory.right() + number;
        if focus != Focus::Disk {
            last += flow;
            number_at(&[READ, WRITE], "disk", Sort::Disk, last, false);
        }
        if focus != Focus::Network {
            last += flow;
            number_at(&[DOWN, UP], "net", Sort::Network, last, false);
        }
        Self {
            x,
            name,
            cpu,
            memory,
            number,
            numbers,
            rest: last + 3,
            end,
        }
    }

    /// The widths of both graphs.
    pub fn graphs(&self) -> [u16; 2] {
        [self.cpu.width, self.memory.width]
    }

    /// The places of the last columns, as far as there is room.
    fn rest<'a>(&self, heads: &'a [Head]) -> impl Iterator<Item = (u16, u16, &'a Head)> + use<'a> {
        let (mut x, end) = (self.rest, self.end);
        heads.iter().map_while(move |head| {
            let left = end.saturating_sub(x);
            let width = if head.width == 0 { left } else { head.width };
            let from = x;
            x += width + 2;
            (width <= left && width >= 4).then_some((from, width, head))
        })
    }
}

/// The same amount for the graphs of all rows, so that they can be compared.
fn row_full(app: &App, scene: &Scene, field: Field) -> f64 {
    let most = scene.highest(|column| {
        let sizes = column.groups.iter().map(|one| one.1[field]);
        sizes.fold(0.0, f64::max)
    });
    let memory = app.model.now.memory.as_ref();
    let least = match field {
        CPU => 4.0,
        _ => memory.map_or(1.0, |memory| memory.total as f64) / 32.0,
    };
    most.max(least)
}

/// The live table. The page has said what can be picked, and the rows scroll by themselves.
pub fn live(app: &mut App, buf: &mut Buffer, area: Rect, table: &Table, each: u16) {
    let places = Places::new(area, table);
    let scenes = places
        .graphs()
        .map(|wide| Scene::live(&app.model, app.cursor, wide));
    let order = table.items.iter().map(|item| item.pick.clone()).collect();
    let room = area.height.saturating_sub(1);
    let fits = if heights(app, table.items, room, each).is_some() {
        table.items.len()
    } else {
        usize::from(room / each)
    };
    app.scroll(order, fits);
    draw(app, buf, area, table, &scenes, each);
}

/// The rows of each item when all of them fit. A title needs only one, and what is left over goes to the
/// programs that have a color: their graphs tell the most.
fn heights(app: &App, items: &[Item], room: u16, each: u16) -> Option<Vec<u16>> {
    let own = |item: &Item| {
        if matches!(item.pick, Pick::Section(_)) {
            1
        } else {
            each
        }
    };
    let mut all: Vec<u16> = items.iter().map(own).collect();
    let sum: usize = all.iter().map(|rows| usize::from(*rows)).sum();
    let left = usize::from(room).checked_sub(sum)?;
    let is_main = |item: &Item| {
        let hue = item.group.and_then(|id| app.model.groups[id].hue);
        item.is_head && item.instead.is_none() && hue.is_some()
    };
    let number = items.iter().filter(|item| is_main(item)).count();
    if each == 1 && number > 0 {
        let more = (left / number).min(2) as u16;
        let main = all.iter_mut().zip(items).filter(|one| is_main(one.1));
        main.for_each(|(rows, _)| *rows += more);
    }
    Some(all)
}

/// The rows in sight, for scenes that have the widths of [`Places::graphs`].
pub fn draw(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    table: &Table,
    scenes: &[Scene; 2],
    each: u16,
) {
    if area.height == 0 {
        return;
    }
    let sheet = Sheet {
        places: Places::new(area, table),
        table,
        scenes,
        full: [
            row_full(app, &scenes[0], CPU),
            row_full(app, &scenes[1], MEMORY),
        ],
    };
    heads(app, buf, area, &sheet);
    let room = area.height - 1;
    let rows = heights(app, table.items, room, each);
    let rows = rows.unwrap_or_else(|| vec![each; table.items.len()]);
    let mut y = area.y + 1;
    for (item, height) in table.items.iter().zip(rows).skip(app.top) {
        if y + height > area.bottom() {
            break;
        }
        row(app, buf, Rect { y, height, ..area }, item, &sheet);
        y += height;
    }
}

/// What all rows of a picture share.
struct Sheet<'a> {
    places: Places,
    table: &'a Table<'a>,
    scenes: &'a [Scene; 2],
    /// The amounts at the top of the graphs, of the processor and of the memory.
    full: [f64; 2],
}

fn heads(app: &mut App, buf: &mut Buffer, area: Rect, sheet: &Sheet) {
    let Sheet {
        places,
        table,
        scenes,
        full,
    } = sheet;
    let (y, mood) = (area.y, table.mood);
    let scene = &scenes[0];
    let row = Rect { height: 1, ..area };
    fill(buf, row, mix(GROUND, mood, 0.13));
    let all = table.items.len();
    let number = if all > app.fits {
        format!("{}–{} of {all}", app.top + 1, (app.top + app.fits).min(all))
    } else {
        String::new()
    };
    let first = places.numbers.iter().find(|one| one.is_strong);
    let limit = first.map_or(places.cpu.x, |one| one.end - width(one.text)) - 1;
    let title = Rect {
        width: (limit + 2).saturating_sub(area.x),
        ..row
    };
    let note = if number.is_empty() {
        table.note
    } else {
        &number
    };
    let after = width(table.title) + 4;
    // Half a word helps nobody.
    let note = if after + width(note) + 2 <= title.width {
        note
    } else {
        ""
    };
    heading(buf, title, y, table.title, note, mood);
    app.hit(title, Hit::Sort(Sort::Name));

    let is_sum = scene.is_past && scene.axis.cursor.is_none();
    let time = if scene.is_past {
        long((scene.axis.step * f64::from(scene.axis.width)) as i64)
    } else {
        "4 minutes".into()
    };
    let is_sorted =
        |sort: Sort| app.rows.sort == sort && table.focus == Focus::Both && !scene.is_past;
    let mut hits = Vec::new();
    let titles = [
        ("CPU", Sort::Cpu, places.cpu),
        ("MEMORY", Sort::Memory, places.memory),
    ];
    for (n, (text, sort, spot)) in titles.into_iter().enumerate() {
        let (text, color) = if is_sorted(sort) {
            (format!("{text} ▼"), key_color(mood))
        } else {
            (text.to_owned(), HIGH)
        };
        let next = bold(buf, spot.x, y, spot.width, &text, color) + 1;
        let scale = format!("up to {}", land::amount(n, full[n]));
        let both = format!("{time}, {scale}");
        let words = [both, scale];
        if let Some(words) = words
            .iter()
            .find(|words| next + width(words) <= spot.right())
        {
            put(buf, next, y, spot.right() - next, words, DIM);
        }
        let word = match scene.axis.cursor {
            Some(_) => "then",
            None if is_sum => ["time", "mean"][n],
            None => "now",
        };
        let end = spot.right() + places.number;
        right(buf, end, y, word, DIM);
        hits.push((Rect::new(spot.x, y, spot.width + places.number, 1), sort));
    }
    for number in &places.numbers {
        let mut text = number.text.to_owned();
        if is_sorted(number.sort) {
            text.push('▼');
        }
        let color = if is_sorted(number.sort) {
            key_color(mood)
        } else {
            TEXT
        };
        right(buf, number.end, y, &text, color);
        let long = width(&text);
        hits.push((Rect::new(number.end - long, y, long, 1), number.sort));
    }
    for (x, width, head) in places.rest(table.heads) {
        if head.is_right {
            right(buf, x + width, y, head.text, DIM);
        } else {
            put(buf, x, y, width, head.text, DIM);
        }
    }
    if table.focus == Focus::Both && !scene.is_past {
        for (spot, sort) in hits {
            app.hit(spot, Hit::Sort(sort));
        }
    }
}

/// What a row used in a column.
fn used(column: &Column, of: &Of) -> Option<Use> {
    match of {
        _ if !column.is_known => None,
        Of::Group(id) => Some(column.group(*id)),
        Of::Processes(pids) => {
            let mut sum = Use::default();
            pids.iter()
                .for_each(|pid| add(&mut sum, &column.process(*pid), 1.0));
            Some(sum)
        }
        Of::Above | Of::Nothing => None,
    }
}

fn graph(
    buf: &mut Buffer,
    spot: Rect,
    scene: &Scene,
    item: &Item,
    field: Field,
    full: f64,
    color: Rgb,
) {
    let least = if field == CPU { 0.02 } else { 64.0 };
    let values: Vec<Option<f64>> = scene
        .columns
        .iter()
        .map(|column| used(column, &item.of).map(|used| used[field]))
        .collect();
    // What did nothing at all has no graph, or a list of them would look like ruled paper.
    if values.iter().flatten().all(|value| *value <= least) {
        return;
    }
    let part = |value: Option<f64>| value.map(|value| value / full);
    land::plain(buf, spot, values.into_iter().map(part), color);
}

fn row(app: &mut App, buf: &mut Buffer, spot: Rect, item: &Item, sheet: &Sheet) {
    let Sheet {
        places,
        table,
        scenes,
        full,
    } = sheet;
    let y = spot.y;
    let is_on = app.picked.as_ref() == Some(&item.pick);
    app.hit(spot, Hit::Pick(item.pick.clone()));
    let hued = item.group.and_then(|id| app.model.groups[id].hue);
    let color = hue(hued);
    let is_section = matches!(item.pick, Pick::Section(_));
    let has_graphs = item.instead.is_none() && !is_section;
    if is_on {
        fill(buf, spot, mix(GROUND, table.mood, 0.3));
    } else if is_section {
        fill(buf, spot, shelf(table.mood));
    }
    let wells = [places.cpu, places.memory].map(|well| Rect {
        y,
        height: spot.height,
        ..well
    });
    if has_graphs {
        for (well, scene) in wells.into_iter().zip(*scenes) {
            ground(
                buf,
                well,
                mix(GROUND, table.mood, if is_on { 0.2 } else { 0.06 }),
            );
            land::marks(buf, well, &scene.axis);
        }
    }

    // The color of the program, and the name with what is around it.
    if hued.is_some() {
        for y in spot.top()..spot.bottom() {
            sign(buf, spot.x, y, "▍", color);
        }
    }
    let end = if is_section {
        places.end
    } else {
        places.x + places.name - 1
    };
    let before = if matches!(item.pick, Pick::Port(_)) {
        TEXT
    } else {
        FAINT
    };
    let mut x = put(buf, places.x, y, places.name, &item.before, before);
    if let Some(is_folded) = item.arrow {
        let arrow = if is_folded { "▸" } else { "▾" };
        sign(buf, x, y, arrow, key_color(table.mood));
        let arrow = Rect::new(spot.x, y, (x + 2).saturating_sub(spot.x), 1);
        app.hit(arrow, Hit::Fold(item.pick.clone()));
        x += 2;
    }
    let tone = match hued {
        _ if is_on => HIGH,
        _ if item.is_faint => DIM,
        Some(_) => name(hued),
        None => TEXT,
    };
    let (note, from) = (&item.note, x);
    let room = end.saturating_sub(x);
    // A note never takes more than a third of the room.
    let short = width(note).min(if width(&item.name) + 1 + width(note) > room {
        room / 3
    } else {
        room
    });
    let names = table.items.iter().map(|one| one.name.as_str());
    let left = room.saturating_sub(if short > 0 { short + 1 } else { 0 });
    let text = apart(&item.name, left, names);
    x = if item.is_head {
        bold(buf, x, y, room, &text, tone)
    } else {
        put(buf, x, y, room, &text, tone)
    };
    if short > 0 {
        put(buf, x + 1, y, end.saturating_sub(x + 1), note, DIM);
    }
    if spot.height > 1 {
        put(buf, from, y + 1, end.saturating_sub(from), &item.about, DIM);
    }

    if let Some(words) = &item.instead {
        let room = places.memory.right() - places.cpu.x;
        bold(buf, places.cpu.x, y, room, words, WARN);
    }
    if has_graphs {
        for (n, (well, scene)) in wells.into_iter().zip(*scenes).enumerate() {
            graph(buf, well, scene, item, n, full[n], color);
        }
    }
    numbers(app, buf, spot, item, sheet);
    // With two rows, what is said once stands in the first.
    for ((x, width, head), text) in places.rest(table.heads).zip(&item.cells) {
        if spot.height > 1 && *text == item.about {
            continue;
        }
        let tone = if is_on { TEXT } else { DIM };
        if head.is_right {
            right(buf, x + width, y, text, tone);
        } else {
            put(buf, x, y, width, text, tone);
        }
    }
}

fn numbers(app: &App, buf: &mut Buffer, spot: Rect, item: &Item, sheet: &Sheet) {
    let Sheet { places, scenes, .. } = sheet;
    let y = spot.y;
    let scene = &scenes[0];
    // With a cursor, the numbers are those of its time.
    let is_then = scene.axis.cursor.is_some() && !scene.is_past;
    let then = is_then.then(|| used(&scene.here, &item.of)).flatten();
    let Some(used) = then.or(item.used) else {
        return;
    };
    let cpu = item.cpu.clone().filter(|_| !is_then);
    let cpu = cpu.unwrap_or_else(|| percent(used[CPU]));
    let end = |graph: Rect| graph.right() + places.number;
    for (end, text, is_there) in [
        (end(places.cpu), cpu, used[CPU] >= 0.05),
        (end(places.memory), bytes(used[MEMORY]), used[MEMORY] > 0.0),
    ] {
        if is_there {
            right_bold(buf, end, y, &text, HIGH);
        } else {
            right(buf, end, y, "·", DIM);
        }
    }
    for number in &places.numbers {
        let value: f64 = number.fields.iter().map(|field| used[*field]).sum();
        // Not known is not the same as nothing.
        if number.sort == Sort::Network && !app.model.knows_network() && !scene.is_past {
            right(buf, number.end, y, "?", DIM);
        } else if value < 512.0 {
            right(buf, number.end, y, "·", DIM);
        } else if number.is_strong {
            right_bold(buf, number.end, y, &bytes(value), HIGH);
        } else {
            right(buf, number.end, y, &bytes(value), TEXT);
        }
    }
}
