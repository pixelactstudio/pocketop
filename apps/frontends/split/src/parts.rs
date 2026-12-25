//! What all pages are built of: a surface with words on the left and a picture on the right, one axis of
//! time for all pictures below each other, graphs of all programs, and controls.

use std::collections::BTreeMap;
use std::rc::Rc;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::graph::{self, AROUND, Look, Pile};
use crate::model::{Column, Gid, Model, Use, What, count};
use crate::paint::*;
use crate::time;

/// Cells in a picture for the words of the scale.
pub const SCALE: u16 = 6;
/// Cells between the two sides of a wide page.
pub const GAP: u16 = 2;

/// From this width on, the two sides stand beside each other.
pub fn is_wide(width: u16) -> bool {
    width >= 170
}

/// The two sides of a page. The left one is a bit wider, in the same way on all pages.
pub fn sides(body: Rect) -> [Rect; 2] {
    let left = (body.width - GAP) * 4 / 7;
    let right = Rect {
        x: body.x + left + GAP,
        width: body.width - left - GAP,
        ..body
    };
    [
        Rect {
            width: left,
            ..body
        },
        right,
    ]
}

/// Two equal cards with a gap.
pub fn halves(area: Rect) -> [Rect; 2] {
    let width = area.width.saturating_sub(GAP) / 2;
    let right = Rect {
        x: area.right() - width,
        width,
        ..area
    };
    [Rect { width, ..area }, right]
}

/// Cells for the words of a part of the computer.
pub fn words_width(width: u16) -> u16 {
    match width {
        0..86 => 21,
        86..100 => 25,
        _ => 28,
    }
}

/// Cells of air at both ends of a surface.
pub fn pad(area: Rect) -> u16 {
    if area.width < 90 { 1 } else { 2 }
}

/// The part of a surface where words can stand.
pub fn inside(area: Rect) -> Rect {
    let pad = pad(area);
    Rect {
        x: area.x + pad,
        width: area.width.saturating_sub(pad * 2),
        ..area
    }
}

/// The part of the words beside a picture where they can stand.
pub fn aside(words: Rect) -> Rect {
    let pad = if words.width < 24 { 1 } else { 2 };
    Rect {
        x: words.x + pad,
        width: words.width.saturating_sub(pad * 2),
        ..words
    }
}

/// Rows of words that a large number takes, with the title over it.
const FIGURE: u16 = 4;

/// Whether what follows a large number starts below it, also when fewer than three readings stand beside
/// it.
pub fn is_airy(words: Rect) -> bool {
    words.height >= 10
}

/// Like `clamp`, but a small window may leave less room than the least that is wanted.
pub fn within(rows: u16, least: u16, most: u16) -> u16 {
    rows.max(least).min(most)
}

/// Takes rows from the top of an area, and leaves one empty row below them.
pub fn take(area: &mut Rect, rows: u16) -> Rect {
    let rows = rows.min(area.height);
    let top = Rect {
        height: rows,
        ..*area
    };
    let used = (rows + 1).min(area.height);
    area.y += used;
    area.height -= used;
    top
}

/// Words on the lighter surface, and the darker ground of a picture. Below the picture the surface goes
/// on for so many rows, for the single parts of a thing.
pub fn surface(buf: &mut Buffer, area: Rect, strip: u16) -> (Rect, Rect) {
    let wide = words_width(area.width).min(area.width);
    let picture = Rect {
        x: area.x + wide,
        width: area.width - wide,
        height: area.height.saturating_sub(strip),
        ..area
    };
    fill(buf, area, PANEL);
    fill(buf, picture, WELL);
    (
        Rect {
            width: wide,
            ..area
        },
        picture,
    )
}

/// The rows of single parts below a picture.
pub fn strip_of(area: Rect, rows: u16) -> Rect {
    let wide = words_width(area.width);
    let rows = rows.min(area.height);
    Rect {
        x: area.x + wide + 1,
        y: area.bottom() - rows,
        width: area.width.saturating_sub(wide + 2),
        height: rows,
    }
}

/// The part of a picture where time goes from left to right.
pub fn graph_of(picture: Rect) -> Rect {
    Rect {
        x: picture.x + SCALE,
        width: picture.width.saturating_sub(SCALE + 1),
        ..picture
    }
}

/// Columns of the graph on a surface of this width.
pub fn columns_of(width: u16) -> u16 {
    width.saturating_sub(words_width(width) + SCALE + 1).max(1)
}

/// The live minutes, ready to draw at one width.
pub struct Live {
    pub columns: Rc<[Column]>,
    /// Milliseconds per column, and the time where the graph starts.
    pub step: i64,
    pub from: i64,
}

impl Live {
    pub fn new(model: &Model, width: u16) -> Self {
        let step = Model::step(usize::from(width)) * 1000;
        let last = model.seconds.back().map_or(0, |second| second.time);
        Self {
            columns: model.columns(usize::from(width)),
            step,
            from: (last.div_euclid(step) - i64::from(width) + 1) * step,
        }
    }

    pub fn hit(&self) -> Hit {
        Hit::Live(self.from, self.step)
    }
}

/// The mark of a program in a legend.
pub const PROGRAM: &str = "■";

/// One reading beside a graph.
pub struct Said {
    mark: Option<(&'static str, Rgb)>,
    word: String,
    value: String,
    color: Rgb,
}

pub fn said(word: &str, value: String) -> Said {
    Said {
        mark: None,
        word: word.into(),
        value,
        color: HIGH,
    }
}

impl Said {
    pub fn marked(self, mark: &'static str, color: Rgb) -> Self {
        Self {
            mark: Some((mark, color)),
            ..self
        }
    }

    pub fn tone(self, color: Rgb) -> Self {
        Self { color, ..self }
    }
}

/// The words of one part of the computer: a title, one large number with a few readings beside it, and
/// more readings below. `is_chosen` marks the part that the programs are sorted by.
pub fn words(
    buf: &mut Buffer,
    area: Rect,
    title: &str,
    is_chosen: bool,
    figure: Option<(&str, &str)>,
    list: &[Said],
) {
    let inner = aside(area);
    let (x, end) = (inner.x, inner.right());
    if is_chosen {
        for y in area.top()..area.bottom() {
            put(buf, area.x, y, 1, "▎", HIGH);
        }
    }
    bold(buf, x, area.y, end.saturating_sub(x), title, HIGH);
    // Readings stand beside a large number for three rows, if they fit there, or below it.
    let (mut y, mut left, mut beside) = (area.y + 1, x, 0);
    if let Some((number, unit)) = figure {
        let long: u16 = number.chars().map(|c| if c == '.' { 2 } else { 4 }).sum();
        let readings = list.iter();
        let readings = readings.take_while(|one| one.mark.is_none_or(|mark| mark.0 != PROGRAM));
        let readings = readings.count();
        let most = if is_airy(area) { readings.min(3) } else { 3 };
        let first = list.iter().take(most);
        let needs = first
            .map(|one| width(&one.word) + width(&one.value) + 1)
            .max();
        let is_narrow = x + long + 3 + needs.unwrap_or(0) > end;
        if area.height >= if is_narrow { 7 } else { 4 } {
            let next = figures(buf, x, area.y + 1, number, HIGH);
            bold(buf, next, area.y + 3, 2, unit, TEXT);
            (left, beside) = (next + 3, most);
            if is_narrow {
                (left, y, beside) = (x, y + 3, 0);
            }
        } else {
            right_bold(buf, end, area.y, &format!("{number}{unit}"), HIGH);
        }
    }
    for (i, one) in (0..).zip(list) {
        if i == beside && beside > 0 {
            y = y.max(area.y + if is_airy(area) { FIGURE } else { 0 });
        }
        if y >= area.bottom() {
            return;
        }
        let mut at = if i < beside { left } else { x };
        if let Some((mark, color)) = one.mark {
            at = put(buf, at, y, 1, mark, color) + 1;
        }
        let room = end.saturating_sub(at + width(&one.value) + 1);
        put(buf, at, y, room, &one.word, DIM);
        right(buf, end, y, &one.value, one.color);
        y += 1;
    }
}

/// Lines of time through a picture, and their words when `row` says where.
pub fn axis(buf: &mut Buffer, graph: Rect, from: i64, step: i64, row: Option<u16>) {
    let to = from + step * i64::from(graph.width);
    for (time, text) in time::ticks(from, to, step * 14) {
        let x = graph.x + ((time - from) / step) as u16;
        if x >= graph.right() {
            continue;
        }
        ground(
            buf,
            Rect {
                x,
                width: 1,
                ..graph
            },
            PANEL,
        );
        if let Some(y) = row
            && x + width(&text) + 5 < graph.right()
        {
            put(buf, x, y, 9, &text, DIM);
        }
    }
    if let Some(y) = row {
        right(buf, graph.right(), y, "now", TEXT);
    }
}

/// How high a value stands, as a part of the graph. Memory is the only one that is even. The others are
/// mostly small, so a quarter of the scale is half of the height.
pub fn height(kind: usize, value: f64, full: f64) -> f64 {
    let part = (value / full.max(1e-9)).clamp(0.0, 1.0);
    if kind == What::Memory as usize {
        part
    } else {
        part.sqrt()
    }
}

/// What the top of a graph means, for its highest value.
pub fn full(model: &Model, what: What, highest: f64) -> f64 {
    const MEGA: f64 = 1024.0 * 1024.0;
    match what {
        What::Cpu => 100.0,
        // The whole memory, or half of it as long as that is enough. Otherwise a large memory would be a
        // thin line in a large empty field.
        What::Memory => {
            let memory = model.now.memory.as_ref();
            let whole = memory.map_or(1.0, |memory| memory.total as f64);
            if highest < whole * 0.45 {
                whole / 2.0
            } else {
                whole
            }
        }
        // A quiet disk or network never looks like a busy one.
        What::Disk => round_up(highest.max(8.0 * MEGA)),
        What::Network => round_up(highest.max(MEGA / 4.0)),
    }
}

/// A round number of bytes, so that the scale stays for a while.
fn round_up(amount: f64) -> f64 {
    let mut unit = 1024.0;
    while unit * 1000.0 < amount {
        unit *= 1024.0;
    }
    let steps = [
        1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0, 1000.0,
    ];
    let mut steps = steps.iter().map(|step| step * unit);
    steps.find(|step| *step >= amount).unwrap_or(amount)
}

/// What is drawn: the columns, the scale, and who is picked.
pub struct Picture<'a> {
    pub columns: &'a [Column],
    pub is_live: bool,
    pub full: f64,
    pub lit: Option<Gid>,
}

impl Picture<'_> {
    fn look(&self, hangs: bool) -> Look {
        Look {
            fades: self.is_live,
            hangs,
        }
    }

    /// For each column, the programs that are large enough around it to have a shape there. The others
    /// would only be specks of color, so they count as the rest. `kind` is a place in [`Use`].
    fn heavy(&self, model: &Model, kind: usize, rows: u16) -> Vec<Vec<Gid>> {
        let steps = f64::from(rows) * 8.0;
        let is_memory = kind == What::Memory as usize;
        // Seconds jump more than hours. Memory is steady at any time, so a thin layer is calm there.
        let (least, once) = match (is_memory, self.is_live) {
            (true, _) => (1.2, 7.0),
            (_, true) => (1.8 + f64::from(rows) / 16.0, 7.0),
            _ => (1.8, 5.0),
        };
        let mut out = vec![Vec::new(); self.columns.len()];
        // The size of every program with a color in every column. Nothing where nobody knows who it was.
        let nobody = self
            .columns
            .iter()
            .map(|column| column.is_known.then_some(0.0));
        let nobody: Vec<Option<f64>> = nobody.collect();
        let mut all: BTreeMap<Gid, Vec<Option<f64>>> = BTreeMap::new();
        for (i, column) in self.columns.iter().enumerate() {
            let whole = column.total[kind];
            let tall = height(kind, whole, self.full) * steps / whole.max(1e-9);
            let colored = column.groups.iter();
            let colored = colored.filter(|one| model.groups[one.0].hue.is_some());
            for (id, used) in colored.filter(|_| column.is_known) {
                all.entry(*id).or_insert_with(|| nobody.clone())[i] = Some(used[kind] * tall);
            }
        }
        for (id, sizes) in all {
            let known: Vec<f64> = sizes.iter().flatten().copied().collect();
            if known.iter().all(|size| *size < 0.5) {
                continue;
            }
            // One high column must not give a shape to its neighbors.
            let is_near = |i: usize| {
                let near = &sizes[i.saturating_sub(AROUND)..(i + AROUND + 1).min(sizes.len())];
                let known = near.iter().flatten().count();
                let large = near.iter().flatten().filter(|size| **size >= least);
                known > 0 && large.count() * 2 > known
            };
            let mean = known.iter().sum::<f64>() / known.len().max(1) as f64;
            // A layer of the live memory is drawn everywhere or nowhere.
            let is_steady = is_memory && self.is_live;
            for (i, out) in out.iter_mut().enumerate() {
                if mean >= least
                    || sizes[i].is_some_and(|size| size >= once)
                    || !is_steady && is_near(i)
                {
                    out.push(id);
                }
            }
        }
        out
    }

    /// One column with the programs as layers. When one is picked, the others step back.
    fn pile(&self, model: &Model, kind: usize, column: &Column, heavy: &[Gid], rows: u16) -> Pile {
        let whole = column.total[kind];
        if whole <= 0.0 {
            return Pile::new();
        }
        let back = |color: Rgb| match self.lit {
            Some(_) => mix(color, WELL, 0.68),
            None => color,
        };
        let mut parts: Vec<(usize, Rgb, f64)> = Vec::new();
        let mut small = 0.0;
        for (id, used) in &column.groups {
            let (hue, size) = (model.groups[*id].hue, used[kind]);
            if size <= 0.0 {
                continue;
            }
            // The picked one lies on the floor, where its shape is easy to see.
            if self.lit == Some(*id) {
                parts.push((0, hue.map_or(HIGH, |hue| HUES[hue]), size));
            } else if let Some(hue) = hue.filter(|_| heavy.contains(id)) {
                parts.push((hue + 1, back(HUES[hue]), size));
            } else {
                small += size;
            }
        }
        parts.sort_by_key(|part| part.0);
        let named: f64 = parts.iter().map(|part| part.2).sum();
        let all = whole.max(named + small);
        let tall = height(kind, whole, self.full);
        let mut pile: Pile = parts
            .iter()
            .map(|part| (part.1, part.2 / all * tall))
            .collect();
        // The picked one is seen wherever it had something to do.
        let least = if kind == 0 { 0.04 } else { 64.0 };
        if parts
            .first()
            .is_some_and(|part| part.0 == 0 && part.2 > least)
        {
            pile[0].1 = pile[0].1.max(0.25 / f64::from(rows.max(1))).min(tall);
        }
        // Small programs are one layer. A thin one would only be a line, so it counts as the system.
        let is_seen = small / all * tall * f64::from(rows) * 8.0 >= 2.0;
        let small = if is_seen && kind < 2 { small } else { 0.0 };
        pile.push((back(REST), small / all * tall));
        pile.push((back(base(kind)), (all - named - small) / all * tall));
        pile
    }

    fn layers(&self, model: &Model, kind: usize, rows: u16) -> Vec<Pile> {
        let heavy = self.heavy(model, kind, rows);
        self.columns
            .iter()
            .zip(&heavy)
            .map(|(column, heavy)| self.pile(model, kind, column, heavy, rows))
            .collect()
    }

    /// One graph from the floor up, with all programs in it.
    pub fn stacked(&self, model: &Model, buf: &mut Buffer, graph: Rect, what: What) {
        let all = self.layers(model, what as usize, graph.height);
        graph::layers(buf, graph, &all, self.look(false));
    }

    /// One direction stands above a line, the other hangs below it. `one` is a single device, with what
    /// comes in and what goes out: then nobody knows which programs used it.
    pub fn mirrored(
        &self,
        model: &Model,
        buf: &mut Buffer,
        graph: Rect,
        what: What,
        one: Option<&[[f64; 2]]>,
    ) {
        let calm = self.is_live.then(|| calm(self.columns, what));
        let calm = Picture {
            columns: calm.as_deref().unwrap_or(self.columns),
            ..*self
        };
        for ((area, kind), hangs) in parted(graph)
            .into_iter()
            .zip(directions(what))
            .zip([false, true])
        {
            if let Some(values) = one {
                let around = usize::from(what == What::Network && self.is_live);
                let mean = |i: usize| {
                    let near =
                        &values[i.saturating_sub(around)..(i + around + 1).min(values.len())];
                    // Even places in `Use` are what comes in.
                    near.iter().map(|both| both[kind % 2]).sum::<f64>() / near.len() as f64
                };
                let all: Vec<f64> = (0..values.len())
                    .map(|i| height(kind, mean(i), self.full))
                    .collect();
                graph::shaded(buf, area, &all, base(kind), self.look(hangs));
            } else {
                let all = calm.layers(model, kind, area.height);
                graph::layers(buf, area, &all, self.look(hangs));
            }
        }
    }
}

/// What no program accounts for: the computer itself.
fn base(kind: usize) -> Rgb {
    match kind {
        2 | 5 => AQUA,
        3 | 4 => ICE,
        _ => SYSTEM,
    }
}

/// The two directions of a graph, as places in [`Use`]: above the line, and below it. What goes up also
/// stands up.
pub fn directions(what: What) -> [usize; 2] {
    if what == What::Disk { [2, 3] } else { [5, 4] }
}

/// Their names, for a scale.
fn names(what: What) -> [&'static str; 2] {
    if what == What::Disk {
        ["read", "write"]
    } else {
        ["up", "down"]
    }
}

/// Where the two parts of a graph with two directions are.
pub fn parted(graph: Rect) -> [Rect; 2] {
    let up = graph.height.div_ceil(2);
    let below = Rect {
        y: graph.y + up,
        height: graph.height - up,
        ..graph
    };
    [
        Rect {
            height: up,
            ..graph
        },
        below,
    ]
}

/// What programs read and send is counted every few seconds only, and then all at once. Who it was is
/// taken from the neighbors too, so that a graph has no stripes. The adapters themselves are counted like
/// that too, so there also the height is that of three columns.
fn calm(columns: &[Column], what: What) -> Vec<Column> {
    let one = |i: usize| {
        let near = &columns[i.saturating_sub(1)..(i + 2).min(columns.len())];
        let share = |is: fn(&&Column) -> bool| 1.0 / near.iter().filter(is).count().max(1) as f64;
        let mut groups = Vec::new();
        let known = share(|column| column.is_known);
        for (id, used) in near.iter().flat_map(|column| &column.groups) {
            count(&mut groups, *id, used, known);
        }
        let mut total = columns[i].total;
        if what == What::Network && columns[i].count > 0 {
            let read = share(|column| column.count > 0);
            for kind in directions(what) {
                total[kind] = near.iter().map(|column| column.total[kind]).sum::<f64>() * read;
            }
        }
        Column {
            count: columns[i].count,
            is_known: columns[i].is_known,
            total,
            groups,
            ..Column::default()
        }
    };
    (0..columns.len()).map(one).collect()
}

/// Why a graph has nothing in it, in its middle.
pub fn empty(buf: &mut Buffer, graph: Rect, text: &str) {
    let text = fit(text, graph.width.saturating_sub(4));
    let long = width(&text) + 2;
    if graph.is_empty() || graph.width < long {
        return;
    }
    let x = graph.x + (graph.width - long) / 2;
    let y = graph.y + (graph.height - 1) / 2;
    ground(buf, Rect::new(x, y, long, 1), WELL);
    put(buf, x + 1, y, long, &text, DIM);
}

/// The words of the scale beside a graph with one direction.
pub fn scale(buf: &mut Buffer, graph: Rect, what: What, full: f64) {
    let text = |part: f64| match what {
        What::Cpu => format!("{:.0}%", full * part),
        _ => bytes(full * part),
    };
    let end = graph.x.saturating_sub(1);
    right(buf, end, graph.y, &text(1.0), DIM);
    if graph.height >= 4 {
        // Where half of the height is, see `height`.
        let half = if what == What::Memory { 0.5 } else { 0.25 };
        right(buf, end, graph.y + graph.height / 2, &text(half), DIM);
    }
}

/// And beside one with two directions.
pub fn scales(buf: &mut Buffer, graph: Rect, what: What, full: f64) {
    let [up, down] = parted(graph);
    let end = graph.x.saturating_sub(1);
    if up.height > 0 {
        right(buf, end, up.bottom() - 1, names(what)[0], AQUA);
    }
    if down.height > 0 {
        right(buf, end, down.y, names(what)[1], ICE);
    }
    if up.height >= 2 {
        right(buf, end, up.y, &bytes(full), DIM);
    }
    if down.height >= 2 {
        right(buf, end, down.bottom() - 1, &bytes(full), DIM);
    }
}

/// A choice of a few words, of which one is on. Returns where it ends.
pub fn choice(
    app: &mut App,
    buf: &mut Buffer,
    mut x: u16,
    y: u16,
    list: Vec<(String, bool, Hit)>,
) -> u16 {
    for (text, is_on, hit) in list {
        let spot = Rect::new(x, y, width(&text) + 2, 1);
        chip(buf, spot, &text, is_on);
        x = spot.right();
        app.hit(spot, hit);
    }
    x
}

/// One of several things to choose from. What is chosen is white.
pub fn chip(buf: &mut Buffer, spot: Rect, text: &str, is_on: bool) {
    fill(buf, spot, if is_on { HIGH } else { LIT });
    let room = spot.width.saturating_sub(1);
    if is_on {
        bold(buf, spot.x + 1, spot.y, room, text, BG);
    } else {
        put(buf, spot.x + 1, spot.y, room, text, HIGH);
    }
}

/// A small button that says its key. Returns where it ends.
pub fn button(
    app: &mut App,
    buf: &mut Buffer,
    x: u16,
    y: u16,
    key: &str,
    text: &str,
    hit: Hit,
) -> u16 {
    let spot = Rect::new(x, y, button_width(key, text), 1);
    fill(buf, spot, LIT);
    let at = put(buf, x + 1, y, 6, key, DIM) + 1;
    bold(buf, at, y, width(text), text, HIGH);
    app.hit(spot, hit);
    spot.right()
}

pub fn button_width(key: &str, text: &str) -> u16 {
    width(key) + width(text) + 3
}

/// The arrow that folds and unfolds, as wide as a small button.
pub const ARROW: u16 = 3;

pub fn arrow(buf: &mut Buffer, x: u16, y: u16, is_folded: bool, color: Rgb) -> Rect {
    let spot = Rect::new(x, y, ARROW, 1);
    fill(buf, spot, color);
    put(buf, x + 1, y, 1, if is_folded { "►" } else { "▼" }, HIGH);
    spot
}

/// A surface with a heading. Returns where its words can stand, below the heading.
pub fn card(buf: &mut Buffer, area: Rect, title: &str) -> Rect {
    fill(buf, area, PANEL);
    let inner = inside(area);
    bold(buf, inner.x, area.y, inner.width, title, HIGH);
    Rect {
        y: area.y + 1,
        height: area.height.saturating_sub(1),
        ..inner
    }
}

/// Lines of words, each from the start of the area.
pub fn paragraph(buf: &mut Buffer, area: Rect, text: &str, color: Rgb) -> u16 {
    let lines = wrap(text, area.width);
    for (y, line) in (area.y..area.bottom()).zip(&lines) {
        put(buf, area.x, y, area.width, line, color);
    }
    lines.len() as u16
}

/// Breaks a text between words.
pub fn wrap(text: &str, room: u16) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match out.last_mut() {
            Some(last) if width(last) + 1 + width(word) <= room => {
                last.push(' ');
                last.push_str(word);
            }
            _ => out.push(word.into()),
        }
    }
    out
}

/// What each column has for a program, see [`Column::groups`].
pub fn lane_of(columns: &[Column], id: Gid) -> Vec<Use> {
    columns.iter().map(|column| column.of(id)).collect()
}
