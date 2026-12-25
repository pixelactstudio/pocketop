use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Pick};
use crate::model::Gid;
use crate::paint::{DIM, HIGH};
use crate::running::{self, Listing};
use crate::table::{Column, Line, Look};

/// One port of one program. The same port on several addresses is one thing.
struct Open {
    pick: Pick,
    port: u16,
    protocol: String,
    addresses: Vec<String>,
    program: String,
    group: Option<Gid>,
    /// Others can reach it, and not only this machine.
    is_open: bool,
}

fn is_local(address: &str) -> bool {
    address.starts_with("127.") || address == "::1" || address.starts_with("::ffff:127.")
}

fn ports(app: &App) -> Vec<Open> {
    let mut all: Vec<Open> = Vec::new();
    for port in &app.model.now.ports {
        let pick = Pick::Port {
            port: port.port,
            is_udp: port.protocol == "udp",
            is_open: !is_local(&port.address),
            pid: port.pid,
        };
        if let Some(same) = all.iter_mut().find(|one| one.pick == pick) {
            same.addresses.push(port.address.clone());
            continue;
        }
        let process = port.pid.and_then(|pid| app.model.process(pid));
        let named = || process.map(|process| process.name.clone());
        all.push(Open {
            pick,
            port: port.port,
            protocol: port.protocol.clone(),
            addresses: vec![port.address.clone()],
            program: port.process.clone().or_else(named).unwrap_or_default(),
            group: app.group_of(pick),
            is_open: !is_local(&port.address),
        });
    }
    all.retain(|one| {
        let group = one.group.map_or("", |id| &app.model.groups[id].name);
        app.is_wanted(&[&one.port.to_string(), &one.program, group, &one.protocol])
    });
    all.sort_by(|a, b| {
        let key = |one: &Open| (!one.is_open, one.port);
        key(a).cmp(&key(b)).then(a.protocol.cmp(&b.protocol))
    });
    all
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool) {
    let all = ports(app);
    let open = all.iter().filter(|one| one.is_open).count();
    // Several ports of one program share its graphs, so they stand only at the first one.
    let mut drawn: Vec<Gid> = Vec::new();
    let mut lines = Vec::new();
    for one in &all {
        let is_first = one.group.is_some_and(|id| !drawn.contains(&id));
        drawn.extend(one.group);
        lines.push(line(app, one, is_first));
    }
    let listing = Listing {
        title: "PORTS",
        counts: vec![
            (open, "open to the network", HIGH),
            (all.len() - open, "only for this machine", DIM),
        ],
        word: "port and program",
        columns: &[
            Column {
                head: "kind",
                width: 4,
                is_right: false,
                from: 100,
            },
            Column {
                head: "open to",
                width: 12,
                is_right: false,
                from: 100,
            },
            Column {
                head: "address",
                width: 0,
                is_right: false,
                from: 135,
            },
        ],
        lines,
        empty: "No program waits for connections.",
        rest: 0,
        kind: "port",
    };
    running::draw(app, buf, body, airy, &listing, |_, _| {});
}

fn line(app: &App, one: &Open, is_first: bool) -> Line {
    let group = one.group.map_or("", |id| &*app.model.groups[id].name);
    let mut places: Vec<&str> = one
        .addresses
        .iter()
        .map(|address| match address.as_str() {
            "0.0.0.0" | "::" | "*" => "every address",
            other => other,
        })
        .collect();
    places.dedup();
    let row = one.group.and_then(|id| app.model.row(id));
    Line {
        now: row.map(|row| row.now).filter(|_| is_first),
        said: (!is_first).then(|| (String::new(), DIM)),
        before: format!("{:>5}  ", one.port),
        look: if one.group.is_some() {
            Look::Own
        } else {
            Look::Faint
        },
        note: if group == one.program {
            String::new()
        } else {
            group.into()
        },
        cells: vec![
            one.protocol.clone(),
            if one.is_open {
                "the network"
            } else {
                "this machine"
            }
            .into(),
            places.join(", "),
        ],
        ..Line::new(
            one.pick,
            one.group,
            if one.program.is_empty() {
                "not known"
            } else {
                &one.program
            },
        )
    }
}
