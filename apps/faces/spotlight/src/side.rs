//! The list at the side: how the whole machine is, and the way to everything else.

use kit::{ServiceState, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::alerts;
use crate::app::{App, Hit, PAGES, Page};
use crate::land;
use crate::paint::*;
use crate::sheets;
use crate::stage;
use crate::words::{count, long, short, to_minutes, to_seconds, width, wrap};

/// Rows for the keys below the list. The list is the same on every page, however many keys that has.
const KEYS: u16 = 11;

/// How wide the list is on a screen of this width.
pub fn wide(screen: u16) -> u16 {
    match screen {
        0..100 => 21,
        100..130 => 27,
        130..180 => 32,
        _ => 40,
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    fill(buf, area, SIDE);
    let parts = app.parts().len() as u16;
    let pages = PAGES.len() as u16;
    let keys = sheets::page_keys(app);
    // What is left when each entry has one row decides how much each of them can say.
    let troubles = troubles(app, area.width - 3);
    let most = match area.height {
        0..34 => 0,
        34..60 => 3,
        _ => 6,
    };
    let trouble_rows = (troubles.len() as u16).min(most);
    let is_roomy = area.height >= 34;
    let top = 2 + u16::from(is_roomy) * 2 + trouble_rows;
    let bottom = if is_roomy { 7 } else { 2 };
    let room = area.height.saturating_sub(top + pages + bottom + 2);
    let each = (room / parts.max(1)).clamp(1, 7);
    let y = head(app, buf, area, &troubles[..trouble_rows.into()], is_roomy);
    let mut y = y + u16::from(is_roomy);
    for part in app.parts() {
        let spot = Rect {
            y,
            height: each,
            ..area
        };
        entry(app, buf, spot, part);
        y += each;
    }
    y += u16::from(is_roomy || y + pages + bottom < area.bottom());
    // On a high screen the pages have air between them too.
    let left = area.bottom().saturating_sub(y + pages);
    let gap = u16::from(left >= pages + KEYS);
    for (page, key, name) in PAGES {
        let row = Rect {
            y,
            height: 1,
            ..area
        };
        page_row(app, buf, row, page, key, name);
        y += 1 + gap;
    }
    let rest = Rect {
        y,
        height: area.bottom().saturating_sub(y),
        ..area
    };
    sheets::keys(app, buf, rest, &keys);
}

/// What needs a look, each in few words. The same trouble twice is one line.
fn troubles(app: &App, room: u16) -> Vec<(String, Rgb)> {
    let mut all: Vec<_> = app.extra().alerts.iter().collect();
    all.sort_by_key(|alert| std::cmp::Reverse((Trouble::of(&alert.severity), alert.since)));
    let mut said: Vec<(String, Rgb, usize)> = Vec::new();
    for alert in all {
        let text = alerts::plain(alert);
        match said.iter_mut().find(|one| one.0 == text) {
            Some(one) => one.2 += 1,
            None => said.push((text, trouble(Trouble::of(&alert.severity)), 1)),
        }
    }
    let lines = said.into_iter().flat_map(|(text, color, times)| {
        let text = if times > 1 {
            format!("{text}, {times} times")
        } else {
            text
        };
        let lines = wrap(&text, room.saturating_sub(2)).into_iter();
        lines.take(2).map(move |line| (line, color))
    });
    lines.collect()
}

/// Whose machine it is, and how it is.
fn head(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    troubles: &[(String, Rgb)],
    is_roomy: bool,
) -> u16 {
    let (x, end) = (area.x + 2, area.right() - 2);
    let mut y = area.y + u16::from(is_roomy);
    let now = app.model.now.time;
    let clock = if area.width > 24 {
        to_seconds(now)
    } else {
        to_minutes(now)
    };
    let status = &app.extra().status;
    let room = (end - x).saturating_sub(width(&clock) + 1);
    bold(buf, x, y, room, &status.host_name, HIGH);
    right(buf, end, y, &clock, TEXT);
    y += 1;
    if is_roomy {
        let up = format!("up {}", short(app.model.now.uptime_secs as i64));
        let text = if status.system.is_empty() || area.width < 36 {
            up
        } else {
            format!("{}, {up}", status.system)
        };
        put(buf, x, y, end - x, &text, DIM);
        y += 1;
    }
    let from = y;
    let source = &app.extra().source;
    let number = app.extra().alerts.len();
    if source.problem.is_some() {
        bold(buf, x, y, end - x, "● the agent fails", WARN);
    } else if !source.agent {
        put(buf, x, y, end - x, "○ no agent, no alerts", TEXT);
    } else if number == 0 {
        put(buf, x, y, end - x, "● no alerts", Rgb(120, 210, 150));
    } else {
        let color = trouble(sheets::worst(app));
        let text = count(number, "thing needs a look", "things need a look");
        let text = if width(&text) + 2 > end - x {
            format!("● {number} to look at")
        } else {
            format!("● {text}")
        };
        bold(buf, x, y, end - x, &text, color);
    }
    y += 1;
    for (line, color) in troubles {
        put(buf, x + 2, y, end - x - 2, line, *color);
        y += 1;
    }
    app.hit(
        Rect {
            y: from,
            height: y - from,
            ..area
        },
        Hit::Page(Page::Alerts),
    );
    y
}

/// The surface of an entry, and the mark of the one on the stage. Returns the color of its title.
fn surface(app: &App, buf: &mut Buffer, spot: Rect, page: Page) -> Rgb {
    if app.page != page {
        return TEXT;
    }
    let mood = stage::mood(app, page);
    // The stage begins where the list ends, in the same color.
    fill(buf, spot, stage::lit(mood));
    let is_away = app.picked.is_some() || app.look.is_some();
    let color = if is_away {
        mix(SIDE, mood, 0.6)
    } else {
        mix(mood, HIGH, 0.3)
    };
    for y in spot.top()..spot.bottom() {
        sign(buf, spot.x, y, "▌", color);
    }
    HIGH
}

/// A part of the machine: its number, its last minutes, and one line about it.
fn entry(app: &mut App, buf: &mut Buffer, area: Rect, part: crate::app::Part) {
    let page = Page::Now(part);
    let mood = stage::mood(app, page);
    let (x, end) = (area.x + 2, area.right() - 2);
    // The last row is air, when there is enough.
    let spot = Rect {
        height: if area.height > 3 {
            area.height - 1
        } else {
            area.height
        },
        ..area
    };
    let tone = surface(app, buf, spot, page);
    let what = stage::sign_of(app, part);
    let is_bad = what.color != DIM;
    if spot.height == 1 {
        // One row: the name, the graph and the number beside each other.
        bold(buf, x, spot.y, 8, part.name(), tone);
        right_bold(
            buf,
            end,
            spot.y,
            &what.number,
            if is_bad { what.color } else { HIGH },
        );
        let from = x + 9;
        let graph = Rect::new(from, spot.y, (end - 6).saturating_sub(from), 1);
        let values = stage::small(app, part, graph.width.max(1));
        land::plain(buf, graph, values.into_iter(), mood);
        app.hit(spot, Hit::Page(page));
        return;
    }
    bold(buf, x, spot.y, end - x, part.name(), tone);
    right_bold(buf, end, spot.y, &what.number, HIGH);
    let has_note = spot.height > 2;
    let graph = Rect {
        x,
        y: spot.y + 1,
        width: end - x,
        height: spot.height - 1 - u16::from(has_note),
    };
    let well = if app.page == page {
        mix(GROUND, mood, 0.12)
    } else {
        mix(SIDE, GROUND, 0.55)
    };
    ground(buf, graph, well);
    let values = stage::small(app, part, graph.width);
    let color = if app.page == page {
        mood
    } else {
        mix(mood, SIDE, 0.12)
    };
    land::plain(buf, graph, values.into_iter(), color);
    if has_note {
        put(buf, x, graph.bottom(), end - x, &what.note, what.color);
    } else {
        // Trouble is always said, also when there is no row for it.
        let from = x + width(part.name()) + 1;
        let room = (end - from).saturating_sub(width(&what.number) + 1);
        if is_bad {
            put(buf, from, spot.y, room, &what.note, what.color);
        }
    }
    app.hit(spot, Hit::Page(page));
}

/// A page, with the one number that counts there.
fn page_row(app: &mut App, buf: &mut Buffer, row: Rect, page: Page, key: char, name: &str) {
    let tone = surface(app, buf, row, page);
    let (x, end) = (row.x + 2, row.right() - 2);
    put(
        buf,
        x,
        row.y,
        1,
        &key.to_string(),
        if tone == HIGH { TEXT } else { DIM },
    );
    let next = if tone == HIGH {
        bold(buf, x + 2, row.y, end - x, name, HIGH)
    } else {
        put(buf, x + 2, row.y, end - x, name, TEXT)
    };
    let (text, color) = state(app, page, row.width);
    if next + 1 + width(&text) <= end {
        right(buf, end, row.y, &text, color);
    }
    app.hit(row, Hit::Page(page));
}

fn state(app: &App, page: Page, side: u16) -> (String, Rgb) {
    let now = &app.model.now;
    let is_wide = side >= 32;
    match page {
        Page::Processes => (now.processes.len().to_string(), DIM),
        Page::Services => {
            let of = |state| now.services.iter().filter(|one| one.state == state).count();
            match of(ServiceState::Failed) {
                0 if is_wide => (format!("{} run", of(ServiceState::Running)), DIM),
                0 => (of(ServiceState::Running).to_string(), DIM),
                failed if width("3 Services") + 13 < side => (format!("{failed} failed"), WARN),
                failed => (format!("● {failed}"), WARN),
            }
        }
        Page::Containers => {
            let run = now.containers.iter().filter(|one| one.running).count();
            (
                if is_wide {
                    format!("{run} run")
                } else {
                    run.to_string()
                },
                DIM,
            )
        }
        Page::Ports => {
            let open = crate::lists::open_ports(app);
            (
                if is_wide {
                    format!("{open} open")
                } else {
                    open.to_string()
                },
                DIM,
            )
        }
        Page::History => match app.extra().status.oldest {
            Some(oldest) if app.has_agent() => (long(now.time - oldest), DIM),
            _ => ("no agent".into(), DIM),
        },
        _ => match app.extra().alerts.len() {
            _ if !app.has_agent() => ("no agent".into(), DIM),
            0 => ("none".into(), DIM),
            number => (format!("● {number}"), trouble(sheets::worst(app))),
        },
    }
}

/// The keys of the page, in the free room below the list. A click on one is the same as the key.
pub fn hints(app: &mut App, buf: &mut Buffer, area: Rect, list: &[(&str, &str)]) {
    let mood = stage::mood(app, app.page);
    let long = list.iter().map(|(keys, _)| width(keys)).max().unwrap_or(0) + 2;
    for (y, (keys, what)) in (area.top()..area.bottom()).zip(list) {
        let mut from = area.x + 2;
        let spot = Rect::new(area.x, y, area.width, 1);
        // Several keys with one word: each of them by itself, and the word belongs to the last one.
        for key in keys.split(' ') {
            let own = Rect {
                x: from,
                width: spot.right() - from,
                ..spot
            };
            let code = code(key);
            code.into_iter()
                .for_each(|code| app.hit(own, Hit::Key(code)));
            from = bold(buf, from, y, own.width, key, key_color(mood)) + 1;
        }
        let x = area.x + 2 + long;
        put(buf, x, y, (area.right() - 1).saturating_sub(x), what, DIM);
    }
}

fn code(name: &str) -> Option<KeyCode> {
    Some(match name {
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "space" => KeyCode::Char(' '),
        "pgup" => KeyCode::PageUp,
        "pgdn" => KeyCode::PageDown,
        "↑" => KeyCode::Up,
        "↓" => KeyCode::Down,
        "←" => KeyCode::Left,
        "→" => KeyCode::Right,
        _ => {
            let mut letters = name.chars();
            let first = letters.next()?;
            KeyCode::Char(letters.next().is_none().then_some(first)?)
        }
    })
}
