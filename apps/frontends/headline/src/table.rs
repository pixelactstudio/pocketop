//! The one table of all pages: programs, processes, services, containers and ports. Each row has a
//! graph of the processor and one of the memory, next to their numbers.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick, Sort};
use crate::graph::{fading, piles};
use crate::grid::inside;
use crate::live::{Live, lane, of_group, row_full};
use crate::model::{Gid, Use, What};
use crate::paint::{
    DIM, HIGH, LIT, PANEL, Rgb, SYSTEM, TEXT, WARN, apart, bold, ground, hue, mix, name, put,
    right, width,
};
use crate::words::{bytes, percent, rate};

/// How a name looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    /// A group, or what stands for one.
    Head,
    /// In the color of its group.
    Own,
    Plain,
    Faint,
    Trouble,
}

#[derive(Clone)]
pub struct Line {
    pub pick: Pick,
    pub group: Option<Gid>,
    /// Branches of a tree, the step below a group, or the number of a port.
    pub before: String,
    /// Nothing when it cannot be folded. True when it is.
    pub fold: Option<bool>,
    pub name: String,
    pub note: String,
    pub look: Look,
    pub now: Option<Use>,
    /// Numbers in words, when they are not those of now.
    pub texts: Option<[String; 4]>,
    /// The processes whose sum the graphs show. Without any, they show the group.
    pub pids: Vec<u32>,
    /// Words that take the place of the graphs.
    pub said: Option<(String, Rgb)>,
    /// One text for each `Column`.
    pub cells: Vec<String>,
}

impl Line {
    pub fn new(pick: Pick, group: Option<Gid>, name: &str) -> Self {
        Self {
            pick,
            group,
            before: String::new(),
            fold: None,
            name: name.into(),
            note: String::new(),
            look: Look::Own,
            now: None,
            texts: None,
            pids: Vec::new(),
            said: None,
            cells: Vec::new(),
        }
    }
}

/// What a page has besides name, processor, memory, disk and network.
#[derive(Clone, Copy)]
pub struct Column {
    pub head: &'static str,
    /// Cells, or 0 for all that is left. There can be only one of those.
    pub width: u16,
    pub is_right: bool,
    /// The table must be this wide to show it.
    pub from: u16,
}

pub const PID: Column = Column {
    head: "pid",
    width: 7,
    is_right: true,
    from: 100,
};
pub const USER: Column = Column {
    head: "user",
    width: 9,
    is_right: false,
    from: 125,
};
pub const AGE: Column = Column {
    head: "runs for",
    width: 8,
    is_right: true,
    from: 100,
};
/// The columns of a list of processes. The age leaves first when it gets narrow.
pub const OF_PROCESSES: [Column; 4] = [
    PID,
    USER,
    Column { from: 125, ..AGE },
    Column {
        head: "command",
        width: 0,
        is_right: false,
        from: 170,
    },
];

pub enum Time<'a> {
    /// The last minutes.
    Live,
    /// Another time, with the words over the two graphs.
    Past(&'a Live, [&'a str; 2]),
}

pub struct Table<'a> {
    /// Cells that the names want.
    pub names: u16,
    /// What the rows are.
    pub word: &'a str,
    pub columns: &'a [Column],
    pub time: Time<'a>,
    pub lines: &'a [Line],
    /// What to say without any line.
    pub empty: &'a str,
}

/// Places of the columns, from the left.
struct Places {
    name: u16,
    graph: u16,
    cpu: u16,
    memory: u16,
    disk: Option<u16>,
    network: Option<u16>,
    /// Start and width of each extra column. Nothing when it does not fit.
    more: Vec<Option<(u16, u16)>>,
}

/// Cells for the number right of a graph, with a space before it.
const NUMBER: u16 = 6;
const RATE: u16 = 8;
const GAP: u16 = 2;
/// The least for a column that takes what is left.
const LONG: u16 = 30;

/// Cells that each graph of a row has, for who wants to prepare its columns.
pub fn graph_width(area: Rect, names: u16, columns: &[Column]) -> u16 {
    places(area, names, columns, true).graph
}

/// Only the agent knows the network of a program. Without it, there is no such column.
fn places(area: Rect, names: u16, columns: &[Column], has_network: bool) -> Places {
    let whole = area.width + 4;
    let is_shown = |column: &&Column| whole >= column.from;
    let shown = || columns.iter().filter(is_shown);
    let least = |column: &Column| {
        if column.width == 0 {
            LONG
        } else {
            column.width
        }
    };
    let more: u16 = shown().map(|column| least(column) + GAP).sum();
    let rates = match whole {
        76.. => RATE * (1 + u16::from(has_network)),
        _ => 0,
    };
    let name = names.min(area.width * 34 / 100).max(16);
    let left = area
        .width
        .saturating_sub(name + 2 * (GAP + NUMBER) + rates + more);
    let graph = (left / 2).clamp(4, 60);
    // What the graphs do not need goes to the column that can grow, or else to the name.
    let spare = left.saturating_sub(graph * 2);
    let grows = shown().any(|column| column.width == 0);
    let name = if grows { name } else { name + spare };
    let cpu = area.x + name + GAP;
    let memory = cpu + graph + NUMBER + GAP;
    let mut x = memory + graph + NUMBER;
    let mut next = |width: u16| {
        x += width;
        x
    };
    let disk = (rates > 0).then(|| next(RATE));
    let network = (rates > RATE).then(|| next(RATE));
    let one = |column: &Column| {
        is_shown(&column).then(|| {
            let width = if column.width == 0 {
                LONG + spare
            } else {
                column.width
            };
            (next(width + GAP) - width, width)
        })
    };
    Places {
        name,
        graph,
        cpu,
        memory,
        disk,
        network,
        more: columns.iter().map(one).collect(),
    }
}

/// The first row of `area` has the headings.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, table: Table) {
    let Table { columns, lines, .. } = table;
    if area.height < 2 {
        return;
    }
    let row = inside(area);
    let has_network = app.has_agent();
    let at = places(row, table.names, columns, has_network);
    let live;
    let (time, is_past, words) = match table.time {
        Time::Past(time, heads) => (time, true, heads),
        Time::Live => {
            live = Live::new(&app.model, at.graph);
            let heads = if at.graph >= 14 {
                ["cpu, last 4 min", "memory, last 4 min"]
            } else {
                ["cpu", "memory"]
            };
            (&live, false, heads)
        }
    };
    heads(app, buf, row, &at, &table, words, is_past);
    let fits = usize::from(area.height) - 1;
    app.scroll(lines.iter().map(|line| line.pick).collect(), fits);
    let full = [What::Cpu, What::Memory].map(|what| row_full(&app.model, what, &time.columns));
    for (y, line) in (area.y + 1..).zip(lines.iter().skip(app.top).take(fits)) {
        let spot = Rect {
            y,
            height: 1,
            ..area
        };
        let is_on = app.picked == Some(line.pick);
        if is_on {
            ground(buf, spot, LIT);
        }
        app.hit(spot, Hit::Pick(line.pick));
        title(
            app,
            buf,
            Rect {
                y,
                height: 1,
                ..row
            },
            at.name,
            line,
            is_on,
            lines,
        );
        if let Some((text, color)) = &line.said {
            let room = at.memory + at.graph + NUMBER - at.cpu;
            put(buf, at.cpu, y, room, text, *color);
        } else {
            graphs(app, buf, y, &at, time, is_past, full, line);
            numbers(buf, y, &at, line);
        }
        let color = if is_on { HIGH } else { DIM };
        for ((place, text), column) in at.more.iter().zip(&line.cells).zip(columns) {
            let Some((x, room)) = *place else { continue };
            if column.is_right {
                right(buf, x + room, y, text, color);
            } else {
                put(buf, x, y, room, text, color);
            }
        }
    }
    if lines.is_empty() {
        let text = if app.filter.is_empty() {
            table.empty
        } else {
            "Nothing has this name."
        };
        put(buf, row.x + 2, area.y + 1, row.width, text, TEXT);
    }
    if lines.len() > fits {
        scrollbar(buf, area, app.top, fits, lines.len());
    }
}

/// How much of a long list is in sight.
fn scrollbar(buf: &mut Buffer, area: Rect, top: usize, fits: usize, all: usize) {
    let (all, fits) = (all as f64, fits as f64);
    let rows = f64::from(area.height - 1);
    let long = (rows * fits / all).ceil().max(1.0);
    let from = ((rows - long) * top as f64 / (all - fits)).round();
    for y in 0..long as u16 {
        let y = area.y + 1 + from as u16 + y;
        put(buf, area.right() - 1, y, 1, "▐", SYSTEM);
    }
}

/// The words over the columns. A click sorts by that column.
fn heads(
    app: &mut App,
    buf: &mut Buffer,
    row: Rect,
    at: &Places,
    table: &Table,
    graphs: [&str; 2],
    is_past: bool,
) {
    let sorted = app.sort;
    let mut head =
        |buf: &mut Buffer, x: u16, room: u16, text: &str, sort: Option<Sort>, to_right| {
            let is_on = sort == Some(sorted);
            let mark = if is_on { " ↓" } else { "" };
            let (text, color) = (format!("{text}{mark}"), if is_on { HIGH } else { DIM });
            if to_right {
                right(buf, x + room, row.y, &text, color);
            } else {
                put(buf, x, row.y, room, &text, color);
            }
            if let Some(sort) = sort {
                app.hit(Rect::new(x, row.y, room, 1), Hit::Sort(sort));
            }
        };
    let name = Some(Sort::Name);
    head(buf, row.x + 2, at.name - 2, table.word, name, false);
    let wide = at.graph + NUMBER;
    let both = [(at.cpu, What::Cpu), (at.memory, What::Memory)];
    for ((x, what), text) in both.into_iter().zip(graphs) {
        head(buf, x, wide, text, Some(Sort::By(what)), false);
        if !is_past && at.graph >= 22 {
            head(buf, x + wide - 3, 3, "now", None, true);
        }
    }
    let rates = [
        (at.disk, What::Disk, "disk"),
        (at.network, What::Network, "network"),
    ];
    for (end, what, text) in rates {
        if let Some(end) = end {
            head(buf, end - 7, 7, text, Some(Sort::By(what)), true);
        }
    }
    for (place, column) in at.more.iter().zip(table.columns) {
        if let Some((x, room)) = *place {
            head(buf, x, room, column.head, None, column.is_right);
        }
    }
}

/// The mark of the color, the arrow to fold, and the name.
fn title(
    app: &mut App,
    buf: &mut Buffer,
    row: Rect,
    wide: u16,
    line: &Line,
    is_on: bool,
    all: &[Line],
) {
    let own = line.group.and_then(|id| app.model.groups[id].hue);
    // The mark says who belongs together, also when a tree or a list parts them.
    if own.is_some() {
        put(buf, row.x, row.y, 1, "▌", hue(own));
    }
    let end = row.x + wide;
    let is_number = matches!(line.pick, Pick::Port { .. });
    let color = if is_number {
        HIGH
    } else {
        mix(DIM, PANEL, 0.35)
    };
    let mut x = put(buf, row.x + 2, row.y, wide - 2, &line.before, color);
    if let Some(is_folded) = line.fold.filter(|_| x + 2 < end) {
        let color = if own.is_some() { name(own) } else { HIGH };
        let mark = if is_folded { "▶" } else { "▼" };
        put(buf, x, row.y, 1, mark, color);
        let spot = Rect::new(x.saturating_sub(1), row.y, 3, 1);
        app.hit(spot, Hit::Fold(line.pick));
        x += 2;
    }
    let color = match line.look {
        _ if is_on => HIGH,
        Look::Trouble => WARN,
        Look::Faint => DIM,
        Look::Plain => TEXT,
        Look::Head | Look::Own => name(own),
    };
    let room = end.saturating_sub(x);
    let others = all.iter().map(|other| other.name.as_str());
    let text = apart(&line.name, room, others);
    x = if line.look == Look::Head {
        bold(buf, x, row.y, room, &text, color)
    } else {
        put(buf, x, row.y, room, &text, color)
    };
    // The first letters of a word help nobody.
    if x + 1 + width(&line.note).min(8) <= end {
        put(buf, x + 1, row.y, end - x - 1, &line.note, DIM);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "all of it differs from row to row or is shared"
)]
fn graphs(
    app: &App,
    buf: &mut Buffer,
    y: u16,
    at: &Places,
    time: &Live,
    is_past: bool,
    full: [f64; 2],
    line: &Line,
) {
    let lanes: Vec<Use> = match line.group {
        _ if !line.pids.is_empty() => app.model.lane(&line.pids, &time.columns),
        Some(id) => of_group(&time.columns, id),
        None => return,
    };
    let color = hue(line.group.and_then(|id| app.model.groups[id].hue));
    let both = [(at.cpu, What::Cpu), (at.memory, What::Memory)];
    for ((x, what), full) in both.into_iter().zip(full) {
        let lane = lane(what, &lanes, full, color);
        let spot = Rect::new(x, y, at.graph, 1);
        if is_past {
            piles(buf, spot, &lane);
        } else {
            fading(buf, spot, &lane);
        }
    }
}

fn numbers(buf: &mut Buffer, y: u16, at: &Places, line: &Line) {
    let texts = match (&line.texts, line.now) {
        (Some(texts), _) => texts.clone(),
        (None, Some(now)) => What::ALL.map(|what| number(what, what.of(&now))),
        (None, None) => return,
    };
    let ends = [
        Some(at.cpu + at.graph + NUMBER),
        Some(at.memory + at.graph + NUMBER),
        at.disk,
        at.network,
    ];
    for ((text, end), strong) in texts.iter().zip(ends).zip([HIGH, HIGH, TEXT, TEXT]) {
        let is_nothing = matches!(text.as_str(), "–" | "0%");
        let color = if is_nothing { DIM } else { strong };
        if let Some(end) = end {
            right(buf, end, y, text, color);
        }
    }
}

fn number(what: What, value: f64) -> String {
    match what {
        What::Cpu if value < 0.05 => "0%".into(),
        What::Cpu => percent(value),
        _ if value < 1.0 => "–".into(),
        What::Memory => bytes(value),
        _ => rate(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fit_in_every_width() {
        for width in 56..296 {
            let area = Rect::new(4, 0, width, 9);
            let at = places(area, 34, &OF_PROCESSES, true);
            let more = at.more.iter().flatten().map(|(x, width)| x + width);
            let last = more
                .chain(at.network)
                .chain([at.memory + at.graph + NUMBER])
                .max();
            assert!(last.is_some_and(|last| last <= area.right()), "{width}");
            assert!(at.graph >= 6 || width < 76, "{width}: {}", at.graph);
        }
    }
}
