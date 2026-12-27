//! A close look at one group or one process: tracks with only its own work in them, all that is known
//! about it, and its processes.

use std::borrow::Cow;
use std::collections::HashSet;

use kit::clock::DAY;
use kit::rows::{Key, Row, Rows, View};
use kit::{LogLine, ProcessDetails, Trouble, Usage};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Track};
use crate::lists;
use crate::model::{CPU, Field, Gid, MEMORY, Use};
use crate::paint::*;
use crate::piles::{Stand, piles};
use crate::processes::{self, HEADS};
use crate::scene::{Cols, Scene};
use crate::table::{self, Line, Table};
use crate::track::{self, amount, halves, said, sides};
use crate::words::{
    bytes, count, moment, percent, short, split_bytes, to_minutes, to_seconds, width, wrap,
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
        None => crate::facts::kind_of(app, who.group),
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
    /// Of the four tracks.
    rows: [u16; 4],
    about: u16,
    events: u16,
    log: u16,
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let Some(who) = subject(app) else {
        // It ended so long ago that nothing is left of it.
        app.look = None;
        return;
    };
    let cols = Cols::new(body);
    let scene = Scene::live(&app.model, app.cursor, cols.width);
    app.column = scene.axis.step as i64;
    let when = app.cursor.map(to_seconds);
    let text = if when.is_some() {
        "at the cursor"
    } else {
        "the last 4 minutes"
    };
    let (x, _) = cols.words();
    put(buf, x, body.y, cols.head - 2, text, DIM);
    scene.axis.times(buf, cols.chart, body.y, when.as_deref());

    let list = beside(app, &who);
    // On a full screen the words stand at the end of the tracks, else below them.
    let is_wide = cols.who > 0;
    let known = facts(
        app,
        &who,
        if is_wide {
            cols.who - 3
        } else {
            cols.end - cols.well() - 2
        },
    );
    let events = events(app, &who);
    let plan = plan(app, body, is_wide, [list.len(), known.len(), events.len()]);
    let top = body.y + 1;
    let mut y = top;
    let tracks = [Track::Cpu, Track::Memory, Track::Disk, Track::Network];
    let narrow = Cols {
        who: 0,
        end: cols.right(),
        ..cols
    };
    for (track, rows) in tracks.into_iter().zip(plan.rows) {
        let area = Rect {
            y,
            height: rows + 1,
            width: body.width - cols.who,
            ..body
        };
        y = area.bottom();
        let area = track::surface(buf, area, narrow, &scene, false, true);
        own(app, buf, area, cols, track, &scene, &who);
    }
    if is_wide {
        let side = Rect {
            x: cols.right() + 1,
            y: top,
            width: cols.who - 1,
            height: y - top,
        };
        beside_all(app, buf, side, &known, &events);
    }
    let rest = |y: u16, height: u16| Rect { y, height, ..body };
    if plan.about > 0 {
        about(buf, rest(y, plan.about), cols, &known);
        y += plan.about;
    }
    if plan.events > 0 {
        events_list(app, buf, rest(y, plan.events), cols, &events);
        y += plan.events;
    }
    if plan.log > 0 {
        log(app, buf, rest(y, plan.log), cols);
        y += plan.log;
    }
    // Air above the list, when it does not need the row.
    y += u16::from(usize::from(body.bottom().saturating_sub(y)) > list.len() + 1);
    if y + 2 <= body.bottom() {
        let lines: Vec<Line> = list.iter().map(|row| processes::line(app, row)).collect();
        let least = match body.width {
            160.. => 62,
            125.. => 10,
            _ => 0,
        };
        let table = Table {
            title: if who.pid.is_some() {
                "BESIDE IT"
            } else {
                "PROCESSES"
            },
            heads: &HEADS,
            lines: &lines,
            least,
        };
        table::small(app, buf, rest(y, body.bottom() - y), &table);
    } else {
        app.scroll(Vec::new(), 1);
    }
}

fn plan(app: &App, body: Rect, is_wide: bool, [list, known, events]: [usize; 3]) -> Plan {
    let is_small = body.height < 30;
    let log = app.look.as_ref().map_or(0, |look| look.log.len()) as u16;
    let list = if list == 0 {
        0
    } else {
        (list as u16 + 2).clamp(3, body.height * 2 / 5)
    };
    let mut about = if is_wide {
        0
    } else {
        (known as u16).min(9) + 1
    };
    let mut events = if is_wide {
        0
    } else {
        (events as u16).clamp(1, 5) + 2
    };
    let mut log = if log > 0 {
        log.min(body.height / 5) + 2
    } else {
        0
    };
    if is_small {
        // What it is matters more than what it said.
        about = about.min(4);
        (events, log) = (0, 0);
    }
    // Four tracks of two rows, each with one of air, are the least.
    let room = (body.height - 1).saturating_sub(list + about + events + log);
    if room < 16 && !is_small {
        log = log.saturating_sub(16 - room);
        log = if log < 3 { 0 } else { log };
    }
    let room = (body.height - 1).saturating_sub(list + about + events + log);
    // The processor gets the most, then the memory. Disk and network have two halves.
    let left = room.max(12) - 4;
    let flow = (left * 22 / 100 / 2 * 2).max(2);
    let memory = (left * 23 / 100).max(2);
    let cpu = left.saturating_sub(flow * 2 + memory).max(2);
    Plan {
        rows: [cpu, memory, flow, flow],
        about,
        events,
        log,
    }
}

/// One part of the machine, only for this one, on a scale of its own.
fn own(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    cols: Cols,
    track: Track,
    scene: &Scene,
    who: &Subject,
) {
    let model = &app.model;
    let of = |column: &crate::model::Column| match who.pid {
        Some(pid) => column.process(pid),
        None => column.group(who.group),
    };
    let used: Vec<Option<Use>> = scene
        .columns
        .iter()
        .map(|column| column.is_known.then(|| of(column)))
        .collect();
    let sides = sides(track);
    let (fields, words): (&[Field], [&str; 2]) = match track {
        Track::Cpu => (&[CPU], ["", ""]),
        Track::Memory => (&[MEMORY], ["", ""]),
        _ => (&[sides[0].0, sides[1].0], [sides[0].1, sides[1].1]),
    };
    // The number of the last seconds, or of the cursor.
    let here = of(&scene.here);
    let known = |field: Field| used.iter().flatten().map(move |used| used[field]);
    let highest = fields
        .iter()
        .flat_map(|field| known(*field).chain([here[*field]]))
        .fold(0.0, f64::max);
    let mean = |field: Field| known(field).sum::<f64>() / known(field).count().max(1) as f64;
    // A tiny amount must not look like a large one.
    let field = fields[0];
    let full = match field {
        CPU => [1.0, 2.0, 5.0, 10.0, 25.0, 50.0]
            .into_iter()
            .find(|full| *full >= highest)
            .unwrap_or(100.0),
        MEMORY => track::round_up(highest.max(16.0 * MEGA) * 1.1),
        _ => track::round_up(highest.max(16.0 * 1024.0)),
    };
    let is_unknown = track == Track::Network && !model.knows_network();
    let graph = cols.chart(area);
    let color = hue(model.groups[who.group].hue);
    let two = halves(graph);
    if !is_unknown {
        for (n, field) in fields.iter().enumerate() {
            let spot = if fields.len() == 1 { graph } else { two[n] };
            // What goes the other way has the same color, a little deeper.
            let color = if n == 0 { color } else { mix(color, WELL, 0.3) };
            let values = used.iter().map(|used| used.map(|used| used[*field]));
            let all = track::plain(*field, values, full, color);
            let stand = Stand {
                is_down: n == 1,
                fades: true,
                glows: true,
                ..Stand::default()
            };
            piles(buf, spot, &all, stand);
        }
        track::scale(buf, cols, graph, field, full, fields.len() == 2);
        scene.axis.cursor(buf, graph);
    }

    let (x, end) = cols.words();
    let title = match track {
        Track::Cpu => "CPU",
        Track::Memory => "MEMORY",
        Track::Disk => "DISK",
        _ => "NETWORK",
    };
    bold(buf, x, area.y, end - x, title, HIGH);
    if is_unknown {
        let text = "Only the agent knows how much of the network one program uses.";
        put(buf, graph.x + 1, area.y, graph.width - 2, text, DIM);
        return;
    }
    if fields.len() == 2 {
        let values = [here[fields[0]], here[fields[1]]];
        track::two_ways(
            buf,
            area,
            (x, end),
            words,
            values,
            [color, mix(color, WELL, 0.3)],
        );
        if area.height > 3 {
            said(
                buf,
                x,
                end,
                area.y + 3,
                "highest",
                &amount(field, highest),
                HIGH,
            );
        }
    } else {
        let (number, unit) = if field == MEMORY {
            split_bytes(here[MEMORY])
        } else {
            let text = percent(here[CPU]);
            (text.trim_end_matches('%').into(), "%")
        };
        let part = if field == CPU {
            ("of a core", here[CPU] * model.cores as f64)
        } else {
            let all = model
                .now
                .memory
                .as_ref()
                .map_or(1.0, |all| all.total as f64);
            ("of all", here[MEMORY] / all * 100.0)
        };
        let lines = [
            ("highest", amount(field, highest)),
            ("average", amount(field, mean(field))),
            (part.0, percent(part.1)),
        ];
        if area.height >= 4 {
            let after = figures(buf, x, area.y + 1, &number, HIGH);
            put(buf, after, area.y + 3, 1, unit, TEXT);
            let left = (x + 10).max(after + 2);
            // Three wide figures leave room for short words only.
            let is_short = end.saturating_sub(left) < 15;
            for (n, (y, (word, value))) in (area.y + 1..).zip(&lines).enumerate() {
                let word = if is_short {
                    ["most", "mean", "part"][n]
                } else {
                    word
                };
                said(buf, left, end, y, word, value, HIGH);
            }
        } else {
            right_bold(buf, end, area.y, &format!("{number}{unit}"), HIGH);
            for (y, (word, value)) in (area.y + 1..area.bottom()).zip(&lines) {
                said(buf, x, end, y, word, value, HIGH);
            }
        }
    }
    app.live_graph(graph, &scene.axis);
}

/// One surface at the end of all four tracks: what it is, and what happened to it.
fn beside_all(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    known: &[(String, String)],
    events: &[Event],
) {
    half(buf, area.x, area.y, area.width, HEAD);
    let area = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    fill(buf, area, HEAD);
    let (x, room) = (area.x + 1, area.width - 2);
    bold(buf, x, area.y, room, "ABOUT IT", HIGH);
    // Air between the facts, when there is some.
    let words = known.iter().filter(|line| !line.0.is_empty()).count();
    let air = u16::from(usize::from(area.height) > known.len() + words * 2 + 12);
    let mut y = area.y + 1 + air;
    for (n, (word, text)) in known.iter().enumerate() {
        if !word.is_empty() {
            y += if n > 0 { air } else { 0 };
            if y < area.bottom() {
                put(buf, x, y, room, word, DIM);
            }
            y += 1;
        }
        if y < area.bottom() {
            put(buf, x, y, room, text, TEXT);
        }
        y += 1;
    }
    y += 1;
    if y + 2 >= area.bottom() || !app.has_agent() {
        return;
    }
    let next = bold(buf, x, y, room, "WHAT HAPPENED", HIGH);
    put(buf, next + 1, y, 14, "in 24 hours", DIM);
    y += 1 + air;
    if events.is_empty() {
        put(buf, x, y, room, "nothing", DIM);
    }
    for event in events {
        let lines = wrap(&event.text, area.width - 9);
        let height = lines.len() as u16;
        if y + height > area.bottom() {
            break;
        }
        put(buf, x, y, 6, &to_minutes(event.time), DIM);
        app.hit(Rect { y, height, ..area }, Hit::Time(event.time));
        for line in lines {
            put(
                buf,
                area.x + 8,
                y,
                area.width - 9,
                &line,
                tone(event.trouble),
            );
            y += 1;
        }
    }
}

fn tone(how: Trouble) -> Rgb {
    if how == Trouble::None {
        TEXT
    } else {
        trouble(how)
    }
}

/// The two grounds of a list below the tracks. Returns where its right side has room for text.
fn grounds(buf: &mut Buffer, area: Rect, cols: Cols) -> (u16, u16) {
    let well = cols.well();
    fill(
        buf,
        Rect {
            width: cols.head,
            ..area
        },
        HEAD,
    );
    let rest = Rect {
        x: well,
        width: cols.end - well,
        ..area
    };
    fill(buf, rest, WELL);
    (well + 1, rest.width - 2)
}

fn about(buf: &mut Buffer, area: Rect, cols: Cols, known: &[(String, String)]) {
    half(buf, cols.x, area.y, cols.head, HEAD);
    half(buf, cols.well(), area.y, cols.end - cols.well(), WELL);
    let area = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    let (text, room) = grounds(buf, area, cols);
    let (x, end) = cols.words();
    for (y, (word, line)) in (area.top()..area.bottom()).zip(known) {
        put(buf, x, y, end - x, word, DIM);
        put(
            buf,
            text,
            y,
            room,
            line,
            if y == area.y { HIGH } else { TEXT },
        );
    }
}

/// The title of a list, with a word about it. Returns the place for its rows.
fn list_title(buf: &mut Buffer, area: Rect, cols: Cols, title: &str, note: &str) -> Rect {
    let (x, end) = cols.words();
    bold(buf, x, area.y, end - x, title, HIGH);
    put(
        buf,
        cols.well() + 1,
        area.y,
        cols.end - cols.well() - 2,
        note,
        DIM,
    );
    // One row of air below it.
    Rect {
        y: area.y + 1,
        height: area.height - 2,
        ..area
    }
}

fn events_list(app: &mut App, buf: &mut Buffer, area: Rect, cols: Cols, events: &[Event]) {
    let note = if app.has_agent() {
        "in the last 24 hours"
    } else {
        "without the agent nobody writes it down"
    };
    let area = list_title(buf, area, cols, "WHAT HAPPENED", note);
    let (text, room) = grounds(buf, area, cols);
    let (x, end) = cols.words();
    if events.is_empty() {
        put(
            buf,
            text,
            area.y,
            room,
            if app.has_agent() {
                "nothing"
            } else {
                "not known"
            },
            DIM,
        );
    }
    for (y, event) in (area.top()..area.bottom()).zip(events) {
        put(buf, x, y, end - x, &to_minutes(event.time), DIM);
        put(buf, text, y, room, &event.text, tone(event.trouble));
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
fn log(app: &App, buf: &mut Buffer, area: Rect, cols: Cols) {
    let Some(look) = &app.look else { return };
    let area = list_title(buf, area, cols, "SYSTEM LOG", "what it wrote, newest first");
    let (text, room) = grounds(buf, area, cols);
    let (x, end) = cols.words();
    for (y, line) in (area.top()..area.bottom()).zip(&look.log) {
        put(buf, x, y, end - x, &moment(line.time, 2 * DAY), DIM);
        put(
            buf,
            text,
            y,
            room,
            &line.message,
            tone(Trouble::of(&line.severity)),
        );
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
