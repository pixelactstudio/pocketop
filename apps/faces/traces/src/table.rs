//! The rows of all lists: a name, then the processor and the memory, each as a line that ends in its
//! number, then disk and network as numbers.

use kit::rows::Sort;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::model::{CPU, Column, DOWN, Field, Gid, MEMORY, READ, UP, Use, WRITE, add};
use crate::paint::*;
use crate::parts::{self, amount, full, rule, say};
use crate::plot::{Ink, Trace, height};
use crate::scene::{Cols, Scene};
use crate::words::{apart, bytes, long, percent, width};

/// Whose lines a row has.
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
    /// Words in place of the lines, when there is trouble.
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

pub struct Table<'a> {
    pub title: &'a str,
    pub heads: &'a [Head],
    pub items: &'a [Item],
    /// Cells that the last columns need at least.
    pub least: u16,
}

/// The places of the columns.
pub struct Places {
    x: u16,
    name: u16,
    cpu: Rect,
    memory: Rect,
    number: u16,
    /// Where these columns end.
    disk: u16,
    network: u16,
    rest: u16,
    end: u16,
}

impl Places {
    pub fn new(area: Rect, least: u16) -> Self {
        let (name, number, flow) = match area.width {
            0..96 => (20, 6, 7),
            96..125 => (26, 6, 7),
            125..190 => (30, 7, 8),
            _ => (34, 7, 10),
        };
        let (x, end) = (area.x + 1, area.right() - 1);
        // The words at the end never leave too little for the lines.
        let least = least.min((end - x) * 3 / 10);
        let fixed = name + number * 2 + 3 + flow * 2 + least;
        let wide = ((end - x).saturating_sub(fixed) / 2).clamp(8, 64);
        let cpu = Rect {
            x: x + name,
            width: wide,
            ..area
        };
        let memory = Rect {
            x: cpu.right() + number + 2,
            ..cpu
        };
        let disk = memory.right() + number + flow;
        Self {
            x,
            name,
            cpu,
            memory,
            number,
            disk,
            network: disk + flow,
            rest: disk + flow + 2,
            end,
        }
    }

    pub fn line(&self) -> u16 {
        self.cpu.width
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

/// The same amount for the lines of all rows, so that they can be compared.
pub fn row_full(app: &App, scene: &Scene, field: Field) -> f64 {
    let most = scene.highest(|column| {
        let sizes = column.groups.iter().map(|one| one.1[field]);
        sizes.fold(0.0, f64::max)
    });
    let least = match field {
        CPU => 4.0,
        _ => full(&app.model, MEMORY, 0.0) / 32.0,
    };
    most.max(least)
}

/// The live table. The page has said what can be picked, and the rows scroll by themselves.
pub fn live(app: &mut App, buf: &mut Buffer, area: Rect, table: &Table, each: u16) {
    let places = Places::new(area, table.least);
    let scene = Scene::live(&app.model, app.cursor, places.line());
    let order = table.items.iter().map(|item| item.pick.clone()).collect();
    app.scroll(order, usize::from(area.height.saturating_sub(1) / each));
    draw(app, buf, area, table, &scene, each);
}

/// The rows in sight, for the times of a scene that has the width of [`Places::line`].
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, table: &Table, scene: &Scene, each: u16) {
    if area.height == 0 {
        return;
    }
    let sheet = Sheet {
        places: Places::new(area, table.least),
        table,
        scene,
        full: [CPU, MEMORY].map(|field| row_full(app, scene, field)),
    };
    heads(app, buf, area, &sheet);
    let fits = usize::from((area.height - 1) / each);
    for (n, item) in (0..).zip(table.items.iter().skip(app.top).take(fits)) {
        let spot = Rect {
            y: area.y + 1 + n * each,
            height: each,
            ..area
        };
        row(app, buf, spot, item, &sheet);
    }
}

/// What all rows of a picture share.
struct Sheet<'a> {
    places: Places,
    table: &'a Table<'a>,
    scene: &'a Scene,
    /// The amounts at the top of the lines, of the processor and of the memory.
    full: [f64; 2],
}

fn heads(app: &mut App, buf: &mut Buffer, area: Rect, sheet: &Sheet) {
    let Sheet {
        places,
        table,
        scene,
        full,
    } = sheet;
    let y = area.y;
    let next = rule(buf, Cols::new(area), y, table.title, None, false);
    let all = table.items.len();
    if all > app.fits {
        let last = (app.top + app.fits).min(all);
        let text = format!("{}–{last} of {all}", app.top + 1);
        say(buf, next, y, places.cpu.x, &text, DIM);
    }
    app.hit(
        Rect::new(places.x, y, places.name, 1),
        Hit::Sort(Sort::Name),
    );
    let is_sum = scene.is_past && scene.axis.cursor.is_none();
    let speed = if is_sum { "" } else { "/s" };
    let time = if scene.is_past {
        long((scene.axis.step * f64::from(scene.axis.width)) as i64)
    } else {
        "4 minutes".into()
    };
    let mark = |text: &str, sort: Sort| {
        if app.rows.sort == sort && !scene.is_past {
            (format!("{text} ▼"), KEY)
        } else {
            (text.to_owned(), TEXT)
        }
    };
    let titles = [
        ("CPU", Sort::Cpu, places.cpu),
        ("MEMORY", Sort::Memory, places.memory),
    ];
    let mut hits = Vec::new();
    for (n, (text, sort, spot)) in titles.into_iter().enumerate() {
        let (text, color) = mark(text, sort);
        sign(buf, spot.x.saturating_sub(1), y, " ", DIM);
        let next = bold(
            buf,
            spot.x,
            y,
            spot.width,
            &text,
            if color == TEXT { HIGH } else { color },
        );
        sign(buf, next, y, " ", DIM);
        let scale = format!("up to {}", amount(n, full[n]));
        let both = format!("{time}, {scale}");
        let words = if next + 2 + width(&both) < spot.right() {
            both
        } else {
            scale
        };
        say(buf, next + 1, y, spot.right() + 1, &words, DIM);
        let word = match scene.axis.cursor {
            Some(_) => "then",
            None if is_sum => ["time", "mean"][n],
            None => "now",
        };
        let end = spot.right() + places.number;
        right(buf, end, y, &format!(" {word}"), DIM);
        sign(buf, end, y, " ", DIM);
        hits.push((Rect::new(spot.x, y, spot.width + places.number, 1), sort));
    }
    for (text, sort, end) in [
        ("disk", Sort::Disk, places.disk),
        ("net", Sort::Network, places.network),
    ] {
        let (text, color) = mark(&format!("{text}{speed}"), sort);
        right(buf, end, y, &format!(" {text}"), color);
        sign(buf, end, y, " ", DIM);
        hits.push((Rect::new(end - width(&text), y, width(&text), 1), sort));
    }
    for (x, width, head) in places.rest(table.heads) {
        if head.is_right {
            right(buf, x + width, y, &format!(" {}", head.text), TEXT);
            sign(buf, x + width, y, " ", DIM);
        } else {
            sign(buf, x - 1, y, " ", DIM);
            say(buf, x, y, x + width + 1, head.text, TEXT);
        }
    }
    if !scene.is_past {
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

/// The line of a row. What did nothing at all has none, or a list of them would look like ruled paper.
fn trace(scene: &Scene, of: &Of, field: Field, full: f64) -> Trace {
    let least = if field == CPU { 0.02 } else { 64.0 };
    let trace = scene.trace(|column| used(column, of).map(|used| used[field]));
    if trace.iter().flatten().all(|value| *value <= least) {
        return Trace::new();
    }
    let part = |value: Option<f64>| value.map(|value| height(value / full));
    trace.into_iter().map(part).collect()
}

fn row(app: &mut App, buf: &mut Buffer, spot: Rect, item: &Item, sheet: &Sheet) {
    let Sheet {
        places,
        table,
        scene,
        full,
    } = sheet;
    let y = spot.y;
    let is_on = app.picked.as_ref() == Some(&item.pick);
    app.hit(spot, Hit::Pick(item.pick.clone()));
    let hued = item.group.and_then(|id| app.model.groups[id].hue);
    let color = hue(hued);
    let has_lines = item.instead.is_none() && !matches!(item.pick, Pick::Section(_));
    if has_lines {
        for well in [places.cpu, places.memory] {
            scene.axis.plate(
                buf,
                Rect {
                    y,
                    height: spot.height,
                    ..well
                },
            );
        }
    }
    if is_on {
        ground(buf, spot, LIT);
        sign(buf, spot.x, y, "▌", KEY);
    }

    // The name, with what is around it.
    let end = places.x + places.name - 1;
    let mut x = put(buf, places.x, y, places.name, &item.before, RULE);
    if let Some(is_folded) = item.arrow {
        sign(buf, x, y, if is_folded { "▶" } else { "▼" }, KEY);
        let arrow = Rect::new(places.x, y, (x + 2).saturating_sub(places.x), 1);
        app.hit(arrow, Hit::Fold(item.pick.clone()));
        x += 2;
    }
    let tone = match hued {
        _ if item.is_faint && !is_on => DIM,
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
    let text = apart(
        &item.name,
        room.saturating_sub(if short > 0 { short + 1 } else { 0 }),
        names,
    );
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
    if has_lines {
        for (n, well) in [places.cpu, places.memory].into_iter().enumerate() {
            let trace = trace(scene, &item.of, n, full[n]);
            let graph = Rect {
                y,
                height: spot.height,
                ..well
            };
            parts::small(buf, graph, trace, Ink::Plain(color));
        }
    }
    // With a cursor, the numbers are those of its time.
    let then = scene
        .axis
        .cursor
        .filter(|_| !scene.is_past)
        .and_then(|_| used(&scene.here, &item.of));
    if let Some(used) = &then.or(item.used) {
        let cpu = item.cpu.clone().unwrap_or_else(|| percent(used[CPU]));
        let amounts = [
            (
                places.cpu.right() + places.number,
                cpu,
                used[CPU] > 0.04,
                true,
            ),
            (
                places.memory.right() + places.number,
                bytes(used[MEMORY]),
                used[MEMORY] > 0.0,
                true,
            ),
            (
                places.disk,
                bytes(used[READ] + used[WRITE]),
                used[READ] + used[WRITE] >= 512.0,
                false,
            ),
            (
                places.network,
                bytes(used[DOWN] + used[UP]),
                used[DOWN] + used[UP] >= 512.0,
                false,
            ),
        ];
        for (end, text, is_there, is_strong) in amounts {
            match (is_there, is_strong) {
                (true, true) => right_bold(buf, end, y, &text, HIGH),
                (true, false) => right(buf, end, y, &text, TEXT),
                // Not known is not the same as nothing.
                _ if end == places.network && !app.model.knows_network() => {
                    right(buf, end, y, "?", DIM)
                }
                _ => right(buf, end, y, "·", DIM),
            }
        }
    }
    for ((x, width, head), text) in places.rest(table.heads).zip(&item.cells) {
        let tone = if is_on { TEXT } else { DIM };
        if head.is_right {
            right(buf, x + width, y, text, tone);
        } else {
            put(buf, x, y, width, text, tone);
        }
    }
}
