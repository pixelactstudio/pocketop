//! One group or one process in the spotlight: its own work, all that is known about it, and its
//! processes.

use std::borrow::Cow;
use std::collections::HashSet;

use kit::clock::DAY;
use kit::rows::{Key, Row, Rows, View};
use kit::{LogLine, ProcessDetails, Trouble, Usage};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::land;
use crate::lists;
use crate::model::{CPU, Column, DOWN, Field, Gid, Kind, MEMORY, READ, UP, WRITE};
use crate::paint::*;
use crate::processes::{self, HEADS};
use crate::scene::Scene;
use crate::stage::{BESIDE, Head, fact, figure_rows, heading, mood, shelf, then};
use crate::table::{self, Focus, Item, Table};
use crate::words::{
    bytes, count, moment, per_second, percent, short, to_minutes, to_seconds, width, wrap,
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
    fn of(&self, column: &Column, field: Field) -> f64 {
        match self.pid {
            Some(pid) => column.process(pid)[field],
            None => column.group(self.group)[field],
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

/// Who this is, in one line.
fn who_words(app: &App, who: &Subject) -> String {
    let model = &app.model;
    let group = &model.groups[who.group];
    if let Some(process) = who.pid.and_then(|pid| model.known(pid)) {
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
        return format!("process {}{of}, as {}, {runs}", process.pid, process.user);
    }
    let what = group.kind.word();
    if who.pids.is_empty() {
        format!("{what}, ended")
    } else {
        format!("{what}, {}", count(who.pids.len(), "process", "processes"))
    }
}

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
        app.picked = None;
        return;
    };
    let mood = mood(app, app.page);
    let hued = app.model.groups[who.group].hue;
    let color = hue(hued);
    let scene = Scene::live(&app.model, app.cursor, area.width);
    app.column = scene.axis.step as i64;
    let rows = figure_rows(area, false);
    let high = Head::height(rows);
    let list = beside(app, &who);
    let events = events(app, &who);
    let log = app
        .look
        .as_ref()
        .map_or(Vec::new(), |look| look.log.clone());
    let across = across(area.width, &log);
    let known = facts(app, &who, (area.width / across).saturating_sub(19));
    let lines = [
        known.len() + 2,
        events.len().clamp(1, 6) + 2,
        log.len().min(8) + 1,
    ];
    let most = if across > 1 {
        lines.into_iter().max().unwrap_or(0)
    } else {
        // Below each other. Without a log there is no part for it.
        lines.into_iter().sum::<usize>() - usize::from(log.is_empty())
    };
    let plan = Plan::new(area, high, list.len().min(999) as u16, most as u16);

    sky(
        buf,
        Rect {
            height: high + plan.cpu,
            ..area
        },
        mix(GROUND, color, 0.2),
        mix(GROUND, color, 0.04),
    );
    let head = head(app, &scene, &who);
    let spots = head.draw(buf, area, rows, color);
    let (word, code) = ("esc back", KeyCode::Esc);
    let x = spots.end.saturating_sub(width(word) + 2);
    if x > spots.title.0 {
        let spot = button(buf, x, spots.title.1, word, false, mood);
        app.hit(spot, Hit::Key(code));
    }

    // Its processor and its memory, on scales of their own.
    let flag = app.cursor.map(to_seconds);
    let mut y = area.y + high;
    for (field, rows) in [(CPU, plan.cpu), (MEMORY, plan.memory)] {
        let spot = Rect {
            y,
            height: rows,
            ..area
        };
        y += rows;
        own_graph(app, buf, spot, &scene, &who, field, color, flag.as_deref());
    }
    let words = Rect {
        y,
        height: plan.words,
        ..area
    };
    if words.height > 0 {
        fill(buf, words, shelf(color));
        told(app, buf, words, &known, &events, &log, color);
    }
    let rest = Rect {
        y: words.bottom(),
        height: area.bottom().saturating_sub(words.bottom()),
        ..area
    };
    if rest.height < 2 || list.is_empty() {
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
        note: "",
        heads: &HEADS,
        items: &items,
        focus: Focus::Cpu,
        least: match area.width {
            150.. => 60,
            100.. => 10,
            _ => 0,
        },
        mood: color,
    };
    let each = ((rest.height - 1) / items.len().min(999) as u16).clamp(1, 4);
    table::live(app, buf, rest, &table, each);
}

/// How many parts with words stand beside each other.
fn across(width: u16, log: &[LogLine]) -> u16 {
    if width >= BESIDE {
        2 + u16::from(!log.is_empty())
    } else {
        1
    }
}

/// How the page divides its height.
struct Plan {
    cpu: u16,
    memory: u16,
    words: u16,
}

impl Plan {
    /// `lines` is what the parts with words want.
    fn new(area: Rect, head: u16, list: u16, lines: u16) -> Self {
        let room = area.height - head;
        let is_small = room < 26;
        // Its processes, but never so many that nothing else has room.
        let list = match list {
            0 => 0,
            // Few of them get higher rows.
            few if few * 2 <= room / 3 => few * (room / 3 / few).min(4) + 1,
            many => (many + 1).min(room / 4).max(3),
        };
        let words = match () {
            () if is_small => 0,
            () if area.width >= BESIDE => lines.min(room / 3),
            () => lines.min(room * 2 / 5),
        };
        let left = room.saturating_sub(list + words).max(6);
        let memory = (left / 3).max(3);
        Self {
            cpu: left - memory,
            memory,
            words,
        }
    }
}

fn head(app: &App, scene: &Scene, who: &Subject) -> Head {
    let model = &app.model;
    let here = &scene.here;
    let of = |field: Field| who.of(here, field);
    let cpu = of(CPU);
    let mut facts = vec![
        fact("memory", bytes(of(MEMORY))),
        fact("read", per_second(of(READ))),
        fact("written", per_second(of(WRITE))),
    ];
    if model.knows_network() {
        facts.push(fact("down", per_second(of(DOWN))));
        facts.push(fact("up", per_second(of(UP))));
    }
    let most = scene.highest(|column| who.of(column, CPU));
    facts.push(fact("highest", percent(most)));
    let mut says = vec![(who_words(app, who), TEXT)];
    if let Some(then) = then(app) {
        says = vec![(then, key_color(hue(model.groups[who.group].hue)))];
    } else if !model.knows_network() {
        says.push((", network use only with the agent".into(), DIM));
    }
    Head {
        number: if cpu < 9.95 {
            format!("{cpu:.1}")
        } else {
            format!("{cpu:.0}")
        },
        unit: "%",
        title: who.name.clone(),
        about: "of the processor".into(),
        says,
        facts,
    }
}

#[expect(clippy::too_many_arguments)]
fn own_graph(
    app: &mut App,
    buf: &mut Buffer,
    spot: Rect,
    scene: &Scene,
    who: &Subject,
    field: Field,
    color: Rgb,
    flag: Option<&str>,
) {
    let graph = Rect {
        height: spot.height - 1,
        ..spot
    };
    let row = Rect {
        y: graph.bottom(),
        height: 1,
        ..spot
    };
    if field == MEMORY {
        sky(
            buf,
            graph,
            mix(GROUND, color, 0.1),
            mix(GROUND, color, 0.04),
        );
    }
    land::times(buf, row, &scene.axis, flag, color);
    land::marks(buf, graph, &scene.axis);
    let most = scene.highest(|column| who.of(column, field));
    let full = if field == CPU {
        [5.0, 10.0, 25.0, 50.0]
            .into_iter()
            .find(|full| most <= *full)
            .unwrap_or(100.0)
    } else {
        land::round_up(most.max(1024.0 * 1024.0) * 1.05)
    };
    let own = if field == CPU {
        color
    } else {
        mix(color, GROUND, 0.22)
    };
    let values = scene
        .columns
        .iter()
        .map(|column| column.is_known.then(|| who.of(column, field) / full));
    land::plain(buf, graph, values, own);
    let name = if field == CPU { "CPU" } else { "memory" };
    let text = format!("{name}, up to {}", land::amount(field, full));
    over(buf, spot.x + 2, spot.y, &text, true);
    app.live_graph(graph, &scene.axis);
}

/// What it is, what happened to it, and what it wrote: beside each other on a wide screen.
fn told(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    known: &[(String, String)],
    events: &[Event],
    log: &[LogLine],
    mood: Rgb,
) {
    let across = across(area.width, log);
    let wide = area.width / across;
    let mut spot = Rect {
        width: wide,
        ..area
    };
    let least = [
        known.len() as u16 + 2,
        events.len().clamp(1, 6) as u16 + 2,
        log.len() as u16 + 1,
    ];
    for (n, rows) in least.into_iter().enumerate() {
        if n == 2 && log.is_empty() || spot.height < 2 {
            return;
        }
        let own = Rect {
            height: if across > 1 {
                spot.height
            } else {
                rows.min(spot.height)
            },
            ..spot
        };
        match n {
            0 => about(buf, own, known, mood),
            1 => happened(app, buf, own, events, mood),
            _ => wrote(buf, own, log, mood),
        }
        if across > 1 {
            spot.x += wide;
        } else {
            spot.y += own.height;
            spot.height -= own.height;
        }
    }
}

fn about(buf: &mut Buffer, area: Rect, known: &[(String, String)], mood: Rgb) {
    heading(buf, area, area.y, "ABOUT IT", "", mood);
    for (y, (word, line)) in (area.y + 1..area.bottom()).zip(known) {
        put(buf, area.x + 2, y, 14, word, DIM);
        put(buf, area.x + 17, y, area.width - 19, line, TEXT);
    }
}

fn happened(app: &mut App, buf: &mut Buffer, area: Rect, events: &[Event], mood: Rgb) {
    let has_agent = app.has_agent();
    let note = if has_agent {
        "in the last 24 hours"
    } else {
        ""
    };
    heading(buf, area, area.y, "WHAT HAPPENED", note, mood);
    if events.is_empty() {
        let text = if has_agent {
            "Nothing."
        } else {
            "Without the agent nobody writes it down."
        };
        put(buf, area.x + 2, area.y + 1, area.width - 4, text, TEXT);
    }
    for (y, event) in (area.y + 1..area.bottom()).zip(events) {
        put(buf, area.x + 2, y, 6, &to_minutes(event.time), DIM);
        let room = area.width.saturating_sub(11);
        put(
            buf,
            area.x + 9,
            y,
            room,
            &event.text,
            trouble(event.trouble),
        );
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

/// The last lines that the service wrote.
fn wrote(buf: &mut Buffer, area: Rect, log: &[LogLine], mood: Rgb) {
    heading(buf, area, area.y, "SYSTEM LOG", "newest first", mood);
    for (y, line) in (area.y + 1..area.bottom()).zip(log) {
        put(buf, area.x + 2, y, 13, &moment(line.time, 2 * DAY), DIM);
        let room = area.width.saturating_sub(18);
        let color = trouble(Trouble::of(&line.severity));
        put(buf, area.x + 16, y, room, &line.message, color);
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
    let container = model.now.containers.iter();
    let container = container
        .filter(|_| model.groups[who.group].kind == Kind::Container)
        .find(|one| *one.name == *model.groups[who.group].name);
    if let Some(container) = container {
        say("image", &container.image, 2);
        say("container", &container.status.to_lowercase(), 1);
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
