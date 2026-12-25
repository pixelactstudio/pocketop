//! A close look at one group or one process: lines with only its own work, all that is known about it, and
//! its processes.

use std::borrow::Cow;
use std::collections::HashSet;

use kit::clock::DAY;
use kit::rows::{Key, Row, Rows, View};
use kit::{LogLine, ProcessDetails, Trouble, Usage};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::lists;
use crate::model::{CPU, Column, DOWN, Field, Gid, MEMORY, READ, UP, WRITE};
use crate::paint::*;
use crate::pair::{self, Whose};
use crate::parts::{End, amount, ends, round_up, rule, say, scale};
use crate::plot::{self, Line, height};
use crate::processes::{self, HEADS};
use crate::scene::{Cols, Scene};
use crate::table::{self, Item, Table};
use crate::words::{bytes, count, moment, short, to_minutes, to_seconds, width, wrap};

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

/// The line under the head: who this is.
pub fn title(app: &mut App, buf: &mut Buffer, row: Rect) {
    let back = button(buf, row.right() - 10, row.y, "esc back", false);
    app.hit(back, Hit::Back);
    let Some(who) = subject(app) else { return };
    let model = &app.model;
    let group = &model.groups[who.group];
    let room = |x: u16| back.x.saturating_sub(x + 1);
    sign(buf, row.x, row.y, "●", hue(group.hue));
    let x = row.x + 2;
    let x = bold(buf, x, row.y, 50.min(room(x)), &who.name, name(group.hue)) + 2;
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
        None if who.pids.is_empty() => format!("{}, ended", group.kind.word()),
        None => {
            let number = count(who.pids.len(), "process", "processes");
            format!("{}, {number}", group.kind.word())
        }
    };
    put(buf, x, row.y, room(x), &text, TEXT);
}

/// Something that happened to it, and leads to its time.
struct Event {
    time: i64,
    text: String,
    trouble: Trouble,
}

/// How a page divides its height.
struct Plan {
    /// Of processor, memory, disk and network, without their ruled lines.
    rows: [u16; 4],
    words: u16,
}

impl Plan {
    fn new(room: u16, list: u16, words: u16) -> Self {
        let is_small = room < 30;
        let list = (list + 1).min(room / 4).max(2);
        let words = if is_small { 0 } else { words.min(room * 2 / 5) };
        let left = room.saturating_sub(list + words + 4).max(8);
        // Disk and network have two halves. The processor gets what is left over.
        let flow = (left / 5 / 2 * 2).clamp(2, 6);
        let memory = (left / 4).max(2);
        Self {
            rows: [
                left.saturating_sub(flow * 2 + memory).max(2),
                memory,
                flow,
                flow,
            ],
            words,
        }
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let Some(who) = subject(app) else {
        // It ended so long ago that nothing is left of it.
        app.look = None;
        return;
    };
    let cols = Cols::new(body);
    let list = beside(app, &who);
    let events = events(app, &who);
    let log = app
        .look
        .as_ref()
        .map_or(Vec::new(), |look| look.log.clone());
    // What it is, what happened, and what it wrote: beside each other on a wide screen.
    let across = if body.width >= 150 {
        2 + u16::from(!log.is_empty())
    } else {
        1
    };
    let gap = 3;
    let each = (cols.end - cols.x + gap) / across - gap;
    let known = facts(app, &who, each.saturating_sub(15));
    let least = [
        known.len() as u16,
        events.len().clamp(1, 6) as u16,
        (log.len() as u16).min(8),
    ];
    let words = if across > 1 {
        least.iter().max().map_or(0, |most| (*most).max(9)) + 1
    } else {
        least
            .iter()
            .filter(|rows| **rows > 0)
            .map(|rows| rows + 1)
            .sum()
    };
    let plan = Plan::new(body.height, list.len() as u16, words);
    let flag = app.cursor.map(to_seconds);
    let mut y = body.y;
    let whose = who.pid.map_or_else(
        || Whose::Program(who.group, who.pids.clone()),
        Whose::Process,
    );
    for (field, rows) in [CPU, MEMORY].into_iter().zip(plan.rows) {
        let area = Rect {
            y,
            height: rows + 1,
            ..body
        };
        let times = (field == CPU).then_some(flag.as_deref());
        pair::graph(app, buf, area, &whose, field, times);
        y = area.bottom();
    }
    let scene = Scene::live(&app.model, app.cursor, cols.width);
    app.column = scene.axis.step as i64;
    for (title, fields, words, rows) in [
        ("DISK", [READ, WRITE], ["read", "written"], plan.rows[2]),
        ("NETWORK", [DOWN, UP], ["down", "up"], plan.rows[3]),
    ] {
        // Without the agent there is only a sentence.
        let is_known = title == "DISK" || app.model.knows_network();
        let rows = if is_known { rows } else { rows.min(1) };
        flow(app, buf, cols, y, rows, &scene, &who, title, fields, words);
        y += rows + 1;
    }
    let mut spot = Rect::new(cols.x, y, each, plan.words);
    let mut turn = |rows: u16| {
        let here = spot;
        if across > 1 {
            spot.x += each + gap;
        } else {
            spot.y += (rows + 1).min(spot.height);
            spot.height = spot.height.saturating_sub(rows + 1);
        }
        here
    };
    if plan.words > 0 {
        about(buf, turn(least[0]), &known);
        happened(app, buf, turn(least[1]), &events);
        if !log.is_empty() {
            wrote(buf, turn(least[2]), &log);
        }
    }
    let area = Rect {
        y: y + plan.words,
        height: body.bottom().saturating_sub(y + plan.words),
        ..body
    };
    if area.height < 2 || list.is_empty() {
        app.scroll(Vec::new(), 1);
        return;
    }
    let items: Vec<Item> = list.iter().map(|row| processes::item(app, row)).collect();
    let table = Table {
        title: if who.pid.is_some() {
            "BESIDE IT"
        } else {
            "PROCESSES"
        },
        heads: &HEADS,
        items: &items,
        least: match body.width {
            160.. => 70,
            125.. => 10,
            96.. => 8,
            _ => 0,
        },
    };
    table::live(app, buf, area, &table, 1);
}

/// Disk or network of only this one, on a scale of its own.
#[expect(clippy::too_many_arguments)]
fn flow(
    app: &mut App,
    buf: &mut Buffer,
    cols: Cols,
    y: u16,
    rows: u16,
    scene: &Scene,
    who: &Subject,
    title: &str,
    fields: [Field; 2],
    words: [&str; 2],
) {
    rule(buf, cols, y, title, Some(&scene.axis), false);
    let graph = cols.chart(y + 1, rows);
    if fields[0] == DOWN && !app.model.knows_network() {
        let text = "Only the agent knows how much of the network one program uses.";
        put(buf, graph.x, graph.y, graph.width, text, DIM);
        return;
    }
    scene.axis.plate(buf, graph);
    let of = |column: &Column, field: Field| match who.pid {
        Some(pid) => column.process(pid)[field],
        None => column.group(who.group)[field],
    };
    let highest = fields.map(|field| scene.highest(|column| of(column, field)));
    let top = round_up(highest[0].max(highest[1]).max(16.0 * 1024.0));
    let half = (rows / 2).max(1);
    for (n, color) in (0..).zip([IN, OUT]) {
        let side = usize::from(n);
        let lane = Rect::new(graph.x, graph.y + n * half, graph.width, half);
        let part = |column: &Column| {
            column
                .is_known
                .then(|| height(of(column, fields[side]) / top))
        };
        plot::line(buf, lane, &Line::new(scene.trace(part), color));
        scale(buf, cols, lane, fields[side], top);
        let end = End {
            at: 1.0,
            color: Some(color),
            number: amount(fields[side], of(&scene.here, fields[side])),
            name: words[side].into(),
            tone: color,
            note: String::new(),
        };
        let spot = cols.ends(lane.y, half);
        ends(buf, Rect { height: 1, ..spot }, vec![end], 6);
        if half > 1 {
            let text = format!("highest {}", amount(fields[side], highest[side]));
            put(buf, spot.x + 9, spot.y + 1, spot.width - 9, &text, DIM);
        }
    }
    scene.axis.light(buf, graph);
    app.live_graph(graph, &scene.axis);
}

/// The ruled line over some words. Returns the place below it.
fn heading(buf: &mut Buffer, area: Rect, title: &str, note: &str) -> Rect {
    if area.height == 0 {
        return area;
    }
    let cols = Cols {
        x: area.x,
        chart: area.x,
        width: 0,
        ends: area.right(),
        end: area.right(),
    };
    let next = rule(buf, cols, area.y, title, None, false);
    say(buf, next, area.y, area.right(), note, DIM);
    Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    }
}

fn about(buf: &mut Buffer, area: Rect, known: &[(String, String)]) {
    let area = heading(buf, area, "ABOUT IT", "");
    for (y, (word, line)) in (area.top()..area.bottom()).zip(known) {
        put(buf, area.x, y, 14, word, DIM);
        put(buf, area.x + 15, y, area.width - 15, line, TEXT);
    }
}

fn happened(app: &mut App, buf: &mut Buffer, area: Rect, events: &[Event]) {
    let has_agent = app.has_agent();
    let note = if has_agent {
        "in the last 24 hours"
    } else {
        ""
    };
    let area = heading(buf, area, "WHAT HAPPENED", note);
    if area.height == 0 {
        return;
    }
    if events.is_empty() {
        let text = if has_agent {
            "Nothing."
        } else {
            "Without the agent nobody writes it down."
        };
        put(buf, area.x, area.y, area.width, text, DIM);
    }
    for (y, event) in (area.top()..area.bottom()).zip(events) {
        put(buf, area.x, y, 6, &to_minutes(event.time), DIM);
        let room = area.width.saturating_sub(7);
        put(
            buf,
            area.x + 7,
            y,
            room,
            &event.text,
            trouble(event.trouble),
        );
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        app.hit(line, Hit::Time(event.time));
    }
}

/// The last lines that the service wrote.
fn wrote(buf: &mut Buffer, area: Rect, log: &[LogLine]) {
    let area = heading(buf, area, "SYSTEM LOG", "newest first");
    for (y, line) in (area.top()..area.bottom()).zip(log) {
        put(buf, area.x, y, 13, &moment(line.time, 2 * DAY), DIM);
        let room = area.width.saturating_sub(14);
        let color = trouble(Trouble::of(&line.severity));
        put(buf, area.x + 14, y, room, &line.message, color);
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
