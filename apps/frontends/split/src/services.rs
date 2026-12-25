//! Services: those that run as a list, and those that do not as names below it.

use std::collections::BTreeMap;

use kit::rows::Key;
use kit::{Service, ServiceState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Sort, pickable};
use crate::close::{List, Subject, fact, program};
use crate::model::Row;
use crate::paint::*;
use crate::parts::*;
use crate::processes::{filter_text, sort_button};
use crate::table::{Entry, More, Of};
use crate::time::{self, ago};

const AGE: [More; 1] = [More {
    head: "runs for",
    width: 10,
    is_left: false,
}];

/// The name without the ending that all services have.
fn short(name: &str) -> &str {
    name.trim_end_matches(".service")
}

fn find<'a>(app: &'a App, name: &str) -> Option<&'a Service> {
    app.model.now.services.iter().find(|one| one.name == name)
}

/// When something that does not run any more changed its state.
pub fn time_of(app: &App, name: &str) -> Option<i64> {
    find(app, name)?.since
}

/// What is known about the service with this full name.
pub fn subject(app: &App, name: &str) -> Option<Subject> {
    let service = find(app, name)?;
    let running = app.model.of_service(name);
    let running = running.filter(|id| app.model.row(*id).is_some());
    if let Some(id) = running {
        return Some(Subject {
            name: short(name).into(),
            ..program(app, id)
        });
    }
    let mut facts = vec![fact("what it is", &service.description)];
    let has_failed = service.state == ServiceState::Failed;
    if let Some(since) = service.since {
        let word = if has_failed { "failed" } else { "since" };
        let (day, clock) = (time::weekday(since), time::hm(since));
        let long = ago((app.model.now.time - since) / 1000);
        facts.push(fact(word, format!("{day} at {clock}, {long} ago")));
        if app.has_agent() {
            facts.push(fact("enter", "shows that time in History"));
        }
    }
    if service.enabled == Some(true) {
        facts.push(fact("starts", "with the computer"));
    }
    Some(Subject {
        name: short(name).into(),
        kind: match service.state {
            ServiceState::Failed => "service, failed",
            ServiceState::Stopped => "service, stopped",
            _ => "service",
        }
        .into(),
        color: has_failed.then_some(WARN),
        facts,
        ..Subject::default()
    })
}

pub fn tools(app: &mut App, buf: &mut Buffer, row: Rect) {
    let count = |states: &[ServiceState]| {
        let all = app.model.now.services.iter();
        all.filter(|one| states.contains(&one.state)).count()
    };
    let running = count(&[ServiceState::Running, ServiceState::Changing]);
    let failed = count(&[ServiceState::Failed]);
    let stopped = count(&[ServiceState::Stopped]);
    let mut parts = vec![(format!("{running} services run"), HIGH)];
    if failed > 0 {
        parts.push((format!("● {failed} failed"), WARN));
    }
    parts.push((format!("{stopped} stopped"), TEXT));
    summary(app, buf, row, &parts);
}

/// How many there are, the way they are sorted, and the filter.
pub fn summary(app: &mut App, buf: &mut Buffer, row: Rect, parts: &[(String, Rgb)]) {
    let mut x = row.x + pad(row);
    for (at, (text, color)) in parts.iter().enumerate() {
        let room = row.right().saturating_sub(x);
        let write = if at == 0 { bold } else { put };
        x = write(buf, x, row.y, room, text, *color) + 3;
    }
    if x + 20 < row.right() {
        x = sort_button(app, buf, x, row.y) + 2;
    }
    filter_text(app, buf, x, row);
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let now = app.model.now.time;
    let age = |one: &Service| one.since.map(|since| ago((now - since) / 1000));
    let mut list = Vec::new();
    let mut stopped: BTreeMap<String, usize> = BTreeMap::new();
    for one in &app.model.now.services {
        let name = short(&one.name);
        if !app.is_wanted(&[name, &one.description]) {
            continue;
        }
        if one.state == ServiceState::Stopped {
            // Many copies of one template are one word.
            let word = name.split_once('@');
            let word = word.map_or(name.into(), |(template, _)| format!("{template}@"));
            *stopped.entry(word).or_default() += 1;
            continue;
        }
        let row = app.model.of_service(&one.name);
        let row = row.and_then(|id| app.model.row(id));
        let trouble = match one.state {
            ServiceState::Failed => {
                Some(age(one).map_or("failed".into(), |age| format!("failed {age} ago")))
            }
            ServiceState::Changing => Some("starting or stopping".into()),
            _ => None,
        };
        let count = row.map_or(0, |row| row.pids.len());
        list.push(Entry {
            group: row.map(|row| row.id),
            note: if count > 1 {
                format!("×{count}")
            } else {
                String::new()
            },
            about: vec![one.description.clone()],
            now: row.map(|row| row.now),
            of: row.map_or(Of::Nothing, |row| Of::Program(row.id)),
            is_strong: row.is_some_and(|row| app.model.groups[row.id].hue.is_some()),
            more: vec![age(one).filter(|_| trouble.is_none()).unwrap_or_default()],
            trouble,
            ..Entry::new(Key::Group(one.name.clone()), name)
        });
    }
    sort(app, &mut list);
    app.show(list.iter().map(pickable).collect());
    let count: usize = stopped.values().sum();
    let names: Vec<(String, usize)> = stopped.into_iter().collect();
    let width = if is_wide(body.width) {
        sides(body)[0].width
    } else {
        body.width
    };
    let rows = names.len().div_ceil(usize::from(across(width))) as u16;
    let page = List {
        title: "SERVICES",
        more: &AGE,
        list,
        can_grow: true,
        rest: if rows > 0 { rows + 1 } else { 0 },
    };
    page.draw(app, buf, body, |_, buf, area| {
        flow(buf, area, &format!("{count} STOPPED"), &names);
    });
}

/// Trouble first, then in the order that the person has chosen.
pub fn sort(app: &App, list: &mut [Entry]) {
    let size = |entry: &Entry| {
        let row = entry.group.and_then(|id| app.model.row(id));
        row.map_or(0.0, |row: &Row| match app.sort {
            Sort::By(what) => what.of(&row.long),
            Sort::Weight => row.weight,
            Sort::Name => 0.0,
        })
    };
    list.sort_by(|a, b| {
        let trouble = b.trouble.is_some().cmp(&a.trouble.is_some());
        let size = size(b).total_cmp(&size(a));
        trouble.then(size).then_with(|| a.name.cmp(&b.name))
    });
}

/// How many names stand side by side.
fn across(width: u16) -> u16 {
    (width.saturating_sub(4) / 26).max(1)
}

/// Names in columns, from top to bottom, with how often each one is there.
fn flow(buf: &mut Buffer, area: Rect, title: &str, names: &[(String, usize)]) {
    let body = card(buf, area, title);
    let across = across(area.width);
    let each = body.width / across;
    let rows = usize::from(body.height.max(1));
    let rows = rows.min(names.len().div_ceil(usize::from(across)).max(1));
    let room = rows * usize::from(across);
    for (i, (name, count)) in names.iter().enumerate().take(room) {
        let x = body.x + (i / rows) as u16 * each;
        let y = body.y + (i % rows) as u16;
        if i + 1 == room && names.len() > room {
            let hidden: usize = names[i..].iter().map(|one| one.1).sum();
            put(buf, x, y, each - 2, &format!("and {hidden} more"), TEXT);
            return;
        }
        let times = if *count > 1 {
            format!(" ×{count}")
        } else {
            String::new()
        };
        let next = put(buf, x, y, each - 2 - width(&times), name, TEXT);
        put(buf, next, y, 6, &times, DIM);
    }
}
