//! A close look at one program or one process. Of a program one sees its processes as blocks, as if one
//! had gone into its block on the map.

use std::collections::HashSet;

use kit::rows::Key;
use kit::{LogLine, ProcessDetails, Trouble, Usage};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::land::share;
use crate::map::{self, Town};
use crate::model::{CPU, DOWN, Gid, MEMORY, READ, UP, Use, WRITE, Who};
use crate::paint::*;
use crate::words::{
    bytes, count, long, moment, per_second, percent, short, to_minutes, weekday, width, wrap,
};
use crate::{graph, home, lists, parts, shell};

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
    who: Who,
    used: Use,
}

fn subject(app: &App) -> Option<Subject> {
    let look = app.look.as_ref()?;
    let here = &app.model.here;
    Some(match &look.key {
        Key::Group(name) => {
            let program = app.model.program(look.group);
            Subject {
                name: name.clone(),
                group: look.group,
                pids: program.map_or(Vec::new(), |one| one.pids.clone()),
                who: Who::Group(look.group),
                used: here.group(look.group),
            }
        }
        Key::Process(pid) => Subject {
            name: app.model.known(*pid)?.name.clone(),
            group: look.group,
            pids: vec![*pid],
            who: Who::Process(*pid),
            used: here.process(*pid),
        },
    })
}

/// One part of this page.
enum Piece {
    /// The processes of a program.
    Map,
    /// Both graphs beside each other, or only one of them.
    Both,
    Cpu,
    Memory,
    /// The time that History shows.
    Longer,
    /// A title, a note and rows of a word and what it says. The time leads to History.
    Words(&'static str, String, Vec<Row>),
}

struct Row {
    word: String,
    text: String,
    color: Rgb,
    time: Option<i64>,
}

impl Row {
    fn new(word: &str, text: &str) -> Self {
        Self {
            word: word.into(),
            text: text.into(),
            color: TEXT,
            time: None,
        }
    }
}

impl Piece {
    /// The least rows, the most, and how much it grows between them.
    fn wants(&self) -> (u16, u16, u16) {
        match self {
            Self::Map => (10, 60, 30),
            Self::Both => (6, 16, 12),
            Self::Cpu | Self::Memory => (6, 40, 14),
            Self::Longer => (8, 30, 12),
            Self::Words(_, _, rows) => {
                let rows = rows.len() as u16;
                (rows.min(4) + 1, rows + 1, 30)
            }
        }
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.blocks.clear();
    app.scroll_page_only();
    let Some(who) = subject(app) else {
        // It ended so long ago that nothing is left of it.
        app.look = None;
        return;
    };
    let head = Rect { height: 2, ..area };
    top(app, buf, head, &who);
    let body = Rect {
        y: area.y + 3,
        height: area.height - 3,
        ..area
    };
    let has_map = matches!(who.who, Who::Group(_)) && who.pids.len() > 1;
    let is_wide = area.width >= home::WIDE;
    let side = if is_wide {
        area.width * 2 / 5
    } else {
        area.width
    };
    let mut words = words(app, &who, side.saturating_sub(18));
    if !is_wide {
        let mut pieces = Vec::new();
        if has_map {
            pieces.push(Piece::Map);
        }
        pieces.push(Piece::Both);
        pieces.append(&mut words);
        let rows =
            |pieces: &[Piece]| pieces.iter().map(|piece| piece.wants().0 + 1).sum::<u16>() - 1;
        if app.has_agent() && rows(&pieces) + Piece::Longer.wants().0 < body.height {
            pieces.push(Piece::Longer);
        }
        let rows = rows(&pieces);
        shell::tall(app, buf, body, rows, |app, buf, area| {
            stack(app, buf, area, &who, &pieces);
        });
        return;
    }
    let mut left = if has_map {
        vec![Piece::Map]
    } else {
        vec![Piece::Cpu, Piece::Memory]
    };
    let has_past = app.has_agent() && body.height >= 40;
    if has_past && has_map {
        left.push(Piece::Longer);
    }
    let mut right = if has_map {
        vec![Piece::Cpu, Piece::Memory]
    } else {
        Vec::new()
    };
    right.append(&mut words);
    if has_past && !has_map {
        right.push(Piece::Longer);
    }
    let place = Rect {
        width: area.width - side - 1,
        ..body
    };
    stack(app, buf, place, &who, &left);
    let place = Rect {
        x: place.right() + 1,
        width: side,
        ..body
    };
    stack(app, buf, place, &who, &right);
}

fn stack(app: &mut App, buf: &mut Buffer, area: Rect, who: &Subject, pieces: &[Piece]) {
    let wants: Vec<_> = pieces.iter().map(Piece::wants).collect();
    let streets = pieces.len().saturating_sub(1) as u16;
    let room = area.height.saturating_sub(streets);
    let mut rows = share(room, &wants);
    // What is left over goes to the last list, whose ground then reaches the end of the page.
    let left = room - rows.iter().sum::<u16>();
    if let Some(last) = rows.iter_mut().rev().find(|rows| **rows > 0) {
        *last += left;
    }
    let mut y = area.y;
    for (piece, rows) in pieces.iter().zip(rows) {
        if rows == 0 {
            continue;
        }
        let place = Rect {
            y,
            height: rows,
            ..area
        }
        .intersection(area);
        if place.height > 1 {
            draw_piece(app, buf, place, who, piece);
        }
        y += rows + 1;
    }
}

fn draw_piece(app: &mut App, buf: &mut Buffer, area: Rect, who: &Subject, piece: &Piece) {
    let body = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    if !matches!(piece, Piece::Map) {
        fill(buf, area, LAND);
    }
    let graph = |app: &mut App, buf: &mut Buffer, area: Rect, field: usize| {
        let highest = graph::highest(&app.model.trace_of(who.who, 60, field));
        let (name, most) = if field == CPU {
            ("cpu, last 4 minutes", percent(highest))
        } else {
            ("memory, last 4 minutes", bytes(highest))
        };
        let next = parts::title(buf, area, name, "");
        let text = format!("highest {most}");
        if next + width(&text) + 3 < area.right() {
            right(buf, area.right() - 1, area.y, &text, DIM);
        }
        let body = Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        };
        home::own_graph(app, buf, body, who.who, field);
    };
    match piece {
        Piece::Map => {
            home::head(app, buf, Rect { height: 1, ..area }, Some(""));
            map::draw(app, buf, body, Town::Inside(who.group, app.measure), None);
        }
        Piece::Cpu => graph(app, buf, area, CPU),
        Piece::Memory => graph(app, buf, area, MEMORY),
        Piece::Both => {
            let each = area.width.saturating_sub(1) / 2;
            let left = Rect {
                width: each,
                ..area
            };
            let right = Rect {
                x: area.right() - each,
                ..left
            };
            fill(buf, area, GROUND);
            for (place, field) in [(left, CPU), (right, MEMORY)] {
                fill(buf, place, LAND);
                graph(app, buf, place, field);
            }
        }
        Piece::Longer => longer(app, buf, area, who),
        Piece::Words(name, note, rows) => {
            let next = parts::title(buf, area, name, "");
            put(
                buf,
                next + 2,
                area.y,
                area.width.saturating_sub(24),
                note,
                DIM,
            );
            for (row, y) in rows.iter().zip(body.top()..body.bottom()) {
                put(buf, area.x + 1, y, 15, &row.word, DIM);
                let room = area.width.saturating_sub(18);
                put(buf, area.x + 17, y, room, &row.text, row.color);
                if let Some(time) = row.time {
                    app.hit(
                        Rect {
                            y,
                            height: 1,
                            ..area
                        },
                        Hit::Time(time),
                    );
                }
            }
        }
    }
}

/// Who it is, its numbers of now, and what one can do.
fn top(app: &mut App, buf: &mut Buffer, area: Rect, who: &Subject) {
    fill(buf, area, HEAD);
    let color = work(who.used[CPU]);
    let end = area.right();
    let back = button(buf, area.x, area.y, "esc  back", false);
    app.hit(back, Hit::Key(KeyCode::Esc));
    let mut keys = end;
    let mut all = Vec::new();
    if who.pids.len() == 1 && app.model.process(who.pids[0]).is_some() {
        all.push(("x  end it", 'x'));
    }
    if app.service_of(who.group).is_some() {
        all.push(("r  restart it", 'r'));
    }
    for (text, key) in all {
        let spot = button(buf, keys - width(text) - 2, area.y, text, false);
        keys = spot.x - 1;
        app.hit(spot, Hit::Key(KeyCode::Char(key)));
    }
    let x = back.right() + 1;
    let wide = (width(&who.name) + 4).min(area.width / 3);
    fill(buf, Rect::new(x, area.y, wide, 1), color);
    bold(buf, x + 2, area.y, wide - 3, &who.name, on(color));
    let x = x + wide + 1;
    let model = &app.model;
    let about = match who.who {
        Who::Group(id) => home::about(app, id),
        Who::Process(pid) => {
            let user = model.known(pid).map_or("", |process| &process.user);
            let group = &model.groups[who.group].name;
            let of = if **group == *who.name {
                String::new()
            } else {
                format!(" of {group}")
            };
            format!("process {pid}{of}, as {user}")
        }
    };
    put(buf, x, area.y, keys.saturating_sub(x), &about, TEXT);
    let used = &who.used;
    let started = who.pids.iter().filter_map(|pid| model.process(*pid));
    let started = started.map(|process| process.started).min();
    let runs = started.map_or("ended".into(), |started| {
        format!("runs for {}", parts::age(app, started))
    });
    let cores = used[CPU] * model.cores as f64 / 100.0;
    let of = 100.0 * used[MEMORY] / model.memory_total();
    let cpu = format!("{} cpu", percent(used[CPU]));
    let cores = if cores >= 0.05 {
        format!("{cores:.1} cores")
    } else {
        String::new()
    };
    let memory = format!("{} memory", bytes(used[MEMORY]));
    let of = format!("{of:.1}% of all");
    let disk = format!(
        "read {}  written {}",
        per_second(used[READ]),
        per_second(used[WRITE])
    );
    let network = if model.knows_network() {
        format!(
            "down {}  up {}",
            per_second(used[DOWN]),
            per_second(used[UP])
        )
    } else {
        "network: only the agent knows".into()
    };
    let texts = [
        (cpu.as_str(), HIGH),
        (&cores, DIM),
        (&memory, HIGH),
        (&of, DIM),
        (&runs, TEXT),
        (&disk, TEXT),
        (&network, TEXT),
    ];
    say(buf, area.x + 1, area.y + 1, end - 1, &texts);
}

/// The time that History shows, for the whole program: the archive does not know processes.
fn longer(app: &mut App, buf: &mut Buffer, area: Rect, who: &Subject) {
    let is_high = area.height >= 19;
    let each = if is_high {
        area.width
    } else {
        area.width.saturating_sub(1) / 2
    };
    let high = if is_high {
        (area.height - 1) / 2
    } else {
        area.height - 1
    };
    let lane = each.saturating_sub(7);
    app.past.need(lane.into());
    let scene = app.records.scene(&mut app.model, &app.past, lane);
    let time = long(app.past.to - app.past.from);
    let group = &app.model.groups[who.group].name;
    let next = parts::title(buf, area, &format!("in {time}"), "");
    let all = if matches!(who.who, Who::Process(_)) {
        format!("all of {group}, ")
    } else {
        String::new()
    };
    let places = if is_high {
        "cpu, and memory below"
    } else {
        "cpu on the left, memory on the right"
    };
    let room = area.right().saturating_sub(next + 17);
    put(buf, next + 2, area.y, room, &format!("{all}{places}"), DIM);
    let spot = button(buf, area.right() - 14, area.y, "7  History", false);
    app.hit(spot, Hit::Key(KeyCode::Char('7')));
    let marks = graph::marks(scene.from, scene.to, lane, 14);
    for (n, field) in (0..).zip([CPU, MEMORY]) {
        let trace = scene.trace_of(who.group, lane, field);
        let most = graph::highest(&trace);
        let (top, text) = if field == CPU {
            let top = graph::top_percent(most);
            (top, format!("{top:.0}%"))
        } else {
            let top = graph::top_amount(most);
            (top, bytes(top))
        };
        let (x, y) = if is_high {
            (area.x, area.y + 1 + n * high)
        } else {
            (area.x + n * (each + 1), area.y + 1)
        };
        let inner = Rect::new(x + 6, y, lane, high - 1);
        graph::ground(buf, inner, &marks);
        right(buf, x + 5, inner.y, &text, DIM);
        right(buf, x + 5, inner.bottom() - 1, "0", DIM);
        if field == CPU {
            graph::bars(buf, inner, &trace, top, |value, _| work(value));
        } else {
            graph::bars(buf, inner, &trace, top, |_, _| AMOUNT);
        }
        graph::times(buf, inner, inner.bottom(), &marks, "now");
        for column in 0..lane {
            let time = scene.from + (scene.to - scene.from) * i64::from(column) / i64::from(lane);
            let spot = Rect::new(inner.x + column, inner.y, 1, inner.height);
            app.hit(spot, Hit::Time(time));
        }
    }
}

/// All that is known about it, in words.
fn words(app: &App, who: &Subject, room: u16) -> Vec<Piece> {
    let mut all = vec![Piece::Words(
        "about it",
        String::new(),
        known(app, who, room),
    )];
    let look = app.look.as_ref();
    if let Some((pid, details)) = look.and_then(|look| look.details.as_ref()) {
        let of = if who.pids.len() > 1 {
            format!("of process {pid}")
        } else {
            String::new()
        };
        if !details.connections.is_empty() {
            let lines = details.connections.iter().map(|one| {
                let state = one.state.to_lowercase().replace('_', " ");
                let text = format!("{} to {}, {state}", one.local, one.remote);
                Row::new(&one.protocol, &text)
            });
            all.push(Piece::Words("connections", of.clone(), lines.collect()));
        }
        if let Some(files) = details.files.as_ref().filter(|files| !files.is_empty()) {
            let lines = files.iter().map(|file| Row::new("", file));
            all.push(Piece::Words("open files", of, lines.collect()));
        }
    }
    let events = events(app, who);
    if !events.is_empty() {
        let note = "in the last 24 hours, a click shows that time".into();
        all.push(Piece::Words("what happened", note, events));
    }
    let log = look.map_or(&[][..], |look| &look.log);
    if !log.is_empty() {
        let lines = log.iter().map(|line| Row {
            word: moment(line.time, 2 * kit::clock::DAY),
            text: line.message.clone(),
            color: trouble(Trouble::of(&line.severity)),
            time: None,
        });
        all.push(Piece::Words(
            "its log",
            "newest first".into(),
            lines.collect(),
        ));
    }
    all
}

fn known(app: &App, who: &Subject, room: u16) -> Vec<Row> {
    let model = &app.model;
    let mut all: Vec<Row> = Vec::new();
    let mut say = |word: &str, text: &str, rows: usize| {
        for (n, line) in wrap(text, room).into_iter().take(rows).enumerate() {
            all.push(Row::new(if n == 0 { word } else { "" }, &line));
        }
    };
    // The largest process speaks for its group.
    let size = |pid: &u32| model.process(*pid).map_or(0, |one| one.memory);
    let main = who.pids.iter().copied().max_by_key(size);
    let details = app.look.as_ref().and_then(|look| look.details.as_ref());
    let details = details.filter(|one| Some(one.0) == main).map(|one| &one.1);
    if let Some(process) = main.and_then(|pid| model.known(pid)) {
        let word = if who.pids.len() < 2 {
            "command"
        } else {
            "main command"
        };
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
        let text = if service.description.is_empty() {
            state
        } else {
            format!("{}, {state}", service.description)
        };
        say("service", &text, 2);
    }
    if let Some(details) = details {
        if let Some(program) = &details.program {
            say("program", program, 2);
        }
        if let Some(directory) = &details.directory {
            say("works in", directory, 2);
        }
        let open = [
            details
                .threads
                .map(|number| count(number as usize, "thread", "threads")),
            details
                .files
                .as_ref()
                .map(|files| count(files.len(), "open file", "open files")),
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
    if let Some(text) = last_hours(app, who) {
        say("last 24 hours", &text, 2);
    }
    all
}

/// What it used in the last 24 hours, by the names of its processes.
fn last_hours(app: &App, who: &Subject) -> Option<String> {
    let known = |pid: &u32| app.model.known(*pid).map(|process| process.name.as_str());
    let names: HashSet<&str> = who.pids.iter().filter_map(known).collect();
    let all = app.extra().usage.iter();
    let usage: Vec<&Usage> = all
        .filter(|usage| names.contains(usage.name.as_str()))
        .collect();
    if usage.is_empty() {
        return None;
    }
    let sum = |of: fn(&Usage) -> u64| usage.iter().map(|usage| of(usage)).sum::<u64>();
    let cpu = short(sum(|usage| usage.cpu_ms) as i64 / 1000);
    let mut names: Vec<&str> = names.into_iter().collect();
    names.sort_unstable();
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
    // The archive counts by the names of programs, and others can have the same.
    Some(format!("all {}: {}", names.join(", "), parts.join(", ")))
}

/// What was recorded about it in the last 24 hours.
fn events(app: &App, who: &Subject) -> Vec<Row> {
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
        .map(|event| Row {
            word: format!("{} {}", weekday(event.time), to_minutes(event.time)),
            text: event.sentence(),
            color: trouble(event.trouble()),
            time: Some(event.time),
        })
        .collect()
}
