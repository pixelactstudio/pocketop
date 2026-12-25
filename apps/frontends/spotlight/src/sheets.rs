//! The whole screen: the list, the stage, and what can lie over it: a question, all keys, a word about
//! what just happened.

use kit::Trouble;
use kit::rows::View;
use kit::wish::Wish;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Rect};

use crate::app::{App, Hit, Page, Part};
use crate::paint::*;
use crate::stage::{self, mood};
use crate::words::{width, wrap};
use crate::{alerts, history, lists, look, processes, side};

/// Less than this cannot show anything well.
const LEAST: (u16, u16) = (64, 18);

const INSTALL: &str = if cfg!(windows) {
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
    let list = Rect {
        width: side::wide(area.width),
        ..area
    };
    let page = Rect {
        x: list.right(),
        width: area.width - list.width,
        ..area
    };
    // The page first: it says what can be picked, and the keys depend on that.
    match app.page {
        _ if app.look.is_some() => look::draw(app, buf, page),
        Page::Now(part) => stage::draw(app, buf, page, part),
        Page::Processes => processes::draw(app, buf, page),
        Page::Services => lists::services(app, buf, page),
        Page::Containers => lists::containers(app, buf, page),
        Page::Ports => lists::ports(app, buf, page),
        Page::History => history::draw(app, buf, page),
        Page::Alerts => alerts::draw(app, buf, page),
    }
    side::draw(app, buf, list);
    toast(app, buf, page);
    if app.has_help {
        help(app, buf, area);
    }
    if app.request.is_some() {
        question(app, buf, area);
    }
}

/// The worst that needs a look now.
pub fn worst(app: &App) -> Trouble {
    let alerts = app.extra().alerts.iter();
    let all = alerts.map(|alert| Trouble::of(&alert.severity));
    all.max().unwrap_or_default()
}

/// The worst about one thing, such as a drive.
pub fn worst_of(app: &App, subject: &str) -> Option<Trouble> {
    let mut alerts = app.extra().alerts.iter();
    let alert = alerts.find(|alert| alert.subject == subject)?;
    Some(Trouble::of(&alert.severity))
}

/// The last row of the stage, when there is something to say or to write.
fn toast(app: &mut App, buf: &mut Buffer, area: Rect) {
    let mood = mood(app, app.page);
    let row = Rect {
        y: area.bottom() - 1,
        height: 1,
        ..area
    };
    let surface = mix(GROUND, mood, 0.34);
    let (x, end) = (row.x + 2, row.right() - 2);
    if app.is_typing {
        fill(buf, row, surface);
        let text = if app.page == Page::History {
            &app.past.filter
        } else {
            &app.rows.filter
        };
        let x = put(buf, x, row.y, 6, "find ", TEXT);
        let x = bold(buf, x, row.y, 40, text, HIGH);
        sign(buf, x, row.y, "▏", HIGH);
        right(buf, end, row.y, "enter done   esc clear", TEXT);
        return;
    }
    let (text, color) = if app.has_ended {
        ("Pocketop has ended. This is the last picture.", WARN)
    } else if let Some(said) = &app.said {
        (said.as_str(), HIGH)
    } else {
        return;
    };
    fill(buf, row, surface);
    bold(buf, x, row.y, end - x, text, color);
}

/// Says why a page is empty, and how to change that. Returns the row after it.
pub fn no_agent(app: &App, buf: &mut Buffer, area: Rect, title: &str, mood: Rgb) -> u16 {
    let room = area.width.saturating_sub(5).min(76);
    let mut lines = vec![(title.to_owned(), HIGH)];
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
    let area = Rect {
        height: (lines.len() as u16 + 2).min(area.height),
        ..area
    };
    fill(buf, area, stage::shelf(mood));
    for y in area.top()..area.bottom() {
        sign(buf, area.x, y, "▌", mood);
    }
    for (n, (y, (line, color))) in (area.y + 1..area.bottom()).zip(&lines).enumerate() {
        if n == 0 {
            bold(buf, area.x + 2, y, room, line, *color);
        } else {
            put(buf, area.x + 2, y, room, line, *color);
        }
    }
    area.bottom()
}

/// The keys of the page, with what they do.
pub fn page_keys(app: &App) -> Vec<(&'static str, &'static str)> {
    let is_inside = app.picked.is_some() || app.look.is_some();
    let arrows = ("↑ ↓", if is_inside { "pick a row" } else { "choose" });
    let enter = ("enter", if is_inside { "open it" } else { "pick a row" });
    let mut keys = match app.page {
        _ if app.look.is_some() => vec![
            arrows,
            ("enter", "open it"),
            ("← →", "back in time"),
            ("x", "end it"),
        ],
        // Only some of these have programs.
        Page::Now(Part::Graphics | Part::Heat | Part::Battery) if app.order.is_empty() => {
            vec![arrows, ("← →", "back in time")]
        }
        Page::Now(Part::Heat | Part::Battery) => vec![arrows, enter, ("← →", "back in time")],
        Page::Now(part) => {
            let own = match part {
                Part::Cpu if app.has_cores => ("c", "fewer cores"),
                Part::Cpu => ("c", "all cores"),
                Part::Memory => ("x", "end one"),
                Part::Disk => ("d", "next drive"),
                _ => ("n", "next adapter"),
            };
            vec![arrows, enter, own, ("← →", "back in time")]
        }
        Page::Processes => {
            let mut keys = vec![arrows, enter, ("g t l", "view")];
            if app.rows.view != View::List {
                keys.extend([("space", "fold"), ("a", "fold all")]);
            }
            keys.extend([("s", "sort"), ("/", "find"), ("x", "end one")]);
            keys
        }
        Page::History if app.past.calendar.is_open => vec![
            ("← ↑ ↓ →", "date"),
            ("pgup pgdn", "month"),
            ("< >", "year"),
            ("space", "first day"),
            ("m", "all month"),
            ("y", "all year"),
            ("enter", "show it"),
        ],
        // Only the log of the system is there.
        Page::History if !app.has_agent() => vec![
            arrows,
            ("+ -", "range"),
            ("[ ]", "move"),
            ("o", "problems"),
            ("/", "find"),
        ],
        Page::History => vec![
            arrows,
            ("← →", "in time"),
            ("+ -", "range"),
            ("c", "dates"),
            ("[ ]", "move"),
            ("p", "peak"),
            ("e", "event"),
            ("0", "now"),
        ],
        Page::Alerts if !app.has_agent() => vec![arrows],
        Page::Alerts => vec![arrows, enter, ("space", "on or off"), ("/", "find")],
        Page::Services => vec![
            arrows,
            enter,
            ("r", "restart"),
            ("a", "fold"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Containers | Page::Ports => {
            vec![
                arrows,
                enter,
                ("space", "fold"),
                ("a", "fold all"),
                ("/", "find"),
            ]
        }
    };
    let service = app
        .look
        .as_ref()
        .and_then(|look| app.service_of(look.group));
    if service.is_some() {
        keys.push(("r", "restart it"));
    }
    if is_inside {
        keys.push(("esc", "back"));
    }
    keys
}

/// The keys of the page, and always the ways to help and out, at the very end.
pub fn keys(app: &mut App, buf: &mut Buffer, area: Rect, list: &[(&str, &str)]) {
    if area.height == 0 {
        return;
    }
    let last = Rect {
        y: area.bottom() - 1,
        height: 1,
        ..area
    };
    let mood = mood(app, app.page);
    let mut x = last.x + 2;
    for (key, what) in [("?", "keys"), ("q", "quit")] {
        let spot = Rect {
            x,
            width: 2 + width(what),
            ..last
        };
        bold(buf, x, last.y, 1, key, key_color(mood));
        put(buf, x + 2, last.y, spot.width, what, DIM);
        let code = key.chars().next().map(KeyCode::Char);
        code.into_iter()
            .for_each(|code| app.hit(spot, Hit::Key(code)));
        x = spot.right() + 3;
    }
    let long = list.len() as u16;
    let room = area.height.saturating_sub(2);
    if room == 0 {
        return;
    }
    let rows = long.min(room);
    let spot = Rect {
        y: last.y - rows - u16::from(area.height > rows + 2),
        height: rows,
        ..area
    };
    side::hints(app, buf, spot, list);
}

/// A sheet over the middle of the screen. A click beside it closes it. Returns the place for its words.
fn sheet(app: &mut App, buf: &mut Buffer, area: Rect, width: u16, rows: u16) -> Rect {
    app.hit(area, Hit::Close);
    let mood = mood(app, app.page);
    // The spotlight is on the sheet, so all else steps back.
    for spot in area.positions() {
        let cell = &mut buf[spot];
        for color in [&mut cell.fg, &mut cell.bg] {
            if let ratatui::style::Color::Rgb(r, g, b) = *color {
                *color = mix(Rgb(r, g, b), GROUND, 0.6).into();
            }
        }
    }
    let sheet = area.centered(
        Constraint::Length(width.min(area.width)),
        Constraint::Length((rows + 2).min(area.height)),
    );
    fill(buf, sheet, mix(GROUND, mood, 0.22));
    for y in sheet.top()..sheet.bottom() {
        sign(buf, sheet.x, y, "▌", mood);
    }
    Rect {
        x: sheet.x + 3,
        y: sheet.y + 1,
        width: sheet.width - 5,
        height: sheet.height - 2,
    }
}

/// Asks before something is done, then says how it went.
fn question(app: &mut App, buf: &mut Buffer, area: Rect) {
    let Some(request) = &app.request else { return };
    let choices = request.choices();
    const WIDE: u16 = 62;
    let has_failed = request.failure().is_some();
    let mut lines: Vec<(String, Rgb)> = Vec::new();
    let mut say = |text: &str, color: Rgb| {
        lines.extend(wrap(text, WIDE - 5).into_iter().map(|line| (line, color)));
    };
    say(&request.text(), if has_failed { WARN } else { HIGH });
    match &request.wish {
        _ if !request.is_question() => {}
        Wish::End { pid, .. } => {
            if let Some(process) = app.model.process(*pid) {
                let group = app.model.id_of(process);
                let group = group.map(|id| &app.model.groups[id].name);
                let group = group.filter(|group| ***group != *process.name);
                let of = group.map_or(String::new(), |group| format!("It is part of {group}. "));
                say(&format!("{of}It runs as {}.", process.user), TEXT);
            }
            say("It is asked to stop, so it can still save its work.", TEXT);
        }
        Wish::Restart { .. } => say("It stops and starts again. Who uses it has to wait.", TEXT),
    }
    if has_failed {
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
    let mood = mood(app, app.page);
    let mut x = spot.x;
    for (key, what, choice) in choices {
        let button = button(
            buf,
            x,
            spot.bottom() - 1,
            &format!("{key} {what}"),
            false,
            mood,
        );
        ground(buf, button, mix(GROUND, mood, 0.5));
        app.hit(button, Hit::Choice(*choice));
        x = button.right() + 1;
    }
}

/// All keys, in two halves. An empty key makes a title out of the words.
const HELP: [&[(&str, &str)]; 2] = [
    &[
        ("", "The list and the stage"),
        ("↑ ↓  tab", "choose in the list"),
        ("enter", "go to the rows there"),
        ("↑ ↓", "pick a row there"),
        ("enter", "see it closely"),
        ("esc", "back, step by step"),
        ("1", "the parts of the computer"),
        ("2 to 7", "the other pages"),
        ("pgup pgdn", "move through a list"),
        ("", "The parts"),
        ("c", "every core, large"),
        ("d  D", "next drive, the one before"),
        ("n  N", "the same for the network"),
        ("v", "show virtual adapters"),
        ("← →", "back in time (shift: far)"),
        ("h", "show that time in History"),
        ("", ""),
        ("?  q", "these keys, quit"),
    ],
    &[
        ("", "Programs and services"),
        ("g  t  l", "groups, a tree, a list"),
        ("space", "fold or unfold"),
        ("a", "fold or unfold all"),
        ("s  S", "sort by another number"),
        ("/", "find by name or number"),
        ("x", "end a process (asks)"),
        ("r", "restart a service (asks)"),
        ("", "History"),
        ("← →", "move the cursor"),
        ("+  -", "less time, more time"),
        ("[  ]", "earlier, later"),
        ("a", "all records"),
        ("c", "choose dates"),
        ("p", "the peak"),
        ("e  E", "the event before, the next"),
        ("o", "only problems"),
        ("0", "back to now"),
    ],
];

fn help(app: &mut App, buf: &mut Buffer, area: Rect) {
    let mood = mood(app, app.page);
    let rows = HELP.map(|half| half.len()).into_iter().max().unwrap_or(0) as u16;
    // With room, a line of air stands above the titles.
    let is_roomy = area.height >= 28;
    let spot = sheet(app, buf, area, 86, rows + if is_roomy { 2 } else { 0 });
    let half = spot.width / 2;
    for (x, list) in [spot.x, spot.x + half].into_iter().zip(HELP) {
        let mut y = spot.y;
        for (n, (key, what)) in list.iter().enumerate() {
            let is_title = key.is_empty() && !what.is_empty();
            if is_title && n > 0 && is_roomy {
                y += 1;
            }
            if y >= spot.bottom() {
                break;
            }
            if is_title {
                bold(buf, x, y, half, what, HIGH);
            } else {
                bold(buf, x, y, 10, key, key_color(mood));
                put(buf, x + 10, y, half.saturating_sub(11), what, TEXT);
            }
            y += 1;
        }
    }
}
