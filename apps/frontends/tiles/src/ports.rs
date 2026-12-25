//! Every open port is a socket with its number and the program behind it.

use kit::Port;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Page, Pick};

use crate::paint::{HIGH, center, fill, ink_on, put, words};
use crate::shell::Size;
use crate::table::{self, Column, Line, Table};
use crate::tile::{Tone, across, below, inner, surface};

/// Whether others in the network can reach it.
fn is_open(port: &Port) -> bool {
    let address = port.address.trim_start_matches('[');
    !(address.starts_with("127.") || address.starts_with("::1") || address == "localhost")
}

/// One entry for each number, also when a program listens on several addresses.
fn sorted(app: &App) -> Vec<(Port, bool)> {
    let mut all: Vec<(Port, bool)> = Vec::new();
    for port in &app.model.now.ports {
        let same = all
            .iter_mut()
            .find(|(one, _)| (one.port, &one.protocol) == (port.port, &port.protocol));
        match same {
            Some((_, open)) => *open |= is_open(port),
            None => all.push((port.clone(), is_open(port))),
        }
    }
    all.sort_by_key(|(port, open)| (!open, port.port, port.protocol.clone()));
    all
}

fn owner(app: &App, port: &Port) -> String {
    let process = port.pid.and_then(|pid| app.model.known(pid));
    let group = process.and_then(|process| app.model.group(process));
    let name = group.map(|id| app.model.groups[id].name.to_string());
    let name = name.or_else(|| port.process.clone());
    name.unwrap_or_else(|| "not known".into())
}

fn pick(port: &Port, is_open: bool) -> Pick {
    Pick::Port {
        port: port.port,
        is_udp: port.protocol == "udp",
        is_open,
        pid: port.pid,
    }
}

/// A socket: the number on a light ground when others can reach it, and the program after it.
fn socket(app: &App, buf: &mut Buffer, area: Rect, tone: Tone, port: &Port, open: bool) {
    let plug = Rect {
        width: 6.min(area.width),
        ..area
    };
    let color = if open { tone.main } else { tone.empty() };
    fill(buf, plug, color);
    center(
        buf,
        plug.x,
        plug.y,
        plug.width,
        &port.port.to_string(),
        ink_on(color),
    );
    let ink = if open { HIGH } else { tone.light };
    let room = area.width.saturating_sub(7);
    put(buf, plug.right() + 1, area.y, room, &owner(app, port), ink);
}

/// What the two kinds of sockets mean.
fn legend(buf: &mut Buffer, x: u16, y: u16, end: u16, tone: Tone) {
    let long = [
        ("■ ", tone.main),
        ("open to the network  ", tone.light),
        ("■ ", tone.empty()),
        ("only this computer", tone.light),
    ];
    let short = [
        ("■ ", tone.main),
        ("network ", tone.light),
        ("■ ", tone.empty()),
        ("only here", tone.light),
    ];
    let is_long = end.saturating_sub(x) >= 43;
    words(buf, x, y, end, if is_long { &long } else { &short });
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Ports);
    let all = sorted(app);
    let open = all.iter().filter(|one| one.1).count();
    if area.width < 20 || all.is_empty() {
        let text = if all.is_empty() {
            "none open".into()
        } else {
            format!("{open} open")
        };
        put(buf, area.x, area.y + 1, area.width, &text, tone.light);
        return;
    }
    let has_legend = area.height >= 5;
    if has_legend {
        legend(buf, area.x, area.y + 1, area.right(), tone);
    }
    let rest = below(
        area,
        if area.height >= 6 {
            3
        } else {
            1 + u16::from(has_legend)
        },
    );
    let columns = across(rest, 1, &vec![1; usize::from((rest.width / 16).max(1))]);
    let fits = usize::from(rest.height) * columns.len();
    for (at, (port, open)) in all.iter().take(fits).enumerate() {
        let place = Rect {
            y: rest.y + (at / columns.len()) as u16,
            height: 1,
            ..columns[at % columns.len()]
        };
        socket(app, buf, place, tone, port, *open);
    }
}

const COLUMNS: [Column; 3] = [
    Column {
        head: "kind",
        width: 5,
        is_right: false,
        from: 0,
    },
    Column {
        head: "who can reach it",
        width: 24,
        is_right: false,
        from: 108,
    },
    Column {
        head: "address",
        width: 22,
        is_right: false,
        from: 130,
    },
];

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Ports);
    let all = sorted(app);
    surface(buf, body, tone);
    let area = inner(body, size);
    let open = all.iter().filter(|one| one.1).count();
    let counts = [
        ("■ ", tone.main),
        (&format!("{open} open to the network   "), tone.light),
        ("■ ", tone.empty()),
        (
            &format!("{} only for this computer", all.len() - open),
            tone.light,
        ),
    ];
    words(buf, area.x, area.y, area.right(), &counts);
    let lines: Vec<Line> = all
        .iter()
        .map(|(port, open)| (port, *open, owner(app, port)))
        .filter(|(port, _, owner)| app.is_wanted(&[&port.port.to_string(), owner]))
        .map(|(port, open, owner)| line(app, tone, port, open, owner))
        .collect();
    let table = Table {
        word: "port     program",
        names: 30,
        lines,
        columns: &COLUMNS,
        more: Vec::new(),
        empty: "No open port, or none with this number or program.",
    };
    table::draw(app, buf, below(area, 1 + size.gap().1), tone, table);
}

fn line(app: &App, tone: Tone, port: &Port, open: bool, owner: String) -> Line {
    let pick = pick(port, open);
    let group = app.group_of(pick);
    let mut line = Line::new(pick, group, &port.port.to_string());
    line.note = owner;
    line.plug = Some(if open { tone.main } else { tone.empty() });
    line.pids = port.pid.into_iter().collect();
    let running = port.pid.filter(|pid| app.model.process(*pid).is_some());
    line.used = running.map(|pid| app.model.used(pid));
    let who = if open {
        "everyone in the network"
    } else {
        "only this computer"
    };
    line.cells = vec![
        (port.protocol.clone(), None),
        (who.into(), None),
        (port.address.clone(), Some(tone.dim())),
    ];
    line
}
