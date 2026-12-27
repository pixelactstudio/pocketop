//! Services, containers and ports, as lists like the one of the processes.

use std::collections::{BTreeMap, HashMap, HashSet};

use kit::rows::{Sort, View};
use kit::{Container, Port, Service, ServiceState};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick, Section};
use crate::grid::{Air, pad, surface};
use crate::layers::What;
use crate::model::{Gid, Program, Use, unit_name};
use crate::paint::*;
use crate::processes::{self, filter_words, fold_button};
use crate::table::{self, Head, Lanes, Line, Table};
use crate::words::{count, short, width};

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

/// The line under the pages: how many there are.
pub fn tools(app: &mut App, buf: &mut Buffer, line: Rect) {
    let now = &app.model.now;
    let mut parts: Vec<(String, Rgb)> = match app.page {
        Page::Services => {
            let of = |state| now.services.iter().filter(|one| one.state == state).count();
            let runs = of(ServiceState::Running) + of(ServiceState::Changing);
            vec![
                (count(runs, "service runs", "services run"), HIGH),
                (format!("{} failed", of(ServiceState::Failed)), WARN),
                (format!("{} stopped", of(ServiceState::Stopped)), TEXT),
            ]
        }
        Page::Containers => {
            let run = now.containers.iter().filter(|one| one.running).count();
            let stopped = now.containers.len() - run;
            vec![
                (count(run, "container runs", "containers run"), HIGH),
                (format!("{stopped} stopped"), TEXT),
            ]
        }
        _ => {
            let all = ports(app);
            let open = all.iter().filter(|port| port.key.is_open).count();
            let text = count(
                open,
                "port is open to the network",
                "ports are open to the network",
            );
            let local = format!("{} only on this machine", all.len() - open);
            vec![(text, HIGH), (local, TEXT)]
        }
    };
    parts.retain(|part| !part.0.starts_with("0 "));
    let mut x = line.x + 1;
    for (n, (text, color)) in parts.iter().enumerate() {
        let room = line.right().saturating_sub(x);
        x = if n == 0 {
            bold(buf, x, line.y, room, text, *color)
        } else {
            put(buf, x, line.y, room, text, *color)
        } + 3;
    }
    if app.page == Page::Containers && !app.shown.is_empty() {
        x = fold_button(app, buf, x, line.y) + 3;
    }
    if app.page == Page::Services {
        let spot = button(buf, x, line.y, "r  restart", false);
        app.hit(spot, Hit::Key(KeyCode::Char('r')));
        x = spot.right() + 3;
    }
    filter_words(app, buf, x, line);
}

/// Trouble first, then like the page is sorted.
fn order(app: &App, lines: &mut [Line]) {
    let size = |line: &Line| {
        let long = line
            .group
            .and_then(|id| app.model.program(id))
            .map_or(Use::default(), |program| program.long);
        match app.rows.sort {
            Sort::Cpu => What::Cpu.of(&long),
            Sort::Memory => What::Memory.of(&long),
            Sort::Disk => What::Disk.of(&long),
            Sort::Network => What::Network.of(&long),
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

pub fn services(app: &mut App, buf: &mut Buffer, body: Rect) {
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
        let mut line = Line::new(Pick::Service(service.name.clone()), name);
        line.group = program.map(|program| program.id);
        line.used = program.map(|program| program.now);
        line.lanes = line.group.map_or(Lanes::None, Lanes::Group);
        line.is_faint = line.used.is_none_or(|used| What::Cpu.of(&used) < 0.05);
        let state = state_since(service, now);
        if service.state == ServiceState::Running {
            let pids = program.map_or(0, |program| program.pids.len());
            line.note = number_of(pids);
        } else {
            line.instead = Some(state.unwrap_or_else(|| "failed".into()));
        }
        let age = service.since.map(|since| short(now - since / 1000));
        let age = age.filter(|_| line.instead.is_none());
        line.cells = vec![age.unwrap_or_default(), service.description.clone()];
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
    let runs = |one: &&Service| one.state != ServiceState::Stopped;
    let whole = app.model.now.services.iter().filter(runs).count();
    let per = (body.width.saturating_sub(4) / 27).max(1);
    let rows = names.len().div_ceil(per.into()) as u16;
    let rest = below(app, body, whole, rows);
    let list = Rect {
        height: body.height - rest,
        ..body
    };
    let each = high_rows(app, list, whole, &mut lines);
    let heads = [
        Head {
            text: "runs for",
            width: 8,
            is_right: true,
        },
        Head {
            text: "what it is",
            width: 0,
            is_right: false,
        },
    ];
    let table = Table {
        title: "SERVICES",
        heads: &heads,
        lines: &lines,
        least: if body.width >= 160 { 66 } else { 10 },
        each,
        is_stacked: true,
    };
    let y = table::page(app, buf, list, &table, whole);
    if rest > 0 {
        let area = self::stopped(app, buf, Rect { y, ..body }, rest, number);
        flow(buf, area, &names, per);
    }
}

/// How many processes a thing has, when it is not the usual one.
fn number_of(pids: usize) -> String {
    match pids {
        0 | 1 => String::new(),
        _ => format!("×{pids}"),
    }
}

/// When the lines of a page have two rows, there is room for the kind of each below its name.
fn high_rows(app: &App, body: Rect, whole: usize, lines: &mut [Line]) -> u16 {
    let each = table::rows_of_each(body, whole, 3);
    if each > 1 {
        for line in lines {
            let program = line.group.and_then(|id| app.model.program(id));
            let pids = program.map_or(0, |program| program.pids.len());
            let is_free = line.note.is_empty() || line.note.starts_with('×');
            if line.is_head && line.instead.is_none() && is_free && pids > 0 {
                line.note = count(pids, "process", "processes");
            }
        }
    }
    each
}

fn program_of<'a>(app: &'a App, service: &str) -> Option<&'a Program> {
    app.model.program(app.model.id(&unit_name(service)?)?)
}

/// Rows for the panel of what does not run, with what is around it. A long list above keeps most of the
/// page.
fn below(app: &App, body: Rect, lines: usize, wanted: u16) -> u16 {
    if wanted == 0 {
        return 0;
    }
    let around = Air::new(body).around();
    if app.folded.contains(&Section::Stopped) {
        return 1 + around;
    }
    let left = body
        .height
        .saturating_sub(lines as u16 + body.height / 5 + around * 2 + 2);
    (wanted + 1 + around).min(left.max(body.height / 5).max(1 + around))
}

/// The panel of what does not run, at the top of a place. Returns the rows below its title, which opens
/// and closes it.
fn stopped(app: &mut App, buf: &mut Buffer, body: Rect, rows: u16, number: usize) -> Rect {
    let around = Air::new(body).around();
    let half = around / 2;
    let panel = Rect {
        y: body.y + 1,
        height: rows - around,
        ..body
    };
    surface(buf, panel, half > 0);
    let pick = Pick::Section(Section::Stopped);
    let is_folded = app.folded.contains(&Section::Stopped);
    let line = Rect { height: 1, ..panel };
    if app.picked.as_ref() == Some(&pick) {
        ground(buf, line, LIT);
    }
    let pad = pad(panel);
    let arrow = if is_folded { "▸" } else { "▾" };
    dot(buf, panel.x + pad, line.y, arrow, HIGH);
    let title = format!("{number} STOPPED");
    bold(buf, panel.x + pad + 2, line.y, 30, &title, HIGH);
    app.hit(line, Hit::Pick(pick.clone()));
    let fold = Rect {
        width: pad + 2,
        ..line
    };
    app.hit(fold, Hit::Fold(pick.clone()));
    app.order.push(pick);
    Rect {
        x: panel.x + pad,
        y: line.bottom(),
        width: panel.width - pad * 2,
        height: panel.height - 1,
    }
}

/// Names in columns, from top to bottom.
fn flow(buf: &mut Buffer, area: Rect, names: &[String], per: u16) {
    let rows = names.len().div_ceil(per.into()).min(area.height.into());
    if rows == 0 {
        return;
    }
    let each = area.width / per;
    let fits = rows * usize::from(per);
    for (n, name) in names.iter().enumerate().take(fits) {
        let x = area.x + 2 + (n / rows) as u16 * each;
        let y = area.y + (n % rows) as u16;
        if n + 1 == fits && names.len() > fits {
            let more = format!("and {} more", names.len() - n);
            put(buf, x, y, each - 2, &more, TEXT);
        } else {
            put(buf, x, y, each - 2, name, DIM);
        }
    }
}

pub fn containers(app: &mut App, buf: &mut Buffer, body: Rect) {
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

    let mut lines: Vec<Line> = Vec::new();
    for row in &app.shown {
        let mut line = processes::line(app, row);
        let command = line.cells.pop().unwrap_or_default();
        let age = line.cells.pop().unwrap_or_default();
        line.cells = vec![age, command];
        let is_first = lines.last().is_none_or(|above| above.group != line.group);
        if let Some(container) = all.iter().find(|one| one.name == row.group && is_first) {
            let (since, health) = state(&container.status);
            line.cells = vec![since.into(), container.image.clone()];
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
        let mut line = Line::new(pick, &container.name);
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
    // A container with more than one process has a line for itself and one for each of them.
    let lines_of = |one: &Container| {
        let program = app.model.id(&one.name).and_then(|id| app.model.program(id));
        match program.map_or(1, |program| program.pids.len()) {
            0 | 1 => 1,
            pids => pids + 1,
        }
    };
    let whole = all.iter().filter(|one| one.running).map(lines_of).sum();
    let rest = below(app, body, whole, stopped.len() as u16);
    let area = Rect {
        height: body.height - rest,
        ..body
    };
    let each = high_rows(app, area, whole, &mut lines);
    let heads = [
        Head {
            text: "runs for",
            width: 10,
            is_right: true,
        },
        Head {
            text: "image, or command",
            width: 0,
            is_right: false,
        },
    ];
    let table = Table {
        title: "CONTAINERS",
        heads: &heads,
        lines: &lines,
        least: if body.width >= 160 { 66 } else { 12 },
        each,
        is_stacked: true,
    };
    let y = table::page(app, buf, area, &table, whole);
    if rest == 0 {
        return;
    }
    let area = self::stopped(app, buf, Rect { y, ..body }, rest, stopped.len());
    let long = stopped.iter().map(|one| width(&one.name)).max();
    let long = (long.unwrap_or(0) + 3).min(area.width / 3);
    for (n, (container, y)) in stopped.iter().zip(area.top()..area.bottom()).enumerate() {
        let x = area.x + 2;
        if y + 1 == area.bottom() && stopped.len() > n + 1 {
            let more = format!("and {} more", stopped.len() - n);
            put(buf, x, y, 30, &more, TEXT);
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
fn ports(app: &App) -> Vec<Listener> {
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

/// Whether the filter shows this one.
fn is_wanted(app: &App, one: &Listener) -> bool {
    let group = one.group.map_or("", |id| &app.model.groups[id].name);
    let port = one.key.port.to_string();
    app.fits_filter(&[&port, &one.program, group, &one.key.protocol])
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

pub fn ports_page(app: &mut App, buf: &mut Buffer, body: Rect) {
    let mut all = ports(app);
    let whole = all.len() + 2;
    all.retain(|one| is_wanted(app, one));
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
        let mut line = Line::new(Pick::Section(section), title);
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
            let mut line = Line::new(Pick::Port(one.key.clone()), name);
            line.before = format!(" {:>5} ", one.key.port);
            line.group = one.group;
            line.cells = vec![one.key.protocol.clone(), places(&one.addresses)];
            line.is_faint = one.key.pid.is_none();
            // The numbers are those of the whole program, so they stand only at its first port.
            let program = one.group.and_then(|id| app.model.program(id));
            if above.is_some() && above == one.key.pid {
                line.is_faint = true;
            } else if let Some(program) = program {
                line.used = Some(program.now);
                line.lanes = Lanes::Group(program.id);
                let group = &app.model.groups[program.id].name;
                if **group != *name {
                    line.note = group.to_string();
                }
            }
            above = one.key.pid;
            lines.push(line);
        }
    }
    let heads = [
        Head {
            text: "kind",
            width: 4,
            is_right: false,
        },
        Head {
            text: "address",
            width: 0,
            is_right: false,
        },
    ];
    let least = match body.width {
        160.. => 66,
        100.. => 22,
        _ => 0,
    };
    let table = Table {
        title: "PORTS",
        heads: &heads,
        lines: &lines,
        least,
        each: table::rows_of_each(body, whole, 2),
        is_stacked: false,
    };
    table::page(app, buf, body, &table, whole);
}
