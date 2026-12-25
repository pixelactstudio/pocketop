//! The live page: the processor leads, memory, disk, network and graphics cards stand below it, all
//! alike, and then the programs.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Pick, Sort};
use crate::grid::{Stack, inside};
use crate::model::{Column, Kind, Row, Use, What, add};
use crate::paint::{HIGH, bold};
use crate::table::{self, Line, Look, Table, Time};
use crate::words::count;
use crate::{cards, graphics, lead, shell};

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool) {
    let has_graphics = graphics::are_known(app);
    // A fourth card only where it is wide enough for its list.
    let is_fourth = has_graphics && body.width >= 176;
    let strip = if has_graphics && !is_fourth && body.height > 30 {
        graphics::rows(app)
    } else {
        0
    };
    let rows = body.height - Stack::extra(3 + u16::from(strip > 0), airy) - strip;
    let list = List::new(app);
    let is_wide = body.width >= 170;
    let count = if is_fourth { 4 } else { 3 };
    let (mut first, cards) = if rows < 24 {
        (lead::smallest(app, body.width), 4)
    } else {
        heights(rows, list.wants(app), cards::wants(app), is_wide)
    };
    if is_wide && rows >= 24 {
        first = lead::snap(app, body, first, count);
    }

    let mut stack = Stack::new(body, airy);
    let area = stack.panel(buf, first);
    lead::draw(app, buf, area, count);
    let all = [
        Some(What::Memory),
        Some(What::Disk),
        Some(What::Network),
        None,
    ];
    for (area, what) in stack.cards(buf, cards, count).into_iter().zip(all) {
        cards::draw(app, buf, area, what);
    }
    if strip > 0 {
        let area = stack.panel(buf, strip);
        graphics::strip(app, buf, area);
    }
    let area = stack.panel(buf, stack.left());
    programs(app, buf, area, &list);
}

/// Rows of the lead and of its companions. The programs get what is left.
fn heights(rows: u16, wanted: u16, list: u16, is_wide: bool) -> (u16, u16) {
    let mut lead = (rows * if is_wide { 40 } else { 42 }).div_ceil(100);
    let mut cards = (rows * 26 / 100).max(11);
    // Rows that the programs do not need go to the lists of the cards, and then to the lead.
    let mut spare = rows.saturating_sub(lead + cards + wanted);
    let more = (list + 13).saturating_sub(cards).min(spare).min(rows / 8);
    cards += more;
    spare -= more;
    lead += spare;
    (lead, cards)
}

/// The programs in the order of the screen, and those that have nothing to show at the end.
struct List {
    rows: Vec<Row>,
    busy: usize,
}

impl List {
    fn new(app: &App) -> Self {
        let columns = app.model.columns(60);
        // Less than this in every column is nothing in the numbers and no line in a graph.
        let is_quiet = |used: &Use| {
            used[0] < 0.1 && What::Disk.of(used) < 32.0 * 1024.0 && What::Network.of(used) < 1024.0
        };
        let is_busy = |row: &Row| {
            let of = |column: &Column| {
                let mut groups = column.groups.iter();
                groups.any(|(id, used)| *id == row.id && !is_quiet(used))
            };
            app.model.groups[row.id].hue.is_some() || columns.iter().filter(|c| of(c)).count() >= 2
        };
        let (mut rows, quiet): (Vec<Row>, Vec<Row>) =
            sorted(app).into_iter().partition(|row| is_busy(row));
        let busy = rows.len();
        rows.extend(quiet);
        Self { rows, busy }
    }

    /// Rows for all of it. In steps, so that the areas above do not change their size all the time.
    fn wants(&self, app: &App) -> u16 {
        let all = if app.is_quiet_open {
            self.rows.len()
        } else {
            self.busy + 1
        };
        (all + 2).next_multiple_of(3) as u16
    }
}

/// All programs, as the person wants to have them sorted.
fn sorted(app: &App) -> Vec<Row> {
    let mut rows = app.model.rows.clone();
    match app.sort {
        Sort::Weight => {}
        Sort::By(what) => rows.sort_by(|a, b| what.of(&b.long).total_cmp(&what.of(&a.long))),
        Sort::Name => rows.sort_by_key(|row| app.model.groups[row.id].name.to_lowercase()),
    }
    rows
}

fn line(app: &App, row: &Row) -> Line {
    let group = &app.model.groups[row.id];
    let is_idle = group.hue.is_none() && row.now[0] < 0.05;
    let many = count(row.pids.len(), "process", "processes");
    let what = match (group.kind, row.pids.len()) {
        (Kind::Program, 0 | 1) => "one process".into(),
        (Kind::Program, _) => many,
        (kind, 0 | 1) => kind.word().into(),
        (kind, _) => format!("{}, {many}", kind.word()),
    };
    Line {
        now: Some(row.now),
        note: match row.pids.len() {
            0 => "ended".into(),
            1 => String::new(),
            n => format!("×{n}"),
        },
        look: if is_idle { Look::Plain } else { Look::Own },
        cells: vec![what],
        ..Line::new(Pick::Group(row.id), Some(row.id), &group.name)
    }
}

fn programs(app: &mut App, buf: &mut Buffer, area: Rect, list: &List) {
    let List { rows, busy } = list;
    // Quiet ones fill the rows that are left.
    let busy = if app.is_quiet_open {
        *busy
    } else {
        let fits = usize::from(area.height).saturating_sub(2);
        fits.clamp(*busy, rows.len().max(*busy)).min(rows.len())
    };
    let mut lines: Vec<Line> = rows.iter().map(|row| line(app, row)).collect();
    let quiet = &rows[busy..];
    if !quiet.is_empty() {
        let mut sum = Use::default();
        quiet.iter().for_each(|row| add(&mut sum, &row.now, 1.0));
        let name = count(quiet.len(), "quiet program", "quiet programs");
        let line = Line {
            fold: Some(!app.is_quiet_open),
            look: Look::Plain,
            now: Some(sum),
            ..Line::new(Pick::Quiet, None, &name)
        };
        lines.insert(busy, line);
        if !app.is_quiet_open {
            lines.truncate(busy + 1);
        }
    }
    // The title stands over the names, so that the table keeps all of its rows.
    let table = Table {
        names: 26,
        word: "",
        columns: &[table::Column {
            head: "what it is",
            width: 28,
            is_right: false,
            from: 170,
        }],
        time: Time::Live,
        lines: &lines,
        empty: "No program is known.",
    };
    table::draw(app, buf, area, table);
    if area.height > 0 {
        let x = bold(buf, inside(area).x, area.y, 10, "PROGRAMS", HIGH);
        shell::order(app, buf, x + 1, area.y);
    }
}
