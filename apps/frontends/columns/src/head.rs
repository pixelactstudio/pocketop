//! The head of the table: the name of each column, its number, what explains it, and its graph.

use kit::Trouble;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::graph::{self, View};
use crate::grid::{Column, Grid, Shape, What};
use crate::model::{CPU, MEMORY, Use};
use crate::paint::*;
use crate::scene::Scene;
use crate::words::{bytes, count, percent, split_bytes, to_seconds, width};

/// The first row of every page: the names of the columns. `title` stands over the names.
pub fn top(app: &mut App, buf: &mut Buffer, grid: &Grid, y: u16, title: &str) {
    grid.head(buf, y, TOP);
    bold(buf, grid.x, y, grid.names, title, HIGH);
    for column in &grid.columns {
        let what = column.what;
        let name = if column.width < 7 {
            ["CPU", "MEM", "DISK", "NET"][what as usize]
        } else {
            what.title()
        };
        let after = bold(buf, column.x, y, column.width, name, HIGH);
        // Nobody knows which drive a single program uses.
        let has_choice = matches!(what, What::Disk | What::Network) && app.look.is_none();
        if has_choice && column.width >= 20 {
            chooser(app, buf, column, after + 1, y);
        }
        // What stands back can be brought to the front.
        if !column.is_wide() && matches!(grid.shape, Shape::Front(_)) {
            let is_first = grid.columns.iter().find(|one| !one.is_wide());
            if is_first.is_some_and(|one| one.what == what) && column.width >= 12 {
                let spot = button(buf, column.right() - 8, y, "w  wide", false);
                app.hit(spot, Hit::Turn);
            }
            app.hit(column.area(y, 1), Hit::Turn);
        }
    }
}

/// `‹ all drives ›`: which drive or adapter the column is about.
fn chooser(app: &mut App, buf: &mut Buffer, column: &Column, from: u16, y: u16) {
    let end = column.right();
    let chosen = app.chosen(column.what);
    let name = match (column.what, chosen) {
        (What::Disk, Some(at)) => app.model.drives[at].clone(),
        (What::Disk, None) => "all drives".into(),
        (_, Some(at)) => app.model.adapters[at].0.clone(),
        _ => "all adapters".into(),
    };
    let name = crate::words::fit(&name, end.saturating_sub(from + 6)).into_owned();
    let spot = button(
        buf,
        end - width(&name) - 6,
        y,
        &format!("‹ {name} ›"),
        false,
    );
    let (last, half) = (spot.right(), 3);
    let step = |by: i32| match column.what {
        What::Disk => Hit::Drive(by),
        _ => Hit::Adapter(by),
    };
    app.hit(spot, step(1));
    app.hit(
        Rect {
            width: half,
            ..spot
        },
        step(-1),
    );
    app.hit(Rect::new(last - half, y, half, 1), step(1));
}

/// A word about a number, such as `heat` and `57°C`.
pub type Fact = (&'static str, String, Rgb);

fn fact(word: &'static str, text: String) -> Fact {
    (word, text, HIGH)
}

/// The large number of a column and its unit.
struct Number {
    text: String,
    unit: &'static str,
    color: Rgb,
}

/// The use of the whole machine, or of the drive and the adapter that are chosen.
pub fn used(app: &App, scene: &Scene, what: What) -> Use {
    let mut used = scene.here.total;
    if let Some(at) = app.chosen(what) {
        let parts = match what {
            What::Disk => &scene.here.drives,
            _ => &scene.here.adapters,
        };
        let part = parts.get(at).copied().unwrap_or_default();
        for (field, value) in what.fields().iter().zip(part.flow) {
            used[*field] = value;
        }
    }
    used
}

fn number(app: &App, scene: &Scene, what: What) -> Number {
    let used = used(app, scene, what);
    let share = used[MEMORY] / app.model.memory_total();
    let (text, unit) = match what {
        What::Cpu => (format!("{:.0}", used[CPU]), "%"),
        What::Memory => (format!("{:.0}", share * 100.0), "%"),
        _ => {
            let (text, unit) = split_bytes(what.sum(&used));
            let units = ["B/s", "K/s", "M/s", "G/s", "T/s"];
            let unit = units.into_iter().find(|one| one.starts_with(unit));
            (text, unit.unwrap_or("/s"))
        }
    };
    let color = match what {
        What::Cpu if used[CPU] > 95.0 => WARN,
        What::Memory if share > 0.95 => BAD,
        What::Memory if share > 0.9 => WARN,
        _ => HIGH,
    };
    Number { text, unit, color }
}

/// What explains the number, the most useful first.
pub fn facts(app: &App, scene: &Scene, what: What) -> Vec<Fact> {
    let used = used(app, scene, what);
    let vitals = &scene.here.vitals;
    let mut all = Vec::new();
    match what {
        What::Cpu => {
            if let Some(heat) = vitals.heat {
                let color = if heat >= 90.0 { WARN } else { HIGH };
                all.push(("heat", format!("{heat:.0}°C"), color));
            }
            if let Some(load) = vitals.load {
                all.push(fact("load", format!("{load:.1}")));
            }
            if scene.is_past {
                let highest = scene.highest(|column| column.peak[CPU]);
                all.push(fact("peak", percent(highest)));
            }
            if let Some(ghz) = vitals.ghz {
                all.push(fact("clock", format!("{ghz:.1} GHz")));
            }
            if let Some(watts) = vitals.watts {
                all.push(fact("power", format!("{watts:.0} W")));
            }
            if !scene.is_past {
                let highest = scene.highest(|column| column.total[CPU]);
                all.push(fact("peak", percent(highest)));
            }
        }
        What::Memory => {
            all.push(fact("used", bytes(used[MEMORY])));
            let left = app.model.memory_total() - used[MEMORY];
            if scene.is_past {
                let highest = scene.highest(|column| column.peak[MEMORY]);
                all.push(fact("peak", bytes(highest)));
            } else {
                all.push(fact("free", bytes(vitals.free.unwrap_or(left))));
            }
            all.push(fact("of", bytes(app.model.memory_total())));
        }
        What::Disk | What::Network => {
            for (word, field) in what.words().iter().zip(what.fields()) {
                all.push(fact(word, format!("{}/s", bytes(used[*field]))));
            }
            let parts = |column: &crate::model::Column| match (app.chosen(what), what) {
                (Some(at), What::Disk) => column.drives.get(at).map(|part| part.peak),
                (Some(at), _) => column.adapters.get(at).map(|part| part.peak),
                _ => None,
            };
            let highest = scene.highest(|column| {
                let flow = parts(column);
                flow.map_or_else(|| what.sum(&column.peak), |flow| flow[0] + flow[1])
            });
            all.push(fact("peak", format!("{}/s", bytes(highest))));
        }
    }
    all
}

/// How a head divides its rows.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    /// Large figures need three rows, and less room has one line.
    pub is_large: bool,
    pub graph: u16,
}

impl Plan {
    pub fn figures(&self) -> u16 {
        if self.is_large { 3 } else { 1 }
    }

    /// With the row of time.
    pub fn rows(&self) -> u16 {
        self.figures() + self.graph + 1
    }
}

/// The numbers and the graphs of all wide columns, and the numbers of the narrow ones.
pub fn draw(app: &mut App, buf: &mut Buffer, grid: &Grid, y: u16, plan: Plan, scene: &Scene) {
    for column in &grid.columns {
        numbers(app, buf, column, y, plan, scene);
        if !column.is_wide() {
            continue;
        }
        let top = y + plan.figures();
        let view = View {
            what: column.what,
            part: app.chosen(column.what),
            lit: app.lit(),
        };
        graph::head(buf, &app.model, scene, column, (top, plan.graph), view);
        let bottom = top + plan.graph;
        let flag = cursor_text(app, scene);
        graph::times(buf, column.x, bottom, scene, flag.as_deref());
        let area = Rect::new(column.x, top, column.lane, plan.graph + 1);
        if scene.is_past {
            app.hit(area, Hit::Chart);
        } else {
            app.hit(area, Hit::Live(scene.from, scene.step as i64));
        }
    }
}

/// The time of the cursor, as exact as the graphs are.
pub fn cursor_text(app: &App, scene: &Scene) -> Option<String> {
    scene.cursor?;
    if scene.is_past {
        let past = &app.past;
        return Some(crate::words::moment(past.cursor?, past.to - past.from));
    }
    app.cursor.map(to_seconds)
}

fn numbers(app: &App, buf: &mut Buffer, column: &Column, y: u16, plan: Plan, scene: &Scene) {
    let what = column.what;
    let end = column.right();
    let number = number(app, scene, what);
    let facts = facts(app, scene, what);
    if !column.is_wide() {
        let x = bold(buf, column.x, y, column.width, &number.text, number.color);
        bold(buf, x, y, column.width, number.unit, number.color);
        if plan.is_large {
            for (y, (word, text, color)) in (y + 1..).zip(facts.iter().take(2)) {
                pair(buf, (column.x, end), y, word, text, *color);
            }
        }
        return;
    }
    if !plan.is_large {
        let text = format!("{}{}", number.text, number.unit);
        let x = bold(buf, column.x, y, column.width, &text, number.color) + 2;
        let mut x = x;
        for (word, text, _) in facts {
            let long = width(word) + width(&text) + 1;
            if x + long > end {
                break;
            }
            x = put(buf, x, y, long, word, DIM) + 1;
            x = put(buf, x, y, long, &text, TEXT) + 2;
        }
        return;
    }
    let after = figures(buf, column.x, y, &number.text, number.color);
    let after = bold(buf, after + 1, y + 2, 4, number.unit, TEXT);
    // The words are at the right side, over the numbers of the rows. Wide columns have two groups.
    let from = (after + 2).max(end.saturating_sub(17));
    for (y, (word, text, color)) in (y..y + 3).zip(&facts) {
        pair(buf, (from, end), y, word, text, *color);
    }
    let left = (after + 2, from.saturating_sub(3));
    if left.1 >= left.0 + 13 {
        let left = (left.0.max(left.1.saturating_sub(16)), left.1);
        for (y, (word, text, color)) in (y..y + 3).zip(facts.iter().skip(3)) {
            pair(buf, left, y, word, text, *color);
        }
    }
}

/// A word at the left and its number at the right.
pub fn pair(buf: &mut Buffer, (from, to): (u16, u16), y: u16, word: &str, text: &str, color: Rgb) {
    let room = (to.saturating_sub(from)).saturating_sub(width(text) + 1);
    if room >= width(word).min(4) {
        put(buf, from, y, room, word, DIM);
    }
    right(buf, to, y, text, color);
}

/// How the machine is, for the corner over the names.
pub fn mood(app: &App) -> (&'static str, Rgb) {
    let model = &app.model;
    let total = crate::model::totals(&model.now);
    match total[CPU] {
        _ if total[MEMORY] / model.memory_total() > 0.92 => ("Memory is nearly full.", WARN),
        cpu if cpu > 90.0 => ("Working at its limit.", HIGH),
        cpu if cpu > 40.0 => ("Busy.", HIGH),
        cpu if cpu > 12.0 => ("Working.", HIGH),
        _ => ("Quiet.", HIGH),
    }
}

/// What needs a look, the worst first. The same trouble twice is one thing to read.
pub fn needs_a_look(app: &App) -> Vec<(String, Rgb)> {
    let mut alerts: Vec<_> = app.extra().alerts.iter().collect();
    alerts.sort_by_key(|alert| std::cmp::Reverse((Trouble::of(&alert.severity), alert.since)));
    let mut said: Vec<(String, Rgb, usize)> = Vec::new();
    for alert in alerts {
        let text = crate::alerts::plain(alert);
        match said.iter_mut().find(|one| one.0 == text) {
            Some(one) => one.2 += 1,
            None => said.push((text, trouble(Trouble::of(&alert.severity)), 1)),
        }
    }
    said.into_iter()
        .map(|(text, color, times)| match times {
            1 => (text, color),
            _ => (format!("{text} {times} times"), color),
        })
        .collect()
}

/// `2 things need a look` in the color of the worst.
pub fn alarm(app: &App) -> Option<(String, Rgb)> {
    let alerts = &app.extra().alerts;
    let worst = alerts.iter().map(|one| Trouble::of(&one.severity)).max()?;
    let text = count(alerts.len(), "thing needs a look", "things need a look");
    Some((text, trouble(worst)))
}

/// Writes the lines of a corner until its end. Each is a text, its color, and whether it is bold.
pub struct Corner {
    pub area: Rect,
    y: u16,
}

impl Corner {
    pub fn new(area: Rect) -> Self {
        Self { area, y: area.y }
    }

    pub fn left(&self) -> u16 {
        self.area.bottom().saturating_sub(self.y)
    }

    pub fn y(&self) -> u16 {
        self.y
    }

    /// Returns the rows that it took.
    pub fn say(&mut self, buf: &mut Buffer, text: &str, color: Rgb, is_bold: bool) -> Rect {
        let from = self.y;
        for line in crate::words::wrap(text, self.area.width) {
            if self.left() == 0 {
                break;
            }
            let Rect { x, width, .. } = self.area;
            if is_bold {
                bold(buf, x, self.y, width, &line, color);
            } else {
                put(buf, x, self.y, width, &line, color);
            }
            self.y += 1;
        }
        Rect {
            y: from,
            height: self.y - from,
            ..self.area
        }
    }

    pub fn air(&mut self) {
        self.y = (self.y + 1).min(self.area.bottom());
    }

    /// One row for something else.
    pub fn row(&mut self) -> Option<u16> {
        let y = self.y;
        (self.left() > 0).then(|| {
            self.y += 1;
            y
        })
    }
}

/// Says that the numbers are from the past, and the ways out of there.
pub fn cursor_note(app: &mut App, buf: &mut Buffer, corner: &mut Corner, scene: &Scene) {
    let Some(at) = app.cursor.filter(|_| scene.cursor.is_some()) else {
        return;
    };
    let ago = crate::words::short((app.model.now.time - at) / 1000);
    let text = format!("At {}, {ago} ago.", to_seconds(at));
    corner.say(buf, &text, HIGH, true);
    corner.say(buf, "All numbers are from then.", TEXT, false);
    for (text, code) in [
        ("esc  now", KeyCode::Esc),
        ("h  in History", KeyCode::Char('h')),
    ] {
        if let Some(y) = corner.row() {
            let spot = button(buf, corner.area.x, y, text, false);
            app.hit(spot, Hit::Key(code));
        }
    }
    corner.air();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::ALL;

    #[test]
    fn every_column_has_its_own_name() {
        let names = ALL.map(What::title);
        assert_eq!(names, ["CPU", "MEMORY", "DISK", "NETWORK"]);
    }
}
