//! What is the same on every page: the sheets of the table at the bottom, the keys, and what lies over a
//! page.

use kit::Trouble;
use kit::rows::View;
use kit::wish::Wish;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, PAGES, Page};
use crate::grid::Grid;
use crate::paint::*;
use crate::words::{to_seconds, width, wrap};
use crate::{alerts, calendar, history, lists, look, now, processes};

/// Less than this cannot show anything well.
pub const LEAST: (u16, u16) = (70, 16);

pub const INSTALL: &str = if cfg!(windows) {
    "pocketop install"
} else {
    "sudo pocketop install"
};

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    fill(buf, area, GROUND);
    if area.width < LEAST.0 || area.height < LEAST.1 {
        let lines = wrap("A little more room, please.", area.width);
        for (y, line) in (area.top()..area.bottom()).zip(lines) {
            put(buf, area.x, y, area.width, &line, TEXT);
        }
        return;
    }
    // In a low window the keys and the sheets share a row.
    let has_keys = area.height >= 30;
    let sheets = area.bottom() - 1 - u16::from(has_keys);
    let body = Rect {
        height: sheets - area.y,
        ..area
    };
    match app.page {
        _ if app.look.is_some() => look::draw(app, buf, body),
        Page::Now => now::draw(app, buf, body),
        Page::Processes => processes::draw(app, buf, body),
        Page::Services => lists::services(app, buf, body),
        Page::Containers => lists::containers(app, buf, body),
        Page::Ports => lists::ports(app, buf, body),
        Page::History => history::draw(app, buf, body),
        Page::Alerts => alerts::draw(app, buf, body),
    }
    let row = |y: u16| Rect {
        y,
        height: 1,
        ..area
    };
    pages(app, buf, row(sheets), !has_keys);
    let needs_words = app.is_typing || app.said.is_some() || app.has_ended;
    if has_keys {
        keys(app, buf, row(sheets + 1));
    } else if needs_words {
        fill(buf, row(sheets), GROUND);
        keys(app, buf, row(sheets));
    }
    if app.has_help {
        help(app, buf, area);
    }
    if app.request.is_some() {
        question(app, buf, area);
    }
}

/// The sheets of the table.
fn pages(app: &mut App, buf: &mut Buffer, row: Rect, is_last: bool) {
    fill(buf, row, HEAD);
    let y = row.y;
    let mut x = row.x;
    for (n, (page, name)) in (1..).zip(PAGES) {
        let is_here = page == app.page;
        // In a very narrow window the start of the other names has to do.
        let room = if row.width < 76 && !is_here { 4 } else { 12 };
        let name = name.get(..room).unwrap_or(name);
        // Trouble is seen on every page.
        let alerts = &app.extra().alerts;
        let worst = alerts.iter().map(|one| Trouble::of(&one.severity)).max();
        let alarm = worst
            .filter(|_| page == Page::Alerts)
            .map(|worst| (format!(" ●{}", alerts.len()), trouble(worst)));
        let more = alarm.as_ref().map_or(0, |one| width(&one.0));
        // Without a row of keys, the question mark needs a place here.
        let air = if is_last && row.width < 90 && !is_here {
            3
        } else {
            4
        };
        let spot = Rect {
            x,
            width: width(name) + air + more,
            ..row
        };
        if is_here {
            fill(buf, spot, HIGH);
        }
        let (number, word) = if is_here {
            (Rgb(30, 92, 140), GROUND)
        } else {
            (KEY, TEXT)
        };
        put(buf, x + 1, y, 1, &n.to_string(), number);
        let after = if is_here {
            bold(buf, x + 3, y, spot.width, name, word)
        } else {
            put(buf, x + 3, y, spot.width, name, word)
        };
        if let Some((text, color)) = alarm {
            bold(buf, after, y, more, &text, color);
        }
        app.hit(spot, Hit::Page(page));
        x = spot.right();
    }
    let end = row.right() - 1;
    let clock = to_seconds(app.model.now.time);
    if x + 10 < end {
        right_bold(buf, end, y, &clock, HIGH);
    } else if is_last && x + 2 < end {
        right(buf, end, y, "?", KEY);
        app.hit(Rect::new(end - 1, y, 2, 1), Hit::Key(KeyCode::Char('?')));
    }
}

/// Says why a page is empty, and how to change that. Returns where the free room begins.
pub fn no_agent(app: &App, buf: &mut Buffer, area: Rect, title: &str) -> u16 {
    let grid = Grid::new(area, false);
    grid.head(buf, area.y, TOP);
    fill(buf, Rect { height: 1, ..area }, TOP);
    bold(buf, grid.x, area.y, area.width - 2, title, HIGH);
    let room = area.width.saturating_sub(4).min(84);
    let mut lines = Vec::new();
    let mut say = |text: &str, color: Rgb| {
        lines.extend(wrap(text, room).into_iter().map(|line| (line, color)));
    };
    if let Some(why) = &app.extra().source.problem {
        say(&format!("It is there, but it does not work: {why}"), WARN);
    }
    say(
        "The agent runs in the background. It writes down what the machine does, also when nobody looks, \
         and it tells you when something is wrong.",
        TEXT,
    );
    let how = if cfg!(windows) {
        "As an administrator, start it with"
    } else {
        "Start it with"
    };
    say(
        &format!("{how} “{INSTALL}”, and this page fills by itself."),
        HIGH,
    );
    let mut y = area.y + 2;
    for (line, color) in &lines {
        if y < area.bottom() {
            put(buf, grid.x, y, room, line, *color);
        }
        y += 1;
    }
    (y + 1).min(area.bottom())
}

type Hint = (&'static str, &'static str);

/// The keys of this page, with what they do.
fn page_keys(app: &App, wide: u16) -> Vec<Hint> {
    let is_small = !matches!(
        Grid::new(Rect::new(0, 0, wide, 50), false).shape,
        crate::grid::Shape::Full
    );
    let turn: Option<Hint> = is_small.then_some(if app.is_turned {
        ("w", "cpu, memory")
    } else {
        ("w", "disk, network")
    });
    let mut all = match app.page {
        _ if app.look.is_some() => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("← →", "time"),
            ("x", "end"),
        ],
        Page::Now => vec![
            ("↑↓", "pick"),
            ("space", "open"),
            ("enter", "look"),
            ("← →", "time"),
            ("s", "sort"),
            ("c", "cores"),
            ("d", "drive"),
            ("n", "network"),
            ("x", "end"),
        ],
        Page::Processes if app.rows.view == View::List => vec![
            ("↑↓", "pick"),
            ("enter", "look"),
            ("s", "sort"),
            ("/", "find"),
            ("x", "end"),
        ],
        Page::Processes => vec![
            ("↑↓", "pick"),
            ("enter", "look"),
            ("space", "open, close"),
            ("a", "all"),
            ("s", "sort"),
            ("/", "find"),
            ("x", "end"),
        ],
        Page::History if app.past.calendar.is_open => vec![
            ("← →", "day"),
            ("↑↓", "month"),
            ("pgup pgdn", "year"),
            ("space", "first of a range"),
            ("m", "whole month"),
            ("y", "whole year"),
            ("enter", "show"),
        ],
        // Only the log of the system is there.
        Page::History if !app.has_agent() => vec![
            ("+ -", "range"),
            ("[ ]", "move"),
            ("o", "only problems"),
            ("/", "find"),
        ],
        Page::History => vec![
            ("← →", "time"),
            ("+ -", "range"),
            ("c", "dates"),
            ("[ ]", "move"),
            ("p", "peak"),
            ("e", "event"),
            ("s", "sort"),
            ("↑↓", "pick"),
        ],
        Page::Alerts if !app.has_agent() => Vec::new(),
        Page::Alerts => vec![
            ("↑↓", "pick"),
            ("space", "switch a rule"),
            ("enter", "show its time"),
        ],
        Page::Services => vec![
            ("↑↓", "pick"),
            ("enter", "look"),
            ("r", "restart"),
            ("a", "fold"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Containers | Page::Ports => vec![
            ("↑↓", "pick"),
            ("enter", "look"),
            ("space", "fold"),
            ("a", "all"),
            ("/", "find"),
        ],
    };
    let has_turn = app.look.is_some() || matches!(app.page, Page::Now | Page::History);
    let has_columns = app.page != Page::History || app.has_agent();
    if has_turn && has_columns && !app.past.calendar.is_open {
        all.splice(2..2, turn);
    }
    all
}

fn keys(app: &mut App, buf: &mut Buffer, row: Rect) {
    // The way out is always there, at the end.
    let last = [("?", "help"), ("q", "quit")];
    let end = row.right().saturating_sub(15);
    hints(app, buf, Rect { x: end, ..row }, &last);
    let row = Rect {
        x: row.x + 1,
        width: end.saturating_sub(row.x + 2),
        ..row
    };
    let said = if app.has_ended {
        Some(("Pocketop has ended. This is the last picture.", WARN))
    } else {
        app.said.as_deref().map(|said| (said, HIGH))
    };
    if let Some((said, color)) = said {
        bold(buf, row.x, row.y, row.width, said, color);
        return;
    }
    if app.is_typing {
        let text = if app.page == Page::History {
            &app.past.filter
        } else {
            &app.rows.filter
        };
        let x = put(buf, row.x, row.y, 6, "find ", DIM);
        let x = bold(buf, x, row.y, 40, text, HIGH);
        let x = put(buf, x, row.y, 1, "▏", HIGH) + 3;
        let rest = Rect {
            x,
            width: row.right().saturating_sub(x),
            ..row
        };
        hints(app, buf, rest, &[("enter", "done"), ("esc", "clear")]);
        return;
    }
    let mut list = page_keys(app, row.width);
    let is_deep = app.look.is_some() || app.picked.is_some() || app.cursor.is_some();
    if app.page != Page::Now || is_deep {
        list.insert(2.min(list.len()), ("esc", "back"));
    }
    hints(app, buf, row, &list);
}

/// Keys with their words. A click on one of them is the same as the key.
fn hints(app: &mut App, buf: &mut Buffer, row: Rect, list: &[Hint]) {
    let mut x = row.x;
    for (keys, what) in list {
        let long = width(keys) + width(what) + 1;
        if x + long > row.right() {
            return;
        }
        // Several keys with one word: each of them by itself, and the word belongs to the last one.
        let mut from = 0;
        for key in keys.split(' ').flat_map(parts) {
            let spot = Rect::new(x + from, row.y, long - from, 1);
            code(key)
                .into_iter()
                .for_each(|code| app.hit(spot, Hit::Key(code)));
            from += width(key) + u16::from(keys.contains(' '));
        }
        x = bold(buf, x, row.y, long, keys, KEY) + 1;
        x = put(buf, x, row.y, long, what, TEXT) + 3;
    }
}

/// Two arrows that stand together are two keys.
fn parts(keys: &str) -> Vec<&str> {
    match keys {
        "↑↓" => vec!["↑", "↓"],
        _ => vec![keys],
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

/// A sheet over the middle of the page. A click beside it closes it. Returns the place for its words.
fn sheet(app: &mut App, buf: &mut Buffer, area: Rect, width: u16, rows: u16) -> Rect {
    app.hit(area, Hit::Close);
    let sheet = area.centered(
        ratatui::layout::Constraint::Length(width.min(area.width)),
        ratatui::layout::Constraint::Length((rows + 2).min(area.height)),
    );
    fill(buf, sheet, GROUND);
    calendar::frame(buf, sheet);
    Rect {
        x: sheet.x + 2,
        y: sheet.y + 1,
        width: sheet.width - 4,
        height: sheet.height - 2,
    }
}

/// Asks before something is done, then says how it went.
fn question(app: &mut App, buf: &mut Buffer, area: Rect) {
    let Some(request) = &app.request else { return };
    let choices = request.choices();
    const WIDE: u16 = 60;
    let color = if request.failure().is_some() {
        WARN
    } else {
        HIGH
    };
    let mut lines: Vec<(String, Rgb)> = Vec::new();
    let mut say = |text: &str, color: Rgb| {
        lines.extend(wrap(text, WIDE - 4).into_iter().map(|line| (line, color)));
    };
    say(&request.text(), color);
    match &request.wish {
        _ if !request.is_question() => {}
        Wish::End { pid, .. } => {
            if let Some(process) = app.model.process(*pid) {
                let group = app
                    .model
                    .id_of(process)
                    .map(|id| &app.model.groups[id].name);
                let group = group.filter(|group| ***group != *process.name);
                let of = group.map_or(String::new(), |group| format!("It is part of {group}. "));
                say(&format!("{of}It runs as {}.", process.user), TEXT);
            }
            say("It is asked to stop, so it can still save its work.", TEXT);
        }
        Wish::Restart { .. } => say("It stops and starts again. Who uses it has to wait.", TEXT),
    }
    if request.failure().is_some() {
        say("Any key closes this.", DIM);
    }
    let rows = lines.len() as u16 + if choices.is_empty() { 0 } else { 2 };
    let spot = sheet(app, buf, area, WIDE, rows);
    for (n, (y, (line, color))) in (spot.y..spot.bottom()).zip(&lines).enumerate() {
        if n == 0 {
            bold(buf, spot.x, y, spot.width, line, *color);
        } else {
            put(buf, spot.x, y, spot.width, line, *color);
        }
    }
    let mut x = spot.x;
    for (key, what, choice) in choices {
        let button = button(buf, x, spot.bottom() - 1, &format!("{key}  {what}"), false);
        app.hit(button, Hit::Choice(*choice));
        x = button.right() + 1;
    }
}

/// All keys, in two halves. An empty key makes a title out of the words.
const HELP: [&[Hint]; 2] = [
    &[
        ("", "EVERYWHERE"),
        ("1-7  tab", "the pages"),
        ("↑ ↓", "pick a row, it lights up"),
        ("enter", "a close look at it"),
        ("esc", "one step back"),
        ("space", "open or close a program"),
        ("a", "open or close all"),
        ("s  S", "sort by another column"),
        ("/", "find by name, user, number"),
        ("w", "disk and network in front"),
        ("d  D", "next drive, the one before"),
        ("n  N", "the same for the network"),
        ("v", "show virtual adapters"),
        ("c", "all cores"),
        ("← →", "back in time, shift: more"),
        ("h", "show that time in History"),
        ("x", "end a process (asks first)"),
        ("r", "restart a service (asks)"),
        ("q", "quit"),
    ],
    &[
        ("", "PROCESSES"),
        ("g  t  l", "programs, a tree, a list"),
        ("← →", "close and open"),
        ("", "HISTORY"),
        ("← →", "move the cursor"),
        ("+  -", "less time, more time"),
        ("[  ]", "earlier, later"),
        ("a", "all records"),
        ("c", "choose dates"),
        ("enter", "closer to the cursor"),
        ("p", "peak of the sorted column"),
        ("e  E", "the event before, the next"),
        ("o", "only problems"),
        ("pgup pgdn", "move the list of events"),
        ("0  end", "back to now"),
        ("", "COLORS"),
        ("■", "a program, on every page"),
        ("■ ", "all other programs"),
        ("■  ", "the system itself"),
        ("●", "orange and red: trouble"),
    ],
];

fn help(app: &mut App, buf: &mut Buffer, area: Rect) {
    let rows = HELP.map(|half| half.len()).into_iter().max().unwrap_or(0) as u16;
    // With room, a line of air stands above the titles.
    let is_roomy = area.height >= 28;
    let air = if is_roomy { 2 } else { 0 };
    let spot = sheet(app, buf, area, 82, rows + air);
    let half = spot.width / 2;
    crate::grid::rule(buf, spot.x + half - 2, spot.y, spot.bottom());
    for (x, list) in [spot.x, spot.x + half].into_iter().zip(HELP) {
        let mut y = spot.y;
        for (n, (key, what)) in list.iter().enumerate() {
            if key.is_empty() && n > 0 && is_roomy {
                y += 1;
            }
            if y >= spot.bottom() {
                break;
            }
            if key.is_empty() {
                bold(buf, x, y, half - 3, what, HIGH);
            } else {
                let color = match *key {
                    "■" => HUES[0],
                    "■ " => OTHER,
                    "■  " => SYSTEM,
                    "●" => WARN,
                    _ => KEY,
                };
                put(buf, x, y, 10, key, color);
                put(buf, x + 10, y, half.saturating_sub(12), what, TEXT);
            }
            y += 1;
        }
    }
}
