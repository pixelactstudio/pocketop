//! The list that all pages share: icon and name, a graph of the processor and one of the memory, and
//! numbers.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph::{self, Live, amount, icon, shade, sort_of};
use crate::model::{Gid, Use, What};
use crate::paint::{HIGH, Rgb, bold, center, fill, fit, ground, ink_on, mix, put, right, width};
use crate::tile::Tone;

pub struct Line {
    pub pick: Pick,
    pub group: Option<Gid>,
    pub name: String,
    /// A word after the name, such as how many processes it has.
    pub note: String,
    /// What stands before the name of a process in a tree.
    pub branch: String,
    /// Belongs to the row above, which has the icon.
    pub is_inner: bool,
    pub fold: Option<bool>,
    /// A light before the name instead of the icon.
    pub lamp: Option<Rgb>,
    /// The name is a number that stands on this color.
    pub plug: Option<Rgb>,
    /// Whose numbers and graphs it has.
    pub pids: Vec<u32>,
    pub used: Option<Use>,
    /// One text for each extra column.
    pub cells: Vec<(String, Option<Rgb>)>,
}

impl Line {
    pub fn new(pick: Pick, group: Option<Gid>, name: &str) -> Self {
        Self {
            pick,
            group,
            name: name.into(),
            note: String::new(),
            branch: String::new(),
            is_inner: false,
            fold: None,
            lamp: None,
            plug: None,
            pids: Vec::new(),
            used: None,
            cells: Vec::new(),
        }
    }
}

/// An extra column.
pub struct Column {
    pub head: &'static str,
    /// Nothing means all that is left.
    pub width: u16,
    pub is_right: bool,
    /// It is only there when the list is this wide.
    pub from: u16,
}

pub struct Table<'a> {
    /// What the names are.
    pub word: &'a str,
    pub names: u16,
    pub lines: Vec<Line>,
    pub columns: &'a [Column],
    /// Rows that can be picked after these ones, and stand somewhere else.
    pub more: Vec<Pick>,
    /// What a list without rows says.
    pub empty: &'a str,
}

const NUMBERS: [(What, &str, u16); 4] = [
    (What::Cpu, "cpu", 6),
    (What::Memory, "memory", 7),
    (What::Disk, "disk", 9),
    (What::Network, "network", 9),
];

/// Between the number of the processor and the graph of the memory.
const GAP: u16 = 2;

/// Rows for each line. Short lists get higher rows, whose graphs say more, and what then is left goes to
/// the programs. The first ones are the most important when the list is sorted by what they use, and
/// otherwise those with much memory, which does not change all the time.
fn heights(lines: &[Line], room: u16, is_sorted: bool) -> Vec<u16> {
    const MOST: u16 = 5;
    let mut high = vec![1; lines.len()];
    if lines.is_empty() || lines.len() > usize::from(room) {
        return high;
    }
    let count = lines.len() as u16;
    let each = (room / count).min(MOST);
    high.fill(each);
    let memory = |at: &usize| lines[*at].used.map_or(0.0, |used| used[1]);
    let is_head = |at: &usize| !lines[*at].is_inner && lines[*at].used.is_some();
    let mut heads: Vec<usize> = (0..lines.len()).filter(is_head).collect();
    if !is_sorted {
        heads.sort_by(|a, b| memory(b).total_cmp(&memory(a)));
    }
    let left = usize::from(room - each * count);
    for at in heads
        .iter()
        .cycle()
        .take(left.min(heads.len() * usize::from(MOST - each)))
    {
        high[*at] += 1;
    }
    high
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, table: Table) {
    let room = area.height.saturating_sub(1);
    let fits = table.lines.len().min(usize::from(room));
    let picks = table.lines.iter().map(|line| line.pick);
    app.scroll(
        picks.chain(table.more.iter().copied()).collect(),
        fits + table.more.len(),
    );
    if area.height < 2 {
        return;
    }
    if table.lines.is_empty() {
        put(buf, area.x, area.y + 1, area.width, table.empty, tone.light);
        return;
    }
    let extras: Vec<&Column> = table
        .columns
        .iter()
        .filter(|column| area.width >= column.from)
        .collect();
    let numbers: u16 = NUMBERS.iter().map(|number| number.2).sum();
    let fixed: u16 = extras.iter().map(|column| column.width + 2).sum();
    let names = table.names.min(area.width / 3);
    let left = area.width.saturating_sub(numbers + GAP + fixed + names + 1);
    let is_flexible = extras.iter().any(|column| column.width == 0);
    // The graphs share what is left with the column that takes the rest.
    let each = if is_flexible { left * 3 / 10 } else { left / 2 };
    let each = if each < 8 { 0 } else { each.min(48) };
    let flexible = left - 2 * each;
    // Without graphs, a higher row would only be emptier.
    let high = heights(
        &table.lines,
        if each > 0 { room } else { 0 },
        app.is_folding(),
    );
    let live = Live::new(&app.model, each.max(1));
    let first = app.here.top;
    let shown = first..(first + fits).min(table.lines.len());
    let rows: Vec<(&Line, [Vec<f64>; 2])> = table.lines[shown]
        .iter()
        .map(|line| {
            let lane = |what| match (line.pick, line.group) {
                _ if each == 0 || line.used.is_none() => Vec::new(),
                (Pick::Group(_) | Pick::Service(_) | Pick::Container(_), Some(id)) => {
                    graph::of_group(&live.columns, what, id)
                }
                _ => graph::lane(&app.model, &line.pids, &live.columns, what),
            };
            (line, [What::Cpu, What::Memory].map(lane))
        })
        .collect();
    let most = [0, 1].map(|at| {
        let past = rows.iter().flat_map(|row| row.1[at].iter().copied());
        // The number beside a graph is never above its scale.
        let now = rows.iter().filter_map(|row| Some(row.0.used?[at]));
        graph::most([What::Cpu, What::Memory][at], past.chain(now))
    });

    let graphs = area.x + names + 1;
    let word = table.word;
    put(buf, area.x, area.y, names + 1, word, tone.dim());
    let row = Rect {
        x: graphs,
        width: area.width - names - 1,
        ..area
    };
    head(app, buf, row, tone, each, most);
    let mut x = graphs + 2 * each + numbers + if each > 0 { GAP } else { 0 };
    for column in &extras {
        let wide = if column.width == 0 {
            flexible
        } else {
            column.width
        };
        if column.is_right {
            right(buf, x + 2 + wide, area.y, column.head, tone.dim());
        } else {
            put(buf, x + 2, area.y, wide, column.head, tone.dim());
        }
        x += wide + 2;
    }

    let mut next = area.y + 1;
    for ((line, lanes), high) in rows.iter().zip(&high[first..]) {
        let y = next;
        next += high;
        let row = Rect::new(area.x, y, area.width, *high);
        let is_picked = app.here.picked == Some(line.pick);
        if is_picked {
            ground(buf, row, tone.raised());
        }
        app.hit(row, Hit::Pick(line.pick));
        name(
            app,
            buf,
            Rect {
                width: names,
                ..row
            },
            tone,
            line,
        );
        let mut x = graphs;
        for (at, (what, _, wide)) in NUMBERS.into_iter().enumerate() {
            if at < 2 && each > 0 && line.used.is_some() {
                let own = line.group.filter(|id| app.model.groups[*id].hue.is_some());
                let color =
                    own.map_or(mix(tone.main, tone.bottom, 0.5), |id| shade(&app.model, id));
                // A free row between graphs that are high.
                let place = Rect::new(x, y, each, high - u16::from(*high > 2));
                graph::small(buf, place, tone, color, &lanes[at], most[at]);
            }
            if at < 2 {
                x += each;
            }
            x += wide;
            let end = x;
            if at == 0 && each > 0 {
                x += GAP;
            }
            if let Some(used) = &line.used {
                let n = what.of(used);
                let is_little = n < if what == What::Cpu { 0.05 } else { 1.0 };
                let is_unknown = what == What::Network && !app.has_agent();
                let text = match what {
                    _ if is_unknown => "?".into(),
                    What::Cpu if is_little => "0%".into(),
                    what => amount(what, n),
                };
                let ink = if is_little || is_unknown {
                    tone.dim()
                } else {
                    HIGH
                };
                right(buf, end, y, &text, ink);
            }
        }
        for (column, (text, ink)) in extras.iter().zip(&line.cells) {
            let wide = if column.width == 0 {
                flexible
            } else {
                column.width
            };
            let ink = ink.unwrap_or(if line.is_inner {
                tone.dim()
            } else {
                tone.light
            });
            if column.is_right {
                right(buf, x + 2 + wide, y, &fit(text, wide), ink);
            } else {
                put(buf, x + 2, y, wide, text, ink);
            }
            x += wide + 2;
        }
    }
    bar(buf, area, tone, first, fits, table.lines.len());
}

/// The words above the graphs, each of them so wide, and above their numbers.
fn head(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, each: u16, most: [f64; 2]) {
    let is_sorted = app.is_folding();
    let mut x = area.x;
    for (at, (what, word, wide)) in NUMBERS.into_iter().enumerate() {
        if at < 2 && each > 0 {
            let top = amount(what, most[at]);
            let texts = [
                format!("{word} up to {top}"),
                format!("{word} ≤ {top}"),
                word.to_owned(),
            ];
            let text = texts.iter().find(|text| width(text) <= each);
            let text = text.map_or(word, String::as_str);
            put(buf, x, area.y, each, text, tone.dim());
            x += each;
        }
        x += wide;
        let word = if at < 2 && each > 0 { "now" } else { word };
        let is_on = is_sorted && app.sorted_by() == sort_of(what);
        if is_on {
            let long = width(word) + 1;
            bold(buf, x - long, area.y, long, &format!("▾{word}"), HIGH);
        } else {
            right(buf, x, area.y, word, tone.dim());
        }
        if is_sorted && app.here.page.what().is_none() {
            let spot = Rect::new(x - wide.min(8), area.y, wide.min(8), 1);
            app.hit(spot, Hit::Sort(sort_of(what)));
        }
        if at == 0 && each > 0 {
            x += GAP;
        }
    }
}

fn name(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, line: &Line) {
    let mut x = area.x;
    let y = area.y;
    if app.is_folding() && line.branch.is_empty() && !line.is_inner {
        let arrow = match line.fold {
            Some(true) => "▸",
            Some(false) => "▾",
            None => " ",
        };
        put(buf, x, y, 2, arrow, HIGH);
        x += 2;
    }
    if let Some(color) = line.plug {
        let plug = Rect::new(x, y, 7, 1);
        fill(buf, plug, color);
        center(buf, x, y, plug.width, &line.name, ink_on(color));
        bold(
            buf,
            x + 9,
            y,
            area.width.saturating_sub(9),
            &line.note,
            HIGH,
        );
        return;
    }
    if let Some(lamp) = line.lamp {
        x = put(buf, x, y, 2, "● ", lamp);
    } else if let Some(id) = line.group {
        if line.is_inner && line.branch.is_empty() {
            put(buf, x + 1, y, 1, "│", shade(&app.model, id));
            x += 4;
        } else if line.branch.is_empty() {
            icon(buf, x, y, &app.model, id);
            x += 4;
        }
    }
    if !line.branch.is_empty() {
        x = put(buf, x + 2, y, area.width / 2, &line.branch, tone.dim());
        let arrow = match line.fold {
            Some(true) => "▸ ",
            Some(false) => "▾ ",
            None => "",
        };
        x = put(buf, x, y, 2, arrow, HIGH);
    }
    let room = area.right().saturating_sub(x);
    let is_head = !line.is_inner;
    let end = if is_head {
        bold(buf, x, y, room, &line.name, HIGH)
    } else {
        put(buf, x, y, room, &line.name, tone.light)
    };
    put(
        buf,
        end + 1,
        y,
        area.right().saturating_sub(end + 1),
        &line.note,
        tone.dim(),
    );
    if line.fold.is_some() {
        let start = if line.branch.is_empty() {
            area.x
        } else {
            x - 2
        };
        app.hit(Rect::new(start, y, 2, 1), Hit::Fold(line.pick));
    }
}

/// Where the visible rows are among all of them, when not all fit.
fn bar(buf: &mut Buffer, area: Rect, tone: Tone, first: usize, fits: usize, all: usize) {
    if all <= fits || fits < 3 {
        return;
    }
    let rows = fits as f64;
    let place = |at: usize| (at as f64 / all as f64 * rows).round() as u16;
    let (from, to) = (place(first), place(first + fits).max(place(first) + 1));
    for at in from..to.min(fits as u16) {
        let x = area.right();
        put(buf, x, area.y + 1 + at, 1, "▐", tone.dim());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_lists_have_high_rows() {
        let line = |is_inner| {
            let mut line = Line::new(Pick::Process(1), None, "x");
            line.is_inner = is_inner;
            line.used = Some(Use::default());
            line
        };
        let lines = [line(false), line(true), line(false)];
        assert_eq!(heights(&lines, 8, true), [3, 2, 3]);
        assert_eq!(heights(&lines, 10, true), [4, 3, 3]);
        assert_eq!(heights(&lines, 3, true), [1, 1, 1]);
        assert_eq!(heights(&lines, 2, true), [1, 1, 1]);
        assert_eq!(heights(&lines, 90, true), [5, 5, 5]);
        assert!(heights(&[], 5, true).is_empty());
    }
}
