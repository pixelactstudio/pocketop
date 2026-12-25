//! Services, containers and ports, as tables like the one of the processes. Below them stands what does
//! not run, and what happened to them.

use std::collections::{BTreeMap, HashMap, HashSet};

use kit::clock::DAY;
use kit::rows::{Sort, View};
use kit::{Event, Port, Service, ServiceState, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick, Section};
use crate::land;
use crate::model::{CPU, Gid, MEMORY, Program, Use, unit_name};
use crate::paint::*;
use crate::processes::{self, find_button, fold_button};
use crate::scene::Axis;
use crate::stage::{Head, heading, mood, shelf};
use crate::table::{self, Focus, Head as Column, Item, Of, Table};
use crate::words::{moment, short, width};

/// The name of a service without the ending that all of them have.
pub fn unit(name: &str) -> &str {
    name.trim_end_matches(".service")
}

/// How a service is, and since when. `now` is in seconds.
pub fn state_since(service: &Service, now: i64) -> Option<String> {
    let time = short(now - service.since? / 1000);
    Some(match service.state {
        ServiceState::Running => format!("runs for {time}"),
        ServiceState::Failed => format!("failed {time} ago"),
        ServiceState::Stopped => format!("stopped {time} ago"),
        ServiceState::Changing => format!("starting or stopping for {time}"),
    })
}

/// The top of the page: one large number, and the rest in words. Returns the area below it.
fn top(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    number: usize,
    about: &str,
    says: Vec<(String, Rgb)>,
) -> Rect {
    let mood = mood(app, app.page);
    let title = match app.page {
        Page::Services => "Services",
        Page::Containers => "Containers",
        _ => "Ports",
    };
    let head = Head {
        number: number.to_string(),
        unit: "",
        title: title.into(),
        about: about.into(),
        says,
        facts: Vec::new(),
    };
    let (y, (mut x, row)) = processes::top(buf, area, &head, mood);
    if app.page == Page::Containers && !app.shown.is_empty() {
        x = fold_button(app, buf, x, row, mood) + 1;
    }
    if app.page == Page::Services {
        let spot = button(buf, x, row, "r restart one", false, mood);
        app.hit(spot, Hit::Key(KeyCode::Char('r')));
        x = spot.right() + 1;
    }
    find_button(app, buf, x, row, area, mood);
    Rect {
        y,
        height: area.bottom() - y,
        ..area
    }
}

/// `3 failed, 14 stopped`, without what is not there.
fn sums(parts: &[(usize, &str, Rgb)]) -> Vec<(String, Rgb)> {
    let mut all: Vec<(String, Rgb)> = Vec::new();
    for (number, word, color) in parts.iter().filter(|part| part.0 > 0) {
        if !all.is_empty() {
            all.push((", ".into(), TEXT));
        }
        all.push((format!("{number} {word}"), *color));
    }
    all
}

/// Trouble first, then like the page is sorted.
fn order(app: &App, lines: &mut [Item]) {
    let size = |line: &Item| {
        let long = line
            .group
            .and_then(|id| app.model.program(id))
            .map_or(Use::default(), |program| program.long);
        match app.rows.sort {
            Sort::Cpu => long[CPU],
            Sort::Memory => long[MEMORY],
            Sort::Disk => long[2] + long[3],
            Sort::Network => long[4] + long[5],
            Sort::Name => 0.0,
        }
    };
    lines.sort_by(|a, b| {
        let trouble = b.instead.is_some().cmp(&a.instead.is_some());
        trouble
            .then_with(|| size(b).total_cmp(&size(a)))
            .then_with(|| a.name.cmp(&b.name))
    });
}

pub fn services(app: &mut App, buf: &mut Buffer, area: Rect) {
    let all = &app.model.now.services;
    let of = |state| all.iter().filter(|one| one.state == state).count();
    let runs = of(ServiceState::Running) + of(ServiceState::Changing);
    let says = sums(&[
        (of(ServiceState::Failed), "failed", WARN),
        (of(ServiceState::Stopped), "do not run", TEXT),
    ]);
    let body = top(app, buf, area, runs, "run now", says);
    let now = app.model.now.time / 1000;
    let mut lines = Vec::new();
    // Many copies of one template are one word.
    let mut stopped: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    let all = std::mem::take(&mut app.model.now.services);
    for service in &all {
        let name = unit(&service.name);
        if !app.fits_filter(&[name, &service.description]) {
            continue;
        }
        if service.state == ServiceState::Stopped {
            let template = name.split_once('@').map(|(template, _)| template);
            let copies = stopped.entry(template.unwrap_or(name)).or_default();
            *copies = (name, copies.1 + 1);
            continue;
        }
        let program = program_of(app, &service.name);
        let mut line = Item::new(Pick::Service(service.name.clone()), name);
        line.group = program.map(|program| program.id);
        line.used = program.map(|program| program.now);
        line.of = line.group.map_or(Of::Nothing, Of::Group);
        line.is_faint = line.used.is_none_or(|used| used[CPU] < 0.05);
        let state = state_since(service, now);
        if service.state == ServiceState::Running {
            let pids = program.map_or(0, |program| program.pids.len());
            line.note = match pids {
                0 | 1 => String::new(),
                _ => format!("×{pids}"),
            };
        } else {
            line.instead = Some(state.unwrap_or_else(|| "failed".into()));
        }
        let age = service.since.map(|since| short(now - since / 1000));
        let age = age.filter(|_| line.instead.is_none());
        let start = match service.enabled {
            Some(true) => "yes",
            Some(false) => "no",
            None => "",
        };
        line.cells = vec![
            age.unwrap_or_default(),
            start.into(),
            service.description.clone(),
        ];
        line.about = program.map_or(String::new(), |program| main_process(app, program));
        lines.push(line);
    }
    let names: Vec<String> = stopped
        .iter()
        .map(|(template, (name, copies))| match copies {
            1 => (*name).to_owned(),
            _ => format!("{template}@ ×{copies}"),
        })
        .collect();
    let number = stopped.values().map(|copies| copies.1).sum();
    app.model.now.services = all;
    order(app, &mut lines);
    let per = (body.width / 25).max(1);
    let rows = names.len().div_ceil(per.into()) as u16;
    let heads = [
        Column::new("runs for", 8),
        Column::left("at start", 8),
        Column::rest("what it is"),
    ];
    let has_failed = lines.iter().any(|line| line.instead.is_some());
    let table = Table {
        title: if has_failed {
            "FAILED, RUNNING"
        } else {
            "RUNNING"
        },
        note: "",
        heads: &heads,
        items: &lines,
        focus: Focus::Both,
        least: least(body),
        mood: mood(app, Page::Services),
    };
    let rest = with_rest(app, buf, body, &table, rows, "service");
    if rest.height > 0 {
        let area = stopped_part(app, buf, rest, number);
        flow(buf, area, &names, per);
    }
}

fn least(body: Rect) -> u16 {
    if body.width >= 150 { 60 } else { 11 }
}

/// The list, and below it so many rows for what does not run. When something is left, it tells what
/// happened to them. Returns the place for what does not run.
fn with_rest(
    app: &mut App,
    buf: &mut Buffer,
    body: Rect,
    table: &Table,
    wanted: u16,
    kind: &str,
) -> Rect {
    let wanted = match wanted {
        0 => 0,
        _ if app.folded.contains(&Section::Stopped) => 1,
        rows => rows + 1,
    };
    let number = (table.items.len() as u16).max(1);
    let room = body.height;
    // A long list keeps most of the page.
    let stopped = wanted.min(room.saturating_sub(number + 1).max(room / 4));
    let left = room.saturating_sub(number + 1 + stopped);
    // Rows of a short list get more height for their graphs, and some of the rest tells what happened.
    let has_events = app.has_agent() && left >= 5;
    let events = if has_events {
        (left / 3).clamp(5, 16)
    } else {
        0
    };
    let each = (1 + (left - events) / number).min(5);
    let titles = table
        .items
        .iter()
        .filter(|item| matches!(item.pick, Pick::Section(_)))
        .count() as u16;
    let list = Rect {
        height: (titles + (number - titles).max(1) * each + 1).min(room - stopped),
        ..body
    };
    table::live(app, buf, list, table, each);
    processes::nothing(app, buf, list, table.items.is_empty());
    let stopped = Rect {
        y: list.bottom(),
        height: stopped,
        ..body
    };
    if has_events {
        let area = Rect {
            y: stopped.bottom(),
            height: body.bottom() - stopped.bottom(),
            ..body
        };
        what_happened(app, buf, area, kind);
    }
    stopped
}

/// Events of this kind, newest first. A click shows their time in History.
fn what_happened(app: &mut App, buf: &mut Buffer, area: Rect, kind: &str) {
    let mood = mood(app, app.page);
    // The archive tells it, and is only read when a page needs it.
    app.past.need(area.width.into());
    let whole = &app.past.whole.events;
    let all = if whole.is_empty() {
        &app.extra().events
    } else {
        whole
    };
    let is_own = |one: &&Event| one.kind == kind && app.fits_filter(&[&one.sentence()]);
    let mut events: Vec<Event> = all.iter().filter(is_own).cloned().collect();
    events.sort_by_key(|event| std::cmp::Reverse(event.time));
    told(app, buf, area, "WHAT HAPPENED", &events, mood);
}

/// Things that happened: how often over all records, and each of them in words, newest first.
pub fn told(app: &mut App, buf: &mut Buffer, area: Rect, title: &str, events: &[Event], mood: Rgb) {
    fill(buf, area, shelf(mood));
    let head = Rect { height: 1, ..area };
    fill(buf, head, mix(GROUND, mood, 0.13));
    let note = "newest first, a click shows that time in History";
    heading(buf, area, area.y, title, note, mood);
    if events.is_empty() {
        let text = app
            .extra()
            .missing
            .or(kit::Topic::Events, "Nothing was recorded.");
        put(buf, area.x + 2, area.y + 1, area.width - 3, &text, DIM);
        return;
    }
    let below = |rows: u16| Rect {
        y: area.y + 1 + rows,
        height: area.height.saturating_sub(1 + rows),
        ..area
    };
    let rows = often(app, buf, below(0), events, mood);
    lines(app, buf, below(rows), events);
}

/// How often it happened to whom, as low graphs over the time of all these events. Returns their rows.
fn often(app: &mut App, buf: &mut Buffer, area: Rect, events: &[Event], mood: Rgb) -> u16 {
    let mut numbers: HashMap<&str, usize> = HashMap::new();
    for event in events {
        *numbers.entry(unit(&event.subject)).or_default() += 1;
    }
    let mut names: Vec<(&str, usize)> = numbers.into_iter().collect();
    names.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    names.truncate(usize::from((area.height / 4).min(8)));
    let (Some(first), true) = (events.last(), area.height >= 8 && area.width >= 80) else {
        return 0;
    };
    let long = names
        .iter()
        .map(|name| width(name.0))
        .max()
        .unwrap_or(0)
        .clamp(8, 24);
    let graph = Rect {
        x: area.x + 2 + long + 7,
        width: area.width - long - 11,
        height: 1,
        ..area
    };
    let now = app.model.now.time;
    let step = ((now - first.time) as f64 / f64::from(graph.width)).max(1.0);
    let axis = Axis::new(first.time, step, graph.width);
    let mut all: Vec<Vec<(usize, Trouble, i64)>> = Vec::new();
    for (name, _) in &names {
        let mut cells = vec![(0, Trouble::None, 0); graph.width.into()];
        for event in events.iter().filter(|event| unit(&event.subject) == *name) {
            if let Some(at) = axis.cell(event.time) {
                let (number, how, time) = &mut cells[usize::from(at)];
                (*number, *how) = (*number + 1, event.trouble().max(*how));
                *time = event.time.max(*time);
            }
        }
        all.push(cells);
    }
    let most = all
        .iter()
        .flatten()
        .map(|cell| cell.0)
        .max()
        .unwrap_or(1)
        .max(2);
    for (y, ((name, number), cells)) in (area.y..).zip(names.iter().zip(all)) {
        put(buf, area.x + 2, y, long, name, TEXT);
        right_bold(buf, graph.x - 2, y, &format!("×{number}"), TEXT);
        let row = Rect { y, ..graph };
        fill(buf, row, mix(GROUND, mood, 0.04));
        land::marks(buf, row, &axis);
        for (x, (number, how, time)) in (graph.x..).zip(cells) {
            if number > 0 {
                let color = if how == Trouble::None {
                    mood
                } else {
                    trouble(how)
                };
                land::pile(buf, x, row, &[(number as f64 / most as f64, color)], false);
                app.hit(Rect { x, width: 1, ..row }, Hit::Time(time));
            }
        }
    }
    let times = Rect {
        y: area.y + names.len() as u16,
        ..graph
    };
    land::times(buf, times, &axis, None, mood);
    ground(buf, times, shelf(mood));
    names.len() as u16 + 1
}

/// Events in columns, from top to bottom. Trouble that is over has only a mark in its color.
fn lines(app: &mut App, buf: &mut Buffer, area: Rect, events: &[Event]) {
    let wide = area.width - 3;
    // As many beside each other as the longest one of them allows.
    let most = events.iter().take(usize::from(area.height) * 4);
    let most = most
        .map(|event| width(&event.sentence()))
        .max()
        .unwrap_or(0);
    let across = (wide / (most + 18).clamp(40, 56)).max(1);
    let rows = area.height;
    let each = wide / across;
    for (n, event) in (0..rows * across).zip(events) {
        let (x, y) = (area.x + 2 + n / rows * each, area.y + n % rows);
        put(buf, x, y, 13, &moment(event.time, 30 * DAY), DIM);
        let how = event.trouble();
        if how != Trouble::None {
            sign(buf, x + 14, y, "●", trouble(how));
        }
        let tone = if how == Trouble::None { DIM } else { TEXT };
        put(
            buf,
            x + 16,
            y,
            each.saturating_sub(18),
            &event.sentence(),
            tone,
        );
        app.hit(Rect::new(x, y, each - 1, 1), Hit::Time(event.time));
    }
}

fn program_of<'a>(app: &'a App, service: &str) -> Option<&'a Program> {
    app.model.program(app.model.id(&unit_name(service)?)?)
}

/// The largest process of a program, for the row below its name.
fn main_process(app: &App, program: &Program) -> String {
    let running = program
        .pids
        .iter()
        .filter_map(|pid| app.model.process(*pid));
    let main = running.max_by_key(|process| process.memory);
    main.map_or(String::new(), |main| {
        format!("process {}, {}", main.pid, main.user)
    })
}

/// The row that opens and closes what does not run. Returns the rows below it.
fn stopped_part(app: &mut App, buf: &mut Buffer, area: Rect, number: usize) -> Rect {
    let mood = mood(app, app.page);
    let pick = Pick::Section(Section::Stopped);
    let is_folded = app.folded.contains(&Section::Stopped);
    let is_on = app.picked.as_ref() == Some(&pick);
    let line = Rect { height: 1, ..area };
    fill(buf, area, shelf(mood));
    fill(buf, line, mix(GROUND, mood, if is_on { 0.3 } else { 0.13 }));
    let arrow = if is_folded { "▸" } else { "▾" };
    let title = format!("{arrow} {number} DO NOT RUN");
    let note = if is_folded {
        "space shows their names"
    } else {
        ""
    };
    heading(buf, line, area.y, &title, note, mood);
    app.hit(line, Hit::Pick(pick.clone()));
    app.hit(Rect { width: 4, ..line }, Hit::Fold(pick.clone()));
    app.order.push(pick);
    Rect {
        y: line.bottom(),
        height: area.height - 1,
        ..area
    }
}

/// Names in columns, from top to bottom.
fn flow(buf: &mut Buffer, area: Rect, names: &[String], per: u16) {
    let rows = names.len().div_ceil(per.into()).min(area.height.into());
    if rows == 0 {
        return;
    }
    let each = (area.width - 3) / per;
    let fits = rows * usize::from(per);
    for (n, name) in names.iter().enumerate().take(fits) {
        let x = area.x + 2 + (n / rows) as u16 * each;
        let y = area.y + (n % rows) as u16;
        if n + 1 == fits && names.len() > fits {
            let more = format!("and {} more", names.len() - n);
            put(buf, x, y, each - 2, &more, HIGH);
        } else {
            put(buf, x, y, each - 2, name, DIM);
        }
    }
}

pub fn containers(app: &mut App, buf: &mut Buffer, area: Rect) {
    let mut rows = std::mem::take(&mut app.containers);
    (rows.view, rows.sort) = (View::Groups, app.rows.sort);
    // A name, an image or a state of a container shows all of it.
    let all = app.model.now.containers.clone();
    let fits: HashSet<&str> = all
        .iter()
        .filter(|one| app.fits_filter(&[&one.name, &one.image, &one.status]))
        .map(|one| one.name.as_str())
        .collect();
    app.shown = processes::list(app, &rows, |process| process.container.is_some());
    app.containers = rows;
    app.shown.retain(|row| fits.contains(row.group.as_str()));
    let runs = all.iter().filter(|one| one.running).count();
    let says = sums(&[(all.len() - runs, "do not run", TEXT)]);
    let body = top(app, buf, area, runs, "run now", says);

    let mut lines: Vec<Item> = Vec::new();
    for row in &app.shown {
        let mut line = processes::item(app, row);
        let command = line.cells.pop().unwrap_or_default();
        let age = line.cells.pop().unwrap_or_default();
        line.cells = vec![age, command];
        let is_first = lines.last().is_none_or(|above| above.group != line.group);
        if let Some(container) = all.iter().find(|one| one.name == row.group && is_first) {
            let (since, health) = state(&container.status);
            line.cells = vec![since.into(), container.image.clone()];
            line.about = container.status.to_lowercase();
            if !matches!(health, "" | "healthy") {
                line.note = health.trim_start_matches("health: ").into();
            }
        }
        lines.push(line);
    }
    // Without the right to see their processes, only what the engine says is known.
    let seen: HashSet<&str> = app.shown.iter().map(|row| row.group.as_str()).collect();
    let is_unseen = |name: &str| fits.contains(name) && !seen.contains(name);
    for container in all.iter().filter(|one| one.running && is_unseen(&one.name)) {
        let pick = Pick::Container(container.name.clone());
        let mut line = Item::new(pick, &container.name);
        let cpu = container.cpu.map_or(0.0, f64::from) / app.model.cores as f64;
        let memory = container.memory.unwrap_or(0) as f64;
        line.used = Some([cpu, memory, 0.0, 0.0, 0.0, 0.0]);
        line.cells = vec![state(&container.status).0.into(), container.image.clone()];
        lines.push(line);
    }
    let stopped: Vec<_> = all
        .iter()
        .filter(|one| !one.running && fits.contains(one.name.as_str()))
        .collect();
    let heads = [
        Column::new("runs for", 10),
        Column::rest("image, or command"),
    ];
    let mood = mood(app, Page::Containers);
    let table = Table {
        title: "RUNNING",
        note: "",
        heads: &heads,
        items: &lines,
        focus: Focus::Both,
        least: least(body) + 2,
        mood,
    };
    let rest = with_rest(app, buf, body, &table, stopped.len() as u16, "container");
    if rest.height == 0 {
        return;
    }
    let area = stopped_part(app, buf, rest, stopped.len());
    let long = stopped.iter().map(|one| width(&one.name)).max();
    let long = (long.unwrap_or(0) + 3).min(area.width / 3);
    for (n, (container, y)) in stopped.iter().zip(area.top()..area.bottom()).enumerate() {
        let x = area.x + 2;
        if y + 1 == area.bottom() && stopped.len() > n + 1 {
            let more = format!("and {} more", stopped.len() - n);
            put(buf, x, y, 30, &more, HIGH);
            return;
        }
        put(buf, x, y, long - 2, &container.name, TEXT);
        let status = container.status.to_lowercase();
        put(buf, x + long, y, 28, &status, DIM);
        let x = x + long + 30;
        let room = area.right().saturating_sub(x + 1);
        put(buf, x, y, room, &container.image, DIM);
    }
}

/// `Up 3 hours (healthy)` as a time and a state.
fn state(status: &str) -> (&str, &str) {
    let (time, state) = status.split_once(" (").unwrap_or((status, ""));
    (time.trim_start_matches("Up "), state.trim_end_matches(')'))
}

/// Tells a port apart from all others.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PortKey {
    pub port: u16,
    pub protocol: String,
    pub pid: Option<u32>,
    /// Others can reach it, not only this machine.
    is_open: bool,
}

impl PortKey {
    pub fn section(&self) -> Section {
        if self.is_open {
            Section::Open
        } else {
            Section::Local
        }
    }
}

struct Listener {
    key: PortKey,
    addresses: Vec<String>,
    program: String,
    group: Option<Gid>,
}

/// One entry for each port and program. The same port on several addresses is one thing.
fn listeners(app: &App) -> Vec<Listener> {
    let mut all: Vec<Listener> = Vec::new();
    for port in &app.model.now.ports {
        let key = PortKey {
            port: port.port,
            protocol: port.protocol.clone(),
            pid: port.pid,
            is_open: !is_local(port),
        };
        if let Some(same) = all.iter_mut().find(|one| one.key == key) {
            same.addresses.push(port.address.clone());
            continue;
        }
        let process = port.pid.and_then(|pid| app.model.process(pid));
        let name = port.process.as_ref().or(process.map(|one| &one.name));
        all.push(Listener {
            key,
            addresses: vec![port.address.clone()],
            program: name.cloned().unwrap_or_default(),
            group: process.and_then(|process| app.model.id_of(process)),
        });
    }
    all.retain(|one| {
        let group = one.group.map_or("", |id| &app.model.groups[id].name);
        let port = one.key.port.to_string();
        app.fits_filter(&[&port, &one.program, group, &one.key.protocol])
    });
    // The ports of one program stand together, at the place of its first one.
    let mut first: HashMap<(bool, Option<u32>), u16> = HashMap::new();
    for one in &all {
        let least = first
            .entry((one.key.is_open, one.key.pid))
            .or_insert(one.key.port);
        *least = one.key.port.min(*least);
    }
    all.sort_by_key(|one| {
        let place = first[&(one.key.is_open, one.key.pid)];
        (!one.key.is_open, place, one.key.pid, one.key.port)
    });
    all
}

fn is_local(port: &Port) -> bool {
    let address = port.address.as_str();
    ["127.", "::ffff:127."]
        .iter()
        .any(|start| address.starts_with(start))
        || address == "::1"
}

/// `0.0.0.0` and its like in words.
fn places(addresses: &[String]) -> String {
    let mut places: Vec<&str> = addresses
        .iter()
        .map(|address| match address.as_str() {
            "0.0.0.0" | "::" | "*" => "everywhere",
            other => other,
        })
        .collect();
    places.dedup();
    places.join(", ")
}

/// How many ports others can reach.
pub fn open_ports(app: &App) -> usize {
    let open = app.model.now.ports.iter().filter(|port| !is_local(port));
    let open: HashSet<(&str, u16, Option<u32>)> = open
        .map(|port| (port.protocol.as_str(), port.port, port.pid))
        .collect();
    open.len()
}

pub fn ports(app: &mut App, buf: &mut Buffer, area: Rect) {
    let all = listeners(app);
    let open = all.iter().filter(|port| port.key.is_open).count();
    let says = sums(&[(all.len() - open, "more only for this machine", TEXT)]);
    let word = if open == 1 {
        "is open to the network"
    } else {
        "are open to the network"
    };
    let body = top(app, buf, area, open, word, says);
    let mut lines = Vec::new();
    for (section, title) in [
        (Section::Open, "OPEN TO THE NETWORK"),
        (Section::Local, "ONLY THIS MACHINE"),
    ] {
        let own: Vec<&Listener> = all
            .iter()
            .filter(|one| one.key.section() == section)
            .collect();
        if own.is_empty() {
            continue;
        }
        let is_folded = app.folded.contains(&section);
        let mut line = Item::new(Pick::Section(section), title);
        (line.arrow, line.note) = (Some(is_folded), own.len().to_string());
        lines.push(line);
        if is_folded {
            continue;
        }
        let mut above = None;
        for one in own {
            let name = if one.program.is_empty() {
                "not known"
            } else {
                &one.program
            };
            let mut line = Item::new(Pick::Port(one.key.clone()), name);
            line.before = format!("{:>5} ", one.key.port);
            line.group = one.group;
            line.cells = vec![one.key.protocol.clone(), places(&one.addresses)];
            line.is_faint = one.key.pid.is_none();
            // The numbers are those of the whole program, so they stand only at its first port.
            let program = one.group.and_then(|id| app.model.program(id));
            if above.is_some() && above == one.key.pid {
                (line.of, line.is_faint) = (Of::Above, true);
                line.about = "the same program".into();
            } else if let Some(program) = program {
                line.used = Some(program.now);
                line.of = Of::Group(program.id);
                line.about = main_process(app, program);
                let group = &app.model.groups[program.id].name;
                if **group != *name {
                    line.note = group.to_string();
                }
            }
            above = one.key.pid;
            lines.push(line);
        }
    }
    let table = Table {
        title: "PORTS",
        note: "and the programs that listen on them",
        heads: &[Column::left("kind", 4), Column::rest("address")],
        items: &lines,
        focus: Focus::Both,
        least: match area.width {
            150.. => 40,
            80.. => 22,
            _ => 0,
        },
        mood: mood(app, Page::Ports),
    };
    with_rest(app, buf, body, &table, 0, "port");
}
