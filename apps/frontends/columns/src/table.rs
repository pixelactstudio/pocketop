//! The rows of the table: a name, words about it, and what it uses of each resource.

use kit::rows::Sort;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph;
use crate::grid::{Column, Grid, What};
use crate::model::{self, CPU, Field, Gid, MEMORY, Use};
use crate::paint::*;
use crate::scene::Scene;
use crate::words::{self, bytes, fit, percent, width, worked};

const MEGA: f64 = 1024.0 * 1024.0;

/// Whose graphs a row has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lanes {
    None,
    Group(Gid),
    Processes(Vec<u32>),
}

impl Lanes {
    /// What they used in one column of time.
    fn of(&self, column: &model::Column, field: Field) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Group(id) => column.group(*id)[field],
            Self::Processes(pids) => pids.iter().map(|pid| column.process(*pid)[field]).sum(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Line {
    pub pick: Option<Pick>,
    /// The branches of a tree.
    pub before: String,
    /// The number of a port, before the name.
    pub number: Option<String>,
    /// True when it is closed. None when there is nothing to open.
    pub arrow: Option<bool>,
    pub name: String,
    pub note: String,
    /// For its color.
    pub group: Option<Gid>,
    /// Words in the columns of [`Words`].
    pub cells: Vec<String>,
    /// What is wrong with it. Stands in the place of the first cell.
    pub trouble: Option<String>,
    pub lanes: Lanes,
    pub used: Option<Use>,
    pub is_faint: bool,
    /// The title of a part of the list.
    pub is_title: bool,
    /// More words, for a line that is higher than one row.
    pub below: String,
    pub rows: u16,
}

impl Line {
    pub fn new(pick: Option<Pick>, name: &str) -> Self {
        Self {
            pick,
            before: String::new(),
            number: None,
            arrow: None,
            name: name.into(),
            note: String::new(),
            group: None,
            cells: Vec::new(),
            trouble: None,
            lanes: Lanes::None,
            used: None,
            is_faint: false,
            is_title: false,
            below: String::new(),
            rows: 1,
        }
    }
}

/// Of `spare` rows, those that so many lines can use to be higher, up to `most` rows each: the same for all
/// lines, or one for each of the first ones when there are not enough.
pub fn growth(spare: usize, count: usize, most: u16) -> usize {
    match spare.checked_div(count) {
        None => 0,
        Some(0) => spare,
        Some(each) => each.min(usize::from(most) - 1) * count,
    }
}

/// Gives the room that a short list leaves to its lines. Those without numbers have no graph, so they stay
/// low.
pub fn spread(lines: &mut [Line], room: u16, most: u16) {
    let count = lines.iter().filter(|line| line.used.is_some()).count();
    let spare = usize::from(room).saturating_sub(lines.len());
    let extra = growth(spare, count, most);
    let high = lines.iter_mut().filter(|line| line.used.is_some());
    for (n, line) in high.enumerate() {
        line.rows = 1 + (extra / count + usize::from(n < extra % count)) as u16;
    }
}

/// The rows of all lines together.
pub fn height(lines: &[Line]) -> u16 {
    let sum: usize = lines.iter().map(|line| usize::from(line.rows)).sum();
    sum.min(u16::MAX.into()) as u16
}

/// A column of words between the name and the resources.
#[derive(Debug, Clone, Copy)]
pub struct Head {
    pub text: &'static str,
    /// Zero takes what is left.
    pub width: u16,
    pub is_right: bool,
}

/// How the numbers are meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// Now, or at the cursor.
    Rate,
    /// In all of a time, and memory on average.
    Sum,
}

/// Where words stand, from the name on.
#[derive(Debug, Clone)]
pub struct Words {
    /// Cells for the name with all that stands before it.
    name: u16,
    spots: Vec<(Head, u16, u16)>,
}

impl Words {
    pub fn new(grid: &Grid, name: u16, heads: &[Head]) -> Self {
        let fixed: u16 = heads.iter().map(|head| head.width + 2).sum();
        let mut heads = heads;
        let free = grid.names.saturating_sub(fixed);
        // The last words take what is left. A few letters of them would say nothing.
        let is_open = match heads {
            [rest @ .., last] if last.width == 0 => {
                let fits = free >= name + 10;
                if !fits {
                    heads = rest;
                }
                fits
            }
            _ => false,
        };
        let name = if is_open { name.min(free) } else { free };
        let mut x = grid.x + name;
        let mut spots = Vec::new();
        for head in heads {
            let left = grid.end().saturating_sub(x + 2);
            let wide = if head.width == 0 { left } else { head.width };
            let wide = wide.min(left);
            if wide >= 4 {
                spots.push((*head, x + 2, wide));
            }
            x += wide + 2;
        }
        Self { name, spots }
    }
}

/// How high the small graphs go. All of a column share a scale, so they can be compared.
#[derive(Debug, Clone, Copy)]
pub struct Full([f64; 2]);

impl Full {
    pub fn new(scene: &Scene) -> Self {
        let highest = |field: Field| {
            scene.highest(|column| {
                let all = column.groups.iter().map(|one| one.1[field]);
                all.fold(0.0, f64::max)
            })
        };
        Self([highest(CPU).max(1.0), highest(MEMORY).max(64.0 * MEGA)])
    }

    fn of(&self, what: What) -> f64 {
        self.0[usize::from(what == What::Memory)]
    }
}

pub struct Table<'a> {
    pub grid: &'a Grid,
    pub words: &'a Words,
    pub scene: &'a Scene,
    pub full: Full,
    pub measure: Measure,
    /// Some lines are higher than one row, and have their peak below the number.
    pub has_peaks: bool,
}

const SORTS: [(What, Sort); 4] = [
    (What::Cpu, Sort::Cpu),
    (What::Memory, Sort::Memory),
    (What::Disk, Sort::Disk),
    (What::Network, Sort::Network),
];

impl Table<'_> {
    /// The first row: how many rows there are, and what the numbers below mean. A click on a column
    /// sorts by it.
    pub fn head(&self, app: &mut App, buf: &mut Buffer, y: u16, title: &str) {
        let grid = self.grid;
        grid.head(buf, y, HEAD);
        let is_named = app.rows.sort == Sort::Name;
        let after = bold(buf, grid.x, y, grid.names, title, HIGH);
        if is_named && after + 9 < grid.end() {
            put(buf, after + 1, y, 9, "▼ by name", TEXT);
        }
        for (head, x, wide) in &self.words.spots {
            if head.is_right {
                right(buf, x + wide, y, &fit(head.text, *wide), DIM);
            } else {
                put(buf, *x, y, *wide, head.text, DIM);
            }
        }
        for (column, (what, sort)) in grid.columns.iter().zip(SORTS) {
            let is_sorted = app.rows.sort == sort;
            self.caption(buf, column, y, is_sorted);
            debug_assert_eq!(column.what, what);
            app.hit(Rect::new(column.x, y, column.width, 1), Hit::Sort(sort));
        }
        app.hit(Rect::new(grid.x, y, grid.names, 1), Hit::Sort(Sort::Name));
    }

    fn caption(&self, buf: &mut Buffer, column: &Column, y: u16, is_sorted: bool) {
        let what = column.what;
        let word = match (self.measure, what) {
            (Measure::Sum, What::Cpu) => "time",
            (Measure::Sum, What::Memory) => "mean",
            (Measure::Sum, _) => "in all",
            _ if self.scene.cursor.is_some() => "then",
            _ => "now",
        };
        let color = if is_sorted { HIGH } else { DIM };
        let say = |buf: &mut Buffer, end: u16, word: &str| {
            let text = if is_sorted {
                format!("▼ {word}")
            } else {
                word.into()
            };
            right(buf, end, y, &text, color);
        };
        if !column.is_wide() {
            say(buf, column.right(), word);
            return;
        }
        if what.has_lanes() {
            let full = self.full.of(what);
            let most = if what == What::Cpu {
                percent(full)
            } else {
                bytes(full)
            };
            let room = column.lane.saturating_sub(2);
            let more = if self.has_peaks { ", gray: peak" } else { "" };
            let texts = [
                format!("graphs go up to {most}{more}"),
                format!("graphs to {most}{more}"),
                format!("to {most}{more}"),
            ];
            if let Some(text) = texts.iter().find(|text| width(text) <= room) {
                put(buf, column.x, y, room, text, DIM);
            }
            say(buf, column.right(), word);
            return;
        }
        for (n, end) in thirds(column).into_iter().enumerate() {
            match n {
                0 | 1 => right(buf, end, y, what.words()[n], DIM),
                _ => say(
                    buf,
                    end,
                    if self.measure == Measure::Sum {
                        "both"
                    } else {
                        word
                    },
                ),
            }
        }
    }

    pub fn row(&self, app: &mut App, buf: &mut Buffer, y: u16, line: &Line) {
        let grid = self.grid;
        let is_picked = line.pick.is_some() && app.picked == line.pick;
        let whole = Rect::new(grid.area.x, y, grid.area.width, line.rows);
        if is_picked {
            fill(buf, whole, PICKED);
        } else if line.is_title {
            grid.head(buf, y, HEAD);
        }
        if let Some(pick) = &line.pick {
            app.hit(whole, Hit::Pick(pick.clone()));
        }
        let hue_of = line.group.and_then(|id| app.model.groups[id].hue);
        // The others step back.
        let is_back = app
            .lit()
            .and_then(|lit| lit.group())
            .is_some_and(|lit| line.group != Some(lit) && app.page != crate::app::Page::Ports);
        let back = |color: Rgb| {
            if is_back {
                mix(color, GROUND, 0.42)
            } else {
                color
            }
        };
        if hue_of.is_some() {
            for y in whole.top()..whole.bottom() {
                dot(buf, grid.area.x, y, "▌", back(hue(hue_of)));
            }
        }
        self.name(
            app,
            buf,
            y,
            line,
            is_picked,
            (back(name(hue_of)), back(DIM)),
        );
        for ((head, x, wide), text) in self.words.spots.iter().zip(&line.cells) {
            let color = back(if is_picked { TEXT } else { DIM });
            if head.is_right {
                right(buf, x + wide, y, &fit(text, *wide), color);
            } else {
                put(buf, *x, y, *wide, text, color);
            }
        }
        if let (Some(text), Some((_, x, _))) = (&line.trouble, self.words.spots.first()) {
            let least = grid.x + width(&line.name) + 3;
            let x = (*x).min(grid.end().saturating_sub(width(text)).max(least));
            let room = grid.end().saturating_sub(x);
            fill(
                buf,
                Rect::new(x, y, room, 1),
                if is_picked { PICKED } else { GROUND },
            );
            put(buf, x, y, room, text, WARN);
        }
        if line.rows > 1 {
            self.below(buf, y + 1, line, back(DIM));
        }
        self.lanes(buf, y, line, back(hue(hue_of)));
        if let Some(used) = &line.used {
            for column in &grid.columns {
                self.numbers(app, buf, y, column, used, line.is_faint, is_back);
            }
        }
    }

    /// What a higher line says in its second row: more words, and the peaks of its graphs.
    fn below(&self, buf: &mut Buffer, y: u16, line: &Line, color: Rgb) {
        let grid = self.grid;
        // The branches go on to the next line.
        let mut branch: String = line.before.chars().map(goes_on).collect();
        if line.arrow == Some(false) {
            branch.push('│');
        }
        for y in y..y + line.rows - 1 {
            put(buf, grid.x, y, grid.names, &branch, RULE);
        }
        let (x, room) = match self.words.spots.last() {
            Some((head, x, wide)) if head.width == 0 => (*x, *wide),
            _ => {
                let from = width(&line.before) + 2;
                (grid.x + from, grid.names.saturating_sub(from))
            }
        };
        put(buf, x, y, room, &line.below, color);
        for column in &grid.columns {
            if line.lanes == Lanes::None || !column.is_wide() || !column.what.has_lanes() {
                continue;
            }
            let field = column.what.fields()[0];
            let most = self.scene.highest(|one| line.lanes.of(one, field));
            if column.what == What::Cpu && most >= 0.05 {
                right(buf, column.right(), y, &percent(most), color);
            } else if column.what == What::Memory && most >= 1024.0 {
                right(buf, column.right(), y, &bytes(most), color);
            }
        }
    }

    fn name(
        &self,
        app: &mut App,
        buf: &mut Buffer,
        y: u16,
        line: &Line,
        is_picked: bool,
        (color, quiet): (Rgb, Rgb),
    ) {
        let grid = self.grid;
        let end = grid.x + self.words.name;
        let room = |x: u16| end.saturating_sub(x);
        let mut x = put(buf, grid.x, y, room(grid.x), &line.before, RULE);
        if let Some(is_folded) = line.arrow {
            let arrow = if is_folded { "▶" } else { "▼" };
            put(
                buf,
                x,
                y,
                room(x),
                arrow,
                if is_picked { HIGH } else { quiet },
            );
            if let Some(pick) = &line.pick {
                let from = x.saturating_sub(1).max(grid.area.x);
                app.hit(Rect::new(from, y, x + 2 - from, 1), Hit::Fold(pick.clone()));
            }
        } else if !line.before.is_empty() {
            put(buf, x, y, room(x), "─", RULE);
        }
        x += 2;
        if let Some(number) = &line.number {
            right(buf, x + 5, y, number, if is_picked { HIGH } else { TEXT });
            x += 7;
        }
        let color = match line.group {
            _ if is_picked => HIGH,
            None if line.is_faint => quiet,
            Some(id) if line.is_faint && app.model.groups[id].hue.is_none() => quiet,
            _ => color,
        };
        x = if is_picked {
            bold(buf, x, y, room(x), &line.name, color)
        } else {
            put(buf, x, y, room(x), &line.name, color)
        };
        if x + 3 < end {
            put(buf, x + 1, y, room(x + 1), &line.note, quiet);
        }
    }

    fn lanes(&self, buf: &mut Buffer, y: u16, line: &Line, color: Rgb) {
        if line.lanes == Lanes::None {
            return;
        }
        for column in &self.grid.columns {
            if !column.is_wide() || !column.what.has_lanes() {
                continue;
            }
            let field = column.what.fields()[0];
            let full = self.full.of(column.what);
            let parts = self.scene.columns.iter().map(|one| {
                let used = line.lanes.of(one, field);
                one.is_known.then(|| graph::height(column.what, used, full))
            });
            // Memory that a program always has is a full lane. It must not outshine the processor.
            let color = if column.what == What::Memory {
                mix(color, GROUND, 0.12)
            } else {
                color
            };
            graph::lane(
                buf,
                Rect::new(column.x, y, column.lane, line.rows),
                color,
                parts,
            );
        }
    }

    #[expect(clippy::too_many_arguments, reason = "one cell of the table")]
    fn numbers(
        &self,
        app: &App,
        buf: &mut Buffer,
        y: u16,
        column: &Column,
        used: &Use,
        is_faint: bool,
        is_back: bool,
    ) {
        let what = column.what;
        if what == What::Network && !app.model.knows_network() && !self.scene.is_past {
            return;
        }
        let total = app.model.memory_total();
        let mut say = |end: u16, value: f64| {
            // What counts now is white.
            let (is_nothing, is_much) = match (what, self.measure) {
                (What::Cpu, Measure::Rate) => (value < 0.05, value >= 1.0),
                (What::Cpu, _) => (value < 0.5, value >= 600.0),
                (What::Memory, _) => (value < 1024.0, value >= total * 0.02),
                (What::Disk, Measure::Rate) => (value < 512.0, value >= MEGA),
                (_, Measure::Rate) => (value < 128.0, value >= 0.1 * MEGA),
                (_, Measure::Sum) => (value < 1024.0, value >= 1024.0 * MEGA),
            };
            let text = match (what, self.measure) {
                _ if is_nothing => "·".into(),
                (What::Cpu, Measure::Rate) => percent(value),
                (What::Cpu, Measure::Sum) => worked(value),
                _ => bytes(value),
            };
            let color = match () {
                () if is_nothing => RULE,
                () if is_much && !is_faint => HIGH,
                () => TEXT,
            };
            let color = if is_back {
                mix(color, GROUND, 0.42)
            } else {
                color
            };
            right(buf, end, y, &text, color);
        };
        if column.is_wide() && !what.has_lanes() {
            let [first, second, both] = thirds(column);
            say(first, used[what.fields()[0]]);
            say(second, used[what.fields()[1]]);
            say(both, what.sum(used));
        } else {
            say(column.right(), what.sum(used));
        }
    }

    /// Draws the rows that are in sight, and says how many are not. `lines` are all of them.
    pub fn rows(&self, app: &mut App, buf: &mut Buffer, y: u16, rows: u16, lines: &[Line]) {
        let mut order = Vec::with_capacity(lines.len());
        order.extend(lines.iter().filter_map(|line| line.pick.clone()));
        // Lines are only higher when all of them are in sight.
        let is_whole = height(lines) <= rows;
        app.scroll(order, if is_whole { lines.len() } else { rows.into() });
        let seen = lines.iter().skip(app.top).take(app.fits);
        let mut at = y;
        for line in seen {
            self.row(app, buf, at, line);
            at += line.rows;
        }
        if !app.model.knows_network() && !self.scene.is_past && rows.min(lines.len() as u16) > 4 {
            self.why_no_network(buf, y + 1);
        }
        self.thumb(app, buf, y, rows, lines.len());
    }

    /// In place of the numbers that only the agent can count.
    fn why_no_network(&self, buf: &mut Buffer, y: u16) {
        let column = &self.grid.columns[3];
        let text = if column.width >= 13 {
            "only with the agent"
        } else {
            "needs the agent"
        };
        for (y, line) in (y..).zip(words::wrap(text, column.width)) {
            put(buf, column.x, y, column.width, &line, DIM);
        }
    }

    /// At the right edge: which part of a long list one sees.
    fn thumb(&self, app: &App, buf: &mut Buffer, y: u16, rows: u16, count: usize) {
        if count <= rows.into() || rows < 3 {
            return;
        }
        let x = self.grid.area.right() - 1;
        let part = |at: usize| (at * usize::from(rows) / count) as u16;
        let (from, to) = (part(app.top), part(app.top + usize::from(rows)));
        for n in 0..rows {
            let is_on = (from..=to.max(from + 1)).contains(&n);
            dot(buf, x, y + n, "▐", if is_on { DIM } else { EMPTY });
        }
    }
}

/// A branch of a tree, in the rows below its own.
fn goes_on(sign: char) -> char {
    if matches!(sign, '├' | '│') {
        '│'
    } else {
        ' '
    }
}

/// Where three numbers of a wide column end.
fn thirds(column: &Column) -> [u16; 3] {
    let each = column.width / 3;
    [column.x + each, column.x + each * 2, column.right()]
}

/// The same without `/s`, for places where it does not fit.
pub fn short_amount(what: What, value: f64) -> String {
    match what {
        What::Cpu => percent(value),
        _ => bytes(value),
    }
}

/// The use of a program in one word, such as `3.4%`.
pub fn amount(what: What, value: f64) -> String {
    match what {
        What::Cpu => percent(value),
        What::Memory => bytes(value),
        _ => words::per_second(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(room: u16) -> Vec<u16> {
        let mut lines = vec![Line::new(None, "one"); 4];
        for line in &mut lines[1..] {
            line.used = Some(Use::default());
        }
        spread(&mut lines, room, 3);
        assert!(height(&lines) <= room.max(4));
        lines.iter().map(|line| line.rows).collect()
    }

    #[test]
    fn lines_share_the_room_that_is_left() {
        assert_eq!(rows(2), [1, 1, 1, 1]);
        assert_eq!(rows(4), [1, 1, 1, 1]);
        assert_eq!(rows(6), [1, 2, 2, 1]);
        assert_eq!(rows(9), [1, 2, 2, 2]);
        assert_eq!(rows(40), [1, 3, 3, 3]);
    }
}
