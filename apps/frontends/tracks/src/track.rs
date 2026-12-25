//! What every track is made of: a head with words, a scale, a graph over the time that all tracks
//! share, and on a full screen the names of who it was.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::app::{App, Hit, Pick, Size, Track};
use crate::model::{CPU, Column, DOWN, Field, Gid, KERNEL, MEMORY, Model, READ, UP, Use, WRITE};
use crate::paint::*;
use crate::piles::{Ends, Pile};
use crate::scene::{Cols, Scene};
use crate::words::{bytes, count, fit, per_second, percent, width};

const MEGA: f64 = 1024.0 * 1024.0;

/// The ground of a track. The first row is half air, when there is a track above.
pub fn surface(
    buf: &mut Buffer,
    area: Rect,
    cols: Cols,
    scene: &Scene,
    is_on: bool,
    has_air: bool,
) -> Rect {
    let air = u16::from(has_air).min(area.height);
    let content = Rect {
        y: area.y + air,
        height: area.height - air,
        ..area
    };
    let head = if is_on { LIT } else { HEAD };
    for (x, end, color) in [
        (cols.x, cols.well(), head),
        (cols.well(), cols.right(), WELL),
        (cols.right(), cols.end, HEAD),
    ] {
        let part = Rect {
            x,
            width: end.saturating_sub(x),
            ..content
        };
        fill(buf, part, color);
        if has_air {
            half(buf, x, area.y, part.width, color);
        }
    }
    scene.axis.lines(buf, cols.chart(content));
    content
}

/// How high a value stands. Except for memory, small amounts keep a shape: a quarter is half of the
/// height.
pub fn height(field: Field, value: f64, full: f64) -> f64 {
    let part = (value / full.max(1e-9)).clamp(0.0, 1.0);
    if field == MEMORY { part } else { part.sqrt() }
}

/// What the top of a graph of the whole machine means.
pub fn full(model: &Model, field: Field, highest: f64) -> f64 {
    match field {
        CPU => 100.0,
        MEMORY => model
            .now
            .memory
            .as_ref()
            .map_or(1.0, |memory| memory.total as f64),
        // A quiet disk or network never looks like a busy one.
        READ | WRITE => round_up(highest.max(8.0 * MEGA)),
        _ => round_up(highest.max(MEGA / 4.0)),
    }
}

/// A round number of bytes, so that the scale stays for a while.
pub fn round_up(amount: f64) -> f64 {
    let mut unit = 1024.0;
    while unit * 1000.0 < amount {
        unit *= 1024.0;
    }
    let steps = (0..10)
        .map(|n| f64::from(1 << n))
        .chain([1000.0])
        .map(|step| step * unit);
    steps
        .into_iter()
        .find(|step| *step >= amount)
        .unwrap_or(amount)
}

/// Less than this is nothing.
pub fn least(field: Field) -> f64 {
    if field == CPU { 0.04 } else { 64.0 }
}

/// For each column, the programs that are large enough around it to have a shape there. The others
/// would only be specks of color, so they count with all others.
fn heavy(model: &Model, field: Field, scene: &Scene, full: f64, rows: u16) -> Vec<Vec<Gid>> {
    const AROUND: usize = 12;
    let columns = &scene.columns;
    // Seconds jump more than hours. Memory is steady at any time, so a thin layer is calm there.
    let (least, once) = match (field, scene.is_past) {
        (MEMORY, false) => (1.2, 8.0),
        (MEMORY, true) => (0.9, 5.0),
        (_, false) => (1.8 + f64::from(rows) / 16.0, 6.0),
        _ => (1.6, 5.0),
    };
    // There a layer is drawn everywhere or nowhere.
    let is_steady = field == MEMORY && !scene.is_past;
    let scale = |column: &Column| {
        let whole = column.total[field];
        height(field, whole, full) / whole.max(1e-9) * f64::from(rows) * 8.0
    };
    let scales: Vec<f64> = columns.iter().map(|column| scale(column)).collect();
    let mut heavy = vec![Vec::new(); columns.len()];
    let mut sizes: Vec<Option<f64>> = Vec::with_capacity(columns.len());
    for id in (0..model.groups.len()).filter(|id| model.groups[*id].hue.is_some()) {
        sizes.clear();
        // Nothing where nobody knows who it was.
        sizes.extend(
            columns
                .iter()
                .zip(&scales)
                .map(|(column, scale)| column.is_known.then(|| column.group(id)[field] * scale)),
        );
        let known = sizes.iter().flatten().count();
        let mean = sizes.iter().flatten().sum::<f64>() / known.max(1) as f64;
        let is_always = mean >= least;
        // How many columns around this one are known, and in how many it is large. One high column must
        // not give a shape to its neighbors, so it has to be large in most of them.
        let (mut near, mut large) = (0_usize, 0_usize);
        for n in 0..sizes.len() + AROUND {
            let is_large = |size: &Option<f64>| size.is_some_and(|size| size >= least);
            if let Some(size) = sizes.get(n) {
                near += usize::from(size.is_some());
                large += usize::from(is_large(size));
            }
            if let Some(size) = n.checked_sub(2 * AROUND + 1).and_then(|n| sizes.get(n)) {
                near -= usize::from(size.is_some());
                large -= usize::from(is_large(size));
            }
            let Some(at) = n.checked_sub(AROUND) else {
                continue;
            };
            let is_mostly = !is_steady && large > 0 && large >= near - near / 2;
            if is_always || is_mostly || sizes[at].is_some_and(|size| size >= once) {
                heavy[at].push(id);
            }
        }
    }
    heavy
}

/// The programs as layers of a graph. When one is picked, the others step back.
pub fn layers(
    model: &Model,
    field: Field,
    scene: &Scene,
    full: f64,
    rows: u16,
    lit: Option<Gid>,
) -> Vec<Pile> {
    let heavy = heavy(model, field, scene, full, rows);
    let back = |color: Rgb| {
        if lit.is_some() {
            mix(color, WELL, 0.6)
        } else {
            color
        }
    };
    let mut parts: Vec<(usize, Rgb, f64)> = Vec::new();
    let columns = scene.columns.iter().zip(&heavy);
    let pile = |(column, heavy): (&std::rc::Rc<Column>, &Vec<Gid>)| {
        if !column.is_there {
            return Pile::new();
        }
        parts.clear();
        let mut others = 0.0;
        for (id, used) in &column.groups {
            let (hue, size) = (model.groups[*id].hue, used[field]);
            match hue {
                // The picked one lies on the floor, where its shape is easy to see.
                _ if lit == Some(*id) => {
                    parts.push((0, hue.map_or(HIGH, |hue| HUES[hue]), size));
                }
                Some(hue) if heavy.contains(id) => parts.push((hue + 1, back(HUES[hue]), size)),
                _ => others += size,
            }
        }
        parts.sort_by_key(|part| part.0);
        let whole = column.total[field];
        let named: f64 = parts.iter().map(|part| part.2).sum::<f64>() + others;
        let all = whole.max(named).max(1e-9);
        let tall = height(field, whole, full);
        let mut pile: Pile = parts
            .iter()
            .map(|part| (part.1, part.2 / all * tall))
            .collect();
        // The picked one is seen wherever it had something to do.
        if parts
            .first()
            .is_some_and(|part| part.0 == 0 && part.2 > least(field))
        {
            pile[0].1 = pile[0].1.max(0.125 / f64::from(rows.max(1))).min(tall);
        }
        pile.push((back(OTHER), others / all * tall));
        pile.push((back(SYSTEM), (all - named).max(0.0) / all * tall));
        pile.retain(|layer| layer.1 > 0.0);
        if pile.is_empty() { zero() } else { pile }
    };
    columns.map(pile).collect()
}

/// Nothing happened, but it was measured: a thin line.
pub fn zero() -> Pile {
    vec![(ZERO, 2e-5)]
}

/// A graph of one color. Nothing where nothing is known.
pub fn plain(
    field: Field,
    values: impl Iterator<Item = Option<f64>>,
    full: f64,
    color: Rgb,
) -> Vec<Pile> {
    let pile = |value: Option<f64>| match value {
        None => Pile::new(),
        Some(value) if value > least(field) => {
            vec![(color, height(field, value, full).max(2e-5))]
        }
        Some(_) => zero(),
    };
    values.map(pile).collect()
}

/// The two halves of a graph around the line of zero.
pub fn halves(area: Rect) -> [Rect; 2] {
    let up = area.height.div_ceil(2);
    [
        Rect { height: up, ..area },
        Rect {
            y: area.y + up,
            height: area.height - up,
            ..area
        },
    ]
}

/// What stands over the line and what below it.
pub fn sides(track: Track) -> [(Field, &'static str); 2] {
    if track == Track::Disk {
        [(READ, "reading"), (WRITE, "writing")]
    } else {
        [(UP, "up"), (DOWN, "down")]
    }
}

/// The words of the scale, left of a graph.
pub fn scale(buf: &mut Buffer, cols: Cols, graph: Rect, field: Field, full: f64, has_sides: bool) {
    let edge = cols.chart - 1;
    let word = |part: f64| {
        if field == CPU {
            let part = full * part;
            let digits = usize::from(part < 1.0);
            format!("{part:.digits$}%")
        } else {
            bytes(full * part)
        }
    };
    right(buf, edge, graph.y, &word(1.0), DIM);
    if has_sides {
        if graph.height >= 2 {
            right(buf, edge, graph.bottom() - 1, &word(1.0), DIM);
        }
        if graph.height >= 6 {
            let zero = graph.y + graph.height.div_ceil(2) - 1;
            right(buf, edge, zero, "0", DIM);
        }
    } else if graph.height >= 5 {
        let part = if field == MEMORY { 0.5 } else { 0.25 };
        right(buf, edge, graph.y + graph.height / 2, &word(part), DIM);
    }
}

/// The first line of a head: the arrow that folds, and the title. Returns where it ends.
pub fn title(app: &mut App, buf: &mut Buffer, cols: Cols, y: u16, track: Track, text: &str) -> u16 {
    let (x, end) = cols.words();
    let is_on = app.picked == Some(Pick::Track(track));
    let line = Rect::new(cols.x, y, cols.head, 1);
    app.hit(line, Hit::Pick(Pick::Track(track)));
    app.hit(Rect { width: 3, ..line }, Hit::Fold(Pick::Track(track)));
    let arrow = if app.size(track) == Size::Line {
        "▶"
    } else {
        "▼"
    };
    dot(buf, x, y, arrow, if is_on { HIGH } else { TEXT });
    bold(buf, x + 2, y, end - x - 2, text, HIGH)
}

/// A word on the left, and its value on the right.
pub fn said(buf: &mut Buffer, x: u16, end: u16, y: u16, word: &str, value: &str, color: Rgb) {
    let room = end.saturating_sub(x + width(value) + 1);
    put(buf, x, y, room, word, DIM);
    right(buf, end, y, value, color);
}

/// What goes each way, under the title of a track. In a low one both stand in one line.
pub fn two_ways(
    buf: &mut Buffer,
    area: Rect,
    place: (u16, u16),
    words: [&str; 2],
    values: [f64; 2],
    colors: [Rgb; 2],
) {
    let (x, end) = place;
    let values = values.map(per_second);
    for side in 0..2 {
        let y = area.y + 1 + if area.height > 2 { side as u16 } else { 0 };
        let from = if area.height > 2 || side == 0 {
            x
        } else {
            end.saturating_sub(width(&values[1]) + 2)
        };
        if y >= area.bottom() {
            return;
        }
        dot(buf, from, y, ["↑", "↓"][side], colors[side]);
        if area.height > 2 {
            said(buf, from + 2, end, y, words[side], &values[side], HIGH);
        } else {
            put(buf, from + 2, y, end - from - 2, &values[side], HIGH);
        }
    }
}

/// The control that goes through drives or adapters. Its two arrows and its name can be pressed.
pub fn switch(
    app: &mut App,
    buf: &mut Buffer,
    end: u16,
    y: u16,
    room: u16,
    (name, by): (&str, fn(i32) -> Hit),
) {
    // In a narrow head the first word says enough: all.
    let is_short = name.starts_with("all ") && width(name) + 4 > room;
    let name = fit(if is_short { "all" } else { name }, room.saturating_sub(4));
    let long = width(&name) + 4;
    let spot = Rect::new(end.saturating_sub(long), y, long, 1);
    fill(buf, spot, mix(LIT, HIGH, 0.12));
    dot(buf, spot.x, y, "‹", HIGH);
    bold(buf, spot.x + 2, y, long, &name, HIGH);
    dot(buf, spot.right() - 1, y, "›", HIGH);
    app.hit(spot, by(1));
    app.hit(Rect { width: 2, ..spot }, by(-1));
}

/// A color, its name, and how much it is.
pub type Share = (Rgb, String, f64);

/// Who it was, largest first: every program that has a color, then all others, then the rest.
pub fn who(model: &Model, field: Field, here: &Column) -> Vec<Share> {
    let mut all: Vec<Share> = Vec::new();
    let (mut others, mut number, mut named) = (0.0, 0, 0.0);
    for (id, used) in &here.groups {
        let (group, size) = (&model.groups[*id], used[field]);
        named += size;
        if size <= least(field) {
            continue;
        }
        if let Some(hue) = group.hue {
            all.push((HUES[hue], group.name.to_string(), size));
        } else {
            (others, number) = (others + size, number + 1);
        }
    }
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    if number > 0 {
        let text = count(number, "other program", "other programs");
        all.push((OTHER, text, others));
    }
    let rest = here.total[field] - named;
    if rest > here.total[field] * 0.01 && rest > least(field) {
        let text = match field {
            CPU => "kernel and short runs",
            MEMORY => "kernel and shared memory",
            _ => "the system itself",
        };
        all.push((SYSTEM, text.into(), rest));
    }
    all
}

/// The same for both ways of a disk or a network.
pub fn who_each_way(model: &Model, track: Track, here: &Column) -> [Vec<Share>; 2] {
    let signs = ["↑", "↓"];
    [0, 1].map(|side| {
        let mut list = who(model, sides(track)[side].0, here);
        for one in &mut list {
            one.1 = format!("{} {}", signs[side], one.1);
        }
        list
    })
}

/// Programs with their colors and what they use, one below the other. When there is no room for all,
/// the smallest ones go. The dull colors stay, at the end.
pub fn names(buf: &mut Buffer, area: Rect, list: &[Share], field: Field) {
    let rows = usize::from(area.height);
    let dull = list
        .iter()
        .filter(|one| [OTHER, SYSTEM].contains(&one.0))
        .count();
    let named = list.len() - dull;
    let is_shown = |n: &usize| *n < rows.saturating_sub(dull) || *n >= named;
    let shown = (0..list.len()).filter(is_shown).map(|n| &list[n]);
    for (y, (color, name, value)) in (area.top()..area.bottom()).zip(shown) {
        let value = amount(field, *value);
        let room = area.width.saturating_sub(width(&value) + 3);
        dot(buf, area.x, y, "■", *color);
        // The names of the dull colors have a shorter form.
        let name = if width(name) > room {
            name.replace(" programs", "s")
                .replace(" program", "")
                .replace(" itself", "")
                .replace(" and shared memory", ", shared")
        } else {
            name.clone()
        };
        put(buf, area.x + 2, y, room, &name, TEXT);
        right(buf, area.right(), y, &value, HIGH);
    }
}

/// The same names in one line of a graph, where that line is free.
pub fn legend(buf: &mut Buffer, line: Rect, list: &[Share], ends: &[Ends]) {
    let is_free = |x: u16| {
        let cell = &buf[(x, line.y)];
        let grounds = [WELL, TICK, LIT].map(Color::from);
        cell.symbol() == " " && grounds.contains(&cell.bg)
    };
    if !line
        .intersection(buf.area)
        .columns()
        .all(|spot| is_free(spot.x))
        || line.width == 0
    {
        return;
    }
    // A color has a layer when it is in a good part of the graph.
    let is_seen = |color: Rgb| {
        let has = |ends: &&Ends| {
            let mut from = 0;
            ends.iter().any(|end| {
                let is_there = end.0 == color && end.1 > from;
                from = end.1;
                is_there
            })
        };
        ends.iter().filter(has).count() * 4 > ends.len()
    };
    let name = |one: &Share| match one.0 {
        SYSTEM => KERNEL.into(),
        OTHER => one.1.replace(" programs", "s").replace(" program", ""),
        _ => one.1.clone(),
    };
    let long = |one: &Share| width(&name(one)) + width(&bytes(one.2)) + 5;
    // The colors that one sees need their names, the dull ones first, then the largest programs.
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by_key(|n| {
        let color = list[*n].0;
        (!is_seen(color), ![OTHER, SYSTEM].contains(&color))
    });
    let mut left = line.width - 1;
    order.retain(|n| {
        let fits = long(&list[*n]) <= left;
        left -= if fits { long(&list[*n]) } else { 0 };
        fits
    });
    order.sort_unstable();
    let mut x = line.x + 1;
    for one in order.into_iter().map(|n| &list[n]) {
        dot(buf, x, line.y, "■", one.0);
        let next = put(buf, x + 2, line.y, line.width, &name(one), DIM) + 1;
        x = put(buf, next, line.y, 8, &bytes(one.2), TEXT) + 2;
    }
}

/// An amount of a field in short.
pub fn amount(field: Field, value: f64) -> String {
    match field {
        CPU => percent(value),
        MEMORY => bytes(value),
        _ => per_second(value),
    }
}

/// The top of the scale for the graphs of all rows of a list, so that they can be compared.
pub fn row_full(model: &Model, scene: &Scene, field: Field) -> f64 {
    let most = scene.highest(|column| {
        let sizes = column.groups.iter().map(|one| one.1[field]);
        sizes.fold(0.0, f64::max)
    });
    let least = match field {
        CPU => 4.0,
        _ => full(model, MEMORY, 0.0) / 16.0,
    };
    most.max(least)
}

/// The graph of one program in a row. Small amounts are lifted, because it is so low.
pub fn lane(scene: &Scene, field: Field, used: &[Use], full: f64, color: Rgb) -> Vec<Pile> {
    // What did nothing at all has no line, or a list of them would look like ruled paper.
    if used.iter().all(|used| used[field] <= least(field)) {
        return Vec::new();
    }
    let lift = if field == CPU { 0.36 } else { 0.55 };
    let pile = |(used, column): (&Use, &std::rc::Rc<Column>)| match used[field] {
        _ if !column.is_there || !column.is_known => Pile::new(),
        value if value > least(field) => {
            let part = (value / full).clamp(0.0, 1.0).powf(lift);
            vec![(color, part * 0.94)]
        }
        _ => zero(),
    };
    used.iter().zip(&scene.columns).map(pile).collect()
}

/// What the memory of a program looks like beside its processor use.
pub fn deeper(color: Rgb) -> Rgb {
    mix(color, WELL, 0.42)
}
