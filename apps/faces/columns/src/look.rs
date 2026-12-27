//! A close look at one program or one process: the same columns, and only this one has a voice in them.

use std::collections::HashSet;
use std::rc::Rc;

use kit::clock::DAY;
use kit::rows::{Key, Row, Rows, View};
use kit::{LogLine, ProcessDetails, Trouble, Usage};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::graph;
use crate::grid::{Column, Grid, TALL, What, share};
use crate::head::{self, Corner, Fact, pair};
use crate::lists;
use crate::model::{self, CPU, Gid, MEMORY, Use};
use crate::paint::*;
use crate::processes;
use crate::records::Ran;
use crate::scene::Scene;
use crate::table::{Full, Line, Measure, Table, Words, spread};
use crate::words::{
    bytes, count, long, moment, percent, short, split_bytes, to_minutes, width, worked, wrap,
};

pub struct Look {
    pub key: Key,
    pub group: Gid,
    /// What only the system knows about the only process, with its PID.
    pub details: Option<(u32, ProcessDetails)>,
    /// The last lines that its service wrote, newest first.
    pub log: Vec<LogLine>,
}

impl Look {
    pub fn new(key: Key, group: Gid) -> Self {
        Self {
            key,
            group,
            details: None,
            log: Vec::new(),
        }
    }
}

struct Subject {
    name: String,
    group: Gid,
    pids: Vec<u32>,
    /// None for a whole group.
    pid: Option<u32>,
}

impl Subject {
    fn used(&self, column: &model::Column) -> Use {
        match self.pid {
            Some(pid) => column.process(pid),
            None => column.group(self.group),
        }
    }
}

fn subject(app: &App) -> Option<Subject> {
    let look = app.look.as_ref()?;
    let (name, pids, pid) = match &look.key {
        Key::Group(name) => {
            let program = app.model.program(look.group);
            let pids = program.map_or(Vec::new(), |one| one.pids.clone());
            (name.clone(), pids, None)
        }
        Key::Process(pid) => {
            let process = app.model.known(*pid)?;
            (process.name.clone(), vec![*pid], Some(*pid))
        }
    };
    Some(Subject {
        name,
        group: look.group,
        pids,
        pid,
    })
}

/// A word and what it says. A long text goes on in the next lines, without its word.
type Known = (String, String);

/// Something that happened to it, and leads to its time.
struct Event {
    time: i64,
    text: String,
    trouble: Trouble,
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let Some(who) = subject(app) else {
        // It ended so long ago that nothing is left of it.
        app.look = None;
        return;
    };
    let grid = Grid::new(area, app.is_turned);
    let scene = Scene::live(&app.model, app.cursor, grid.lane());
    app.column = scene.step as i64;
    let rows = members(app, &who);
    let room = grid.right() - grid.columns[0].x;
    // A long list of processes needs that room itself.
    let has_room = area.height >= TALL && rows.len() < 16;
    let longer = if has_room {
        longer_past(app, &who, grid.lane())
    } else {
        None
    };
    let known = known(app, &who, room, longer.is_none());
    let events = events(app, &who);
    let log = app.look.as_ref().map_or(0, |look| look.log.len()) as u16;

    // The graphs get what the words leave.
    let is_large = area.height >= 32;
    let figures = if is_large { 3 } else { 1 };
    let members = (rows.len() as u16 + 1).min(area.height * 2 / 5);
    let about = (known.len() as u16 + 1).min(area.height / 3);
    let fixed = 1 + figures + 1 + about + if rows.is_empty() { 0 } else { members };
    let left = area.height.saturating_sub(fixed);
    let words = (events.len().max(1) as u16 + 1).min(area.height / 7) + log.min(area.height / 5);
    let mut graph = left.saturating_sub(words).clamp(4, area.height / 3);
    let mut members = members;
    let mut past_rows = 0;
    let lists = open_lists(app);
    if area.height >= TALL {
        // The words get what they need, and the graphs share all the rest.
        let lines = lists.iter().map(|list| list.2.len() + 1).sum::<usize>();
        let lines =
            lines + events.len().max(1) + 1 + if log > 0 { usize::from(log) + 1 } else { 0 };
        let lines = lines.min(usize::from(area.height / 3)) as u16;
        let room = area.height.saturating_sub(fixed + lines);
        let higher = (rows.len().min(20) as u16 * 2).min(room / 4);
        if higher > 0 && rows.len() as u16 + 1 == members {
            members += higher;
        }
        let room = area.height.saturating_sub(fixed + lines + higher);
        past_rows = if longer.is_some() { room * 2 / 5 } else { 0 };
        graph = (room - past_rows).max(4);
    }

    let top = area.y + 1;
    let mut y = top + figures + graph + 1;
    grid.rules(buf, area.y, y);
    head::top(app, buf, &grid, area.y, "");
    let color = app.model.groups[who.group].hue;
    dot(buf, area.x, area.y, "▌", hue(color));
    bold(buf, grid.x, area.y, grid.names, &who.name, name(color));
    corner(
        app,
        buf,
        Rect::new(grid.x, top, grid.names, y - top),
        &who,
        &scene,
    );
    for column in &grid.columns {
        numbers(app, buf, column, top, is_large, &scene, &who);
        if column.is_wide() {
            let place = (top + figures, graph);
            graphs(app, buf, column, place, &scene, &who);
        }
    }
    let part = |y: u16, height: u16| Rect {
        y,
        height: height.min(area.bottom().saturating_sub(y)),
        ..area
    };
    if rows.is_empty() {
        app.scroll(Vec::new(), 1);
    } else {
        let place = part(y, members);
        processes_part(app, buf, &grid, place, &scene, &rows, who.pid.is_some());
        y = place.bottom();
    }
    if let Some((scene, ran)) = longer {
        let place = part(y, past_rows);
        longer_graphs(app, buf, &grid, place, &scene, &ran, &who);
        y = place.bottom();
    }
    let place = part(y, about);
    title(buf, place, &grid, "ABOUT IT", "");
    for ((word, text), y) in known.iter().zip(place.y + 1..place.bottom()) {
        put(buf, grid.x, y, grid.names, word, DIM);
        put(buf, grid.columns[0].x, y, room, text, TEXT);
    }
    y = place.bottom();
    let mut wants = vec![events.len().max(1) + 1];
    wants.extend(lists.iter().map(|list| list.2.len() + 1));
    if log > 0 {
        wants.push(usize::from(log) + 1);
    }
    let rest = area.bottom().saturating_sub(y);
    let mut shares = share(rest, &wants);
    // The last part has all rows that are left.
    let left = rest - shares.iter().sum::<u16>();
    if let Some(last) = shares.last_mut() {
        *last += left;
    }
    happened(app, buf, &grid, part(y, shares[0]), &events);
    y += shares[0];
    for ((word, note, lines), rows) in lists.iter().zip(&shares[1..]) {
        let place = part(y, *rows);
        if *rows < 2 {
            break;
        }
        title(buf, place, &grid, word, note);
        for ((word, text), y) in lines.iter().zip(place.y + 1..place.bottom()) {
            put(buf, grid.x, y, grid.names, word, DIM);
            put(buf, grid.columns[0].x, y, room, text, TEXT);
        }
        y = place.bottom();
    }
    if log > 0 {
        its_log(app, buf, &grid, part(y, area.bottom().saturating_sub(y)));
    }
}

/// What was recorded in the time that History shows, when it has something of this program.
fn longer_past(app: &mut App, who: &Subject, lane: u16) -> Option<Longer> {
    if !app.has_agent() {
        return None;
    }
    app.past.need(lane.into());
    let (scene, ran) = app.records.scene(&mut app.model, &app.past, lane);
    let is_there =
        |column: &Rc<model::Column>| column.group(who.group).iter().any(|used| *used > 0.0);
    let is_reading = app.past.window.series.is_empty() && app.past.failure.is_none();
    (is_reading || scene.columns.iter().any(is_there)).then_some((scene, ran))
}

/// The same columns over a longer time, for the whole program: the archive does not know processes.
fn longer_graphs(
    app: &mut App,
    buf: &mut Buffer,
    grid: &Grid,
    area: Rect,
    scene: &Scene,
    ran: &[Ran],
    who: &Subject,
) {
    if area.height < 5 {
        return;
    }
    grid.head(buf, area.y, HEAD);
    grid.rules(buf, area.y, area.bottom());
    let past = &app.past;
    let time = long(past.to - past.from).to_uppercase();
    bold(buf, grid.x, area.y, grid.names, &format!("IN {time}"), HIGH);
    let mut corner = Corner::new(Rect::new(grid.x, area.y + 1, grid.names, area.height - 1));
    corner.say(buf, &past.title(), TEXT, false);
    let group = &app.model.groups[who.group];
    let own = group.hue;
    if who.pid.is_some() {
        corner.say(buf, &format!("all of {}", group.name), TEXT, false);
    }
    corner.air();
    if let Some(y) = corner.row() {
        let spot = button(buf, grid.x, y, "6  History", false);
        app.hit(spot, Hit::Key(KeyCode::Char('6')));
    }
    let color = if own.is_some() { hue(own) } else { PLAIN };
    let used = ran.iter().find(|one| one.id == who.group);
    let used = used.map(|one| one.used).filter(|_| scene.cursor.is_none());
    for column in grid.columns.iter().filter(|one| one.is_wide()) {
        let place = (area.y + 1, area.height - 2);
        graph::own(buf, scene, column, place, |one| one.group(who.group), color);
        nothing(buf, scene, column, place.0, |one| one.group(who.group));
        graph::times(buf, column.x, area.bottom() - 1, scene, None);
        if let Some(used) = &used {
            let (word, text) = match column.what {
                What::Cpu => ("processor time", worked(used[CPU])),
                What::Memory => ("on average", bytes(used[MEMORY])),
                what => ("in all", bytes(what.sum(used))),
            };
            pair(buf, (column.x, column.right()), area.y, word, &text, HIGH);
        }
        for at in 0..scene.width() {
            let spot = Rect::new(column.x + at, area.y + 1, 1, area.height - 1);
            app.hit(spot, Hit::Time(scene.time(at)));
        }
    }
}

/// Says that a graph of a drive or an adapter is empty because nothing went through.
fn nothing(
    buf: &mut Buffer,
    scene: &Scene,
    column: &Column,
    y: u16,
    of: impl Fn(&model::Column) -> Use,
) {
    let is_empty = scene.highest(|one| column.what.sum(&of(one))) <= 0.0;
    if is_empty && !column.what.has_lanes() {
        put(buf, column.x, y, column.lane, "nothing in this time", DIM);
    }
}

type Longer = (Rc<Scene>, Rc<[Ran]>);

/// A title, a note and rows.
type List = (&'static str, String, Vec<Known>);

/// Connections and open files of the process, as far as the system tells them.
fn open_lists(app: &App) -> Vec<List> {
    let look = app.look.as_ref().and_then(|look| look.details.as_ref());
    let Some((pid, details)) = look else {
        return Vec::new();
    };
    let of = format!("of process {pid}");
    let mut all: Vec<List> = Vec::new();
    if !details.connections.is_empty() {
        let lines = details.connections.iter();
        let lines = lines.map(|one| {
            let state = one.state.to_lowercase().replace('_', " ");
            let text = format!("{} to {}", one.local, one.remote);
            (format!("{} {state}", one.protocol), text)
        });
        all.push(("CONNECTIONS", of.clone(), lines.collect()));
    }
    if let Some(files) = details.files.as_ref().filter(|files| !files.is_empty()) {
        let lines = files.iter().map(|file| (String::new(), file.clone()));
        all.push(("OPEN FILES", of, lines.collect()));
    }
    all
}

/// The title of a part with words, whose rows have only one rule.
fn title(buf: &mut Buffer, area: Rect, grid: &Grid, text: &str, note: &str) {
    if area.height == 0 {
        return;
    }
    fill(buf, area, GROUND);
    fill(buf, Rect { height: 1, ..area }, HEAD);
    bold(buf, grid.x, area.y, grid.names, text, HIGH);
    let x = grid.columns[0].x;
    put(buf, x, area.y, grid.right() - x, note, DIM);
    crate::grid::rule(buf, x - 2, area.y, area.bottom());
}

fn corner(app: &mut App, buf: &mut Buffer, area: Rect, who: &Subject, scene: &Scene) {
    let mut corner = Corner::new(area);
    if area.height >= 6 {
        let model = &app.model;
        if let Some(process) = who.pid.and_then(|pid| model.known(pid)) {
            let group = &model.groups[who.group];
            let text = format!("process {}", process.pid);
            corner.say(buf, &text, TEXT, false);
            if *group.name != *process.name {
                corner.say(buf, &format!("of {}", group.name), TEXT, false);
            }
            corner.say(buf, &format!("as {}", process.user), TEXT, false);
            let age = model.now.time / 1000 - process.started as i64;
            let text = if model.process(process.pid).is_some() {
                format!("runs for {}", short(age))
            } else {
                "ended".into()
            };
            corner.say(buf, &text, TEXT, false);
        } else {
            let kind = model.groups[who.group].kind.word();
            corner.say(buf, kind, TEXT, false);
            let text = match who.pids.len() {
                0 => "ended".into(),
                number => count(number, "process", "processes"),
            };
            corner.say(buf, &text, TEXT, false);
        }
        corner.air();
    }
    if scene.cursor.is_some() && corner.left() > 6 {
        head::cursor_note(app, buf, &mut corner, scene);
        return;
    }
    let mut keys = vec![("esc  back", KeyCode::Esc)];
    if who.pids.len() == 1 {
        keys.push(("x  end it", KeyCode::Char('x')));
    }
    if app.service_of(who.group).is_some() {
        keys.push(("r  restart it", KeyCode::Char('r')));
    }
    for (text, code) in keys {
        if let Some(y) = corner.row() {
            let spot = button(buf, area.x, y, text, false);
            app.hit(spot, Hit::Key(code));
        }
    }
}

/// Its number and what explains it.
fn numbers(
    app: &App,
    buf: &mut Buffer,
    column: &Column,
    y: u16,
    is_large: bool,
    scene: &Scene,
    who: &Subject,
) {
    let what = column.what;
    let here = who.used(&scene.here);
    let highest = |field: usize| scene.highest(|column| who.used(column)[field]);
    let known = scene.columns.iter().filter(|column| column.is_known);
    let mean = |field: usize| {
        let sum: f64 = known.clone().map(|column| who.used(column)[field]).sum();
        sum / known.clone().count().max(1) as f64
    };
    let fact = |word: &'static str, text: String| -> Fact { (word, text, HIGH) };
    if what == What::Network && !app.model.knows_network() {
        let text = wrap(
            "Only the agent knows this of a single program.",
            column.width,
        );
        for (y, line) in (y..y + if is_large { 3 } else { 1 }).zip(text) {
            put(buf, column.x, y, column.width, &line, DIM);
        }
        return;
    }
    let (number, unit, facts) = match what {
        What::Cpu => {
            let text = percent(here[CPU]);
            let number = text.trim_end_matches('%').to_owned();
            let facts = vec![
                fact("peak", percent(highest(CPU))),
                fact("mean", percent(mean(CPU))),
                fact("of a core", percent(here[CPU] * app.model.cores as f64)),
            ];
            (number, "%".to_owned(), facts)
        }
        What::Memory => {
            let (number, unit) = split_bytes(here[MEMORY]);
            let part = here[MEMORY] / app.model.memory_total() * 100.0;
            let facts = vec![
                fact("peak", bytes(highest(MEMORY))),
                fact("mean", bytes(mean(MEMORY))),
                fact("of all", percent(part)),
            ];
            (number, unit.to_owned(), facts)
        }
        _ => {
            let (number, unit) = split_bytes(what.sum(&here));
            let fields = what.fields().iter().zip(what.words());
            let mut facts: Vec<Fact> = fields
                .map(|(field, word)| fact(word, format!("{}/s", bytes(here[*field]))))
                .collect();
            let most = scene.highest(|column| what.sum(&who.used(column)));
            facts.push(fact("peak", format!("{}/s", bytes(most))));
            (number, format!("{unit}/s"), facts)
        }
    };
    let end = column.right();
    if !column.is_wide() || !is_large {
        let text = format!("{number}{unit}");
        let after = bold(buf, column.x, y, column.width, &text, HIGH) + 2;
        if is_large {
            for (y, (word, text, color)) in (y + 1..).zip(&facts) {
                pair(buf, (column.x, end), y, word, text, *color);
            }
        } else if let Some((word, text, _)) = facts.first()
            && after + width(word) + width(text) < end
        {
            let x = put(buf, after, y, 12, word, DIM) + 1;
            put(buf, x, y, 10, text, TEXT);
        }
        return;
    }
    let after = figures(buf, column.x, y, &number, HIGH);
    let after = bold(buf, after + 1, y + 2, 4, &unit, TEXT);
    let from = (after + 2).max(end.saturating_sub(17));
    for (y, (word, text, color)) in (y..y + 3).zip(&facts) {
        pair(buf, (from, end), y, word, text, *color);
    }
}

fn graphs(
    app: &mut App,
    buf: &mut Buffer,
    column: &Column,
    (y, rows): (u16, u16),
    scene: &Scene,
    who: &Subject,
) {
    let is_known = column.what != What::Network || app.model.knows_network();
    if is_known {
        // Alone, a program needs a color, also when it has none of its own.
        let own = app.model.groups[who.group].hue;
        let color = if own.is_some() { hue(own) } else { PLAIN };
        graph::own(buf, scene, column, (y, rows), |one| who.used(one), color);
        nothing(buf, scene, column, y, |one| who.used(one));
        graph::glow(buf, scene, column.x, y, y + rows);
    }
    let flag = head::cursor_text(app, scene);
    graph::times(buf, column.x, y + rows, scene, flag.as_deref());
    let area = Rect::new(column.x, y, column.lane, rows + 1);
    app.hit(area, Hit::Live(scene.from, scene.step as i64));
}

/// The processes of a program as a tree, or the others that belong to the same one.
fn members(app: &App, who: &Subject) -> Vec<Row> {
    let program = app.model.program(who.group);
    let pids = program.map_or(&[][..], |one| &one.pids);
    if who.pid.is_none() && pids.len() < 2 {
        return Vec::new();
    }
    let mut rows = Rows::default();
    rows.view = if who.pid.is_none() {
        View::Tree
    } else {
        View::List
    };
    rows.sort = app.rows.sort;
    processes::list(app, &rows, |process| {
        Some(process.pid) != who.pid && pids.contains(&process.pid)
    })
}

fn processes_part(
    app: &mut App,
    buf: &mut Buffer,
    grid: &Grid,
    area: Rect,
    scene: &Scene,
    rows: &[Row],
    is_beside: bool,
) {
    if area.height < 2 {
        app.scroll(Vec::new(), 1);
        return;
    }
    grid.rules(buf, area.y, area.bottom());

    let mut lines: Vec<Line> = rows
        .iter()
        .map(|row| {
            let mut line = processes::line(app, row, &scene.here);
            if let Key::Process(pid) = row.key {
                line.note = pid.to_string();
            }
            line.below = line.cells.pop().unwrap_or_default();
            // They are all shown here, so there is nothing to open.
            line.arrow = None;
            line
        })
        .collect();
    spread(&mut lines, area.height - 1, 3);
    let words = Words::new(grid, grid.names, &[]);
    let table = Table {
        grid,
        words: &words,
        scene,
        full: Full::new(scene),
        measure: Measure::Rate,
        has_peaks: lines.iter().any(|line| line.rows > 1),
    };
    let title = if is_beside {
        count(rows.len(), "OTHER OF IT", "OTHERS OF IT")
    } else {
        count(rows.len(), "PROCESS", "PROCESSES")
    };
    table.head(app, buf, area.y, &title);
    table.rows(app, buf, area.y + 1, area.height - 1, &lines);
    for column in grid.columns.iter().filter(|one| one.is_wide()) {
        if column.what.has_lanes() {
            graph::glow(buf, scene, column.x, area.y + 1, area.bottom());
        }
    }
}

fn happened(app: &mut App, buf: &mut Buffer, grid: &Grid, area: Rect, events: &[Event]) {
    if area.height < 2 {
        return;
    }
    let note = if app.has_agent() {
        "in the last 24 hours, a click shows that time"
    } else {
        "without the agent nobody writes it down"
    };
    title(buf, area, grid, "WHAT HAPPENED", note);
    let x = grid.columns[0].x;
    let room = grid.right() - x;
    if events.is_empty() {
        let text = if app.has_agent() {
            "nothing"
        } else {
            "not known"
        };
        put(buf, x, area.y + 1, room, text, DIM);
    }
    for (event, y) in events.iter().zip(area.y + 1..area.bottom()) {
        put(buf, grid.x, y, grid.names, &to_minutes(event.time), DIM);
        put(buf, x, y, room, &event.text, trouble(event.trouble));
        app.hit(
            Rect {
                y,
                height: 1,
                ..area
            },
            Hit::Time(event.time),
        );
    }
}

/// The last lines that its service wrote.
fn its_log(app: &App, buf: &mut Buffer, grid: &Grid, area: Rect) {
    let Some(look) = &app.look else { return };
    if area.height < 2 {
        return;
    }
    title(buf, area, grid, "ITS LOG", "newest first");
    let x = grid.columns[0].x;
    for (line, y) in look.log.iter().zip(area.y + 1..area.bottom()) {
        let time = moment(line.time, 2 * DAY);
        put(buf, grid.x, y, grid.names, &time, DIM);
        let color = trouble(Trouble::of(&line.severity));
        put(buf, x, y, grid.right() - x, &line.message, color);
    }
}

/// All that is known about it, in words.
fn known(app: &App, who: &Subject, room: u16, has_hours: bool) -> Vec<Known> {
    let model = &app.model;
    let mut all: Vec<Known> = Vec::new();
    let mut say = |word: &str, text: &str, rows: usize| {
        for (n, line) in wrap(text, room).into_iter().take(rows).enumerate() {
            let word = if n == 0 { word.into() } else { String::new() };
            all.push((word, line));
        }
    };
    let look = app.look.as_ref().and_then(|look| look.details.as_ref());
    // The largest process speaks for its group.
    let size = |pid: &u32| model.process(*pid).map_or(0, |one| one.memory);
    let largest = || who.pids.iter().copied().max_by_key(size);
    let main = who.pid.or_else(largest);
    let details = look.filter(|one| Some(one.0) == main).map(|one| &one.1);
    if let Some(process) = main.and_then(|pid| model.known(pid)) {
        let is_only = who.pid.is_some() || who.pids.len() < 2;
        let word = if is_only { "command" } else { "main command" };
        say(word, &process.command, 3);
        let mut parents = Vec::new();
        let mut at = process.parent;
        while let Some(parent) = at.and_then(|pid| model.known(pid)) {
            parents.push(parent.name.as_str());
            at = parent.parent.filter(|_| parents.len() < 8);
        }
        parents.reverse();
        if !parents.is_empty() {
            say("started by", &parents.join(" › "), 2);
        }
    }
    if let Some(service) = app.service_of(who.group) {
        let state = lists::state_since(service, model.now.time / 1000);
        let text = [Some(service.description.clone()), state];
        let text: Vec<String> = text
            .into_iter()
            .flatten()
            .filter(|text| !text.is_empty())
            .collect();
        say("service", &text.join(", "), 2);
    }
    if let Some(details) = details {
        if let Some(directory) = &details.directory {
            say("works in", directory, 2);
        }
        let connections = details.connections.len();
        let open = [
            details
                .threads
                .map(|number| count(number as usize, "thread", "threads")),
            details
                .files
                .as_ref()
                .map(|files| count(files.len(), "open file", "open files")),
            (connections > 0).then(|| count(connections, "connection", "connections")),
        ];
        let open: Vec<String> = open.into_iter().flatten().collect();
        if !open.is_empty() {
            say("has", &open.join(", "), 2);
        }
    }
    let ports = model.now.ports.iter();
    let ports = ports.filter(|port| port.pid.is_some_and(|pid| who.pids.contains(&pid)));
    let mut ports: Vec<u16> = ports.map(|port| port.port).collect();
    ports.sort_unstable();
    ports.dedup();
    if !ports.is_empty() {
        let list: Vec<String> = ports.iter().map(u16::to_string).collect();
        let word = if list.len() > 1 { "ports" } else { "port" };
        say("listens on", &format!("{word} {}", list.join(", ")), 2);
    }
    if let Some(text) = last_hours(app, who).filter(|_| has_hours) {
        say("last 24 hours", &text, 2);
    }
    all
}

/// What it used in the last 24 hours, by the names of its processes.
fn last_hours(app: &App, who: &Subject) -> Option<String> {
    let pids = who.pids.iter();
    let names: HashSet<&str> = pids
        .filter_map(|pid| app.model.known(*pid))
        .map(|process| process.name.as_str())
        .collect();
    let all = app.extra().usage.iter();
    let usage: Vec<&Usage> = all
        .filter(|usage| names.contains(usage.name.as_str()))
        .collect();
    if usage.is_empty() {
        return None;
    }
    let sum = |of: fn(&Usage) -> u64| usage.iter().map(|usage| of(usage)).sum::<u64>();
    let cpu = short(sum(|usage| usage.cpu_ms) as i64 / 1000);
    let mut parts = vec![format!("{cpu} of processor time")];
    for (sum, word) in [
        (sum(|usage| usage.read_bytes), "read"),
        (sum(|usage| usage.written_bytes), "written"),
        (sum(|usage| usage.down_bytes), "down"),
        (sum(|usage| usage.up_bytes), "up"),
    ] {
        if sum > 0 {
            parts.push(format!("{} {word}", bytes(sum as f64)));
        }
    }
    Some(parts.join(", "))
}

/// What was recorded about it in the last 24 hours.
fn events(app: &App, who: &Subject) -> Vec<Event> {
    let model = &app.model;
    let mut names: HashSet<&str> = [&*model.groups[who.group].name, &who.name].into();
    let processes = who.pids.iter().filter_map(|pid| model.known(*pid));
    names.extend(processes.map(|process| process.name.as_str()));
    // Very short names are words of other sentences.
    names.retain(|name| width(name) > 2);
    let is_about = |event: &&kit::Event| {
        names.contains(lists::unit(&event.subject))
            || event.message.split(' ').any(|word| names.contains(word))
    };
    let events = app.extra().events.iter().filter(is_about);
    events
        .map(|event| Event {
            time: event.time,
            text: event.sentence(),
            trouble: event.trouble(),
        })
        .collect()
}
