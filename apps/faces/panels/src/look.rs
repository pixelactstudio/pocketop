//! A close look at one group or one process: the same panels, with only its own work in them, all that
//! is known about it, and its processes.

use std::borrow::Cow;
use std::collections::HashSet;

use kit::clock::DAY;
use kit::rows::{Key, Row, Rows, View};
use kit::{LogLine, ProcessDetails, Trouble, Usage};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::grid::{Air, Grid, Stack, Want, columns};
use crate::layers::{self, What};
use crate::lists;
use crate::model::{Column, Gid, Use};
use crate::paint::*;
use crate::piles::{Pile, Stand, piles};
use crate::processes::{self, HEADS, room_for_heads};
use crate::resource::{large, scale};
use crate::scene::Scene;
use crate::table::{self, Line, Places, Table};
use crate::words::{
    bytes, count, moment, per_second, percent, short, split_bytes, to_minutes, width, wrap,
};

const MEGA: f64 = 1024.0 * 1024.0;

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
    fn of(&self, column: &Column) -> Use {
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
            (
                name.clone(),
                program.map_or(Vec::new(), |one| one.pids.clone()),
                None,
            )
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

/// The line under the pages: who this is.
pub fn title(app: &mut App, buf: &mut Buffer, row: Rect) {
    let end = row.right();
    let back = button(buf, end - 11, row.y, "esc  back", false);
    app.hit(back, Hit::Back);
    let Some(who) = subject(app) else { return };
    let model = &app.model;
    let group = &model.groups[who.group];
    let room = |x: u16| back.x.saturating_sub(x + 1);
    dot(buf, row.x, row.y, "▌", hue(group.hue));
    let x = bold(
        buf,
        row.x + 1,
        row.y,
        50.min(room(row.x + 1)),
        &who.name,
        name(group.hue),
    ) + 2;
    let text = match who.pid.and_then(|pid| model.known(pid)) {
        Some(process) => {
            let of = if *group.name == *process.name {
                String::new()
            } else {
                format!(" of {}", group.name)
            };
            let age = model.now.time / 1000 - process.started as i64;
            let runs = if model.process(process.pid).is_some() {
                format!("runs for {}", short(age))
            } else {
                "ended".into()
            };
            format!("process {}{of}, as {}, {runs}", process.pid, process.user)
        }
        None => processes::kind_of(app, who.group),
    };
    put(buf, x, row.y, room(x), &text, TEXT);
}

/// Something that happened to it, and leads to its time.
struct Event {
    time: i64,
    text: String,
    trouble: Trouble,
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
    let Some(who) = subject(app) else {
        // It ended so long ago that nothing is left of it.
        app.look = None;
        return;
    };
    let air = Air::new(body);
    let rows = beside(app, &who);
    let events = events(app, &who);
    let lines = app.look.as_ref().map_or(0, |look| look.log.len()) as u16;
    app.order.clear();
    let tall = body.height;
    if let Some([wide, _]) = columns(body) {
        // The list of processes stands below everything, as high as what is in it.
        let list = |each: u16| (rows.len() as u16).saturating_mul(each).saturating_add(2);
        let each = [3, 2].into_iter().find(|each| list(*each) <= tall / 3);
        let each = each.unwrap_or(1);
        let below = match rows.len() {
            0 => 0,
            _ => list(each).min(tall * 2 / 5) + air.around(),
        };
        // The graphs take the rest, but nobody needs them higher than this.
        let most = if lines > 0 { tall } else { 56 };
        let above = Rect {
            height: (tall - below).min(most),
            ..body
        };
        if below > 0 {
            let gap = 2 - air.around();
            let place = Rect {
                y: above.bottom() + gap,
                height: below - gap,
                ..body
            };
            let wants = [want(below - air.around(), 0, 0)];
            if let Some(panel) = Stack::new(place, air, &wants).next(buf) {
                processes_of(app, buf, panel, &who, &rows, each);
            }
        }
        // The processor and the memory lead. Everything else is told beside them.
        let narrow = columns(above).map_or(above, |two| two[1]);
        let grid = Grid::new(narrow);
        let known = facts(app, &who, grid.end - grid.x - 15);
        let wants = [want(tall / 8, 4, 0), want(tall / 10, 3, 0)];
        let mut stack = Stack::new(
            Rect {
                height: above.height,
                ..wide
            },
            air,
            &wants,
        );
        let own_grid = Grid::new(wide);
        let scene = Scene::live(&app.model, own_grid.width);
        for what in [What::Cpu, What::Memory] {
            if let Some(panel) = stack.next(buf) {
                own(app, buf, panel, own_grid, what, &scene, &who);
            }
        }
        let scene = Scene::live(&app.model, grid.width);
        let flow = |what: What| match highest(&who, what, &scene) > what.least() {
            true => want((tall / 6).max(4), 3, 0),
            false => want(4, 0, 0),
        };
        let open = open(app, &who);
        let rows_of = |lines: usize| match lines {
            0 => 0,
            lines => (lines as u16).saturating_add(1).min(tall / 5),
        };
        let wants = [
            want((known.len() as u16 + 1).min(tall / 4), 0, 0),
            flow(What::Disk),
            flow(What::Network),
            want(rows_of(open.len()), 0, 3),
            want(rows_of(events.len()).max(1), 0, 1),
            match lines {
                0 => want(0, 0, 2),
                _ if lines < tall / 4 => want(lines + 1, 0, 2),
                _ => want(4, 6, 2),
            },
        ];
        let mut stack = Stack::new(narrow, air, &wants);
        if let Some(panel) = stack.next(buf) {
            about(buf, panel, grid, &known);
        }
        for what in [What::Disk, What::Network] {
            if let Some(panel) = stack.next(buf) {
                own(app, buf, panel, grid, what, &scene, &who);
            }
        }
        if let Some(panel) = stack.next(buf) {
            bold(buf, grid.x, panel.y, 20, "OPEN NOW", HIGH);
            for (y, (word, line)) in (panel.y + 1..panel.bottom()).zip(&open) {
                put(buf, grid.x, y, 14, word, DIM);
                put(buf, grid.x + 15, y, grid.end - grid.x - 15, line, TEXT);
            }
        }
        if let Some(panel) = stack.next(buf) {
            happened(app, buf, panel, grid, &events);
        }
        if let Some(panel) = stack.next(buf) {
            log(app, buf, panel, grid);
        }
        return;
    }
    let grid = Grid::new(body);
    let known = facts(app, &who, grid.end - grid.x - 15);
    let list = |rows: usize, least: u16| match rows as u16 {
        0 => 0,
        rows => (rows + 1).min((tall / 5).max(least)),
    };
    let small = (tall / 10).max(2);
    let wants = [
        want((tall / 6).max(4), 3, 0),
        want(small, 1, 0),
        want(small, 1, 0),
        want(small, 1, 0),
        want(list(known.len(), 3), 0, 1),
        want(list(events.len(), 3), 0, 2),
        want(list(rows.len(), 4), 0, 3),
        want(if lines > 0 { 4 } else { 0 }, 2, 4),
    ];
    let mut stack = Stack::new(body, air, &wants);
    let scene = Scene::live(&app.model, grid.width);
    for what in [What::Cpu, What::Memory, What::Disk, What::Network] {
        if let Some(panel) = stack.next(buf) {
            own(app, buf, panel, grid, what, &scene, &who);
        }
    }
    if let Some(panel) = stack.next(buf) {
        about(buf, panel, grid, &known);
    }
    if let Some(panel) = stack.next(buf) {
        happened(app, buf, panel, grid, &events);
    }
    if let Some(panel) = stack.next(buf) {
        processes_of(app, buf, panel, &who, &rows, 1);
    }
    if let Some(panel) = stack.next(buf) {
        log(app, buf, panel, grid);
    }
}

/// What it used in all columns of a scene, where that is known.
fn used(who: &Subject, what: What, scene: &Scene) -> Vec<Option<f64>> {
    let columns = scene.columns.iter();
    let of = |column: &Column| what.of(&who.of(column));
    columns
        .map(|column| column.is_known.then(|| of(column)))
        .collect()
}

fn highest(who: &Subject, what: What, scene: &Scene) -> f64 {
    let all = used(who, what, scene).into_iter().flatten();
    all.fold(what.of(&who.of(&scene.here)), f64::max)
}

/// One resource, only for this one, on a scale of its own.
fn own(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    grid: Grid,
    what: What,
    scene: &Scene,
    who: &Subject,
) {
    let model = &app.model;
    bold(buf, grid.x, area.y, grid.left, what.title(), HIGH);
    if what == What::Network && !model.knows_network() {
        let text = "Only the agent knows how much of it one program uses.";
        let room = grid.end - grid.chart;
        for (y, line) in (area.y..area.bottom()).zip(wrap(text, room)) {
            put(buf, grid.chart, y, room, &line, DIM);
        }
        return;
    }
    let used = used(who, what, scene);
    let here = who.of(&scene.here);
    let amount = what.of(&here);
    let known = || used.iter().flatten().copied();
    let highest = highest(who, what, scene);
    let mean = known().sum::<f64>() / known().count().max(1) as f64;
    // A tiny amount must not look like a large one.
    let full = match what {
        What::Cpu => [1.0, 2.0, 5.0, 10.0, 25.0, 50.0]
            .into_iter()
            .find(|full| *full >= highest)
            .unwrap_or(100.0),
        What::Memory => layers::round_up(highest.max(16.0 * MEGA) * 1.1),
        _ => layers::round_up(highest.max(16.0 * 1024.0)),
    };
    let top = u16::from(area.height > 5 || what == What::Cpu);
    let graph = grid.graph(Rect {
        y: area.y + top,
        height: area.height - top,
        ..area
    });
    // The gray of all others would only look dull here, where nobody else is.
    let color = model.groups[who.group].hue.map_or(FULL, |hue| HUES[hue]);
    let all: Vec<Pile> = layers::plain(what, used.iter().copied(), full, color);
    let stand = Stand {
        fades: true,
        glows: true,
        ..Stand::default()
    };
    scene.axis.lines(buf, graph);
    piles(buf, graph, &all, stand);
    scale(buf, grid, graph, what, full);
    if top > 0 {
        scene.axis.times(buf, grid.chart, area.y, None);
    }

    let (number, unit) = match what {
        What::Cpu => {
            let text = percent(amount);
            (text.trim_end_matches('%').to_owned(), "%".to_owned())
        }
        What::Memory => {
            let (number, unit) = split_bytes(amount);
            (number, unit.into())
        }
        _ => {
            let (number, unit) = split_bytes(amount);
            (number, format!("{unit}/s"))
        }
    };
    let mut facts = vec![
        ("highest", what.amount(highest)),
        ("average", what.amount(mean)),
    ];
    match what {
        What::Cpu => facts.push(("of one core", percent(amount * model.cores as f64))),
        What::Memory => {
            let memory = model.now.memory.as_ref();
            let whole = memory.map_or(1.0, |memory| memory.total.max(1) as f64);
            facts.push(("of all", percent(amount / whole * 100.0)));
        }
        _ => {
            let words = if what == What::Disk {
                ["read", "written"]
            } else {
                ["down", "up"]
            };
            let ways = words.into_iter().zip(what.fields());
            facts.extend(ways.map(|(word, field)| (word, per_second(here[*field]))));
        }
    }
    large(buf, area, grid, &number, &unit);
    for (y, (word, value)) in (graph.y..graph.bottom()).zip(&facts) {
        said(buf, grid.right, grid.end, y, word, value, HIGH);
    }
    app.hit(graph, Hit::Live(scene.axis.from, scene.axis.step as i64));
}

fn processes_of(
    app: &mut App,
    buf: &mut Buffer,
    panel: Rect,
    who: &Subject,
    rows: &[Row],
    each: u16,
) {
    let lines: Vec<Line> = rows.iter().map(|row| processes::line(app, row)).collect();
    let least = room_for_heads(panel.width);
    let table = Table {
        title: if who.pid.is_some() {
            "BESIDE IT"
        } else {
            "PROCESSES"
        },
        heads: &HEADS,
        lines: &lines,
        least,
        each,
        is_stacked: false,
    };
    let scene = Scene::live(&app.model, Places::new(panel, least).graph());
    table::list(app, buf, panel, &table, &scene);
}

fn tone(how: Trouble) -> Rgb {
    if how == Trouble::None {
        TEXT
    } else {
        trouble(how)
    }
}

fn about(buf: &mut Buffer, area: Rect, grid: Grid, known: &[(String, String)]) {
    bold(buf, grid.x, area.y, 20, "ABOUT IT", HIGH);
    let text = grid.x + 15;
    for (y, (word, line)) in (area.y + 1..area.bottom()).zip(known) {
        put(buf, grid.x, y, 14, word, DIM);
        put(buf, text, y, grid.end.saturating_sub(text), line, TEXT);
    }
}

fn happened(app: &mut App, buf: &mut Buffer, area: Rect, grid: Grid, events: &[Event]) {
    let after = bold(buf, grid.x, area.y, 20, "WHAT HAPPENED", HIGH);
    let note = match (app.has_agent(), events.is_empty()) {
        (false, _) => "not known without the agent",
        (_, true) => "nothing in the last 24 hours",
        _ => "in the last 24 hours, a click shows it",
    };
    let room = grid.end.saturating_sub(after + 2);
    put(buf, after + 2, area.y, room, note, DIM);
    for (y, event) in (area.y + 1..area.bottom()).zip(events) {
        put(buf, grid.x, y, 6, &to_minutes(event.time), DIM);
        let text = grid.x + 7;
        let room = grid.end.saturating_sub(text);
        put(buf, text, y, room, &event.text, tone(event.trouble));
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        app.hit(line, Hit::Time(event.time));
    }
}

/// The last lines that the service wrote.
fn log(app: &App, buf: &mut Buffer, area: Rect, grid: Grid) {
    let Some(look) = &app.look else { return };
    let after = bold(buf, grid.x, area.y, 20, "SYSTEM LOG", HIGH);
    put(
        buf,
        after + 2,
        area.y,
        40,
        "what it wrote, newest first",
        DIM,
    );
    for (y, line) in (area.y + 1..area.bottom()).zip(&look.log) {
        let time = moment(line.time, 2 * DAY);
        put(buf, grid.x, y, 13, &time, DIM);
        let text = grid.x + 15;
        let room = grid.end.saturating_sub(text);
        let color = tone(Trouble::of(&line.severity));
        put(buf, text, y, room, &line.message, color);
    }
}

/// Words about it, each with what it says. A long one goes on in the next lines, without its word.
fn facts(app: &App, who: &Subject, room: u16) -> Vec<(String, String)> {
    let model = &app.model;
    let mut all: Vec<(String, String)> = Vec::new();
    let mut say = |word: &str, text: &str, rows: usize| {
        for (n, line) in wrap(text, room).into_iter().take(rows).enumerate() {
            let word = if n == 0 { word.into() } else { String::new() };
            all.push((word, line));
        }
    };
    let look = app.look.as_ref().and_then(|look| look.details.as_ref());
    // The largest process speaks for its group.
    let size = |pid: &u32| model.process(*pid).map_or(0, |one| one.memory);
    let main = who
        .pid
        .or_else(|| who.pids.iter().copied().max_by_key(size));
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
    let names: HashSet<&str> = who
        .pids
        .iter()
        .filter_map(|pid| model.known(*pid))
        .map(|process| process.name.as_str())
        .collect();
    let usage: Vec<&Usage> = app
        .extra()
        .usage
        .iter()
        .filter(|usage| names.contains(usage.name.as_str()))
        .collect();
    if !usage.is_empty() {
        let sum = |of: fn(&Usage) -> u64| usage.iter().map(|usage| of(usage)).sum::<u64>();
        let cpu = short(sum(|usage| usage.cpu_ms) as i64 / 1000);
        let mut parts = vec![format!("{cpu} of cpu time")];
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
        say("last 24 hours", &parts.join(", "), 2);
    }
    all
}

/// The connections and files that the only process has open, each kind with a word at its first one.
fn open(app: &App, who: &Subject) -> Vec<(&'static str, String)> {
    let look = app.look.as_ref().and_then(|look| look.details.as_ref());
    let Some((_, details)) = look.filter(|one| Some(one.0) == who.pid) else {
        return Vec::new();
    };
    let connections = details.connections.iter();
    let connections = connections.map(|one| format!("{} {}", one.remote, one.state.to_lowercase()));
    let files = details.files.iter().flatten().cloned();
    let with_word = |(n, line, word)| (if n == 0 { word } else { "" }, line);
    let connections = connections
        .enumerate()
        .map(|(n, line)| (n, line, "connected to"));
    let files = files.enumerate().map(|(n, line)| (n, line, "files"));
    connections.chain(files).map(with_word).collect()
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

/// The processes of a group, or the others that belong to the same one.
fn beside(app: &App, who: &Subject) -> Vec<Row> {
    let program = app.model.program(who.group);
    let pids: Cow<[u32]> = program.map_or(Cow::default(), |one| Cow::Borrowed(&one.pids));
    let mut rows = Rows::default();
    (rows.view, rows.sort) = (View::List, app.rows.sort);
    let is_beside = |pid: u32| Some(pid) != who.pid && pids.contains(&pid);
    processes::list(app, &rows, |process| is_beside(process.pid))
}
