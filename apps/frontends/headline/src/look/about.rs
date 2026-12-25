//! Words about a group or a process: what it is, what it did, and what was recorded about it.

use std::collections::HashSet;

use kit::clock::{self, DAY};
use kit::{Trouble, Usage};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{Happened, Subject};
use crate::app::{App, Hit, Pick};
use crate::grid::{Stack, inside};
use crate::model::unit;
use crate::paint::{DIM, HIGH, Rgb, TEXT, WARN, bold, hue, name, put, right, width, wrap};
use crate::shell::color_of;
use crate::words::{ago, bytes, date_and_time, percent, times};
use crate::{closer, containers, events};

/// Cells for the first word of a fact, with a space after it.
const WORD: u16 = 15;
/// More rows of one text say nothing new.
const ROWS: usize = 3;

const DAY_BEFORE: &str = "last 24 hours";

/// A word and what it says.
pub type Fact = (&'static str, String);

pub fn facts(app: &App, subject: &Subject) -> Vec<Fact> {
    let model = &app.model;
    let mut facts: Vec<Fact> = Vec::new();
    if subject.pid.is_none() {
        let services = &mut model.now.services.iter();
        let is_it = |name: &str| model.of_unit(name) == Some(subject.group);
        if let Some(service) = services.find(|service| is_it(&service.name)) {
            facts.push(("what it is", service.description.clone()));
            if let Some(more @ 1..) = service.restarts {
                facts.push(("started again", times(more.into())));
            }
        }
        if let Some(container) = containers::of_group(app, subject.group) {
            facts.push(("image", container.image.clone()));
            facts.push(("state", container.status.to_lowercase()));
        }
    }
    let memory = |pid: &u32| model.process(*pid).map_or(0, |process| process.memory);
    let main = subject.pids.iter().copied().max_by_key(memory);
    if let Some(process) = main.and_then(|pid| model.known(pid)) {
        let is_one = subject.pids.len() < 2;
        let word = if is_one { "command" } else { "main command" };
        facts.push((word, process.command.clone()));
        let mut chain = Vec::new();
        let mut next = process.parent;
        while let Some(parent) = next
            .and_then(|pid| model.known(pid))
            .filter(|_| chain.len() < 8)
        {
            chain.insert(0, parent.name.as_str());
            next = parent.parent;
        }
        if !chain.is_empty() {
            facts.push(("started by", chain.join(" › ")));
        }
    }
    let is_own = |port: &&kit::Port| port.pid.is_some_and(|pid| subject.pids.contains(&pid));
    let mut ports: Vec<u16> = model
        .now
        .ports
        .iter()
        .filter(is_own)
        .map(|port| port.port)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    if !ports.is_empty() {
        let word = if ports.len() > 1 { "ports" } else { "port" };
        let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
        facts.push(("listens on", format!("{word} {}", ports.join(", "))));
    }
    facts.extend(details(app, subject));
    let used = last_day(app, subject);
    if !used.is_empty() {
        let parts = used.iter().map(|(word, amount)| match *word {
            "cpu time" => format!("{amount} of cpu time"),
            word => format!("{amount} {word}"),
        });
        facts.push((DAY_BEFORE, parts.collect::<Vec<_>>().join(", ")));
    }
    facts
}

/// What only a closer look at the process says.
fn details(app: &App, subject: &Subject) -> Vec<Fact> {
    let mut facts = Vec::new();
    if app.closer.subject != subject.closer(app) {
        return facts;
    }
    let Some(details) = &app.closer.found.details else {
        return facts;
    };
    if let Some(folder) = &details.directory {
        facts.push(("works in", folder.clone()));
    }
    let mut parts = Vec::new();
    parts.extend(details.threads.map(|threads| format!("{threads} threads")));
    if let Some(files) = &details.files {
        parts.push(format!("{} open files", files.len()));
    }
    if !parts.is_empty() {
        facts.push(("has", parts.join(", ")));
    }
    let mut others: Vec<&str> = details
        .connections
        .iter()
        .map(|connection| connection.remote.as_str())
        .collect();
    others.sort_unstable();
    others.dedup();
    if !others.is_empty() {
        facts.push(("connected to", others.join(", ")));
    }
    facts
}

/// What its programs used in the last 24 hours. The agent counts by the names of programs.
fn last_day(app: &App, subject: &Subject) -> Vec<(&'static str, String)> {
    let known = subject.pids.iter().filter_map(|pid| app.model.known(*pid));
    let names: HashSet<&str> = known.map(|process| process.name.as_str()).collect();
    let usage = app.model.extra.usage.iter();
    let own: Vec<&Usage> = usage
        .filter(|used| names.contains(used.name.as_str()))
        .collect();
    if own.is_empty() {
        return Vec::new();
    }
    let sum = |of: fn(&Usage) -> u64| own.iter().map(|used| of(used)).sum::<u64>();
    let cpu = ago(sum(|used| used.cpu_ms) as i64 / 1000);
    let amounts = [
        ("read", sum(|used| used.read_bytes)),
        ("written", sum(|used| used.written_bytes)),
        ("down", sum(|used| used.down_bytes)),
        ("up", sum(|used| used.up_bytes)),
    ];
    let amounts = amounts.into_iter().filter(|one| one.1 > 0);
    [("cpu time", cpu)]
        .into_iter()
        .chain(amounts.map(|(word, amount)| (word, bytes(amount as f64))))
        .collect()
}

/// Rows that a list of facts needs, with its title.
pub fn rows(facts: &[Fact], room: u16) -> u16 {
    let rows = facts.iter().map(|(_, text)| {
        let lines = wrap(text, room.saturating_sub(WORD));
        lines.len().min(ROWS) as u16
    });
    rows.sum::<u16>() + 1
}

/// The facts with their words on the left.
pub fn list(buf: &mut Buffer, area: Rect, facts: &[Fact]) {
    if area.height == 0 {
        return;
    }
    bold(buf, area.x, area.y, 14, "ABOUT IT", HIGH);
    let mut y = area.y + 1;
    let room = area.width.saturating_sub(WORD);
    for (word, text) in facts {
        for (n, line) in wrap(text, room).iter().take(ROWS).enumerate() {
            if y >= area.bottom() {
                return;
            }
            if n == 0 {
                put(buf, area.x, y, WORD - 1, word, DIM);
            }
            put(buf, area.x + WORD, y, room, line, TEXT);
            y += 1;
        }
    }
}

/// The first of the cards below a list: everything in words, as far as there is room.
pub fn card(app: &mut App, buf: &mut Buffer, area: Rect, subject: &Subject, trail: &[Happened]) {
    /// With so many free rows, the last 24 hours, the processes and what happened get lists.
    const LISTS: u16 = 5;
    let own = app.model.groups[subject.group].hue;
    put(buf, area.x, area.y, 1, "▌", hue(own));
    let room = area.width.saturating_sub(2);
    let x = bold(buf, area.x + 2, area.y, room, &subject.name, name(own));
    let hint = "enter opens it";
    if x + width(hint) + 2 < area.right() {
        right(buf, area.right(), area.y, hint, DIM);
    }
    if let Some(pick) = app.picked {
        // A click on the row that is picked opens it.
        app.hit(Rect { height: 1, ..area }, Hit::Pick(pick));
    }
    let mut lines = vec![(subject.kind(app), TEXT)];
    let mut before = None;
    for (word, text) in facts(app, subject) {
        match word {
            DAY_BEFORE => before = Some((format!("{word} {text}"), DIM)),
            // These need no word before them.
            "what it is" | "command" | "main command" | "image" => lines.push((text, DIM)),
            _ => lines.push((format!("{word} {text}"), DIM)),
        }
    }
    let y = paragraphs(buf, from(area, area.y + 1), &lines);
    if area.bottom().saturating_sub(y) < LISTS {
        paragraphs(buf, from(area, y), before.as_slice());
        return;
    }
    let y = used_lately(app, buf, from(area, y + 1), subject);
    let y = heaviest(app, buf, from(area, y + 1), subject);
    if !trail.is_empty() {
        super::list_trail(app, buf, from(area, y + 1), trail);
    } else if app.closer.subject == subject.closer(app) {
        list_files(app, buf, from(area, y + 1));
    }
}

/// The files that the process has open.
fn list_files(app: &App, buf: &mut Buffer, area: Rect) {
    let details = app.closer.found.details.as_ref();
    let files = details.and_then(|details| details.files.as_ref());
    let Some(files) = files.filter(|files| !files.is_empty() && area.height > 1) else {
        return;
    };
    let x = bold(buf, area.x, area.y, area.width, "OPEN FILES", HIGH) + 2;
    let fits = usize::from(area.height) - 1;
    if files.len() > fits {
        let text = format!("{fits} of {}", files.len());
        put(buf, x, area.y, area.right().saturating_sub(x), &text, DIM);
    }
    for (y, file) in (area.y + 1..).zip(files.iter().take(fits)) {
        put(buf, area.x, y, area.width, file, TEXT);
    }
}

/// The part of an area from this row on.
fn from(area: Rect, y: u16) -> Rect {
    Rect {
        y: y.min(area.bottom()),
        height: area.bottom().saturating_sub(y),
        ..area
    }
}

/// Texts below each other. Returns the row after the last one.
fn paragraphs(buf: &mut Buffer, area: Rect, texts: &[(String, Rgb)]) -> u16 {
    let rows = texts.iter().flat_map(|(text, color)| {
        let lines = wrap(text, area.width).into_iter().take(ROWS);
        lines.map(|line| (line, *color))
    });
    let mut y = area.y;
    for (line, color) in rows.take(usize::from(area.height)) {
        put(buf, area.x, y, area.width, &line, color);
        y += 1;
    }
    y
}

/// Returns the row after the last one, like the others. Without anything to say, that is the one
/// before the area.
fn used_lately(app: &App, buf: &mut Buffer, area: Rect, subject: &Subject) -> u16 {
    let used = last_day(app, subject);
    if used.is_empty() || area.height < 2 {
        return area.y.saturating_sub(1);
    }
    bold(buf, area.x, area.y, area.width, "THE LAST 24 HOURS", HIGH);
    let room = area.width.saturating_sub(WORD);
    let mut y = area.y + 1;
    for (word, amount) in used.iter().take(usize::from(area.height) - 1) {
        put(buf, area.x, y, WORD, word, DIM);
        put(buf, area.x + WORD, y, room, amount, HIGH);
        y += 1;
    }
    y
}

/// The processes of a group with the most memory.
fn heaviest(app: &mut App, buf: &mut Buffer, area: Rect, subject: &Subject) -> u16 {
    const MOST: usize = 6;
    if area.height < 3 || subject.pids.len() < 2 {
        return area.y.saturating_sub(1);
    }
    bold(buf, area.x, area.y, area.width, "ITS PROCESSES", HIGH);
    let mut own: Vec<(u32, String, f64, f64)> = Vec::new();
    for pid in &subject.pids {
        if let Some(process) = app.model.process(*pid) {
            let used = app.model.used(*pid);
            own.push((*pid, process.name.clone(), used[0], used[1]));
        }
    }
    own.sort_by(|a, b| b.3.total_cmp(&a.3).then(a.0.cmp(&b.0)));
    let mut y = area.y + 1;
    let fits = MOST.min(usize::from(area.height) - 1);
    for (pid, name, cpu, memory) in own.into_iter().take(fits) {
        put(buf, area.x, y, area.width.saturating_sub(14), &name, TEXT);
        right(buf, area.right() - 7, y, &percent(cpu), HIGH);
        right(buf, area.right(), y, &bytes(memory), HIGH);
        app.hit(
            Rect {
                y,
                height: 1,
                ..area
            },
            Hit::Pick(Pick::Process(pid)),
        );
        y += 1;
    }
    y
}

/// What was recorded about it in the last 24 hours, and what it wrote, newest first.
pub fn trail(app: &App, subject: &Subject) -> Vec<Happened> {
    let model = &app.model;
    let mut names = vec![&*model.groups[subject.group].name, &*subject.name];
    let known = subject.pids.iter().filter_map(|pid| model.known(*pid));
    names.extend(known.map(|process| process.name.as_str()));
    names.retain(|name| name.chars().count() > 2);
    let is_named = |event: &&kit::Event| {
        names.iter().any(|name| {
            unit(&event.subject) == *name || event.message.split(' ').any(|word| word == *name)
        })
    };
    let events = model.extra.events.iter().filter(is_named);
    let mut trail: Vec<Happened> = events
        .map(|event| Happened {
            time: event.time,
            text: event.sentence(),
            trouble: event.trouble(),
            is_event: true,
        })
        .collect();
    if app.closer.subject == subject.closer(app) {
        trail.extend(log(app));
    }
    trail.sort_by_key(|one| std::cmp::Reverse(one.time));
    trail
}

/// What it wrote to the log lately, for a service.
fn log(app: &App) -> impl Iterator<Item = Happened> {
    let since = app.model.now.time - DAY;
    let lines = app
        .closer
        .found
        .log
        .iter()
        .filter(move |line| line.time > since);
    lines.map(|line| Happened {
        time: line.time,
        text: line.message.clone(),
        // Programs warn about much that is no trouble.
        trouble: match Trouble::of(&line.severity) {
            Trouble::Critical => Trouble::Critical,
            _ => Trouble::None,
        },
        is_event: false,
    })
}

/// Below a list when a row is picked that has no processes: it has no graphs. What it wrote and what
/// else happened then say more.
pub fn idle(app: &mut App, buf: &mut Buffer, stack: &mut Stack) {
    /// From here on, the log gets the full width, below the words.
    const TWO_ROWS: u16 = 16;
    let time = app.picked.and_then(|pick| app.time_of(pick));
    let subject = closer::Subject {
        pid: None,
        service: app.service().map(str::to_owned),
        events: time.map(closer::Events::Around),
    };
    let has_log = subject.service.is_some();
    app.closer.need(&app.api, app.model.now.time, subject);
    let (title, said) = words(app);
    let rows = stack.left();
    let both = rows >= TWO_ROWS && has_log;
    let height = if both || !has_log {
        let lines = said
            .iter()
            .map(|(text, _)| wrap(text, stack.width() / 3 - 4).len() as u16);
        (lines.sum::<u16>() + 1).clamp(4, rows.max(4))
    } else {
        rows
    };
    let [left, right] = stack.aside(buf, height).map(inside);
    bold(buf, left.x, left.y, left.width, &title.0, title.1);
    paragraphs(buf, from(left, left.y + 1), &said);
    if both {
        happened(app, buf, right, time);
        let area = inside(stack.panel(buf, stack.left()));
        log_of(app, buf, area);
    } else if has_log {
        log_of(app, buf, right);
    } else {
        happened(app, buf, right, time);
    }
}

/// What such a row is: its name, and what is known about it.
fn words(app: &App) -> ((String, Rgb), Vec<(String, Rgb)>) {
    let now = &app.model.now;
    let nothing = || (("Nothing is picked.".to_owned(), TEXT), Vec::new());
    let mut said = Vec::new();
    match app.picked {
        Some(Pick::Service(at)) => {
            let Some(service) = now.services.get(at) else {
                return nothing();
            };
            let is_failed = service.state == kit::ServiceState::Failed;
            said.push((service.description.clone(), TEXT));
            if let Some(since) = service.since {
                let long = ago((now.time - since) / 1000);
                let text = if is_failed {
                    format!("failed {long} ago")
                } else {
                    format!("like this for {long}")
                };
                said.push((text, TEXT));
            }
            if let Some(more @ 1..) = service.restarts {
                said.push((format!("started again {}", times(more.into())), TEXT));
            }
            said.push(("r restarts it".into(), DIM));
            if app.has_agent() {
                said.push(("enter shows that time in History".into(), DIM));
            }
            let color = if is_failed { WARN } else { HIGH };
            ((unit(&service.name).to_owned(), color), said)
        }
        Some(Pick::Container(at)) => match now.containers.get(at) {
            Some(container) => ((container.name.clone(), HIGH), containers::about(container)),
            None => nothing(),
        },
        Some(Pick::Port { port, .. }) => {
            let who = if cfg!(windows) {
                "Windows does not say which program it is. An administrator sees more."
            } else {
                "It belongs to another user, so nobody can say which program it is. \
                 `sudo pocketop` sees more."
            };
            said.push((who.to_owned(), TEXT));
            ((format!("port {port}"), HIGH), said)
        }
        _ => nothing(),
    }
}

/// What was recorded around the time when it changed, newest first.
fn happened(app: &mut App, buf: &mut Buffer, area: Rect, time: Option<i64>) {
    let Some(time) = time else {
        let text = "There are no graphs without its processes.";
        put(buf, area.x, area.y, area.width, text, DIM);
        return;
    };
    let x = bold(buf, area.x, area.y, 30, "WHAT HAPPENED AROUND THEN", HIGH) + 2;
    put(
        buf,
        x,
        area.y,
        area.right().saturating_sub(x),
        &date_and_time(time),
        DIM,
    );
    let mut found = app.closer.found.events.clone();
    if found.is_empty() {
        let text = if app.has_agent() {
            "Nothing else was recorded."
        } else {
            "The agent records it, and it does not run."
        };
        put(buf, area.x, area.y + 1, area.width, text, TEXT);
        return;
    }
    // Those that are nearest to it, when there is not enough room for all.
    found.sort_by_key(|event| (event.time - time).abs());
    found.truncate(usize::from(area.height - 1));
    found.sort_by_key(|event| std::cmp::Reverse(event.time));
    events::list(app, buf, from(area, area.y + 1), &found);
}

fn log_of(app: &App, buf: &mut Buffer, area: Rect) {
    let x = bold(buf, area.x, area.y, 30, "WHAT IT WROTE LAST", HIGH) + 2;
    let log = &app.closer.found.log;
    let text = match log.len() {
        0 if app.closer.is_waiting() => "reading the log",
        0 => "nothing in the log",
        _ => "newest first",
    };
    put(buf, x, area.y, 30, text, DIM);
    for (y, line) in (area.y + 1..area.bottom()).zip(log.iter().rev()) {
        let time = format!("{:>12}", clock::text(line.time, "%-d %b %H:%M"));
        put(buf, area.x, y, 12, &time, DIM);
        let color = color_of(Trouble::of(&line.severity));
        put(
            buf,
            area.x + 14,
            y,
            area.width.saturating_sub(14),
            &line.message,
            color,
        );
    }
}
