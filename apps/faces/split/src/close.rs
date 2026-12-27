//! One program or process, seen closely: beside the list where it is picked, or on a page of its own.

use std::collections::HashSet;

use kit::rows::Key;
use kit::{Process, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, PAGES, Page};
use crate::graph::{self, Look};
use crate::history::color_of;
use crate::model::{Gid, Row, Use, What};
use crate::overview::kind_of;
use crate::paint::*;
use crate::parts::*;
use crate::processes::{COLUMNS, single};
use crate::table::{self, Entry, More};
use crate::time::{self, ago};
use crate::{containers, ports, services};

/// What something is, as a word and what stands for it.
pub type Fact = (String, String);

pub fn fact(word: &str, text: impl Into<String>) -> Fact {
    (word.into(), text.into())
}

/// What is looked at, in words, and whose graphs belong to it.
#[derive(Default)]
pub struct Subject {
    pub name: String,
    pub kind: String,
    pub color: Option<Rgb>,
    pub group: Option<Gid>,
    pub pids: Vec<u32>,
    /// Nothing for a whole program.
    pub pid: Option<u32>,
    pub facts: Vec<Fact>,
}

fn subject(app: &App, key: &Key) -> Option<Subject> {
    match key {
        Key::Process(pid) => {
            let seen = app.model.seen.get(pid)?;
            let mut subject = Subject {
                name: seen.process.name.clone(),
                kind: format!("process {pid}"),
                color: Some(name_color(app.model.groups[seen.group].hue)),
                group: Some(seen.group),
                pids: vec![*pid],
                pid: Some(*pid),
                facts: Vec::new(),
            };
            subject.facts = facts(app, &subject);
            Some(subject)
        }
        Key::Group(name) => {
            let special = match app.page {
                _ if app.look.is_some() => None,
                Page::Services => services::subject(app, name),
                Page::Ports => ports::subject(app, name),
                Page::Containers => containers::subject(app, name),
                _ => None,
            };
            special.or_else(|| Some(program(app, app.model.by_name(name)?)))
        }
    }
}

/// A whole program with all its processes.
pub fn program(app: &App, id: Gid) -> Subject {
    let group = &app.model.groups[id];
    let pids = app.model.row(id).map_or(Vec::new(), |row| row.pids.clone());
    let mut subject = Subject {
        name: group.name.clone(),
        kind: kind_of(app, id, pids.len()),
        color: Some(name_color(group.hue)),
        group: Some(id),
        pids,
        ..Subject::default()
    };
    subject.facts = facts(app, &subject);
    subject
}

/// All that is known about it, most important first.
fn facts(app: &App, subject: &Subject) -> Vec<Fact> {
    let model = &app.model;
    let mut out = Vec::new();
    let known = |pid: &u32| model.seen.get(pid).map(|seen| &seen.process);
    let group = subject.group.map(|id| &model.groups[id]);
    let is_program = subject.pid.is_none();
    if let Some(group) = group.filter(|_| is_program) {
        let mut services = model.now.services.iter();
        let service = services.find(|one| model.of_service(&one.name) == subject.group);
        if let Some(service) = service.filter(|_| group.kind == "service") {
            out.push(fact("what it is", &service.description));
            if let Some(count) = service.restarts.filter(|count| *count > 0) {
                out.push(fact("restarts", format!("started again {count} times")));
            }
        }
        let mut containers = model.now.containers.iter();
        if let Some(container) = containers.find(|one| one.name == group.name) {
            out.push(fact("image", &container.image));
            out.push(fact("state", container.status.to_lowercase()));
        }
    }
    let running = subject.pids.iter().filter_map(known);
    let main = running.max_by_key(|process| process.memory);
    if let Some(process) = main {
        out.push(fact("command", &process.command));
        out.push(fact("runs for", age(app, process)));
        out.push(fact("as user", &process.user));
        if let Some(group) = group.filter(|group| !is_program && group.name != process.name) {
            out.push(fact("part of", &group.name));
        }
        let parents = parents(app, process);
        if !parents.is_empty() {
            out.push(fact("started by", parents.join(" › ")));
        }
    }
    out.extend(details(app, subject));
    let own = model.now.ports.iter();
    let own = own.filter(|port| port.pid.is_some_and(|pid| subject.pids.contains(&pid)));
    let mut ports: Vec<u16> = own.map(|port| port.port).collect();
    ports.sort_unstable();
    ports.dedup();
    if !ports.is_empty() {
        let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
        out.push(fact("listens on", format!("port {}", ports.join(", "))));
    }
    let names = subject.pids.iter().filter_map(known);
    let names: HashSet<&str> = names.map(|process| process.name.as_str()).collect();
    out.extend(last_hours(app, &names));
    out
}

fn age(app: &App, process: &Process) -> String {
    if app.model.process(process.pid).is_none() {
        return "it ended".into();
    }
    let since = process.started as i64 * 1000;
    let long = ago((app.model.now.time - since) / 1000);
    format!("{long}, since {} {}", time::weekday(since), time::hm(since))
}

/// Who started it, the first one first.
fn parents(app: &App, process: &Process) -> Vec<String> {
    let mut out = Vec::new();
    let mut next = process.parent;
    while let Some(seen) = next.and_then(|pid| app.model.seen.get(&pid)) {
        if out.len() == 8 {
            break;
        }
        out.push(seen.process.name.clone());
        next = seen.process.parent;
    }
    out.reverse();
    out
}

/// What only somebody who may look into a process can tell. It is asked for when a process is opened.
fn details(app: &App, subject: &Subject) -> Vec<Fact> {
    let known = app.details.as_ref();
    let Some((_, details)) = known.filter(|known| subject.pid == Some(known.0)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(program) = &details.program {
        out.push(fact("program", program));
    }
    if let Some(directory) = &details.directory {
        out.push(fact("folder", directory));
    }
    if let Some(threads) = details.threads {
        out.push(fact("threads", threads.to_string()));
    }
    if !details.connections.is_empty() {
        let mut remote: Vec<&str> = details.connections.iter().map(|one| &*one.remote).collect();
        remote.retain(|remote| !remote.is_empty());
        remote.dedup();
        out.push(fact("talks to", remote.join(", ")));
    }
    if let Some(files) = details.files.as_ref().filter(|files| !files.is_empty()) {
        let text = format!("{}: {}", files.len(), files.join(", "));
        out.push(fact("open files", text));
    }
    out
}

/// What programs with these names used in the last 24 hours.
fn last_hours(app: &App, names: &HashSet<&str>) -> Option<Fact> {
    let usage = app.model.extra.usage.iter();
    let own: Vec<_> = usage
        .filter(|one| names.contains(one.name.as_str()))
        .collect();
    if own.is_empty() {
        return None;
    }
    let sum = |of: fn(&kit::Usage) -> u64| own.iter().map(|one| of(one)).sum::<u64>();
    let mut parts = vec![format!(
        "{} of cpu time",
        ago(sum(|one| one.cpu_ms) as i64 / 1000)
    )];
    for (amount, word) in [
        (sum(|one| one.read_bytes), "read"),
        (sum(|one| one.written_bytes), "written"),
        (sum(|one| one.down_bytes), "down"),
        (sum(|one| one.up_bytes), "up"),
    ] {
        if amount > 0 {
            parts.push(format!("{} {word}", bytes(amount as f64)));
        }
    }
    Some(fact("last 24 hours", parts.join(", ")))
}

/// Facts as lines. A long text goes on in the next line, up to three.
fn lines(facts: &[Fact], width: u16, rows: usize) -> Vec<Fact> {
    let mut out: Vec<Fact> = Vec::new();
    for (i, (word, text)) in facts.iter().enumerate() {
        let others = facts.len() - i - 1;
        let most = rows.saturating_sub(out.len() + others).clamp(1, 3);
        let mut parts = wrap(text, width);
        if parts.len() > most {
            parts.truncate(most);
            parts[most - 1].push_str(" …");
        }
        for (n, part) in parts.into_iter().enumerate() {
            out.push((if n == 0 { word.clone() } else { String::new() }, part));
        }
    }
    out
}

/// Cells for the words before the facts.
fn words_before(width: u16) -> u16 {
    if width < 90 { 13 } else { 15 }
}

/// Name, kind and facts on one surface. `is_beside` is false on the page of its own.
fn about(app: &mut App, buf: &mut Buffer, area: Rect, subject: &Subject, is_beside: bool) {
    fill(buf, area, PANEL);
    let inner = inside(area);
    let hue_of = subject.group.and_then(|id| app.model.groups[id].hue);
    if hue_of.is_some() {
        for y in area.top()..area.bottom() {
            put(buf, area.x, y, 1, "▌", hue(hue_of));
        }
    }
    let mut end = inner.right();
    if is_beside {
        for (key, text, hit) in actions(app, subject).into_iter().rev() {
            let long = button_width(key, text);
            if inner.x + 20 + long > end {
                break;
            }
            button(app, buf, end - long, area.y, key, text, hit);
            end -= long + 1;
        }
    }
    let color = subject.color.unwrap_or(HIGH);
    let next = bold(buf, inner.x, area.y, end - inner.x, &subject.name, color) + 2;
    put(
        buf,
        next,
        area.y,
        end.saturating_sub(next),
        &subject.kind,
        TEXT,
    );
    let before = words_before(area.width);
    let room = usize::from(area.height.saturating_sub(1));
    let width = inner.width.saturating_sub(before);
    let lines = lines(&subject.facts, width, room);
    for (y, (word, text)) in (area.y + 1..area.bottom()).zip(&lines) {
        put(buf, inner.x, y, before - 1, word, DIM);
        put(buf, inner.x + before, y, width, text, TEXT);
    }
}

/// What one can do with the picked row, with the keys.
fn actions(app: &App, subject: &Subject) -> Vec<(&'static str, &'static str, Hit)> {
    let mut out = Vec::new();
    if app.page == Page::Services {
        out.push(("r", "restart it …", Hit::Restart));
    } else if app.process_at_hand().is_some() {
        out.push(("x", "end it …", Hit::End));
    }
    if subject.group.is_some() {
        out.push(("enter", "open", Hit::Open));
    }
    out
}

fn about_rows(subject: &Subject, width: u16, most: u16) -> u16 {
    let room = width.saturating_sub(words_before(width) + 4);
    let lines = lines(&subject.facts, room, usize::from(most - 1));
    (lines.len() as u16 + 1).min(most)
}

/// The use of the subject over the columns of a graph.
fn lane(app: &App, live: &Live, subject: &Subject) -> Vec<Use> {
    match (subject.pid, subject.group) {
        (Some(pid), _) => app.model.lane(&[pid], &live.columns),
        (None, Some(id)) => lane_of(&live.columns, id),
        _ => vec![Use::default(); live.columns.len()],
    }
}

/// Whether it did something with this in the minutes of the graphs.
fn is_used(app: &App, subject: &Subject, what: What) -> bool {
    let live = Live::new(&app.model, 24);
    let used = lane(app, &live, subject);
    used.iter().any(|one| what.of(one) >= 1.0)
}

/// Now, on average and at most, over the visible time.
fn summary(used: &[Use], live: &Live, of: impl Fn(&Use) -> f64) -> (f64, f64, f64) {
    let both = used.iter().zip(live.columns.iter());
    let known: Vec<f64> = both
        .filter(|(_, column)| column.is_known)
        .map(|(used, _)| of(used))
        .collect();
    let mean = known.iter().sum::<f64>() / known.len().max(1) as f64;
    let highest = known.iter().copied().fold(0.0, f64::max);
    (known.last().copied().unwrap_or(0.0), mean, highest)
}

fn say(what: What, value: f64) -> String {
    match what {
        What::Cpu => percent(value),
        What::Memory => bytes(value),
        _ => rate(value),
    }
}

/// The top of a scale that belongs to one subject only. A tiny amount must not look like a large one.
fn top(what: What, highest: f64) -> f64 {
    let (least, air) = match what {
        What::Cpu => (1.0, 1.05),
        What::Memory => (8.0 * 1024.0 * 1024.0, 1.25),
        _ => (16.0 * 1024.0, 1.05),
    };
    highest.max(least) * air
}

/// The colors of what comes in and of what goes out.
fn colors(app: &App, subject: &Subject) -> [Rgb; 2] {
    let own = subject.group.and_then(|id| app.model.groups[id].hue);
    // Seen closely, a program without a color of its own is more than one of many gray ones.
    let color = own.map_or(mix(REST, AQUA, 0.4), |own| HUES[own]);
    [color, mix(color, HIGH, 0.45)]
}

/// A graph with nothing in it says so.
fn is_still(buf: &mut Buffer, graph: Rect, what: What, used: &[Use]) -> bool {
    let (least, text) = match what {
        What::Cpu => (0.04, "no work in these minutes"),
        What::Memory => (1.0, "no memory of its own"),
        What::Disk => (1.0, "nothing read or written in these minutes"),
        What::Network => (1.0, "nothing sent or received in these minutes"),
    };
    let is_still = used.iter().all(|one| what.of(one) < least);
    if is_still {
        empty(buf, graph, text);
    }
    is_still
}

fn paint(buf: &mut Buffer, graph: Rect, what: What, used: &[Use], colors: [Rgb; 2]) {
    if graph.is_empty() || is_still(buf, graph, what, used) {
        return;
    }
    let look = |hangs: bool| Look { fades: true, hangs };
    if matches!(what, What::Cpu | What::Memory) {
        let top = top(
            what,
            used.iter().map(|one| what.of(one)).fold(0.0, f64::max),
        );
        let parts: Vec<f64> = used.iter().map(|one| what.of(one) / top).collect();
        graph::shaded(buf, graph, &parts, colors[0], look(false));
        right(buf, graph.x - 1, graph.y, &say(what, top), DIM);
        return;
    }
    let kinds = directions(what);
    let highest = used.iter().flat_map(|one| kinds.map(|kind| one[kind]));
    let top = top(what, highest.fold(0.0, f64::max));
    for (at, area) in parted(graph).into_iter().enumerate() {
        let kind = kinds[at];
        let parts: Vec<f64> = used
            .iter()
            .map(|one| height(kind, one[kind], top))
            .collect();
        graph::shaded(buf, area, &parts, colors[at], look(at == 1));
    }
    scales(buf, graph, what, top);
}

/// One resource, only of this one, on a scale of its own.
fn own(app: &mut App, buf: &mut Buffer, area: Rect, what: What, subject: &Subject, has_time: bool) {
    let (left, picture) = surface(buf, area, 0);
    let top = u16::from(has_time);
    let graph = graph_of(Rect {
        y: area.y + top,
        height: area.height.saturating_sub(top),
        ..picture
    });
    let live = Live::new(&app.model, graph.width.max(1));
    axis(buf, graph, live.from, live.step, has_time.then_some(area.y));
    let used = lane(app, &live, subject);
    let colors = colors(app, subject);
    let is_unknown = what == What::Network && !app.model.knows_network();
    if is_unknown {
        let text = "only the agent can tell";
        put(
            buf,
            graph.x,
            graph.y + graph.height / 2,
            graph.width,
            text,
            DIM,
        );
        words(
            buf,
            left,
            what.title(),
            false,
            None,
            &[said("not measured", String::new())],
        );
        return;
    }
    paint(buf, graph, what, &used, colors);
    let (now, mean, highest) = summary(&used, &live, |one| what.of(one));
    let mut list = Vec::new();
    let figure = match what {
        What::Cpu if now >= 9.95 => Some((format!("{now:.0}"), "%")),
        What::Cpu => Some((format!("{now:.1}"), "%")),
        What::Memory => Some(split_bytes(now)),
        _ => {
            let kinds = directions(what);
            let names = if what == What::Disk {
                ["read", "written"]
            } else {
                ["up", "down"]
            };
            for (at, sign) in ["▲", "▼"].into_iter().enumerate() {
                let now = summary(&used, &live, |one| one[kinds[at]]).0;
                list.push(said(names[at], rate(now)).marked(sign, colors[at]));
            }
            None
        }
    };
    list.push(said("most", say(what, highest)));
    list.push(said("usual", say(what, mean)));
    if what == What::Cpu {
        let cores = now / 100.0 * app.model.cores() as f64;
        list.push(said("cores in use", format!("{cores:.1}")));
    } else if let Some(memory) = app
        .model
        .now
        .memory
        .as_ref()
        .filter(|_| what == What::Memory)
    {
        list.push(said(
            "of all",
            percent(now / memory.total.max(1) as f64 * 100.0),
        ));
    }
    // Where it stands among all others, when there is room to say it.
    if area.height >= 9 && figure.is_some() {
        let sizes: Vec<f64> = if subject.pid.is_some() {
            let all = app.model.now.processes.iter();
            all.map(|process| what.of(&app.model.used(process.pid).1))
                .collect()
        } else {
            app.model
                .rows
                .iter()
                .map(|row: &Row| what.of(&row.long))
                .collect()
        };
        let place = sizes.iter().filter(|size| **size > mean * 1.02).count() + 1;
        let place = place.min(sizes.len().max(1));
        list.push(said("place", format!("{place} of {}", sizes.len())));
    }
    let figure = figure
        .as_ref()
        .map(|(number, unit)| (number.as_str(), *unit));
    words(buf, left, what.title(), false, figure, &list);
    app.hit(graph, live.hit());
}

/// A card with its words on one line and a graph that fills it. For two of them side by side.
fn small(app: &mut App, buf: &mut Buffer, area: Rect, what: What, subject: &Subject) {
    fill(buf, area, WELL);
    let head = Rect { height: 1, ..area };
    fill(buf, head, PANEL);
    let graph = graph_of(Rect {
        y: area.y + 1,
        height: area.height.saturating_sub(1),
        ..area
    });
    let live = Live::new(&app.model, graph.width.max(1));
    axis(buf, graph, live.from, live.step, None);
    let used = lane(app, &live, subject);
    let colors = colors(app, subject);
    paint(buf, graph, what, &used, colors);
    let (now, mean, highest) = summary(&used, &live, |one| what.of(one));
    let x = bold(buf, area.x + 2, area.y, 10, what.title(), HIGH) + 2;
    let x = bold(
        buf,
        x,
        area.y,
        8,
        &say(what, now),
        subject.color.unwrap_or(HIGH),
    ) + 2;
    let text = format!("usual {}, most {}", say(what, mean), say(what, highest));
    let end = area.right() - 2;
    right(buf, end, area.y, &fit(&text, end.saturating_sub(x)), DIM);
    app.hit(graph, live.hit());
}

/// When, what, and how bad it is.
type Line = (i64, String, Trouble);

/// What was recorded about it, and what a service wrote, newest first.
fn trail(app: &mut App, subject: &Subject) -> Vec<Line> {
    if let Some(service) = service_of(app, subject) {
        let now = app.model.now.time;
        app.background.need_lines(&service, now);
    }
    let mut names: HashSet<&str> = HashSet::from([subject.name.as_str()]);
    names.extend(subject.group.map(|id| app.model.groups[id].name.as_str()));
    let seen = subject
        .pids
        .iter()
        .filter_map(|pid| app.model.seen.get(pid));
    names.extend(seen.map(|seen| seen.process.name.as_str()));
    names.retain(|name| name.len() > 2);
    let is_own = |event: &&kit::Event| {
        names.contains(event.subject.trim_end_matches(".service"))
            || event.message.split(' ').any(|word| names.contains(word))
    };
    let own = app.model.events.iter().filter(is_own);
    let events = own.map(|event| (event.time, event.sentence(), event.trouble()));
    let service = service_of(app, subject);
    let (of, lines) = &app.lines;
    let lines = lines.iter().filter(|_| service.as_ref() == Some(of));
    let lines = lines.map(|line| {
        let trouble = Trouble::of(&line.severity);
        (line.time, line.message.clone(), trouble)
    });
    let mut all: Vec<Line> = events.chain(lines).collect();
    all.sort_by_key(|one| std::cmp::Reverse(one.0));
    all
}

/// The full name of the service that is seen closely, on the page of the services.
fn service_of(app: &App, subject: &Subject) -> Option<String> {
    if app.page != Page::Services || subject.pid.is_some() {
        return None;
    }
    match &app.rows.picked {
        Some(Key::Group(name)) if app.look.is_none() => Some(name.clone()),
        _ => {
            let mut all = app.model.now.services.iter();
            let own = all.find(|one| app.model.of_service(&one.name) == subject.group);
            own.map(|one| one.name.clone())
        }
    }
}

fn happened(app: &mut App, buf: &mut Buffer, area: Rect, trail: &[Line]) {
    let body = card(buf, area, "WHAT HAPPENED TO IT");
    if trail.is_empty() {
        let text = if app.has_agent() {
            "Nothing that was worth a record."
        } else {
            "Only the agent keeps records."
        };
        put(buf, body.x, body.y, body.width, text, TEXT);
        return;
    }
    right(buf, body.right(), area.y, "newest first", DIM);
    // Many lines of the same are one line.
    let same = trail.chunk_by(|a, b| (&a.1, a.2) == (&b.1, b.2));
    for (y, lines) in (body.y..body.bottom()).zip(same) {
        let (time, text, trouble) = &lines[0];
        let when = format!("{:>6} {}", time::day(*time), time::hm(*time));
        let next = put(buf, body.x, y, 16, &when, DIM) + 2;
        let color = color_of(*trouble);
        let sign = if color.is_some() { "●" } else { "·" };
        let next = put(buf, next, y, 1, sign, color.unwrap_or(DIM)) + 1;
        let room = body.right().saturating_sub(next + 6);
        let next = put(buf, next, y, room, text, TEXT) + 1;
        if let [_, .., (first, ..)] = lines {
            let next = put(buf, next, y, 5, &format!("×{}", lines.len()), HIGH) + 1;
            let since = format!("since {} {}", time::day(*first), time::hm(*first));
            if next + width(&since) <= body.right() {
                put(buf, next, y, 20, &since, DIM);
            }
        }
        let row = Rect::new(area.x, y, area.width, 1);
        app.hit(row, Hit::Time(*time));
    }
}

/// A list with the picked row beside it or below it, and below the list an area for the rest.
pub struct List<'a> {
    pub title: &'a str,
    pub more: &'a [More],
    pub list: Vec<Entry>,
    pub can_grow: bool,
    /// Rows for what does not run.
    pub rest: u16,
}

impl List<'_> {
    pub fn draw(
        mut self,
        app: &mut App,
        buf: &mut Buffer,
        body: Rect,
        rest: impl FnOnce(&mut App, &mut Buffer, Rect),
    ) {
        let is_beside = is_wide(body.width);
        let most = match body.height {
            _ if is_beside => body.height,
            0..30 => body.height,
            30..60 => body.height - 12,
            _ => body.height - 15,
        };
        // A long list keeps most of the rows.
        let has_rest = self.rest > 0 && most >= 16;
        let below = if has_rest {
            let long = self.list.len() as u16 + 2;
            let free = most.saturating_sub(long).max(6);
            self.rest.min(free) + 1
        } else {
            0
        };
        let mut rows = most - below;
        if self.can_grow {
            table::stretch(app, &mut self.list, rows.saturating_sub(1));
        }
        let (mut left, right) = if is_beside {
            let [left, right] = sides(body);
            (left, Some(right))
        } else {
            // What a short list does not need, the close look below it gets.
            rows = rows.min(table::rows_of(&self.list).max(8));
            let mut below_it = body;
            let list = take(&mut below_it, rows + below);
            (list, Some(below_it).filter(|area| area.height >= 6))
        };
        let more = if body.width < 100 { &[] } else { self.more };
        let area = take(&mut left, rows);
        table::draw(app, buf, area, self.title, more, &self.list);
        if has_rest {
            rest(app, buf, left);
        }
        if let Some(area) = right {
            closely(app, buf, area, is_beside);
        }
    }
}

/// The picked row of a list: on the other side of a wide window, and below the list in a small one.
fn closely(app: &mut App, buf: &mut Buffer, area: Rect, is_beside: bool) {
    let picked = app.rows.picked.clone();
    let Some(subject) = picked.and_then(|key| subject(app, &key)) else {
        fill(buf, area, PANEL);
        return;
    };
    let has_graphs = subject.group.is_some();
    let trail = trail(app, &subject);
    let mut left = area;
    if !is_beside {
        // Words, then two equal cards, or what happened when there is nothing to draw.
        let rows = about_rows(&subject, area.width, within(area.height / 2, 4, 9));
        let top = take(&mut left, rows);
        about(app, buf, top, &subject, true);
        if !has_graphs {
            happened(app, buf, left, &trail);
            return;
        }
        let graphs = match left.height {
            // With enough room for both, both are there.
            18.. => left.height * 6 / 10,
            all => all,
        };
        for (area, what) in halves(take(&mut left, graphs)).into_iter().zip(What::ALL) {
            small(app, buf, area, what, &subject);
        }
        if left.height > 2 {
            happened(app, buf, left, &trail);
        }
        return;
    }
    let top = take(&mut left, about_rows(&subject, area.width, 12).max(5));
    about(app, buf, top, &subject, true);
    if has_graphs && area.height >= 24 {
        let last = within(trail.len() as u16 + 1, 2, left.height / 4);
        let rest = left.height.saturating_sub(last + 4);
        let low = (rest / 6).max(4);
        let high = rest.saturating_sub(low * 2);
        let cpu = high * 55 / 100;
        for (what, rows) in What::ALL.into_iter().zip([cpu, high - cpu, low, low]) {
            let area = take(&mut left, rows);
            own(app, buf, area, what, &subject, what == What::Cpu);
        }
    }
    happened(app, buf, left, &trail);
}

/// The page of its own.
pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let look = app.look.clone();
    let Some(subject) = look.and_then(|key| subject(app, &key)) else {
        // It ended so long ago that nothing is left of it.
        let body = card(buf, body, "IT ENDED");
        let text = "Nothing of it is left in the last minutes. Go back with esc.";
        put(buf, body.x, body.y, body.width, text, TEXT);
        return;
    };
    let trail = trail(app, &subject);
    // The processes of a program, or the others that belong to the same one.
    let id = subject.group.unwrap_or_default();
    let mut pids = app.model.row(id).map_or(Vec::new(), |row| row.pids.clone());
    pids.retain(|pid| Some(*pid) != subject.pid);
    pids.sort_by_cached_key(|pid| {
        let weight = app.model.weight(&app.model.used(*pid).1);
        (std::cmp::Reverse((weight * 1e6) as u64), *pid)
    });
    let mut list: Vec<Entry> = pids.into_iter().map(|pid| single(app, pid, id)).collect();
    app.list = list.iter().map(crate::app::pickable).collect();
    let title = if subject.pid.is_some() {
        "OTHERS OF THE SAME"
    } else {
        "ITS PROCESSES"
    };
    let mut left = body;
    if is_wide(body.width) {
        // What matters most, with the processes below it, and on the other side the words and the rest.
        let [mut left, mut right] = sides(body);
        let most = left.height * 45 / 100;
        table::stretch(app, &mut list, most - 1);
        let wants = match list.len() {
            0 => 1,
            // With the gaps below both graphs.
            _ => within(table::rows_of(&list), 4, most) + 2,
        };
        let graphs = left.height.saturating_sub(wants);
        let cpu = graphs * 56 / 100;
        for (what, rows) in [(What::Cpu, cpu), (What::Memory, graphs - cpu)] {
            let area = take(&mut left, rows);
            own(app, buf, area, what, &subject, what == What::Cpu);
        }
        if !list.is_empty() {
            table::draw(app, buf, left, title, &COLUMNS, &list);
        }
        let rows = about_rows(&subject, right.width, 20);
        let area = take(&mut right, rows);
        about(app, buf, area, &subject, false);
        let last = within(trail.len() as u16 + 1, 2, right.height / 2);
        let graphs = right.height.saturating_sub(last + 2);
        // An empty graph needs less room.
        let is_used = [What::Disk, What::Network].map(|what| is_used(app, &subject, what));
        let disk = match is_used {
            [true, false] => graphs * 2 / 3,
            [false, true] => graphs / 3,
            _ => graphs / 2,
        };
        for (what, rows) in [(What::Disk, disk), (What::Network, graphs - disk)] {
            let area = take(&mut right, rows);
            own(app, buf, area, what, &subject, what == What::Disk);
        }
        happened(app, buf, right, &trail);
        return;
    }
    let is_small = body.height < 30;
    let rows = about_rows(&subject, body.width, if is_small { 3 } else { 10 });
    let area = take(&mut left, rows);
    about(app, buf, area, &subject, false);
    let below = if list.is_empty() {
        trail.len()
    } else {
        list.len()
    };
    let below = within(below as u16 + 1, 3, body.height / 4);
    let rest = left.height.saturating_sub(below + 4);
    let low = if is_small {
        2.min(rest / 5)
    } else {
        (rest / 6).max(4)
    };
    let high = rest.saturating_sub(low * 2);
    let memory = high * 2 / 5;
    for (what, rows) in What::ALL.into_iter().zip([high - memory, memory, low, low]) {
        let area = take(&mut left, rows);
        own(app, buf, area, what, &subject, what == What::Cpu);
    }
    if list.is_empty() {
        happened(app, buf, left, &trail);
    } else {
        let count = usize::from(body.width >= 100);
        table::draw(app, buf, left, title, &COLUMNS[..count], &list);
    }
}

/// The line under the pages: who this is, and the way back.
pub fn title(app: &mut App, buf: &mut Buffer, row: Rect) {
    let page = PAGES.iter().find(|page| page.0 == app.page);
    let back = format!("◄ {}", page.map_or("back", |page| page.1));
    let x = button(app, buf, row.x, row.y, "esc", &back, Hit::Back) + 2;
    let Some(subject) = app.look.clone().and_then(|key| subject(app, &key)) else {
        return;
    };
    let mut end = row.right();
    if app.process_at_hand().is_some() && app.rows.picked.is_none() {
        end -= button_width("x", "end it …");
        button(app, buf, end, row.y, "x", "end it …", Hit::End);
    }
    let color = subject.color.unwrap_or(HIGH);
    let next = bold(
        buf,
        x,
        row.y,
        end.saturating_sub(x).min(40),
        &subject.name,
        color,
    ) + 2;
    put(
        buf,
        next,
        row.y,
        end.saturating_sub(next),
        &subject.kind,
        TEXT,
    );
}
