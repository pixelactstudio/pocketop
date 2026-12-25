//! The live page: how the computer is on one side, and who keeps it busy on the other.

use kit::rows::Key;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::alerts;
use crate::app::{App, Hit, Sort, pickable};
use crate::machine::{self, Plan};
use crate::model::{Gid, KERNEL, Row, Use, What, add, totals};
use crate::paint::*;
use crate::parts::*;
use crate::table::{self, Entry, NONE, Of};
use crate::time::ago;

/// The line that folds the quiet programs away. No program can have this name, because names arrive
/// without line breaks.
pub fn quiet_key() -> Key {
    Key::Group("\nquiet".into())
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let programs = Programs::new(app);
    if is_wide(body.width) {
        let [left, right] = sides(body);
        let plan = Plan::new(app, left.width, left.height, true);
        machine::draw(app, buf, left, &plan);
        programs.beside(app, buf, right);
        return;
    }
    // One above the other. The programs get what they need, but never more than their share.
    let share = match body.height {
        0..30 => 25,
        _ => 40,
    };
    let share = body.height * share / 100;
    let mut below = programs.rows().max(6).min(share.max(4));
    if body.height >= 30 {
        // Many cores need more rows. Then the programs keep the most important ones.
        let least = Plan::least_rows(app, body.width);
        let free = body.height.saturating_sub(least + 1);
        below = below.min(free.max(body.height * 28 / 100));
    }
    let is_roomy = body.height >= 60;
    let room = body.height.saturating_sub(below + 1);
    let plan = Plan::new(app, body.width, room, is_roomy);
    let rows = plan.rows().min(room);
    let mut left = body;
    let area = take(&mut left, rows);
    machine::draw(app, buf, area, &plan);
    programs.below(app, buf, left);
}

/// The programs that did something, and those that did not.
struct Programs {
    busy: Vec<Entry>,
    quiet: Vec<Row>,
}

/// What a program may do and still count as quiet.
fn is_quiet(used: &Use) -> bool {
    used[0] < 0.1 && What::Disk.of(used) < 32.0 * 1024.0 && What::Network.of(used) < 1024.0
}

impl Programs {
    fn new(app: &App) -> Self {
        let columns = app.model.columns(24);
        let is_still = |row: &Row| {
            // Of what ended, only its work is still seen.
            let is_quiet = |used: &Use| is_quiet(used) || row.pids.is_empty() && used[0] < 0.1;
            let busy = columns
                .iter()
                .filter(|column| !is_quiet(&column.of(row.id)));
            app.model.groups[row.id].hue.is_none() && busy.count() < 2
        };
        let mut rows = app.model.rows.clone();
        app.sort_rows(&mut rows);
        let (mut quiet, busy): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(is_still);
        quiet.retain(|row| !row.pids.is_empty());
        Self {
            busy: busy.iter().map(|row| entry(app, row)).collect(),
            quiet,
        }
    }

    /// Rows that it needs, with the quiet ones as one line. In steps, so that the areas above do not
    /// change their size all the time.
    fn rows(&self) -> u16 {
        (self.busy.len() as u16 + 2).next_multiple_of(2)
    }

    /// In a small window, the quiet ones are rows of the same table.
    fn below(self, app: &mut App, buf: &mut Buffer, area: Rect) {
        let count = self.busy.len() + self.quiet.len();
        let is_open = app.quiet.unwrap_or(false);
        let mut list = self.busy;
        if !self.quiet.is_empty() {
            let mut sum = Use::default();
            self.quiet
                .iter()
                .for_each(|row| add(&mut sum, &row.now, 1.0));
            list.push(Entry {
                fold: Some(!is_open),
                now: Some(sum),
                ..Entry::new(quiet_key(), &format!("{} quiet", self.quiet.len()))
            });
            if is_open {
                list.extend(self.quiet.iter().map(|row| entry(app, row)));
            }
        }
        table::stretch(app, &mut list, area.height.saturating_sub(1));
        app.list = list.iter().map(pickable).collect();
        table::draw(app, buf, area, &format!("{count} PROGRAMS"), &[], &list);
    }

    /// In a wide one, they stand in a field of their own.
    fn beside(mut self, app: &mut App, buf: &mut Buffer, area: Rect) {
        let is_open = app.quiet.unwrap_or(true);
        let mut left = area;
        let across = 3;
        let rows = match self.quiet.len() {
            0 => 0,
            _ if !is_open => 1,
            count => (count.div_ceil(across) as u16 + 1).min(area.height * 2 / 5),
        };
        let used = if rows > 0 { rows + 1 } else { 0 };
        let area = take(&mut left, area.height.saturating_sub(used));
        table::stretch(app, &mut self.busy, area.height.saturating_sub(1));
        app.list = self.busy.iter().map(pickable).collect();
        let title = format!("{} BUSY PROGRAMS", self.busy.len());
        table::draw(app, buf, area, &title, &[], &self.busy);
        if rows > 0 {
            app.list.push(crate::app::row(quiet_key()));
            self.field(app, buf, left, across as u16, is_open);
        }
    }

    /// The quiet programs with their memory. More would say nothing about them.
    fn field(&self, app: &mut App, buf: &mut Buffer, area: Rect, across: u16, is_open: bool) {
        fill(buf, area, PANEL);
        let inner = inside(area);
        let is_on = app.rows.picked == Some(quiet_key());
        let head = Rect { height: 1, ..area };
        if is_on {
            ground(buf, head, LIT);
        }
        let color = if is_on { mix(LIT, HIGH, 0.3) } else { LIT };
        let next = arrow(buf, inner.x, area.y, !is_open, color).right() + 1;
        let title = format!("{} QUIET PROGRAMS", self.quiet.len());
        let next = bold(buf, next, area.y, 30, &title, HIGH) + 2;
        app.hit(head, Hit::Fold(quiet_key()));
        let memory: f64 = self.quiet.iter().map(|row| row.now[1]).sum();
        let text = format!("{} of memory together", bytes(memory));
        if next + width(&text) <= inner.right() {
            right(buf, inner.right(), area.y, &text, DIM);
        }
        let rows = usize::from(area.height - 1);
        let room = rows * usize::from(across);
        // The rest of the width is spread, so that the last column ends where the words above it end.
        let place = |column: u16| inner.x + column * (inner.width + 3) / across;
        for (i, row) in self.quiet.iter().enumerate().take(room) {
            let (column, line) = ((i / rows) as u16, (i % rows) as u16);
            let spot = Rect {
                x: place(column),
                y: area.y + 1 + line,
                width: place(column + 1) - place(column) - 3,
                height: 1,
            };
            let hidden = self.quiet.len() - i;
            if i + 1 == room && hidden > 1 {
                put(
                    buf,
                    spot.x,
                    spot.y,
                    spot.width,
                    &format!("and {hidden} more"),
                    DIM,
                );
                return;
            }
            let group = &app.model.groups[row.id];
            let key = Key::Group(group.name.clone());
            let is_on = app.rows.picked.as_ref() == Some(&key);
            if is_on {
                let around = Rect {
                    x: spot.x - 1,
                    width: spot.width + 2,
                    ..spot
                };
                ground(buf, around, LIT);
            }
            let amount = table::number(What::Memory, row.now[1]);
            let room = spot.width.saturating_sub(6);
            put(
                buf,
                spot.x,
                spot.y,
                room,
                &group.name,
                if is_on { HIGH } else { TEXT },
            );
            let color = if is_on { HIGH } else { DIM };
            let end = spot.right();
            if amount != NONE {
                right(buf, end, spot.y, &amount, color);
            }
            app.hit(spot, Hit::Pick(key.clone()));
            app.list.push(crate::app::row(key));
        }
    }
}

fn entry(app: &App, row: &Row) -> Entry {
    let group = &app.model.groups[row.id];
    Entry {
        group: Some(row.id),
        note: match row.pids.len() {
            0 => "ended".into(),
            1 => String::new(),
            many => format!("×{many}"),
        },
        about: vec![kind(app, row.id).into()],
        now: Some(row.now),
        of: Of::Program(row.id),
        is_strong: group.hue.is_some(),
        ..Entry::new(Key::Group(group.name.clone()), &group.name)
    }
}

pub fn kind(app: &App, id: Gid) -> &'static str {
    match app.model.groups[id].kind {
        "" => "program",
        kind => kind,
    }
}

/// What a program is, in words.
pub fn kind_of(app: &App, id: Gid, processes: usize) -> String {
    let kind = kind(app, id);
    match processes {
        0 => format!("{kind}, ended"),
        1 => format!("{kind}, 1 process"),
        many => format!("{kind}, {many} processes"),
    }
}

/// The line under the pages: how the computer is, in words.
pub fn sentence(app: &App, buf: &mut Buffer, row: Rect) {
    let model = &app.model;
    let mut end = row.right();
    if let Some(battery) = model.now.batteries.first() {
        let is_low = battery.state == "discharging" && battery.percent < 15.0;
        let mut text = format!("battery {:.0}%", battery.percent);
        if let Some(left) = battery.seconds_left.filter(|_| row.width >= 100) {
            let word = if battery.state == "charging" {
                "until full"
            } else {
                "left"
            };
            text = format!("{text}, {} {word}", ago(left as i64));
        }
        right(buf, end - 1, row.y, &text, if is_low { WARN } else { TEXT });
        end = end.saturating_sub(width(&text) + 3);
    }
    let mut x = row.x + pad(row);
    let used = totals(&model.now);
    let memory = model.now.memory.as_ref();
    let memory = memory.map_or(0.0, |memory| used[1] / memory.total.max(1) as f64);
    let mood = match used[0] {
        _ if memory > 0.92 => "Memory is nearly full.",
        cpu if cpu > 90.0 => "Working at its limit.",
        cpu if cpu > 40.0 => "Busy.",
        cpu if cpu > 12.0 => "Working.",
        _ => "Quiet.",
    };
    x = bold(buf, x, row.y, end.saturating_sub(x), mood, HIGH) + 1;
    if row.width >= 100 {
        x = work(
            app,
            buf,
            x,
            Rect {
                width: end - row.x,
                ..row
            },
            used[0],
        );
    }
    alerts::in_short(
        app,
        buf,
        Rect::new(x + 2, row.y, end.saturating_sub(x + 2), 1),
    );
}

/// Who keeps the processor busy now. When nobody does, who did in the time of the graphs.
fn work(app: &App, buf: &mut Buffer, x: u16, row: Rect, total: f64) -> u16 {
    let model = &app.model;
    let say = |buf: &mut Buffer, before: &str, id: Gid, after: &str| {
        let group = &model.groups[id];
        let room = |x: u16| row.right().saturating_sub(x);
        let x = put(buf, x, row.y, room(x), before, TEXT);
        let x = bold(
            buf,
            x,
            row.y,
            room(x).min(26),
            &group.name,
            name_color(group.hue),
        );
        put(buf, x, row.y, room(x), after, TEXT) + 1
    };
    let is_named = |id: Gid| model.groups[id].name != KERNEL;
    let rows = model.rows.iter().filter(|row| is_named(row.id));
    let top = rows.max_by(|a, b| a.now[0].total_cmp(&b.now[0]));
    if let Some(top) = top.filter(|top| total >= 8.0 && top.now[0] >= total * 0.1) {
        return say(buf, "Most work comes from ", top.id, ".");
    }
    // The last time when one program had a quarter of the processor or more.
    let columns = model.columns(60);
    let last = columns.iter().enumerate().rev().find_map(|(at, column)| {
        let busy = column
            .groups
            .iter()
            .filter(|one| is_named(one.0) && one.1[0] >= 25.0);
        let most = busy.max_by(|a, b| a.1[0].total_cmp(&b.1[0]))?;
        Some((at, most.0))
    });
    match last {
        Some((at, id)) => {
            let seconds = (columns.len() - at) as i64 * crate::model::Model::step(columns.len());
            let when = if seconds < 10 {
                " was busy just now.".into()
            } else {
                format!(" was busy {} ago.", ago(seconds))
            };
            say(buf, "", id, &when)
        }
        None => x,
    }
}

impl App {
    /// The order of programs that the person has chosen.
    pub fn sort_rows(&self, rows: &mut [Row]) {
        match self.sort {
            Sort::Weight => {}
            Sort::By(what) => {
                rows.sort_by(|a, b| what.of(&b.long).total_cmp(&what.of(&a.long)));
            }
            Sort::Name => {
                rows.sort_by_cached_key(|row| self.model.groups[row.id].name.to_lowercase());
            }
        }
    }
}
