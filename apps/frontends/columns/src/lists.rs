//! Services, containers and ports, as rows of the same table. What does not run stands below, by name.

use std::collections::{BTreeMap, HashMap, HashSet};

use kit::rows::{Sort, View};
use kit::{Event, Port, Service, ServiceState};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::about;
use crate::app::{App, Hit, Pick, Section};
use crate::grid::{TALL, What, columns, least, tiles};
use crate::head::Corner;
use crate::model::{CPU, Gid, MEMORY, Program, Use, unit_name};
use crate::paint::*;
use crate::processes::{self, Frame, fold_button, nothing};
use crate::table::{Head, Lanes, Line, Table, Words, height, spread};
use crate::words::{count, short, to_minutes, weekday, width};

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

/// Cells for a stopped service.
const STOPPED: u16 = 72;
/// Rows that the events keep below a short list.
const EVENTS: usize = 6;
/// Rows of the smallest head of a high page, with the titles of the list.
const HEAD_ROWS: usize = 14;

const HEADS: [[Head; 2]; 3] = {
    const fn two(
        first: &'static str,
        width: u16,
        is_right: bool,
        second: &'static str,
    ) -> [Head; 2] {
        [
            Head {
                text: first,
                width,
                is_right,
            },
            Head {
                text: second,
                width: 0,
                is_right: false,
            },
        ]
    }
    [
        two("runs for", 8, true, "what it is"),
        two("runs for", 10, true, "image, or command"),
        two("kind", 4, false, "address"),
    ]
};

/// How many there are, each with its color.
type Counts = Vec<(String, Rgb)>;

/// The words over the names: how many there are, and what is picked.
fn corner(app: &mut App, buf: &mut Buffer, frame: &Frame, counts: Counts, has_folds: bool) {
    let mut corner = Corner::new(frame.corner);
    let Some(y) = corner.row() else { return };
    let grid = &frame.grid;
    let mut x = grid.x;
    let mut all = counts.into_iter().filter(|one| !one.0.starts_with("0 "));
    if let Some((text, color)) = all.next() {
        x = bold(buf, x, y, grid.names, &text, color) + 3;
    }
    for (text, color) in all {
        if x + width(&text) <= grid.end() {
            x = put(buf, x, y, width(&text), &text, color) + 3;
        }
    }
    if app.page == crate::app::Page::Services && x + 12 <= grid.end() {
        let spot = button(buf, x, y, "r  restart", false);
        app.hit(spot, Hit::Key(KeyCode::Char('r')));
        x = spot.right() + 1;
    }
    if has_folds {
        fold_button(app, buf, x, y, grid.end());
    }
    if corner.left() > 2 {
        corner.air();
    }
    about::draw(app, buf, &mut corner);
}

/// Trouble first, then as the page is sorted.
fn order(app: &App, lines: &mut [Line]) {
    let size = |line: &Line| {
        let program = line.group.and_then(|id| app.model.program(id));
        let long = program.map_or(Use::default(), |program| program.long);
        match app.rows.sort {
            Sort::Cpu => long[CPU],
            Sort::Memory => long[MEMORY],
            Sort::Disk => What::Disk.sum(&long),
            Sort::Network => What::Network.sum(&long),
            Sort::Name => 0.0,
        }
    };
    lines.sort_by(|a, b| {
        let trouble = b.trouble.is_some().cmp(&a.trouble.is_some());
        trouble
            .then_with(|| size(b).total_cmp(&size(a)))
            .then_with(|| a.name.cmp(&b.name))
    });
}

pub fn services(app: &mut App, buf: &mut Buffer, area: Rect) {
    let services = app.model.now.services.iter();
    let quiet = services.filter(|one| one.state == ServiceState::Stopped);
    let (quiet, all) = (quiet.count(), app.model.now.services.len());
    let per = columns(area.width, quiet, STOPPED);
    let events = events(app, "service");
    let rows = if area.height >= TALL {
        let below = with_title(quiet.div_ceil(per.into())) + event_rows(&events, area.width);
        wanted(area, all - quiet, 2, below)
    } else {
        all + 2
    };
    let frame = Frame::new(app, buf, area, rows);
    let now = app.model.now.time / 1000;
    let mut lines = Vec::new();
    let mut quiet: Vec<Line> = Vec::new();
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
            let mut line = Line::new(Some(Pick::Service(service.name.clone())), name);
            let since = service.since.map(|since| short(now - since / 1000));
            line.cells = vec![since.unwrap_or_default(), service.description.clone()];
            line.is_faint = true;
            quiet.push(line);
            continue;
        }
        let program = program_of(app, &service.name);
        let mut line = Line::new(Some(Pick::Service(service.name.clone())), name);
        line.group = program.map(|program| program.id);
        line.used = line.group.map(|id| frame.scene.here.group(id));
        line.lanes = line.group.map_or(Lanes::None, Lanes::Group);
        line.below = program.map_or(String::new(), |program| main_command(app, program));
        line.is_faint = line.used.is_none_or(|used| used[CPU] < 0.05);
        if service.state != ServiceState::Running {
            let state = state_since(service, now);
            line.trouble = Some(state.unwrap_or_else(|| "failed".into()));
        }
        let age = service.since.map(|since| short(now - since / 1000));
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
    let failed = all.iter().filter(|one| one.state == ServiceState::Failed);
    let counts = vec![
        (
            count(
                lines.len() - failed.clone().count().min(lines.len()),
                "runs",
                "run",
            ),
            HIGH,
        ),
        (format!("{} failed", failed.count()), WARN),
        (format!("{number} stopped"), TEXT),
    ];
    app.model.now.services = all;
    order(app, &mut lines);
    corner(app, buf, &frame, counts, false);

    let title = count(lines.len(), "SERVICE", "SERVICES");
    let per = (area.width / 30).max(1);
    let quiet_per = columns(area.width, quiet.len(), STOPPED);
    // With room for all, what does not run has as many words as the others. Else only names.
    let quiet_rows = quiet.len().div_ceil(quiet_per.into());
    let has_rows = lines.len() + quiet_rows + 2 <= frame.body.height.into();
    let wanted = if has_rows {
        quiet_rows
    } else {
        names.len().div_ceil(per.into())
    };
    let words = words(&frame, lines.iter().chain(&quiet), &HEADS[0]);
    let room = Room {
        stopped: wanted as u16,
        events: event_rows(&events, frame.body.width),
        most: 3,
        is_sorted: true,
    };
    let rest = list(app, buf, &frame, &words, &title, &mut lines, room);
    frame.glow(buf, rest.y);
    let mut end = rest.y;
    if rest.height > 0 {
        let below = stopped_part(app, buf, &frame, rest, number);
        end = below.y + if below.height == 0 { 0 } else { wanted as u16 };
        if has_rows && quiet_per > 1 {
            for (spot, line) in tiles(buf, below, quiet.len(), STOPPED)
                .into_iter()
                .zip(&quiet)
            {
                stopped_service(app, buf, spot, line);
            }
        } else if has_rows {
            let table = frame.table(&words, false);
            frame.grid.rules(buf, below.top(), below.bottom());
            for (y, line) in (below.top()..below.bottom()).zip(&quiet) {
                table.row(app, buf, y, line);
                app.order.extend(line.pick.clone());
            }
        } else {
            flow(buf, below, &names, per);
        }
    }
    happened(app, buf, &frame, end, &events);
}

/// One of many in columns: its name, for how long it has not run, and what it is.
fn stopped_service(app: &mut App, buf: &mut Buffer, spot: Rect, line: &Line) {
    let is_picked = app.picked == line.pick;
    if is_picked {
        fill(buf, spot, PICKED);
    }
    let color = if is_picked { HIGH } else { TEXT };
    put(buf, spot.x + 3, spot.y, 22, &line.name, color);
    if let [age, what] = line.cells.as_slice() {
        right(buf, spot.x + 34, spot.y, age, DIM);
        put(
            buf,
            spot.x + 36,
            spot.y,
            spot.width.saturating_sub(37),
            what,
            DIM,
        );
    }
    if let Some(pick) = &line.pick {
        app.hit(spot, Hit::Pick(pick.clone()));
        app.order.push(pick.clone());
    }
}

/// How a program was started. Its first process speaks for all of them.
fn main_command(app: &App, program: &Program) -> String {
    let all = program
        .pids
        .iter()
        .filter_map(|pid| app.model.process(*pid));
    all.min_by_key(|process| (process.started, process.pid))
        .map_or(String::new(), |process| process.command.clone())
}

/// What happened to services, containers or ports, the newest first.
fn events(app: &mut App, kind: &str) -> Vec<Event> {
    if !app.has_agent() {
        return Vec::new();
    }
    app.past.need(100);
    crate::alerts::events(app, |one| one == kind)
}

/// Cells for something that happened: its time and its sentence.
fn event_width(events: &[Event]) -> u16 {
    let sentences: Vec<String> = events.iter().map(Event::sentence).collect();
    least(sentences.iter().map(String::as_str), 24)
}

/// Rows that the events should have below a list of this width.
fn event_rows(events: &[Event], width: u16) -> usize {
    let per = columns(width, events.len(), event_width(events));
    with_title(events.len().div_ceil(per.into()).min(EVENTS))
}

fn with_title(rows: usize) -> usize {
    if rows == 0 { 0 } else { rows + 1 }
}

/// Rows for a list on a high page: its lines are as high as they may be and as all of them fit. The graphs
/// above get the others.
fn wanted(area: Rect, lines: usize, most: usize, below: usize) -> usize {
    let room = usize::from(area.height).saturating_sub(HEAD_ROWS + below);
    let high = (room / lines.max(1)).clamp(1, most);
    lines * high + 1 + below
}

/// Below a short list: what happened to such things. A click shows the time of it.
fn happened(app: &mut App, buf: &mut Buffer, frame: &Frame, y: u16, events: &[Event]) {
    let bottom = frame.body.bottom();
    if y + 4 > bottom || events.is_empty() {
        return;
    }
    let area = Rect {
        y,
        height: bottom - y,
        ..frame.body
    };
    fill(buf, area, GROUND);
    fill(buf, Rect { height: 1, ..area }, HEAD);
    bold(
        buf,
        frame.grid.x,
        y,
        frame.grid.names,
        "WHAT HAPPENED",
        HIGH,
    );
    let below = Rect {
        y: y + 1,
        height: area.height - 1,
        ..area
    };
    for (spot, event) in tiles(buf, below, events.len(), event_width(events))
        .into_iter()
        .zip(events)
    {
        let time = format!("{} {}", weekday(event.time), to_minutes(event.time));
        put(buf, spot.x + 3, spot.y, 17, &time, DIM);
        let x = spot.x + 22;
        let color = trouble(event.trouble());
        put(buf, x, spot.y, spot.right() - x, &event.sentence(), color);
        app.hit(spot, Hit::Time(event.time));
    }
}

fn words<'a>(frame: &Frame, lines: impl Iterator<Item = &'a Line>, heads: &[Head]) -> Words {
    let names = processes::names(&frame.grid, lines);
    Words::new(&frame.grid, names, heads)
}

fn program_of<'a>(app: &'a App, service: &str) -> Option<&'a Program> {
    app.model.program(app.model.id(&unit_name(service)?)?)
}

/// What a list shares its page with.
#[derive(Clone, Copy)]
struct Room {
    /// Rows for what does not run.
    stopped: u16,
    /// Rows for what happened, with their title.
    events: usize,
    /// Rows that one line may have.
    most: u16,
    /// The first lines are the largest, so they can be higher than the others.
    is_sorted: bool,
}

/// The rows, and below them room for what does not run, with its title. A long list keeps most of the
/// page, and the lines of a short one are higher, as far as the events below keep some room. Returns the
/// room below the rows.
fn list(
    app: &mut App,
    buf: &mut Buffer,
    frame: &Frame,
    words: &Words,
    title: &str,
    lines: &mut [Line],
    room: Room,
) -> Rect {
    let body = frame.body;
    let left = body.height.saturating_sub(lines.len() as u16 + 1);
    let rest = match room.stopped {
        0 => 0,
        _ if app.folded.contains(&Section::Stopped) => 1,
        _ => (room.stopped + 1).min(left.max(body.height / 5)),
    };
    let rows = body.height.saturating_sub(rest + 1);
    if frame.is_tall {
        let high = rows.saturating_sub(room.events as u16);
        let titles = lines.iter().filter(|line| line.is_title).count();
        if room.is_sorted || usize::from(high) >= lines.len() * 2 - titles {
            spread(lines, high, room.most);
        }
    }
    let table: Table = frame.table(words, height(lines) as usize > lines.len());
    table.head(app, buf, body.y, title);
    table.rows(app, buf, body.y + 1, rows, lines);
    if lines.is_empty() {
        nothing(app, buf, frame);
    }
    // What does not run follows the rows, however few they are.
    let y = (body.y + 1 + height(lines).max(1)).min(body.bottom() - rest);
    Rect {
        y,
        height: if rest == 0 { 0 } else { body.bottom() - y },
        ..body
    }
}

/// The row that opens and closes what does not run. Returns the rows below it.
fn stopped_part(app: &mut App, buf: &mut Buffer, frame: &Frame, area: Rect, number: usize) -> Rect {
    let pick = Pick::Section(Section::Stopped);
    let is_folded = app.folded.contains(&Section::Stopped);
    fill(buf, area, GROUND);
    let line = Rect { height: 1, ..area };
    let is_picked = app.picked.as_ref() == Some(&pick);
    fill(buf, line, if is_picked { PICKED } else { HEAD });
    let x = frame.grid.x;
    put(buf, x, area.y, 1, if is_folded { "▶" } else { "▼" }, HIGH);
    let next = bold(buf, x + 2, area.y, 30, &format!("{number} STOPPED"), HIGH);
    if is_folded {
        put(buf, next + 2, area.y, 40, "space shows them", DIM);
    }
    app.hit(line, Hit::Pick(pick.clone()));
    app.hit(Rect { width: 3, ..line }, Hit::Fold(pick.clone()));
    app.order.push(pick);
    Rect {
        y: area.y + 1,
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
    let each = (area.width - 2) / per;
    let fits = rows * usize::from(per);
    for (n, name) in names.iter().enumerate().take(fits) {
        let x = area.x + 3 + (n / rows) as u16 * each;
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
    let inside = app.model.now.processes.iter();
    let inside = inside.filter(|one| one.container.is_some()).count();
    let number = app.model.now.containers.len();
    let events = events(app, "container");
    let rows = if area.height >= TALL {
        let running = app.model.now.containers.iter().filter(|one| one.running);
        let running = running.count();
        let below = with_title(number - running) + event_rows(&events, area.width);
        wanted(area, running + inside, 3, below)
    } else {
        number + inside + 2
    };
    let frame = Frame::new(app, buf, area, rows);
    let here = &frame.scene.here;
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
    processes::add_branches(&mut app.shown);

    let mut lines: Vec<Line> = Vec::new();
    for row in &app.shown {
        let mut line = processes::line(app, row, here);
        let command = line.cells.pop().unwrap_or_default();
        let age = line.cells.pop().unwrap_or_default();
        if let [pid, user] = line.cells.as_slice() {
            line.below = format!("process {pid}, as {user}");
        }
        line.cells = vec![age, command];
        let is_first = lines.last().is_none_or(|above| above.group != line.group);
        if let Some(container) = all.iter().find(|one| one.name == row.group && is_first) {
            let (since, health) = state(&container.status);
            line.below = match row.pids.len() {
                1 => line.cells.pop().unwrap_or_default(),
                number => count(number, "process", "processes"),
            };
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
        let mut line = Line::new(Some(pick), &container.name);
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
    let running = all.iter().filter(|one| one.running).count();
    let counts = vec![
        (count(running, "runs", "run"), HIGH),
        (format!("{} stopped", stopped.len()), TEXT),
    ];
    corner(app, buf, &frame, counts, !app.shown.is_empty());
    let title = count(running, "CONTAINER", "CONTAINERS");
    let wanted = stopped.len() as u16;
    let words = words(&frame, lines.iter(), &HEADS[1]);
    let room = Room {
        stopped: wanted,
        events: event_rows(&events, frame.body.width),
        most: 3,
        is_sorted: false,
    };
    let rest = list(app, buf, &frame, &words, &title, &mut lines, room);
    frame.glow(buf, rest.y);
    if rest.height == 0 {
        happened(app, buf, &frame, rest.y, &events);
        return;
    }
    let area = stopped_part(app, buf, &frame, rest, stopped.len());
    let long = stopped.iter().map(|one| width(&one.name)).max();
    let long = (long.unwrap_or(0) + 3).min(area.width / 3);
    for (n, (container, y)) in stopped.iter().zip(area.top()..area.bottom()).enumerate() {
        let x = frame.grid.x + 2;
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
    let end = area.y + stopped.len() as u16;
    happened(app, buf, &frame, end, &events);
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
    let events = events(app, "port");
    let all = listeners(app);
    let rows = if area.height >= TALL {
        // With the titles of both parts.
        wanted(area, all.len(), 2, event_rows(&events, area.width) + 2)
    } else {
        app.model.now.ports.len() + 3
    };
    let frame = Frame::new(app, buf, area, rows);
    let is_narrow = frame.grid.names < 44;
    let mut lines = Vec::new();

    let mut seen = HashSet::new();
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
        let mut line = Line::new(Some(Pick::Section(section)), title);
        (line.arrow, line.note) = (Some(is_folded), own.len().to_string());
        line.is_title = true;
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
            let mut line = Line::new(Some(Pick::Port(one.key.clone())), name);
            line.number = Some(one.key.port.to_string());
            line.group = one.group;
            let place = places(&one.addresses);
            line.cells = match one.key.protocol.as_str() {
                kind if !is_narrow => vec![kind.into(), place],
                "tcp" => vec![place],
                kind => vec![format!("{place} {kind}")],
            };
            line.is_faint = one.key.pid.is_none();
            line.is_faint |= above.is_some() && above == one.key.pid;
            // The numbers are those of the whole program, so they stand only at its first port.
            let program = one.group.and_then(|id| app.model.program(id));
            if let Some(program) = program.filter(|program| seen.insert(program.id)) {
                line.used = Some(frame.scene.here.group(program.id));
                line.lanes = Lanes::Group(program.id);
                line.below = processes::kind_of(app, program.id, program.pids.len());
                let group = &app.model.groups[program.id].name;
                if **group != *name && !is_narrow {
                    line.note = group.to_string();
                }
            }
            above = one.key.pid;
            lines.push(line);
        }
    }
    let open = all.iter().filter(|one| one.key.is_open).count();
    let counts = vec![
        (format!("{open} open to the network"), HIGH),
        (format!("{} only here", all.len() - open), TEXT),
    ];
    corner(app, buf, &frame, counts, false);
    let title = count(all.len(), "PORT", "PORTS");
    let heads = &HEADS[2][usize::from(is_narrow)..];
    let words = words(&frame, lines.iter(), heads);
    let room = Room {
        stopped: 0,
        events: event_rows(&events, frame.body.width),
        most: 2,
        is_sorted: false,
    };
    let rest = list(app, buf, &frame, &words, &title, &mut lines, room);
    frame.glow(buf, rest.y);
    happened(app, buf, &frame, rest.y, &events);
}
