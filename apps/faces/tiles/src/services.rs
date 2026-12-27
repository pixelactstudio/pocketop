//! Every service is a light: green when it runs, dark when it does not, and orange when it failed.

use kit::{Service, ServiceState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::model::unit;
use crate::paint::{HIGH, Rgb, WARN, bold, ground, put, width, words};
use crate::shell::{Size, choice, lamp};
use crate::table::{self, Column, Line, Table};
use crate::tile::{Tone, above, across, below, down, inner, section, surface};
use crate::words::{ago, count};

/// Trouble first, then what runs, each by name.
fn sorted(app: &App) -> Vec<(usize, Service)> {
    let mut all: Vec<(usize, Service)> =
        app.model.now.services.iter().cloned().enumerate().collect();
    let rank = |state| match state {
        ServiceState::Failed => 0,
        ServiceState::Changing => 1,
        ServiceState::Running => 2,
        ServiceState::Stopped => 3,
    };
    all.sort_by_key(|(_, one)| (rank(one.state), one.name.to_lowercase()));
    all
}

fn how_many(all: &[(usize, Service)], state: ServiceState) -> usize {
    all.iter().filter(|one| one.1.state == state).count()
}

/// One light for each. Returns the row after the last one.
fn lights(buf: &mut Buffer, area: Rect, tone: Tone, all: &[(usize, Service)]) -> u16 {
    let across = usize::from((area.width / 2).max(1));
    let rows = (area.y..area.bottom()).zip(all.chunks(across));
    let mut end = area.y;
    for (y, row) in rows {
        for (at, (_, one)) in row.iter().enumerate() {
            put(
                buf,
                area.x + at as u16 * 2,
                y,
                1,
                "●",
                lamp(one.state, tone),
            );
        }
        end = y + 1;
    }
    end
}

/// All of them as one line, with a part for each state. Returns the row after it.
fn line_of(buf: &mut Buffer, area: Rect, tone: Tone, all: &[(usize, Service)]) -> u16 {
    if area.height == 0 {
        return area.y;
    }
    for x in 0..area.width {
        let at = usize::from(x) * all.len() / usize::from(area.width);
        if let Some((_, one)) = all.get(at) {
            bold(buf, area.x + x, area.y, 1, "━", lamp(one.state, tone));
        }
    }
    area.bottom()
}

/// How many are in which state, with the light that they have.
fn counts(buf: &mut Buffer, x: u16, y: u16, end: u16, tone: Tone, all: &[(usize, Service)]) -> u16 {
    let mut x = x;
    for (state, word) in [
        (ServiceState::Failed, "failed"),
        (ServiceState::Running, "run"),
        (ServiceState::Stopped, "off"),
    ] {
        let n = how_many(all, state);
        let text = format!("{n} {word}");
        if n == 0 || x + width(&text) + 2 > end {
            continue;
        }
        let ink = if state == ServiceState::Failed {
            WARN
        } else {
            tone.light
        };
        x = words(buf, x, y, end, &[("● ", lamp(state, tone)), (&text, ink)]) + 2;
    }
    x
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Services);
    let all = sorted(app);
    let failed: Vec<&Service> = all
        .iter()
        .map(|one| &one.1)
        .filter(|one| one.state == ServiceState::Failed)
        .collect();
    let row = area.y + 1;
    if area.height < 3 {
        let (text, ink) = match failed.len() {
            0 => (
                format!("{} run", how_many(&all, ServiceState::Running)),
                tone.light,
            ),
            n => (format!("{n} failed"), WARN),
        };
        put(buf, area.x, row, area.width, &text, ink);
        return;
    }
    counts(buf, area.x, row, area.right(), tone, &all);
    // Too few lights would say something wrong, so a low tile has one line in these colors.
    let is_low = usize::from(area.width / 2 * area.height.saturating_sub(4)) < all.len();
    let lamps = below(area, if is_low { 2 } else { 3 });
    let lamps = Rect {
        height: lamps.height.saturating_sub(u16::from(!failed.is_empty())),
        ..lamps
    };
    let end = if is_low {
        line_of(buf, above(lamps, 1), tone, &all)
    } else {
        lights(buf, lamps, tone, &all)
    };
    let y = if is_low {
        end
    } else {
        (end + 1).min(area.bottom() - 1)
    };
    if let Some(one) = failed.first().filter(|_| y < area.bottom()) {
        let text = match failed.len() {
            1 => format!("{} failed", unit(&one.name)),
            n => format!("{} and {} more failed", unit(&one.name), n - 1),
        };
        bold(buf, area.x, y, area.width, &text, WARN);
    }
}

const COLUMNS: [Column; 4] = [
    Column {
        head: "state",
        width: 9,
        is_right: false,
        from: 0,
    },
    Column {
        head: "since",
        width: 9,
        is_right: true,
        from: 108,
    },
    Column {
        head: "restarted",
        width: 9,
        is_right: true,
        from: 150,
    },
    Column {
        head: "what it is",
        width: 0,
        is_right: false,
        from: 130,
    },
];

fn line(app: &App, at: usize, one: &Service, tone: Tone) -> Line {
    let group = app.model.of_unit(&one.name);
    let row = group.and_then(|id| app.model.row(id));
    let mut line = Line::new(Pick::Service(at), group, unit(&one.name));
    line.lamp = Some(lamp(one.state, tone));
    line.used = row.map(|row| row.now);
    line.pids = row.map(|row| row.pids.clone()).unwrap_or_default();
    let (word, ink): (&str, Option<Rgb>) = match one.state {
        ServiceState::Running => ("runs", None),
        ServiceState::Stopped => ("stopped", Some(tone.dim())),
        ServiceState::Failed => ("failed", Some(WARN)),
        ServiceState::Changing => ("changing", Some(HIGH)),
    };
    let now = app.model.now.time;
    let since = one
        .since
        .map_or(String::new(), |since| ago((now - since) / 1000));
    let again = match one.restarts {
        Some(n @ 1..) => format!("{n}×"),
        _ => String::new(),
    };
    line.cells = vec![
        (word.into(), ink),
        (since, None),
        (again, None),
        (one.description.clone(), Some(tone.dim())),
    ];
    line
}

/// A service that is stopped has nothing to show but its name and what it is.
fn stopped(app: &App, buf: &mut Buffer, area: Rect, tone: Tone, at: usize, one: &Service) {
    if app.here.picked == Some(Pick::Service(at)) {
        ground(buf, area, tone.raised());
    }
    put(buf, area.x, area.y, 1, "●", lamp(one.state, tone));
    let name = unit(&one.name);
    let end = put(buf, area.x + 2, area.y, area.width - 2, name, tone.light);
    let x = end.max(area.x + 20) + 2;
    let room = area.right().saturating_sub(x);
    put(buf, x, area.y, room, &one.description, tone.dim());
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Services);
    let all = sorted(app);
    let gap = size.gap().1;
    let wanted: Vec<&(usize, Service)> = all
        .iter()
        .filter(|(_, one)| app.is_wanted(&[&one.name, &one.description]))
        .collect();
    let is_stopped = |one: &&(usize, Service)| one.1.state == ServiceState::Stopped;
    let quiet = wanted.iter().filter(|one| is_stopped(one)).count();
    // Those that are stopped stand beside each other, when that leaves enough room for the others.
    let columns = usize::from((body.width / 50).max(1));
    let rows = quiet.div_ceil(columns);
    let is_split = size != Size::Tiny
        && (1..wanted.len()).contains(&quiet)
        && wanted.len() - quiet + rows + 8 <= usize::from(body.height);
    let parts = if is_split {
        let low = rows as u16 + 4;
        down(body, gap, &[body.height - low - gap, low])
    } else {
        vec![body]
    };

    surface(buf, parts[0], tone);
    let area = inner(parts[0], size);
    counts(buf, area.x, area.y, area.right(), tone, &all);
    let spot = area.right().saturating_sub(11);
    let restart = [("r restart", false, Hit::Restart)];
    if app.service().is_some() {
        choice(app, buf, spot, area.y, tone, &restart);
    }
    let (own, others): (Vec<_>, Vec<_>) = wanted
        .into_iter()
        .partition(|one| !is_split || !is_stopped(one));
    let count = count(own.len(), "service", "services");
    let table = Table {
        word: &count,
        names: 30,
        lines: own
            .iter()
            .map(|(at, one)| line(app, *at, one, tone))
            .collect(),
        columns: &COLUMNS,
        more: others.iter().map(|one| Pick::Service(one.0)).collect(),
        empty: "No service here, or none with this name.",
    };
    table::draw(app, buf, below(area, 1 + gap), tone, table);

    let Some(place) = parts.get(1) else { return };
    surface(buf, *place, tone);
    let area = inner(*place, size);
    let note = "enter shows when it stopped";
    section(buf, area, tone, &format!("{} stopped", others.len()), note);
    let places = across(below(area, 1 + gap), 3, &vec![1; columns]);
    for (n, (at, one)) in others.into_iter().enumerate() {
        // By column, as names in a list are read.
        let spot = Rect {
            y: places[0].y + (n % rows) as u16,
            height: 1,
            ..places[n / rows]
        };
        stopped(app, buf, spot, tone, *at, one);
        app.hit(spot, Hit::Pick(Pick::Service(*at)));
    }
}
