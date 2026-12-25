//! Ports that something listens on, those that the network can reach first.

use std::collections::HashMap;

use kit::rows::Key;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, pickable};
use crate::close::{self, List, Subject, fact};
use crate::model::Gid;
use crate::paint::*;
use crate::table::{Entry, More, Of};

const MORE: [More; 2] = [
    More {
        head: "kind",
        width: 6,
        is_left: true,
    },
    More {
        head: "on address",
        width: 0,
        is_left: true,
    },
];

struct Open {
    port: u16,
    protocol: String,
    addresses: Vec<String>,
    process: String,
    program: Option<Gid>,
    pid: Option<u32>,
    /// Whether others than this computer can reach it.
    is_public: bool,
}

impl Open {
    fn key(&self) -> String {
        format!("{} {} {:?}", self.protocol, self.port, self.pid)
    }
}

fn is_local(address: &str) -> bool {
    ["127.", "::ffff:127."]
        .iter()
        .any(|start| address.starts_with(start))
        || address == "::1"
}

/// One entry for each port and process. The same port on several addresses is one thing.
fn all(app: &App) -> Vec<Open> {
    let mut out: Vec<Open> = Vec::new();
    for port in &app.model.now.ports {
        let is_public = !is_local(&port.address);
        let same = out.iter_mut().find(|open| {
            (open.port, open.pid, open.is_public) == (port.port, port.pid, is_public)
                && open.protocol == port.protocol
        });
        if let Some(open) = same {
            open.addresses.push(port.address.clone());
            continue;
        }
        let seen = port.pid.and_then(|pid| app.model.seen.get(&pid));
        let name = seen.map(|seen| seen.process.name.clone());
        out.push(Open {
            port: port.port,
            protocol: port.protocol.clone(),
            addresses: vec![port.address.clone()],
            process: port.process.clone().or(name).unwrap_or_default(),
            program: seen.map(|seen| seen.group),
            pid: port.pid,
            is_public,
        });
    }
    out.retain(|open| {
        let program = open.program.map_or("", |id| &app.model.groups[id].name);
        let port = open.port.to_string();
        app.is_wanted(&[&port, &open.process, program, &open.protocol])
    });
    out.sort_by_key(|open| (!open.is_public, open.port, open.protocol.clone()));
    out
}

/// The program behind a row.
pub fn program(app: &App, key: &str) -> Option<Gid> {
    all(app).into_iter().find(|open| open.key() == key)?.program
}

pub fn subject(app: &App, key: &str) -> Option<Subject> {
    let open = all(app).into_iter().find(|open| open.key() == key)?;
    let who = if open.is_public {
        "every computer that reaches this one"
    } else {
        "only programs on this computer"
    };
    let mut facts = vec![
        fact("open to", who),
        fact("on address", open.addresses.join(", ")),
    ];
    let mut subject = open
        .program
        .map_or_else(Subject::default, |id| close::program(app, id));
    let is_wanted = |word: &str| !["started by", "last 24 hours"].contains(&word);
    subject.facts.retain(|one| is_wanted(&one.0));
    facts.append(&mut subject.facts);
    let process = if open.process.is_empty() {
        "a process of somebody else"
    } else {
        &open.process
    };
    Some(Subject {
        name: format!("Port {}", open.port),
        kind: format!("{}, opened by {process}", open.protocol),
        facts,
        ..subject
    })
}

pub fn tools(app: &mut App, buf: &mut Buffer, row: Rect) {
    let all = all(app);
    let public = all.iter().filter(|open| open.is_public).count();
    let parts = [
        (format!("{public} ports are open to the network"), HIGH),
        (
            format!("{} only on this computer", all.len() - public),
            TEXT,
        ),
    ];
    let mut x = row.x + crate::parts::pad(row);
    x = bold(buf, x, row.y, row.width, &parts[0].0, parts[0].1) + 3;
    x = put(
        buf,
        x,
        row.y,
        row.right().saturating_sub(x),
        &parts[1].0,
        parts[1].1,
    ) + 3;
    crate::processes::filter_text(app, buf, x, row);
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let all = all(app);
    let mut list = Vec::new();
    for (is_public, title) in [(true, "FROM THE NETWORK"), (false, "FROM THIS COMPUTER")] {
        let own: Vec<&Open> = all
            .iter()
            .filter(|open| open.is_public == is_public)
            .collect();
        if own.is_empty() {
            continue;
        }
        list.push(Entry {
            is_heading: true,
            note: own.len().to_string(),
            ..Entry::new(Key::Group(title.into()), title)
        });
        let mut drawn = HashMap::new();
        for open in own {
            let row = open.program.and_then(|id| app.model.row(id));
            // The graphs are those of the whole program, so they stand only at its first port.
            let first = row.map(|row| *drawn.entry(row.id).or_insert(open.port));
            let own = row.filter(|_| first == Some(open.port));
            let mut places: Vec<&str> = open
                .addresses
                .iter()
                .map(|address| match address.as_str() {
                    "0.0.0.0" | "::" | "*" => "all addresses",
                    other => other,
                })
                .collect();
            places.dedup();
            let program = open.program.map(|id| app.model.groups[id].name.clone());
            let program = program.filter(|name| *name != open.process);
            let name = if open.process.is_empty() {
                "not known"
            } else {
                &open.process
            };
            list.push(Entry {
                group: open.program,
                before: format!("{:>5}  ", open.port),
                note: program.unwrap_or_default(),
                now: own.map(|row| row.now),
                of: own.map_or(Of::Nothing, |row| Of::Program(row.id)),
                remark: match first {
                    Some(first) if first != open.port => format!("see port {first}"),
                    _ => String::new(),
                },
                more: vec![open.protocol.clone(), places.join(", ")],
                ..Entry::new(Key::Group(open.key()), name)
            });
        }
    }
    let rows = list.iter().filter(|entry| !entry.is_heading).map(pickable);
    app.show(rows.collect());
    let page = List {
        title: "PORTS",
        more: &MORE,
        list,
        can_grow: true,
        rest: 0,
    };
    page.draw(app, buf, body, |_, _, _| {});
}
