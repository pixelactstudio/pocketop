//! Services, containers and ports, as rows of the same table.

use std::collections::{HashMap, HashSet};

use kit::rows::{Sort, View};
use kit::{Event, Port, Service, ServiceState};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick, Section};
use crate::map::Measure;
use crate::model::{CPU, Gid, MEMORY, Program, Who, unit_name};
use crate::paint::*;
use crate::table::{Head, Line, Source, Table};
use crate::words::{count, short, to_minutes, weekday, width};
use crate::{alerts, home, processes};

/// The name of a service without the ending that all of them have.
pub fn unit(name: &str) -> &str {
    name.trim_end_matches(".service")
}

/// How a service is, and since when. `now` is in seconds.
pub fn state_since(service: &Service, now: i64) -> String {
    let time = service.since.map(|since| short(now - since / 1000));
    let (word, time) = match service.state {
        ServiceState::Running => ("runs", time.map(|time| format!("for {time}"))),
        ServiceState::Failed => ("failed", time.map(|time| format!("{time} ago"))),
        ServiceState::Stopped => ("stopped", time.map(|time| format!("{time} ago"))),
        ServiceState::Changing => ("changing", time.map(|time| format!("for {time}"))),
    };
    time.map_or(word.into(), |time| format!("{word} {time}"))
}

const fn head(text: &'static str, width: u16, is_right: bool) -> Head {
    Head {
        text,
        width,
        is_right,
    }
}

const SERVICE: [Head; 2] = [head("runs for", 8, true), head("what it is", 0, false)];
const CONTAINER: [Head; 2] = [
    head("runs for", 10, false),
    head("image, or command", 0, false),
];
const PORT: [Head; 2] = [head("kind", 4, false), head("address", 0, false)];

/// The rows, and below a short list what happened to such things.
fn page(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    title: &str,
    lines: &[Line],
    heads: &[Head],
    kind: &str,
) {
    let lens = if area.height >= 30 { 4 } else { 0 };
    let body = Rect {
        y: area.y + 1,
        height: area.height - 1 - lens,
        ..area
    };
    fill(buf, body, LAND);
    let events = events(app, kind);
    // Events have some room when there are any, as long as every row still has one.
    let wish = events.len().min(6) as u16 + 2;
    let room = body.height.saturating_sub(1);
    let left = room.saturating_sub(lines.len() as u16);
    let kept = if events.is_empty() || left < 5 {
        0
    } else {
        wish.min(left)
    };
    let list = Rect {
        height: (lines.len() as u16 * 3).min(room - kept) + 1,
        ..body
    };
    let end = Table::new(list, lines, heads, None).draw(app, buf, title, lines, 3);
    if lines.is_empty() {
        processes::nothing(app, buf, body);
    }
    let y = end.max(body.y + 4) + 1;
    if y + 3 <= body.bottom() && !events.is_empty() {
        let place = Rect {
            y,
            height: body.bottom() - y,
            ..body
        };
        fill(
            buf,
            Rect {
                y: y - 1,
                height: 1,
                ..body
            },
            GROUND,
        );
        happened(app, buf, place, &events);
    }
    if lens > 0 {
        let place = Rect {
            y: body.bottom() + 1,
            height: lens - 1,
            ..area
        };
        note(app, buf, place);
    }
}

/// How many there are, on the first row of a page, and what one can do there.
fn counts(app: &mut App, buf: &mut Buffer, area: Rect, texts: &[(String, Rgb)]) {
    let row = Rect { height: 1, ..area };
    fill(buf, row, HEAD);
    let mut x = row.x + 1;
    for (n, (text, color)) in texts
        .iter()
        .filter(|one| !one.0.starts_with("0 "))
        .enumerate()
    {
        x = if n == 0 {
            bold(buf, x, row.y, row.width, text, *color)
        } else {
            put(buf, x, row.y, row.width, text, *color)
        } + 3;
    }
    let keys: &[(&str, char)] = match app.page {
        Page::Services => &[("r  restart", 'r')],
        Page::Containers => &[("a  fold all", 'a')],
        _ => &[],
    };
    for (text, key) in keys {
        let spot = button(buf, x, row.y, text, false);
        app.hit(spot, Hit::Key(KeyCode::Char(*key)));
        x = spot.right() + 1;
    }
    let is_wide = row.width >= 120;
    let legend = home::scale_width(is_wide);
    if x + 1 + legend <= row.right() {
        home::scale(buf, row.right() - legend, row.y, is_wide);
    }
}

/// What is picked, in words, at the foot of a list.
fn note(app: &mut App, buf: &mut Buffer, area: Rect) {
    let service = match &app.picked {
        Some(Pick::Service(name)) => app.model.now.services.iter().find(|one| one.name == *name),
        _ => None,
    };
    if let Some(service) = service {
        let service = service.clone();
        fill(buf, area, LAND);
        fill(buf, Rect { height: 1, ..area }, HEAD);
        let end = area.right() - 1;
        let x = bold(
            buf,
            area.x + 1,
            area.y,
            area.width / 2,
            unit(&service.name),
            HIGH,
        );
        put(buf, x + 2, area.y, end - x - 2, &service.description, TEXT);
        let state = state_since(&service, app.model.now.time / 1000);
        let boot = match service.enabled {
            Some(true) => "starts with the computer",
            Some(false) => "does not start by itself",
            None => "",
        };
        let again = service.restarts.filter(|number| *number > 0);
        let again = again.map_or(String::new(), |number| {
            count(number as usize, "restart", "restarts")
        });
        let color = if service.state == ServiceState::Failed {
            WARN
        } else {
            HIGH
        };
        let texts = [(state.as_str(), color), (boot, TEXT), (&again, TEXT)];
        say(buf, area.x + 1, area.y + 1, end, &texts);
        let text = if service.pid.is_some() {
            "enter shows its processes, r restarts it"
        } else {
            "r starts it again"
        };
        put(buf, area.x + 1, area.y + 2, end - area.x - 1, text, DIM);
        return;
    }
    let group = app
        .picked_group()
        .filter(|id| app.model.program(*id).is_some());
    if let Some(id) = group {
        // The words are the same as those of its block on the map.
        let name = app.model.groups[id].name.to_string();
        let old = app.picked.replace(Pick::Row(kit::rows::Key::Group(name)));
        home::closer(app, buf, area);
        app.picked = old;
        return;
    }
    fill(buf, area, LAND);
    fill(buf, Rect { height: 1, ..area }, HEAD);
    let text = if app.picked.is_some() {
        "It does not run, so there is no more to say."
    } else {
        "Pick one with ↑ and ↓, or with a click."
    };
    put(buf, area.x + 1, area.y, area.width - 2, text, TEXT);
    let text = "Its block has the color of its work, as on the map. The words about it stand here.";
    put(buf, area.x + 1, area.y + 1, area.width - 2, text, DIM);
}

/// Trouble first, then as the page is sorted.
fn order(app: &App, lines: &mut [Line]) {
    let size = |line: &Line| {
        let Source::Live(Who::Group(id)) = line.source else {
            return 0.0;
        };
        let long = app.model.program(id).map(|program| program.long);
        let long = long.unwrap_or_default();
        match app.rows.sort {
            Sort::Cpu => long[CPU],
            Sort::Memory => long[MEMORY],
            Sort::Disk => Measure::Disk.of(&long),
            Sort::Network => Measure::Network.of(&long),
            Sort::Name => 0.0,
        }
    };
    lines.sort_by(|a, b| {
        let trouble = b.says.is_some().cmp(&a.says.is_some());
        trouble
            .then_with(|| size(b).total_cmp(&size(a)))
            .then_with(|| a.name.cmp(&b.name))
    });
}

pub fn services(app: &mut App, buf: &mut Buffer, area: Rect) {
    let now = app.model.now.time / 1000;
    let all = std::mem::take(&mut app.model.now.services);
    let mut lines = Vec::new();
    let mut quiet = Vec::new();
    for service in &all {
        let name = unit(&service.name);
        if !app.fits_filter(&[name, &service.description]) {
            continue;
        }
        let mut line = Line::new(Some(Pick::Service(service.name.clone())), name);
        let age = service.since.map(|since| short(now - since / 1000));
        line.cells = vec![age.unwrap_or_default(), service.description.clone()];
        line.below.clone_from(&service.description);
        if service.state == ServiceState::Stopped {
            line.cells[0].clear();
            line.depth = 1;
            let since = state_since(service, now);
            line.says = Some((since, None));
            quiet.push(line);
            continue;
        }
        if let Some(program) = program_of(app, &service.name) {
            line = line.using(&app.model.here.group(program.id));
            line.source = Source::Live(Who::Group(program.id));
        } else if let Some(memory) = service.memory {
            // Its processes are not known, but the system says what it uses.
            line.numbers[1] = crate::words::bytes(memory as f64);
        }
        if service.state != ServiceState::Running {
            line.cells[0].clear();
            line.says = Some((state_since(service, now), Some(WARN)));
        }
        lines.push(line);
    }
    order(app, &mut lines);
    quiet.sort_by(|a, b| a.name.cmp(&b.name));
    let failed = all.iter().filter(|one| one.state == ServiceState::Failed);
    let failed = failed.count();
    let texts = [
        (format!("{} run", lines.len().saturating_sub(failed)), HIGH),
        (format!("{failed} failed"), WARN),
        (format!("{} stopped", quiet.len()), TEXT),
    ];
    app.model.now.services = all;
    counts(app, buf, area, &texts);
    if !quiet.is_empty() {
        let is_folded = app.folded.contains(&Section::Stopped);
        let text = format!("{} stopped", quiet.len());
        let note = if is_folded {
            "space shows them".into()
        } else {
            String::new()
        };
        let title = Pick::Section(Section::Stopped);
        lines.push(Line::title(title, &text, note, is_folded));
        if !is_folded {
            lines.append(&mut quiet);
        }
    }
    page(app, buf, area, "services", &lines, &SERVICE, "service");
}

fn program_of<'a>(app: &'a App, service: &str) -> Option<&'a Program> {
    app.model.program(app.model.id(&unit_name(service)?)?)
}

/// What happened to services, containers or ports, the newest first.
fn events(app: &mut App, kind: &str) -> Vec<Event> {
    if !app.has_agent() {
        return Vec::new();
    }
    app.past.need(100);
    alerts::events(app, |one| one == kind)
}

/// Below a short list: what happened to such things. A click shows the time of it.
fn happened(app: &mut App, buf: &mut Buffer, area: Rect, events: &[Event]) {
    fill(buf, area, LAND);
    fill(buf, Rect { height: 1, ..area }, HEAD);
    let x = bold(buf, area.x + 1, area.y, 30, "WHAT HAPPENED", TEXT);
    put(buf, x + 2, area.y, 40, "a click shows that time", DIM);
    let long = events.iter().take(60).map(|event| width(&event.sentence()));
    let wide = (long.max().unwrap_or(0) + 23).clamp(44, 80);
    let per = (area.width / wide).clamp(1, 4);
    let rows = area.height - 1;
    let each = area.width / per;
    for (n, event) in events.iter().take(usize::from(rows * per)).enumerate() {
        let (column, row) = (n as u16 / rows, n as u16 % rows);
        let spot = Rect::new(area.x + column * each, area.y + 1 + row, each - 1, 1);
        let time = format!("{} {}", weekday(event.time), to_minutes(event.time));
        put(buf, spot.x + 1, spot.y, 17, &time, DIM);
        let color = trouble(event.trouble());
        let room = spot.width.saturating_sub(20);
        put(buf, spot.x + 19, spot.y, room, &event.sentence(), color);
        app.hit(spot, Hit::Time(event.time));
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

    let mut lines: Vec<Line> = Vec::new();
    let mut last = "";
    for row in &app.shown {
        let mut line = processes::line(app, row);
        let command = line.cells.pop().unwrap_or_default();
        let age = line.cells.pop().unwrap_or_default();
        line.cells = vec![age, command];
        if let Some(container) = all
            .iter()
            .find(|one| one.name == row.group && last != row.group)
        {
            let (since, health) = state(&container.status);
            line.below.clone_from(&container.image);
            line.cells = vec![since.into(), container.image.clone()];
            if !matches!(health, "" | "healthy") {
                line.note = health.trim_start_matches("health: ").into();
            }
        }
        last = &row.group;
        lines.push(line);
    }
    // Without the right to see their processes, only what the engine says is known.
    let seen: HashSet<&str> = app.shown.iter().map(|row| row.group.as_str()).collect();
    let is_unseen = |name: &str| fits.contains(name) && !seen.contains(name);
    for container in all.iter().filter(|one| one.running && is_unseen(&one.name)) {
        let pick = Pick::Container(container.name.clone());
        let cpu = container.cpu.map_or(0.0, f64::from) / app.model.cores as f64;
        let memory = container.memory.unwrap_or(0) as f64;
        let mut line =
            Line::new(Some(pick), &container.name).using(&[cpu, memory, 0.0, 0.0, 0.0, 0.0]);
        line.cells = vec![state(&container.status).0.into(), container.image.clone()];
        lines.push(line);
    }
    let stopped = all
        .iter()
        .filter(|one| !one.running && fits.contains(one.name.as_str()));
    let stopped: Vec<_> = stopped.collect();
    let running = all.iter().filter(|one| one.running).count();
    let texts = [
        (count(running, "runs", "run"), HIGH),
        (format!("{} stopped", stopped.len()), TEXT),
    ];
    counts(app, buf, area, &texts);
    if !stopped.is_empty() {
        let is_folded = app.folded.contains(&Section::Stopped);
        let title = Pick::Section(Section::Stopped);
        let text = format!("{} stopped", stopped.len());
        lines.push(Line::title(title, &text, String::new(), is_folded));
        for one in stopped.iter().filter(|_| !is_folded) {
            let pick = Pick::Container(one.name.clone());
            let mut line = Line::new(Some(pick), &one.name);
            line.depth = 1;
            line.below.clone_from(&one.image);
            line.says = Some((one.status.to_lowercase(), None));
            line.cells = vec![String::new(), one.image.clone()];
            lines.push(line);
        }
    }
    page(
        app,
        buf,
        area,
        "containers",
        &lines,
        &CONTAINER,
        "container",
    );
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

pub fn ports(app: &mut App, buf: &mut Buffer, area: Rect) {
    let all = listeners(app);
    let mut lines = Vec::new();
    let mut seen = HashSet::new();
    for (section, title) in [
        (Section::Open, "open to the network"),
        (Section::Local, "only for this computer"),
    ] {
        let own: Vec<&Listener> = all
            .iter()
            .filter(|one| one.key.section() == section)
            .collect();
        if own.is_empty() {
            continue;
        }
        let is_folded = app.folded.contains(&section);
        let note = count(own.len(), "port", "ports");
        lines.push(Line::title(Pick::Section(section), title, note, is_folded));
        for one in own.iter().filter(|_| !is_folded) {
            let program = if one.program.is_empty() {
                "not known"
            } else {
                &one.program
            };
            let name = format!("{:>5}  {program}", one.key.port);
            let mut line = Line::new(Some(Pick::Port(one.key.clone())), &name);
            let place = places(&one.addresses);
            line.cells = vec![one.key.protocol.clone(), place.clone()];
            let about = match one.group {
                // A wide list has columns for these.
                Some(id) if area.width >= home::WIDE => home::kind(app, id),
                _ => format!("{}, {place}", one.key.protocol),
            };
            line.below = format!("       {about}");
            // The numbers are those of the whole program, so they stand only at its first port.
            if let Some(id) = one.group.filter(|id| app.model.program(*id).is_some()) {
                let used = app.model.here.group(id);
                if seen.insert(id) {
                    line = line.using(&used);
                    line.source = Source::Live(Who::Group(id));
                } else {
                    line.work = used[CPU];
                    let name = &app.model.groups[id].name;
                    line.says = Some((format!("also {name}, see above"), None));
                }
                let group = &app.model.groups[id].name;
                if **group != *program {
                    line.note = group.to_string();
                }
            } else {
                line.says = Some(("the system does not say whose it is".into(), None));
            }
            lines.push(line);
        }
    }
    let open = all.iter().filter(|one| one.key.is_open).count();
    let texts = [
        (format!("{open} open to the network"), HIGH),
        (format!("{} only here", all.len() - open), TEXT),
    ];
    counts(app, buf, area, &texts);
    page(app, buf, area, "ports", &lines, &PORT, "port");
}
