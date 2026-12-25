use std::collections::BTreeMap;

use kit::{Service, ServiceState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Pick};
use crate::model::unit;
use crate::paint::{DIM, HIGH, TEXT, WARN, bold, put};
use crate::running::{self, Listing, order};
use crate::table::{AGE, Column, Line, Look};
use crate::words::ago;

/// Cells for the name of one that is stopped.
const NAME: u16 = 26;

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool) {
    let mut lines = Vec::new();
    let mut stopped: BTreeMap<String, usize> = BTreeMap::new();
    for (at, service) in app.model.now.services.iter().enumerate() {
        let name = unit(&service.name);
        if !app.is_wanted(&[name, &service.description]) {
            continue;
        }
        if service.state == ServiceState::Stopped {
            // Many copies of one template are one word.
            let short = match name.split_once('@') {
                Some((template, _)) => format!("{template}@"),
                None => name.to_owned(),
            };
            *stopped.entry(short).or_default() += 1;
        } else {
            lines.push(line(app, at, service));
        }
    }
    order(app, &mut lines);
    let count = stopped.values().sum();
    let names: Vec<String> = stopped
        .into_iter()
        .map(|(name, count)| match count {
            1 => name,
            n => format!("{name} ×{n}"),
        })
        .collect();
    let across = (body.width - 4) / NAME;
    let of = |states: &[ServiceState]| {
        let services = app.model.now.services.iter();
        services
            .filter(|service| states.contains(&service.state))
            .count()
    };
    let listing = Listing {
        title: "SERVICES",
        counts: vec![
            (
                of(&[ServiceState::Running, ServiceState::Changing]),
                "run",
                HIGH,
            ),
            (of(&[ServiceState::Failed]), "failed", WARN),
            (count, "stopped", DIM),
        ],
        word: "service",
        columns: &[
            AGE,
            Column {
                head: "what it is",
                width: 0,
                is_right: false,
                from: 135,
            },
        ],
        lines,
        empty: "This system has no services that Pocketop can see.",
        rest: match names.len() as u16 {
            0 => 0,
            n => n.div_ceil(across) + 1,
        },
        kind: "service",
    };
    running::draw(app, buf, body, airy, &listing, |buf, area| {
        flow(buf, area, &format!("{count} STOPPED"), &names);
    });
}

fn line(app: &App, at: usize, service: &Service) -> Line {
    let model = &app.model;
    let row = app.group_of(Pick::Service(at)).and_then(|id| model.row(id));
    let age = service
        .since
        .map(|since| ago((model.now.time - since) / 1000));
    let is_failed = service.state == ServiceState::Failed;
    let said = match service.state {
        ServiceState::Failed => Some(match &age {
            Some(age) => format!("failed {age} ago"),
            None => "failed".into(),
        }),
        ServiceState::Changing => Some("starting or stopping".into()),
        _ => None,
    };
    let age = age.filter(|_| said.is_none()).unwrap_or_default();
    Line {
        look: match row {
            _ if is_failed => Look::Trouble,
            Some(_) => Look::Own,
            None => Look::Plain,
        },
        now: row.map(|row| row.now),
        cells: vec![age, service.description.clone()],
        said: said.map(|said| (said, WARN)),
        ..Line::new(
            Pick::Service(at),
            row.map(|row| row.id),
            unit(&service.name),
        )
    }
}

/// Names in columns, from top to bottom.
fn flow(buf: &mut Buffer, area: Rect, title: &str, names: &[String]) {
    bold(buf, area.x, area.y, 30, title, HIGH);
    let columns = (area.width / NAME).max(1);
    let wide = area.width / columns;
    let rows = usize::from(area.height.saturating_sub(1).max(1));
    let rows = rows.min(names.len().div_ceil(usize::from(columns))).max(1);
    let fits = rows * usize::from(columns);
    for (n, name) in names.iter().enumerate().take(fits) {
        let x = area.x + (n / rows) as u16 * wide;
        let y = area.y + 1 + (n % rows) as u16;
        if n + 1 == fits && names.len() > fits {
            let text = format!("and {} more", names.len() - n);
            put(buf, x, y, wide - 2, &text, TEXT);
        } else {
            put(buf, x, y, wide - 2, name, DIM);
        }
    }
}
