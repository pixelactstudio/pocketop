//! A time that is ready to be drawn at one width: columns, layers of programs, and scales.

use std::rc::Rc;

use kit::clock::MINUTE;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::App;
use crate::graph::{AROUND, Pile, fading, rule};
use crate::model::{Column, Gid, Model, Use, What};
use crate::paint::{DIM, HIGH, HUES, PANEL, REST, Rgb, SYSTEM, TEXT, mix, put, right, width};
use crate::words;

const MB: f64 = 1024.0 * 1024.0;

pub struct Live {
    pub columns: Rc<Vec<Column>>,
    /// Milliseconds per column, and the time where the graph starts.
    pub step: i64,
    pub from: i64,
}

impl Live {
    /// The last minutes.
    pub fn new(model: &Model, width: u16) -> Self {
        let step = model.step(usize::from(width));
        let last = model.frames.back().map_or(0, |frame| frame.time);
        Self {
            columns: model.columns(usize::from(width)),
            step,
            from: (last.div_euclid(step) - i64::from(width) + 1) * step,
        }
    }
}

/// Faint lines at round times, without words.
pub fn lines(buf: &mut Buffer, graph: Rect, live: &Live) {
    for (x, _) in marks(graph, live) {
        rule(buf, x, graph);
    }
}

/// The same with their times in the row `y`, above the graph.
pub fn axis(buf: &mut Buffer, y: u16, graph: Rect, live: &Live) {
    lines(buf, graph, live);
    for (x, text) in marks(graph, live) {
        if x + width(&text) + 5 < graph.right() {
            put(buf, x, y, 9, &text, DIM);
        }
    }
    right(buf, graph.right(), y, "now", TEXT);
}

fn marks(graph: Rect, live: &Live) -> Vec<(u16, String)> {
    let to = live.from + live.step * i64::from(graph.width);
    let place = |(time, text)| (graph.x + ((time - live.from) / live.step) as u16, text);
    let ticks = words::ticks(live.from, to, (live.step * 12).max(MINUTE)).into_iter();
    ticks
        .map(place)
        .filter(|(x, _)| *x < graph.right())
        .collect()
}

/// How high a value stands. Small amounts keep a shape: a quarter is half of the height.
pub fn height(what: What, value: f64, full: f64) -> f64 {
    let part = (value / full.max(1e-9)).clamp(0.0, 1.0);
    if what == What::Memory {
        part
    } else {
        part.sqrt()
    }
}

/// What the top of the graph means.
pub fn full(model: &Model, what: What, highest: f64) -> f64 {
    match what {
        What::Cpu => 100.0,
        What::Memory => model
            .now
            .memory
            .as_ref()
            .map_or(1.0, |memory| memory.total as f64),
        // A quiet disk or network never looks like a busy one.
        What::Disk => round_up(highest.max(8.0 * MB)),
        What::Network => round_up(highest.max(MB / 2.0)),
    }
}

/// A round number of bytes, so that the scale stays for a while.
fn round_up(n: f64) -> f64 {
    let mut unit = 1024.0;
    while unit * 1000.0 < n {
        unit *= 1024.0;
    }
    let mut step = 1.0;
    while step * unit < n && step < 512.0 {
        step *= 2.0;
    }
    if step * unit < n {
        1000.0 * unit
    } else {
        step * unit
    }
}

/// For each column, the programs that are large enough around it to have a shape there, at most `most`
/// of them. The others would only be specks of color, so they count as other programs.
pub fn heavy(
    model: &Model,
    what: What,
    live: &Live,
    full: f64,
    rows: u16,
    most: usize,
) -> Vec<Vec<Gid>> {
    let steps = f64::from(rows) * 8.0;
    let is_live = live.step < 30_000;
    // Seconds jump more than hours. Memory is steady at any time, so a thin layer is calm there.
    let (least, once) = match (what, is_live) {
        (What::Memory, true) => (2.2, 9.0),
        (What::Memory, false) => (1.0, 6.0),
        (_, true) => (2.2 + f64::from(rows) / 16.0, 7.0),
        (_, false) => (1.8, 5.0),
    };
    // Memory of the last minutes is drawn everywhere or nowhere.
    let is_steady = what == What::Memory && is_live;
    let mean = |part: &[Option<f64>]| {
        let (sum, n) = part
            .iter()
            .flatten()
            .fold((0.0, 0), |(sum, n), size| (sum + size, n + 1));
        sum / f64::from(n.max(1))
    };
    // One high column must not give a shape to its neighbors.
    let middle = |part: &[Option<f64>]| {
        let mut all: Vec<f64> = part.iter().flatten().copied().collect();
        let half = all.len() / 2;
        match all.get(half) {
            Some(_) => *all.select_nth_unstable_by(half, f64::total_cmp).1,
            None => 0.0,
        }
    };
    let colored = (0..model.groups.len()).filter(|id| model.groups[*id].hue.is_some());
    let mut all: Vec<(f64, Gid, Vec<Option<f64>>)> = colored
        .map(|id| {
            let size = |column: &Column| {
                let whole = what.of(&column.total);
                let own = column.groups.iter().find(|group| group.0 == id);
                let own = own.map_or(0.0, |group| what.of(&group.1));
                own / whole.max(1e-9) * height(what, whole, full) * steps
            };
            // Nothing where nobody knows who it was.
            let columns = live.columns.iter();
            let sizes: Vec<Option<f64>> = columns
                .map(|column| column.is_known.then(|| size(column)))
                .collect();
            (mean(&sizes), id, sizes)
        })
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut heavy = vec![Vec::new(); live.columns.len()];
    for (mean, id, sizes) in all.into_iter().take(most) {
        for (at, heavy) in heavy.iter_mut().enumerate() {
            let near = &sizes[at.saturating_sub(AROUND)..(at + AROUND + 1).min(sizes.len())];
            if mean >= least
                || sizes[at].is_some_and(|size| size >= once)
                || !is_steady && middle(near) >= least
            {
                heavy.push(id);
            }
        }
    }
    heavy
}

/// How a graph of programs is drawn.
pub struct Layers<'a> {
    pub model: &'a Model,
    pub what: What,
    pub full: f64,
    /// The picked group. Then the others step back.
    pub lit: Option<Gid>,
    pub rows: u16,
}

impl Layers<'_> {
    /// The programs of one column, from the floor up.
    pub fn pile(&self, column: &Column, heavy: &[Gid]) -> Pile {
        let whole = self.what.of(&column.total);
        if whole <= 0.0 {
            return Pile::new();
        }
        let back = |own: Rgb| match self.lit {
            Some(_) => mix(own, PANEL, 0.7),
            None => own,
        };
        let (mut parts, mut other): (Vec<(usize, Rgb, f64)>, f64) = (Vec::new(), 0.0);
        for (id, used) in &column.groups {
            let size = self.what.of(used);
            let hue = self.model.groups[*id].hue;
            if self.lit == Some(*id) {
                // The picked one lies on the floor, where its shape is easy to see.
                parts.push((0, hue.map_or(HIGH, |hue| HUES[hue]), size));
            } else if let Some(hue) = hue.filter(|_| heavy.contains(id)) {
                parts.push((hue + 1, back(HUES[hue]), size));
            } else {
                other += size;
            }
        }
        parts.retain(|part| part.2 > 0.0);
        parts.sort_by_key(|part| part.0);
        let sum: f64 = parts.iter().map(|part| part.2).sum::<f64>() + other;
        let all = whole.max(sum);
        let tall = height(self.what, whole, self.full);
        let mut pile: Pile = parts
            .iter()
            .map(|part| (part.1, part.2 / all * tall))
            .collect();
        // The picked one is seen wherever it had something to do.
        if parts
            .first()
            .is_some_and(|part| part.0 == 0 && part.2 > least(self.what))
        {
            pile[0].1 = pile[0].1.max(0.25 / f64::from(self.rows.max(1))).min(tall);
        }
        pile.push((back(REST), other / all * tall));
        pile.push((back(SYSTEM), (all - sum) / all * tall));
        pile
    }
}

/// Draws the programs of the whole machine as layers. Says which of them have a shape in it.
pub fn stacked(app: &App, buf: &mut Buffer, graph: Rect, what: What, live: &Live) -> Vec<Gid> {
    let layers = Layers {
        model: &app.model,
        what,
        full: full(&app.model, what, 0.0),
        lit: app.lit(),
        rows: graph.height,
    };
    let heavy = heavy(
        &app.model,
        what,
        live,
        layers.full,
        graph.height,
        usize::MAX,
    );
    let columns = live.columns.iter().zip(&heavy);
    let piles: Vec<Pile> = columns
        .map(|(column, heavy)| layers.pile(column, heavy))
        .collect();
    fading(buf, graph, &piles);
    let mut seen: Vec<Gid> = heavy.into_iter().flatten().collect();
    seen.sort_unstable();
    seen.dedup();
    seen
}

/// Less than this is nothing.
fn least(what: What) -> f64 {
    if what == What::Cpu { 0.04 } else { 64.0 }
}

/// The graph of one program in a row. All rows share the scale, so they can be compared.
pub fn lane(what: What, all: &[Use], full: f64, color: Rgb) -> Vec<Pile> {
    let one = |used: &Use| {
        let value = what.of(used);
        // A row has only eight steps, so small amounts are lifted more than in the large graphs.
        // It never fills the row, so that two rows do not touch.
        let lift = if what == What::Memory { 0.5 } else { 0.4 };
        let part = (value / full).clamp(0.0, 1.0).powf(lift) * 0.875;
        if value > least(what) {
            vec![(color, part)]
        } else {
            Pile::new()
        }
    };
    all.iter().map(one).collect()
}

/// The top of the scale for the graphs in rows.
pub fn row_full(model: &Model, what: What, columns: &[Column]) -> f64 {
    let groups = columns.iter().flat_map(|column| &column.groups);
    let most = groups.map(|group| what.of(&group.1)).fold(0.0, f64::max);
    most.max(match what {
        What::Cpu => 4.0,
        _ => full(model, What::Memory, 0.0) / 32.0,
    })
}

/// Of a group, the use over the columns of a graph.
pub fn of_group(columns: &[Column], id: Gid) -> Vec<Use> {
    let own = |column: &Column| column.groups.iter().find(|group| group.0 == id).copied();
    columns
        .iter()
        .map(|column| own(column).map_or(Use::default(), |group| group.1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_are_round() {
        assert_eq!(round_up(1.0), 1024.0);
        assert_eq!(round_up(33.0 * MB), 64.0 * MB);
        assert_eq!(round_up(600.0 * MB), 1000.0 * MB);
        assert_eq!(round_up(1000.5 * MB), 1024.0 * MB);
    }
}
