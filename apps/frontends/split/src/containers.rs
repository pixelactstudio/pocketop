//! Containers with their processes, and below them those that do not run.

use kit::Container;
use kit::rows::{Key, View};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, pickable};
use crate::close::{List, Subject, fact};
use crate::paint::*;
use crate::parts::*;
use crate::processes::{self, entry};
use crate::services::summary;
use crate::table::{Entry, More};

const AGE: [More; 1] = [More {
    head: "runs for",
    width: 13,
    is_left: false,
}];

/// A container whose processes cannot be seen, such as one of another user.
pub fn subject(app: &App, name: &str) -> Option<Subject> {
    if app.model.by_name(name).is_some() {
        return None;
    }
    let mut all = app.model.now.containers.iter();
    let one = all.find(|one| one.name == name)?;
    Some(Subject {
        name: one.name.clone(),
        kind: "container".into(),
        facts: vec![
            fact("image", &one.image),
            fact("state", one.status.to_lowercase()),
            fact("id", &one.id),
        ],
        ..Subject::default()
    })
}

pub fn tools(app: &mut App, buf: &mut Buffer, row: Rect) {
    let all = &app.model.now.containers;
    let running = all.iter().filter(|one| one.running).count();
    let parts = [
        (format!("{running} containers run"), HIGH),
        (format!("{} stopped", all.len() - running), TEXT),
    ];
    if all.is_empty() {
        let text = "No containers";
        bold(buf, row.x + pad(row), row.y, row.width, text, HIGH);
        return;
    }
    summary(app, buf, row, &parts);
    if app.list.iter().any(|row| row.fold.is_some()) {
        let text = if app.rows.is_all_folded(&app.list) {
            "unfold all"
        } else {
            "fold all"
        };
        let x = row.right().saturating_sub(button_width("a", text));
        button(app, buf, x, row.y, "a", text, Hit::FoldAll);
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let all = app.model.now.containers.clone();
    if all.is_empty() {
        let area = Rect {
            height: body.height.min(4),
            ..body
        };
        let inner = card(buf, area, "NO CONTAINERS");
        let text = if cfg!(windows) {
            "Neither Docker nor Podman has one that you may see."
        } else {
            "Neither Docker nor Podman has one that you may see. For those of root, start `sudo pocketop`."
        };
        paragraph(buf, inner, text, TEXT);
        app.list.clear();
        return;
    }
    let is_own = |process: &kit::Process| process.container.is_some();
    let mut rows = processes::list(app, View::Groups, is_own);
    let mut list: Vec<Entry> = Vec::new();
    for row in &rows {
        let mut entry = entry(app, row, View::Groups);
        let container = all.iter().find(|one| one.name == row.group);
        entry.more = vec![entry.more.pop().unwrap_or_default()];
        if let Some(container) = container.filter(|_| row.depth == 0) {
            describe(&mut entry, container);
        }
        list.push(entry);
    }
    let is_missing = |one: &&Container| {
        one.running
            && app.is_wanted(&[&one.name, &one.image])
            && rows.iter().all(|row| row.group != one.name)
            && app.model.by_name(&one.name).is_none()
    };
    let missing: Vec<Entry> = all
        .iter()
        .filter(is_missing)
        .map(|one| {
            let part = one.cpu.map_or(0.0, f64::from) / app.model.cores() as f64;
            let memory = one.memory.unwrap_or(0) as f64;
            let mut entry = Entry {
                now: Some([part, memory, 0.0, 0.0, 0.0, 0.0]),
                is_strong: true,
                ..Entry::new(Key::Group(one.name.clone()), &one.name)
            };
            describe(&mut entry, one);
            entry
        })
        .collect();
    rows.extend(missing.iter().map(pickable));
    list.extend(missing);
    app.show(rows);
    let stopped: Vec<&Container> = all
        .iter()
        .filter(|one| !one.running && app.is_wanted(&[&one.name, &one.image]))
        .collect();
    let page = List {
        title: "CONTAINERS",
        more: &AGE,
        list,
        can_grow: true,
        rest: if stopped.is_empty() {
            0
        } else {
            stopped.len() as u16 + 1
        },
    };
    page.draw(app, buf, body, |_, buf, area| {
        not_running(buf, area, &stopped)
    });
}

/// `Up 3 hours (healthy)` is a time and a state.
fn describe(entry: &mut Entry, container: &Container) {
    let (time, state) = container
        .status
        .split_once(" (")
        .unwrap_or((&container.status, ""));
    let state = state.trim_end_matches(')').replace("health: ", "");
    entry.more = vec![time.trim_start_matches("Up ").into()];
    entry.about = vec![container.image.clone(), container.status.to_lowercase()];
    if entry.fold.is_none() || !state.is_empty() {
        entry.note = state;
    }
}

fn not_running(buf: &mut Buffer, area: Rect, all: &[&Container]) {
    let body = card(buf, area, &format!("{} STOPPED", all.len()));
    let columns = if body.width < 90 { [24, 50] } else { [31, 62] };
    for (x, head) in columns.into_iter().zip(["since", "image"]) {
        put(buf, body.x + x, area.y, 20, head, DIM);
    }
    let room = usize::from(body.height);
    for (at, (y, one)) in (body.y..body.bottom()).zip(all).enumerate() {
        if at + 1 == room && all.len() > room {
            put(
                buf,
                body.x,
                y,
                30,
                &format!("and {} more", all.len() - at),
                TEXT,
            );
            return;
        }
        put(buf, body.x, y, columns[0] - 2, &one.name, TEXT);
        let room = columns[1] - columns[0] - 2;
        put(
            buf,
            body.x + columns[0],
            y,
            room,
            &one.status.to_lowercase(),
            DIM,
        );
        let room = body.width.saturating_sub(columns[1]);
        put(buf, body.x + columns[1], y, room, &one.image, DIM);
    }
}
