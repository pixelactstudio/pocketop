//! The page of the past. The same panels as on the live page show any time that was recorded, all below
//! each other on one axis, with the programs of that time. Beside them stands what happened.

use kit::rows::Key;
use kit::{Past, RANGES, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::calendar;
use crate::grid::{Air, Grid, Stack, Want, columns, pad, surface};
use crate::layers::What;
use crate::paint::*;
use crate::piles::{Pile, Stand, piles};
use crate::records::{Ran, slots};
use crate::resource;
use crate::scene::Scene;
use crate::shell;
use crate::table::{self, Lanes, Line, Places, Table};
use crate::words::{count, date, long, moment, percent, short, ticks, width, worked};

/// The two lines under the pages: how much time one sees, and which exactly.
pub fn tools(app: &mut App, buf: &mut Buffer, line: Rect) {
    let mut x = line.x;
    for (n, (name, _)) in RANGES.iter().enumerate() {
        let spot = button(buf, x, line.y, name, app.past.range == Some(n));
        if app.past.fits(n) {
            app.hit(spot, Hit::Range(n));
        } else {
            // The archive is shorter than this.
            fill(buf, spot, PANEL);
            put(buf, x + 1, line.y, 4, name, mix(DIM, PANEL, 0.5));
        }
        x = spot.right();
    }
    let is_wide = line.width >= 100;
    if app.has_agent() {
        let text = if is_wide {
            "c  choose dates"
        } else {
            "c  dates"
        };
        let is_on = app.past.calendar.is_open || app.past.range.is_none();
        let spot = button(buf, x + 1, line.y, text, is_on);
        app.hit(spot, Hit::Key(KeyCode::Char('c')));
    }
    let past = &app.past;
    if !past.follows() || past.cursor.is_some() {
        let text = if is_wide { "0  back to now" } else { "0  now" };
        let spot = button(buf, line.right() - width(text) - 2, line.y, text, false);
        app.hit(spot, Hit::Key(KeyCode::Char('0')));
    }

    let past = &app.past;
    let y = line.y + 1;
    let x = bold(buf, line.x + 1, y, line.width - 1, &past.title(), HIGH);
    let room = |x: u16| line.right().saturating_sub(x);
    let length = long(past.to - past.from);
    let x = put(buf, x, y, room(x), &format!(", {length}"), TEXT);
    let Some(at) = past.cursor else { return };
    let ago = short((past.now - at) / 1000);
    let time = app.flag().unwrap_or_default();
    let text = format!("cursor at {time}, {ago} ago");
    if x + 3 + width(&text) < line.right() {
        right(buf, line.right() - 1, y, &text, TEXT);
    }
}

fn want(least: u16, share: u16, rank: u8) -> Want {
    Want {
        least,
        most: if share == 0 { least } else { u16::MAX },
        share,
        rank,
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    app.order.clear();
    let air = Air::new(body);
    if !app.has_agent() {
        let y = shell::no_agent(app, buf, body, "There is no history without the agent.");
        let rest = Rect {
            y,
            height: body.bottom().saturating_sub(y),
            ..body
        };
        let has_lines = app.past.trail().next().is_some();
        let log = want(4, u16::from(has_lines), 0);
        if let Some(panel) = Stack::new(rest, air, &[log]).next(buf) {
            trail(app, buf, panel, "SYSTEM LOG");
        }
        return;
    }
    // The first panel is over all others: the whole archive, or the dates of it to choose from.
    let is_choosing = app.past.calendar.is_open;
    let top = match body.height {
        _ if is_choosing => calendar::rows(body),
        0..28 => 0,
        28..54 => 3,
        _ => 4,
    };
    let mut rest = body;
    if top > 0 {
        let first = Rect {
            height: (top + air.around()).min(body.height),
            ..body
        };
        (rest.y, rest.height) = (first.bottom(), body.height - first.height);
        // Only the last panel of a page has no gap below it.
        let rows = Rect {
            height: top.min(body.height.saturating_sub(air.around())),
            y: body.y + air.around() / 2,
            ..body
        };
        surface(buf, rows, air.around() > 1);
        if is_choosing {
            calendar::draw(app, buf, rows);
        } else {
            strip(app, buf, rows);
        }
    }
    if rest.height < 6 {
        return;
    }
    // Below the dates there may be room for one graph, which already shows the time that is chosen.
    if rest.height < 14 {
        let wants = [want(4, 1, 0)];
        graphs(app, buf, &mut Stack::new(rest, air, &wants), rest);
        return;
    }
    match columns(rest) {
        Some([wide, narrow]) => {
            let share = |part: u16| (wide.height * part / 100).max(3);
            let wants = [
                want(share(19), 0, 0),
                want(share(12), 0, 0),
                want(share(12), 0, 0),
                want(share(12), 0, 0),
                want(5, 1, 1),
            ];
            graphs(app, buf, &mut Stack::new(wide, air, &wants), wide);
            if let Some(panel) = Stack::new(narrow, air, &[want(4, 1, 0)]).next(buf) {
                trail(app, buf, panel, "WHAT HAPPENED");
            }
        }
        None => {
            let share = |part: u16| (rest.height * part / 100).max(2);
            let wants = [
                want(share(17).max(4), 0, 0),
                want(share(9), 0, 0),
                want(share(9), 0, 0),
                want(share(9), 0, 0),
                want(4, 1, 1),
                want(3, 1, 2),
            ];
            let mut stack = Stack::new(rest, air, &wants);
            graphs(app, buf, &mut stack, rest);
            if let Some(panel) = stack.next(buf) {
                trail(app, buf, panel, "WHAT HAPPENED");
            }
        }
    }
}

/// The four resources and the programs, on one time.
fn graphs(app: &mut App, buf: &mut Buffer, stack: &mut Stack, area: Rect) {
    let grid = Grid::new(area);
    app.past.need(grid.width.into());
    let (scene, ran) = app.records.scene(&mut app.model, &app.past, grid.width);
    for what in [What::Cpu, What::Memory, What::Disk, What::Network] {
        let Some(mut panel) = stack.next(buf) else {
            return;
        };
        let is_first = what == What::Cpu;
        if is_first && panel.height >= 8 {
            panel.height -= 1;
            events(app, buf, panel, grid, &scene);
        }
        resource::draw(
            app,
            buf,
            panel,
            grid,
            &scene,
            what,
            is_first || area.height >= 54,
        );
        if is_first {
            silence(app, buf, panel, grid, &scene);
        }
    }
    if let Some(panel) = stack.next(buf) {
        programs(app, buf, panel, &scene, &ran);
    }
}

/// A dot below the graph for every column in which something happened, with trouble in its color.
fn events(app: &App, buf: &mut Buffer, panel: Rect, grid: Grid, scene: &Scene) {
    let mut worst: Vec<Option<Trouble>> = vec![None; grid.width.into()];
    for event in &app.past.window.events {
        if let Some(at) = scene.axis.column(event.time)
            && let Some(slot) = worst.get_mut(usize::from(at))
        {
            *slot = Some(slot.unwrap_or_default().max(event.trouble()));
        }
    }
    let y = panel.bottom();
    put(buf, grid.x, y, grid.left, "events", DIM);
    for (n, how) in (0..).zip(worst) {
        let Some(how) = how else { continue };
        let color = if how == Trouble::None {
            DIM
        } else {
            trouble(how)
        };
        dot(buf, grid.chart + n, y, "•", color);
    }
}

/// Why there is nothing to see.
fn silence(app: &App, buf: &mut Buffer, panel: Rect, grid: Grid, scene: &Scene) {
    let text = match &app.past.failure {
        Some(why) => format!("The archive cannot be read: {why}"),
        None if scene.columns.iter().any(|column| column.is_there) => return,
        None if app.past.window.series.is_empty() => "One moment, the archive is reading.".into(),
        None => "Nothing was recorded in this time.".into(),
    };
    let color = if app.past.failure.is_some() {
        WARN
    } else {
        TEXT
    };
    let y = panel.y + panel.height / 2;
    put(buf, grid.chart + 1, y, grid.width - 1, &text, color);
}

/// All records in one small graph, and the time of the page in it.
fn strip(app: &mut App, buf: &mut Buffer, area: Rect) {
    let grid = Grid::new(area);
    let past = &app.past;
    bold(buf, grid.x, area.y, grid.left, "ALL RECORDS", HIGH);
    let whole = long(past.now - past.oldest);
    put(buf, grid.x, area.y + 1, grid.left, &whole, TEXT);
    let since = date(past.oldest);
    said(buf, grid.right, grid.end, area.y, "since", &since, HIGH);
    let events = past.whole.events.iter();
    let bad = events.filter(|event| event.trouble() != Trouble::None);
    let bad = bad.count().to_string();
    said(
        buf,
        grid.right,
        grid.end,
        area.y + 1,
        "problems",
        &bad,
        HIGH,
    );

    let graph = grid.graph(Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    });
    let span = (past.now - past.oldest).max(1);
    let wide = f64::from(graph.width);
    let place = |time: i64| {
        let part = (time - past.oldest) as f64 / span as f64;
        (part * wide).clamp(0.0, wide)
    };
    let mut free = graph.x;
    for (time, text) in ticks(past.oldest, past.now, (span as f64 * 9.0 / wide) as i64) {
        let x = graph.x + place(time) as u16;
        if x >= free && x + width(&text) + 4 < graph.right() {
            free = put(buf, x, area.y, 9, &text, DIM) + 2;
        }
    }
    right(buf, graph.right(), area.y, "now", TEXT);
    let first = (place(past.from) as u16).min(graph.width - 1);
    let last = (place(past.to).ceil() as u16).clamp(first + 1, graph.width);
    // Times with trouble have its color, so one sees where to go. What is everywhere shows nothing, so
    // then only the worst has it.
    let mut troubles = vec![Trouble::None; graph.width.into()];
    for event in &past.whole.events {
        if let Some(slot) = troubles.get_mut(place(event.time) as usize) {
            *slot = event.trouble().max(*slot);
        }
    }
    let many = troubles.iter().filter(|how| **how != Trouble::None).count();
    let least = if many * 5 > troubles.len() {
        Trouble::Critical
    } else {
        Trouble::Warning
    };
    let mut cpu = past.whole.series.iter();
    let cpu = cpu.find(|series| series.metric == "cpu.used_percent");
    let points = cpu.map_or(&[][..], |series| &series.points);
    let slots = slots(points, past.oldest, past.now, graph.width);
    let shown = Rect {
        x: graph.x + first,
        width: last - first,
        ..graph
    };
    fill(buf, graph, HEAD);
    ground(buf, shown, LIT);
    let pile = |((n, slot), how): ((u16, _), &Trouble)| {
        let Some((average, peak)) = slot else {
            return Pile::new();
        };
        // Halfway between both, so that short peaks are seen and long work is too.
        let tall = What::Cpu.height(f64::midpoint(average, peak), 100.0);
        let color = if *how >= least {
            trouble(*how)
        } else {
            glow((average / 50.0_f64).min(1.0).powf(0.8))
        };
        let is_shown = (first..last).contains(&n);
        let gone = if is_shown { 0.0 } else { 0.55 };
        vec![(mix(color, PANEL, gone), tall * 0.94)]
    };
    let all: Vec<Pile> = (0..).zip(slots).zip(&troubles).map(pile).collect();
    piles(buf, graph, &all, Stand::default());
    // The two ends of the time that the page shows.
    for x in [shown.x, shown.right() - 1] {
        let end = Rect {
            x,
            width: 1,
            ..graph
        };
        fill(buf, end, HIGH);
    }
    app.hit(graph, Hit::Strip);
}

/// Who ran in this time, and how much each of them used.
fn programs(app: &mut App, buf: &mut Buffer, panel: Rect, scene: &Scene, ran: &[Ran]) {
    let has_cursor = scene.axis.cursor.is_some();
    let lines: Vec<Line> = ran
        .iter()
        .map(|one| {
            let group = &app.model.groups[one.id];
            let key = Key::Group(group.name.to_string());
            let mut line = Line::new(Pick::Row(key), &group.name);
            line.group = Some(one.id);
            line.used = Some(one.used);
            let work = What::Cpu.of(&one.used);
            line.cpu = Some(if has_cursor {
                percent(work)
            } else {
                worked(work)
            });
            line.lanes = Lanes::Group(one.id);
            line
        })
        .collect();
    app.order = lines.iter().map(|line| line.pick.clone()).collect();
    let table = Table {
        title: "PROGRAMS",
        heads: &[],
        lines: &lines,
        least: 0,
        each: 1,
        is_stacked: false,
    };
    if lines.is_empty() {
        let text = if app.past.window.series.is_empty() {
            "One moment, the archive is reading.".into()
        } else {
            app.past
                .missing
                .or(kit::Topic::Usage, "No programs are known from this time.")
        };
        let grid = Grid::new(panel);
        bold(buf, grid.x, panel.y, grid.left, "PROGRAMS", HIGH);
        put(buf, grid.x, panel.y + 1, panel.width - 4, &text, TEXT);
        return;
    }
    let scene = scene.narrow(Places::new(panel, 0).graph());
    table::list(app, buf, panel, &table, &scene);
}

/// Everything, or only problems. Returns where the buttons end.
fn filters(app: &mut App, buf: &mut Buffer, x: u16, y: u16) -> u16 {
    let only = app.past.only_problems;
    let mut x = x;
    for (text, is_on, problems) in [
        ("everything", !only, false),
        ("o  only problems", only, true),
    ] {
        let spot = button(buf, x, y, text, is_on);
        app.hit(spot, Hit::Problems(problems));
        x = spot.right();
    }
    x
}

/// The entry at the cursor, or the last one before it.
pub fn entry_at_cursor(past: &Past) -> Option<usize> {
    let time = past.cursor?;
    let later = past.trail().take_while(|entry| entry.time > time).count();
    let last = past.trail().count().checked_sub(1)?;
    Some(later.min(last))
}

/// Events and log lines, newest first, around the cursor or from the end of the time.
fn trail(app: &mut App, buf: &mut Buffer, panel: Rect, title: &str) {
    if panel.height < 2 {
        return;
    }
    let pad = pad(panel);
    let (x, end) = (panel.x + pad, panel.right() - pad);
    let after = bold(buf, x, panel.y, 20, title, HIGH);
    let after = filters(app, buf, after + 2, panel.y);
    let number = app.past.trail().count();
    let text = format!("newest first, {}", count(number, "line", "lines"));
    if after + 2 + width(&text) <= end {
        right(buf, end, panel.y, &text, DIM);
    }
    // Air under the buttons, where there is some.
    let air = u16::from(panel.height >= 20);
    let area = Rect {
        y: panel.y + 1 + air,
        height: panel.height - 1 - air,
        ..panel
    };
    app.hit(area, Hit::Trail);
    if number == 0 {
        nothing(app, buf, area, x, end);
        return;
    }
    let fits = usize::from(area.height);
    let at = match app.picked {
        Some(Pick::Event(at)) => Some(at.min(number - 1)),
        _ => entry_at_cursor(&app.past),
    };
    let middle = at.map_or(0, |at| at.saturating_sub(fits / 2)) as isize;
    let last = number.saturating_sub(fits) as isize;
    let first = (middle + app.scrolled).clamp(0, last);
    app.scrolled = first - middle;
    let shown: Vec<kit::Entry> = {
        let from = app.past.trail().skip(first as usize);
        from.take(fits).cloned().collect()
    };
    let range = app.past.to - app.past.from;
    let time = |entry: &kit::Entry| moment(entry.time, range);
    let long = shown.iter().map(|entry| width(&time(entry))).max();
    let source = x + long.unwrap_or(0) + 2;
    let words = source + if panel.width >= 100 { 16 } else { 12 };
    for (n, entry) in shown.iter().enumerate() {
        let line = Rect {
            y: area.y + n as u16,
            height: 1,
            ..area
        };
        let row = first as usize + n;
        let is_on = at == Some(row);
        if is_on {
            ground(buf, line, LIT);
        }
        let y = line.y;
        put(buf, x, y, 18, &time(entry), if is_on { HIGH } else { DIM });
        // What the machine did stands out from what programs wrote.
        let tone = if entry.is_event { TEXT } else { DIM };
        put(buf, source, y, words - source - 1, &entry.source, tone);
        let color = match entry.trouble {
            Trouble::None if is_on => HIGH,
            Trouble::None if !entry.is_event => DIM,
            how => trouble(how),
        };
        let mut from = words;
        if entry.trouble != Trouble::None {
            dot(buf, from, y, "●", color);
            from += 2;
        }
        let times = if entry.times > 1 {
            format!("  {} times", entry.times)
        } else {
            String::new()
        };
        let room = end.saturating_sub(from + width(&times));
        let next = put(buf, from, y, room, &entry.text, color);
        put(buf, next, y, width(&times), &times, TEXT);
        app.hit(line, Hit::Pick(Pick::Event(row)));
    }
}

/// Why the list is empty, and where the last event was.
fn nothing(app: &App, buf: &mut Buffer, area: Rect, x: u16, end: u16) {
    let past = &app.past;
    let is_limited = past.only_problems || !past.filter.is_empty();
    let text = if is_limited {
        "Nothing like that in this time."
    } else {
        "Nothing was written in this time."
    };
    let room = end.saturating_sub(x);
    put(buf, x, area.y, room, text, TEXT);
    let times = past.whole.events.iter().map(|event| event.time);
    let before = times.filter(|time| *time < past.from).max();
    if let Some(time) = before.filter(|_| !is_limited && area.height > 1) {
        let when = moment(time, 2 * kit::clock::DAY);
        let text = format!("The last event before it was on {when}. The key e goes there.");
        put(buf, x, area.y + 1, room, &text, DIM);
    }
}
