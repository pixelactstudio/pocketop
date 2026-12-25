//! The companions of the processor: memory, disk and network. All are built alike: what it is with its
//! number, some readings, a graph, and lists that fill the card to its last row.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::choice::{adapters, drives};
use crate::graph::{figures, mirror};
use crate::graphics::graphics;
use crate::grid::inside;
use crate::lead::shares;
use crate::live::{self, Live, height, lines, stacked};
use crate::model::{Row, What};
use crate::paint::{
    BAD, BAR, DIM, GROUND, HIGH, IN, LIT, OUT, PANEL, Rgb, TEXT, TRACK, bold, fit, ground,
    ground_of, hue, mix, put, right, right_bold, width, wrap,
};
use crate::words::{bytes, rate, split_bytes};

/// One word and its value, with a mark in its color when it has one in the graph.
pub struct Said {
    pub mark: Option<(&'static str, Rgb)>,
    pub word: &'static str,
    pub value: String,
}

impl Said {
    pub fn new(word: &'static str, value: String) -> Self {
        Self {
            mark: None,
            word,
            value,
        }
    }
}

/// A list in a card: names on bars, and numbers in columns.
pub struct List<'a> {
    pub title: &'a str,
    /// What the bars mean, over their end.
    pub bars: &'a str,
    /// Name and width of each column of numbers.
    pub columns: &'a [(&'a str, u16)],
    pub entries: Vec<Entry>,
    /// What the entries are that did not fit, such as ` virtual`.
    pub more: &'a str,
}

pub struct Entry {
    pub name: String,
    /// The share that the bar fills, its color, and the words at its end.
    pub bar: Option<(f64, Rgb, String)>,
    pub values: Vec<String>,
    pub is_on: bool,
    pub is_faint: bool,
    pub hit: Option<Hit>,
}

/// From so many rows on, a card has a large figure, when it is also wide enough for words beside it.
const LARGE: u16 = 14;
/// Below this width the words of the readings have no room.
const SLIM: u16 = 26;
/// From this width on, lists have more columns.
pub const ROOMY: u16 = 44;

/// `what` is nothing for the graphics cards.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, what: Option<What>) {
    let area = inside(area);
    match what {
        Some(What::Memory) => memory(app, buf, area),
        Some(what) => flow(app, buf, area, what),
        None => graphics(app, buf, area),
    }
}

/// Rows that the list of a card would like to have.
pub fn wants(app: &App) -> u16 {
    let now = &app.model.now;
    let real = now.networks.iter().filter(|one| one.physical).count() + 2;
    let most = drives(now).len().max(real).max(now.gpus.len());
    most.max(4) as u16
}

/// The rows of a card below its readings: the graph, and the lists.
pub fn parts(rest: Rect, list: u16) -> (Rect, Rect) {
    // The graph never has fewer rows than half of a low card, and an even number for two directions.
    let most = if rest.height < 9 {
        rest.height / 2 + 1
    } else {
        rest.height
    };
    let list = (list + 1).min(rest.height.saturating_sub(4)).min(most);
    let graph = Rect {
        height: (rest.height - list) / 2 * 2,
        ..rest
    };
    let below = Rect {
        y: graph.bottom(),
        height: rest.height - graph.height,
        ..rest
    };
    (graph, below)
}

/// Rows for a first list with so many entries, and for whatever fills the card below it.
pub fn halves(area: Rect, entries: usize) -> (Rect, Rect) {
    let first = (entries as u16 + 1).min(area.height);
    let rest = area.height - first;
    if rest < 2 {
        return (area, Rect { height: 0, ..area });
    }
    // A free row between them only when there is one to spare.
    let gap = u16::from(rest >= 4);
    let second = Rect {
        y: area.y + first + gap,
        height: rest - gap,
        ..area
    };
    (
        Rect {
            height: first,
            ..area
        },
        second,
    )
}

/// Title, number and readings. Returns the rows below them.
pub fn head(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    title: &str,
    what: Option<What>,
    number: (&str, &str),
    said: &[Said],
) -> Rect {
    let x = bold(buf, area.x, area.y, 10, title, HIGH) + 1;
    let is_slim = area.width < SLIM;
    if let Some(what) = what {
        // Room for the number at the end of the row.
        let small = if is_slim { 0 } else { 1 };
        let room = (area.right() - x).saturating_sub(8 * small);
        selector(app, buf, Rect::new(x + small, area.y, room, 1), what);
    }
    if area.height >= LARGE && area.width >= 37 {
        large_head(buf, area, number, said);
        return below(area, 4);
    }
    let sum = format!("{}{}", number.0, number.1);
    if is_slim {
        // Only the numbers have room, with their marks. The sum of both is not needed.
        if what.is_none() {
            right_bold(buf, area.right(), area.y, &sum, HIGH);
        }
        let count = if what.is_some() { 2 } else { 1 };
        for (n, one) in said.iter().take(count).enumerate() {
            let word = if one.mark.is_some() { "" } else { one.word };
            let long = width(&one.value) + 2;
            let x = if n == 0 { area.x } else { area.right() - long };
            say(buf, x, area.y + 1, one, word);
        }
        return below(area, 2);
    }
    right_bold(buf, area.right(), area.y, &sum, HIGH);
    for (n, one) in said.iter().take(2).enumerate() {
        let mark = if one.mark.is_some() { 2 } else { 0 };
        let long = width(one.word) + width(&one.value) + 1 + mark;
        let x = if n == 0 {
            area.x
        } else {
            area.right().saturating_sub(long)
        };
        say(buf, x, area.y + 1, one, one.word);
    }
    below(area, 2)
}

fn below(area: Rect, rows: u16) -> Rect {
    let rows = rows.min(area.height);
    Rect {
        y: area.y + rows,
        height: area.height - rows,
        ..area
    }
}

/// The readings stand in columns, right of the largest figure that there can be.
fn large_head(buf: &mut Buffer, area: Rect, number: (&str, &str), said: &[Said]) {
    let x = figures(buf, area.x, area.y + 1, number.0, HIGH);
    let unit = put(buf, x, area.y + 3, 4, number.1, TEXT);
    let (start, gap) = if area.width < 46 {
        ((area.x + 16).max(unit + 1), 10)
    } else {
        ((area.x + 20).max(unit + 2), 11)
    };
    for (y, one) in (area.y + 1..).zip(said.iter().take(3)) {
        let x = match one.mark {
            Some((mark, color)) => put(buf, start, y, 1, mark, color) + 1,
            None => start,
        };
        put(buf, x, y, 12, one.word, DIM);
        let room = area.right().saturating_sub(start + gap);
        put(buf, start + gap, y, room, &one.value, HIGH);
    }
}

fn say(buf: &mut Buffer, x: u16, y: u16, one: &Said, word: &str) {
    let mut x = x;
    if let Some((mark, color)) = one.mark {
        x = put(buf, x, y, 1, mark, color) + 1;
    }
    if !word.is_empty() {
        x = put(buf, x, y, 14, word, DIM) + 1;
    }
    put(buf, x, y, 16, &one.value, HIGH);
}

/// What is shown, between two arrows that switch to the one before and the next.
pub fn selector(app: &mut App, buf: &mut Buffer, row: Rect, what: What) {
    let shown = app.choice.shown(what, &app.model.now);
    let room = row.width.saturating_sub(6).clamp(3, 24);
    let text = if width(&shown.title) > room {
        fit(&shown.short, room)
    } else {
        shown.title.as_str().into()
    };
    let long = width(&text);
    let pill = Rect {
        width: long + 6,
        height: 1,
        ..row
    };
    ground(buf, pill, LIT);
    bold(buf, pill.x + 1, row.y, 1, "‹", HIGH);
    bold(buf, pill.x + 3, row.y, long, &text, HIGH);
    bold(buf, pill.right() - 2, row.y, 1, "›", HIGH);
    app.hit(Rect { width: 3, ..pill }, Hit::Turn(what, -1));
    let next = Rect {
        x: pill.x + 3,
        width: long + 3,
        ..pill
    };
    app.hit(next, Hit::Turn(what, 1));
}

/// The top of the scale stands in the first cells of a graph.
pub fn corner(buf: &mut Buffer, graph: Rect, text: &str) {
    let end = put(buf, graph.x, graph.y, 9, text, DIM);
    // A bar can be as high as the graph. On it, the text is dark.
    for x in graph.x..end {
        if ground_of(buf, x, graph.y) != PANEL {
            buf[(x, graph.y)].set_fg(GROUND.into());
        }
    }
}

pub fn list(app: &mut App, buf: &mut Buffer, area: Rect, list: List) {
    if area.height < 2 {
        return;
    }
    let numbers: u16 = list.columns.iter().map(|column| column.1).sum();
    let bar = area.width.saturating_sub(numbers);
    let ends: Vec<u16> = list
        .columns
        .iter()
        .scan(area.x + bar, |end, column| {
            *end += column.1;
            Some(*end)
        })
        .collect();
    put(buf, area.x, area.y, bar, list.title, DIM);
    right(buf, area.x + bar, area.y, list.bars, DIM);
    for (end, column) in ends.iter().zip(list.columns) {
        right(buf, *end, area.y, column.0, DIM);
    }
    let entries = &list.entries;
    let fits = usize::from(area.height) - 1;
    let is_cut = entries.len() > fits;
    let shows = if is_cut { fits - 1 } else { fits };
    // The chosen one is always in sight.
    let at = entries.iter().position(|entry| entry.is_on).unwrap_or(0);
    let first = (at + 1).saturating_sub(shows);
    let first = first.min(entries.len().saturating_sub(shows));
    for (y, entry) in (area.y + 1..).zip(entries.iter().skip(first).take(shows)) {
        let row = Rect {
            y,
            height: 1,
            ..area
        };
        draw_entry(buf, row, bar, &ends, entry);
        if let Some(hit) = entry.hit {
            app.hit(row, hit);
        }
    }
    if is_cut {
        let is_hidden = |n: usize| n < first || n >= first + shows;
        let hidden = entries.iter().enumerate().filter(|(n, _)| is_hidden(*n));
        let full: Vec<f64> = hidden
            .filter_map(|(_, entry)| Some(entry.bar.as_ref()?.0 * 100.0))
            .collect();
        let count = entries.len() - shows;
        let least = full.iter().copied().reduce(f64::min);
        let most = full.iter().copied().reduce(f64::max);
        let text = match least.zip(most).filter(|_| list.bars == "full") {
            Some((least, most)) => format!("{count} more, {least:.0} to {most:.0}% full"),
            None => format!("{count} more{}", list.more),
        };
        put(buf, area.x, area.bottom() - 1, area.width, &text, DIM);
    }
}

fn draw_entry(buf: &mut Buffer, row: Rect, bar: u16, ends: &[u16], entry: &Entry) {
    if entry.is_on {
        ground(buf, row, LIT);
    }
    let mut room = bar.saturating_sub(1);
    if let Some((part, color, text)) = &entry.bar {
        let spot = Rect { width: bar, ..row };
        let empty = if entry.is_on {
            mix(LIT, HIGH, 0.12)
        } else {
            TRACK
        };
        ground(buf, spot, empty);
        let long = (part.clamp(0.0, 1.0) * f64::from(bar)).round() as u16;
        let filled = Rect {
            width: long,
            ..spot
        };
        ground(buf, filled, *color);
        right(buf, spot.right(), row.y, text, HIGH);
        room = room.saturating_sub(width(text));
    }
    if entry.is_on {
        bold(buf, row.x, row.y, room, &entry.name, HIGH);
    } else {
        let color = match entry.is_faint {
            true => DIM,
            false if entry.bar.is_some() => HIGH,
            false => TEXT,
        };
        put(buf, row.x, row.y, room, &entry.name, color);
    }
    for (end, value) in ends.iter().zip(&entry.values) {
        let color = match value.as_str() {
            "–" => DIM,
            _ if entry.is_faint => TEXT,
            _ => HIGH,
        };
        right(buf, *end, row.y, value, color);
    }
}

fn amount(n: f64) -> String {
    if n >= 1.0 { rate(n) } else { "–".into() }
}

fn memory(app: &mut App, buf: &mut Buffer, area: Rect) {
    let Some(now) = app.model.now.memory.clone() else {
        put(
            buf,
            area.x,
            area.y,
            area.width,
            "MEMORY is not known.",
            TEXT,
        );
        return;
    };
    let of = |used: u64, total: u64| format!("{} of {}", bytes(used as f64), bytes(total as f64));
    let free = now
        .available
        .unwrap_or_else(|| now.total.saturating_sub(now.used));
    let mut free = bytes(free as f64);
    if let Some(cached) = now.cached.filter(|_| area.width >= 60) {
        free = format!("{free}, {} of it file cache", bytes(cached as f64));
    }
    let mut said = vec![
        Said::new("used", of(now.used, now.total)),
        Said::new("free", free),
    ];
    if now.swap_total > 0 {
        said.push(Said::new("swap", of(now.swap_used, now.swap_total)));
    }
    let part = now.used as f64 / now.total.max(1) as f64;
    let number = format!("{:.0}", part * 100.0);
    let rest = head(app, buf, area, "MEMORY", None, (&number, "%"), &said);
    let (graph, below) = parts(rest, wants(app));
    let live = Live::new(&app.model, graph.width);
    lines(buf, graph, &live);
    stacked(app, buf, graph, What::Memory, &live);
    app.hit(graph, Hit::Live(live.from, live.step));
    corner(buf, graph, &bytes(now.total as f64));

    // As many programs as there are rows, then all others and the system.
    let mut rows: Vec<&Row> = app.model.rows.iter().collect();
    rows.retain(|row| !row.pids.is_empty());
    rows.sort_by(|a, b| b.now[1].total_cmp(&a.now[1]));
    let mut room = usize::from(below.height).saturating_sub(3);
    // The picked one has a row too, wherever it stands.
    let lit = app.lit();
    if lit.is_some_and(|lit| !rows.iter().take(room).any(|row| row.id == lit)) {
        room = room.saturating_sub(1);
    }
    let seen: Vec<_> = rows.iter().take(room).map(|row| row.id).collect();
    let shares = shares(app, What::Memory, &seen);
    let most = shares.iter().map(|share| share.value).fold(1.0, f64::max);
    let entry = |share: crate::lead::Share| Entry {
        bar: Some((
            share.value / most,
            mix(share.color, PANEL, 0.42),
            String::new(),
        )),
        values: vec![bytes(share.value)],
        is_on: share.group.is_some() && lit == share.group,
        is_faint: false,
        hit: share.group.map(|id| Hit::Pick(Pick::Group(id))),
        name: share.name,
    };
    let entries = shares.into_iter().map(entry).collect();
    let own = List {
        title: "who has it",
        bars: "",
        columns: &[("memory", 7)],
        entries,
        more: "",
    };
    list(app, buf, below, own);
}

fn flow(app: &mut App, buf: &mut Buffer, area: Rect, what: What) {
    let is_disk = what == What::Disk;
    let shown = app.choice.shown(what, &app.model.now);
    let now = &app.model.now;
    let is_shown = |name: &String| shown.names.contains(name);
    let rates: Vec<(f64, f64)> = if is_disk {
        let own = now.disks.iter().filter(|disk| is_shown(&disk.mount));
        own.map(|disk| (disk.read_rate, disk.write_rate)).collect()
    } else {
        let own = now.networks.iter().filter(|one| is_shown(&one.name));
        own.map(|one| (one.down_rate, one.up_rate)).collect()
    };
    let sum = rates
        .iter()
        .fold((0.0, 0.0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
    let words = if is_disk {
        ["read", "written"]
    } else {
        ["down", "up"]
    };
    let mut said = vec![
        Said {
            mark: Some(("▲", IN[1])),
            ..Said::new(words[0], rate(sum.0))
        },
        Said {
            mark: Some(("▼", OUT[1])),
            ..Said::new(words[1], rate(sum.1))
        },
    ];
    // Who does it is known for all drives together, and for the real adapters.
    let load = shown.one.as_ref().and_then(|one| {
        let disk = now.disks.iter().find(|disk| disk.mount == *one)?;
        disk.busy.filter(|_| is_disk)
    });
    let is_real = !is_disk
        && now
            .networks
            .iter()
            .any(|one| one.physical && is_shown(&one.name));
    if let Some(load) = load {
        said.push(Said::new("busy", format!("{load:.0}% of the time")));
    } else if shown.one.is_none() || is_real || now.disks.len() == 1 {
        let rows = app.model.rows.iter();
        let top = rows.max_by(|a, b| what.of(&a.now).total_cmp(&what.of(&b.now)));
        if let Some(top) = top.filter(|top| what.of(&top.now) >= 1024.0) {
            let name = app.model.groups[top.id].name.to_string();
            said.push(Said::new("most by", name));
        }
    }
    let (number, unit) = split_bytes(sum.0 + sum.1);
    let title = if is_disk { "DISK" } else { "NETWORK" };
    let unit = format!("{unit}/s");
    let rest = head(app, buf, area, title, Some(what), (&number, &unit), &said);
    let (graph, below) = parts(rest, wants(app));
    let live = Live::new(&app.model, graph.width);
    lines(buf, graph, &live);
    let all = app.model.flow(what, &shown.names, &live.columns);
    let highest = all.iter().map(|one| one.0.max(one.1)).fold(0.0, f64::max);
    let full = live::full(&app.model, what, highest);
    let tall = |one: &(f64, f64)| (height(what, one.0, full), height(what, one.1, full));
    mirror(buf, graph, &all.iter().map(tall).collect::<Vec<_>>());
    corner(buf, graph, &rate(full));
    app.hit(graph, Hit::Live(live.from, live.step));

    let entries = if is_disk {
        drive_entries(app, below.width, shown.one.as_deref())
    } else {
        adapter_entries(app, below.width, shown.one.as_deref())
    };
    let is_roomy = below.width >= ROOMY;
    // Without the agent, there is a row to say what is missing.
    let most = match is_disk || app.has_agent() {
        true => entries.len(),
        false => entries
            .len()
            .min(usize::from(below.height).saturating_sub(3)),
    };
    let (first, second) = halves(below, most);
    let own = match (is_disk, is_roomy) {
        (true, true) => List {
            title: "drive",
            bars: "full",
            columns: &[("free", 7), ("read", 8), ("write", 8)],
            entries,
            more: "",
        },
        (true, false) => List {
            title: "drive",
            bars: "full",
            columns: &[("read", 7), ("write", 7)],
            entries,
            more: "",
        },
        (false, true) => List {
            title: "adapter",
            bars: "",
            columns: &[("in total", 9), ("down", 8), ("up", 8)],
            entries,
            more: " virtual ones",
        },
        (false, false) => List {
            title: "adapter",
            bars: "",
            columns: &[("down", 7), ("up", 7)],
            entries,
            more: " virtual",
        },
    };
    list(app, buf, first, own);
    users(app, buf, second, what, words);
}

fn drive_entries(app: &App, room: u16, one: Option<&str>) -> Vec<Entry> {
    let all = drives(&app.model.now).into_iter().enumerate();
    let is_only = app.model.now.disks.len() == 1;
    all.map(|(n, disk)| {
        let part = disk.used as f64 / disk.total as f64;
        let color = if part >= 0.9 {
            mix(BAD, PANEL, 0.4)
        } else {
            BAR
        };
        let mut values = vec![amount(disk.read_rate), amount(disk.write_rate)];
        if room >= ROOMY {
            values.insert(0, bytes(disk.total.saturating_sub(disk.used) as f64));
        }
        Entry {
            name: disk.mount.clone(),
            bar: Some((part, color, format!("{:.0}%", part * 100.0))),
            values,
            is_on: !is_only && one == Some(&disk.mount),
            is_faint: false,
            hit: Some(Hit::Choose(What::Disk, n)),
        }
    })
    .collect()
}

fn adapter_entries(app: &App, room: u16, one: Option<&str>) -> Vec<Entry> {
    let all = adapters(&app.model.now).into_iter().enumerate();
    all.map(|(n, network)| {
        let mut values = vec![amount(network.down_rate), amount(network.up_rate)];
        let mut name = network.name.clone();
        if room >= ROOMY {
            let total = network.down_total.saturating_add(network.up_total);
            values.insert(0, bytes(total as f64));
            if !network.physical {
                name.push_str(" virtual");
            }
        }
        Entry {
            name,
            bar: None,
            values,
            is_on: one == Some(&network.name),
            is_faint: !network.physical,
            hit: Some(Hit::Choose(What::Network, n)),
        }
    })
    .collect()
}

/// The programs that use the disk or the network, as far as there is room.
fn users(app: &mut App, buf: &mut Buffer, area: Rect, what: What, words: [&str; 2]) {
    if area.height < 2 {
        return;
    }
    let is_known = what == What::Disk || app.has_agent();
    let mut rows: Vec<&Row> = app.model.rows.iter().collect();
    rows.retain(|row| what.of(&row.long) >= 1.0 && !row.pids.is_empty());
    if !is_known || rows.is_empty() {
        put(buf, area.x, area.y, area.width, "who uses it", DIM);
        let text = if is_known {
            "Nobody did in the last minutes."
        } else {
            "Only the agent knows."
        };
        for (y, line) in (area.y + 1..area.bottom()).zip(wrap(text, area.width)) {
            put(buf, area.x, y, area.width, &line, TEXT);
        }
        return;
    }
    // Who uses nothing now comes last, but still in the order of the last minutes.
    let size = |row: &Row| (what.of(&row.now), what.of(&row.long));
    rows.sort_by(|a, b| {
        let (a, b) = (size(a), size(b));
        b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1))
    });
    let most = size(rows[0]).0.max(1.0);
    let lit = app.lit();
    let first = if what == What::Disk { 2 } else { 4 };
    let entry = |row: &&Row| {
        let group = &app.model.groups[row.id];
        Entry {
            name: group.name.to_string(),
            bar: Some((
                size(row).0 / most,
                mix(hue(group.hue), PANEL, 0.42),
                String::new(),
            )),
            values: vec![amount(row.now[first]), amount(row.now[first + 1])],
            is_on: lit == Some(row.id),
            is_faint: false,
            hit: Some(Hit::Pick(Pick::Group(row.id))),
        }
    };
    let fits = usize::from(area.height) - 1;
    let entries = rows.iter().take(fits).map(entry).collect();
    let own = List {
        title: "who uses it",
        bars: "",
        columns: &[(words[0], 8), (words[1], 8)],
        entries,
        more: "",
    };
    list(app, buf, area, own);
}
