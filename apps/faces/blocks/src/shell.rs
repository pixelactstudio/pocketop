//! What is the same on every page: the pages at the top, what needs a look, the keys at the bottom, and
//! what lies over a page.

use kit::Trouble;
use kit::rows::View;
use kit::wish::Wish;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Rect};

use crate::app::{App, Hit, PAGES, Page};
use crate::paint::*;
use crate::words::{short, to_seconds, width, wrap};
use crate::{alerts, close, computer, history, home, lists, processes};

/// Less than this cannot show anything well.
pub const LEAST: (u16, u16) = (72, 18);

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
    let row = |y: u16| Rect {
        y,
        height: 1,
        ..area
    };
    pages(app, buf, row(area.y));
    state(app, buf, row(area.y + 1));
    let body = Rect {
        y: area.y + 2,
        height: area.height - 3,
        ..area
    };
    match app.page {
        _ if app.look.is_some() => close::draw(app, buf, body),
        Page::Map => home::draw(app, buf, body),
        Page::Computer => computer::draw(app, buf, body),
        Page::Processes => processes::draw(app, buf, body),
        Page::Services => lists::services(app, buf, body),
        Page::Containers => lists::containers(app, buf, body),
        Page::Ports => lists::ports(app, buf, body),
        Page::History => history::draw(app, buf, body),
        Page::Alerts => alerts::draw(app, buf, body),
    }
    keys(app, buf, row(area.bottom() - 1));
    if app.has_help {
        help(app, buf, area);
    }
    if app.request.is_some() {
        question(app, buf, area);
    }
}

/// Draws a page that can be higher than its place, and shows the part of it that one has moved to.
pub fn tall(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    rows: u16,
    draw: impl FnOnce(&mut App, &mut Buffer, Rect),
) {
    if rows <= area.height {
        app.top = 0;
        draw(app, buf, area);
        return;
    }
    // The mark at the edge has a street of its own.
    let sheet = Rect {
        height: rows,
        width: area.width - 2,
        ..area
    };
    let mut paper = Buffer::empty(sheet);
    fill(&mut paper, sheet, GROUND);
    let before = app.hits_before();
    draw(app, &mut paper, sheet);
    let hidden = rows - area.height;
    app.top = app.top.min(hidden.into());
    app.fits = usize::from(area.height) - 2;
    let top = app.top as u16;
    app.move_hits(before, area, top);
    fill(buf, area, GROUND);
    for spot in (Rect {
        width: sheet.width,
        ..area
    })
    .positions()
    {
        buf[spot] = paper[(spot.x, spot.y + top)].clone();
    }
    // A mark at the edge says that there is more, and where one is.
    let long = (area.height * area.height / rows).max(1);
    let from = (area.height - long) * top / hidden.max(1);
    for y in 0..area.height {
        let is_here = (from..from + long).contains(&y);
        dot(
            buf,
            area.right() - 1,
            area.y + y,
            "▐",
            if is_here { HIGH } else { BUTTON },
        );
    }
}

fn pages(app: &mut App, buf: &mut Buffer, row: Rect) {
    fill(buf, row, HEAD);
    let y = row.y;
    let is_wide = row.width >= 112;
    let mut x = row.x;
    if is_wide {
        let host = app.extra().status.host_name.clone();
        x = bold(buf, x + 1, y, 16, &host, HIGH) + 2;
    }
    for (n, (page, name)) in (1..).zip(PAGES) {
        let is_here = page == app.page;
        let text = if is_wide {
            format!("{n} {name}")
        } else {
            name.into()
        };
        let spot = Rect {
            x,
            width: width(&text) + 2,
            ..row
        };
        if is_here {
            fill(buf, spot, HIGH);
        }
        let ink = if is_here { GROUND } else { TEXT };
        if is_here {
            bold(buf, x + 1, y, spot.width, &text, ink);
        } else {
            put(buf, x + 1, y, spot.width, &text, ink);
        }
        if is_wide {
            let key = if is_here { Rgb(86, 54, 170) } else { KEY };
            bold(buf, x + 1, y, 1, &n.to_string(), key);
        }
        app.hit(spot, Hit::Page(page));
        x = spot.right();
    }
    let clock = to_seconds(app.model.now.time);
    let end = row.right() - 1;
    if x + 10 < end {
        right_bold(buf, end, y, &clock, HIGH);
        let up = format!("up {}", short(app.model.now.uptime_secs as i64));
        let system = app.extra().status.system.clone();
        let mut end = end - 10;
        for text in [up, system] {
            if !text.is_empty() && x + width(&text) + 3 < end {
                right(buf, end, y, &text, DIM);
                end -= width(&text) + 3;
            }
        }
    }
}

/// What needs a look, on every page. Only trouble is orange or red.
fn state(app: &mut App, buf: &mut Buffer, row: Rect) {
    let end = row.right() - 1;
    let mut x = row.x + 1;
    if app.has_ended {
        let text = " Pocketop has ended. This is the last picture. ";
        fill(buf, Rect::new(x, row.y, width(text), 1), WARN);
        bold(buf, x, row.y, width(text), text, on(WARN));
        return;
    }
    if !app.has_agent() {
        let text = match &app.extra().source.problem {
            Some(why) => format!("The agent does not work: {why}"),
            None => format!("Without the agent: no history and no alerts. {INSTALL} brings it."),
        };
        let is_problem = app.extra().source.problem.is_some();
        put(
            buf,
            x,
            row.y,
            end - x,
            &text,
            if is_problem { WARN } else { DIM },
        );
        return;
    }
    let alarms = home::alarms(app);
    let number = alarms.len();
    for (n, (text, how)) in alarms.into_iter().enumerate() {
        let wide = width(&text) + 2;
        if x + wide + 8 > end {
            put(
                buf,
                x + 1,
                row.y,
                12,
                &format!("+{} more", number - n),
                WARN,
            );
            break;
        }
        let color = if how == Trouble::None {
            AMOUNT
        } else {
            trouble(how)
        };
        let spot = Rect::new(x, row.y, wide, 1);
        fill(buf, spot, color);
        bold(buf, x + 1, row.y, wide, &text, on(color));
        app.hit(spot, Hit::Page(Page::Alerts));
        x += wide + 1;
    }
    let problems = app.extra().status.problems.clone();
    let quiet = if number == 0 {
        "Nothing needs a look."
    } else {
        ""
    };
    let text = problems.first().map_or(quiet, |problem| problem);
    put(
        buf,
        x + u16::from(number > 0),
        row.y,
        end.saturating_sub(x),
        text,
        DIM,
    );
}

/// Says why a page is empty, and how to change that. Returns where the free room begins.
pub fn no_agent(app: &App, buf: &mut Buffer, area: Rect, title: &str) -> u16 {
    fill(buf, Rect { height: 1, ..area }, HEAD);
    bold(buf, area.x + 1, area.y, area.width - 2, title, HIGH);
    let room = area.width.saturating_sub(4).min(92);
    let mut lines = Vec::new();
    let mut say = |text: &str, color: Rgb| {
        lines.extend(wrap(text, room).into_iter().map(|line| (line, color)));
    };
    if let Some(why) = &app.extra().source.problem {
        say(&format!("It is there, but it does not work: {why}"), WARN);
    }
    say(
        "The agent runs in the background. It writes down what the computer does, also when nobody looks, \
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
    let rows = lines.len() as u16 + 2;
    let ground = Rect {
        y: area.y + 1,
        height: rows,
        ..area
    };
    fill(buf, ground.intersection(area), LAND);
    let mut y = area.y + 2;
    for (line, color) in &lines {
        if y < area.bottom() {
            put(buf, area.x + 2, y, room, line, *color);
        }
        y += 1;
    }
    (y + 2).min(area.bottom())
}

type Hint = (&'static str, &'static str);

/// The keys of this page, with what they do.
fn page_keys(app: &App) -> Vec<Hint> {
    match app.page {
        _ if app.has_map() => vec![
            ("←→↑↓", "walk"),
            ("enter", "go in"),
            ("s", "area"),
            ("c", "computer"),
            ("d", "drive"),
            ("n", "network"),
            ("x", "end"),
            ("/", "find"),
        ],
        _ if app.look.is_some() => vec![("↑↓", "move"), ("x", "end")],
        Page::Map => Vec::new(),
        Page::Computer => vec![
            ("d", "drive"),
            ("n", "network"),
            ("v", "virtual ones"),
            ("↑↓", "move"),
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
            ("space", "fold"),
            ("a", "all"),
            ("s", "sort"),
            ("/", "find"),
            ("x", "end"),
        ],
        Page::History if app.past.calendar.is_open => vec![
            ("←→↑↓", "day"),
            ("pgup pgdn", "month"),
            ("space", "first of a range"),
            ("m", "month"),
            ("y", "year"),
            ("enter", "show"),
        ],
        // Only the log of the system is there.
        Page::History if !app.has_agent() => vec![
            ("+ -", "range"),
            ("[ ]", "move"),
            ("o", "problems"),
            ("/", "find"),
        ],
        Page::History => vec![
            ("← →", "time"),
            ("+ -", "range"),
            ("c", "dates"),
            ("[ ]", "move"),
            ("p", "peak"),
            ("e", "event"),
            ("↑↓", "pick"),
            ("/", "find"),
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
    }
}

fn keys(app: &mut App, buf: &mut Buffer, row: Rect) {
    fill(buf, row, GROUND);
    // The way out is always there, at the end.
    let last = [("?", "help"), ("q", "quit")];
    let end = row.right().saturating_sub(16);
    hints(app, buf, Rect { x: end, ..row }, &last);
    let row = Rect {
        x: row.x + 1,
        width: end.saturating_sub(row.x + 2),
        ..row
    };
    if let Some(said) = &app.said {
        bold(buf, row.x, row.y, row.width, said, HIGH);
        return;
    }
    let text = if app.page == Page::History {
        &app.past.filter
    } else {
        &app.rows.filter
    };
    if app.is_typing || !text.is_empty() {
        let x = put(buf, row.x, row.y, 6, "find ", DIM);
        let x = bold(buf, x, row.y, 40, text, HIGH);
        let x = if app.is_typing {
            put(buf, x, row.y, 1, "▏", HIGH)
        } else {
            x
        } + 3;
        let rest = Rect {
            x,
            width: row.right().saturating_sub(x),
            ..row
        };
        let list: &[Hint] = if app.is_typing {
            &[("enter", "done"), ("esc", "clear")]
        } else {
            &[("esc", "clear"), ("↑↓", "pick"), ("enter", "look")]
        };
        hints(app, buf, rest, list);
        return;
    }
    let mut list = page_keys(app);
    let is_deep = app.look.is_some() || app.picked.is_some() || app.is_small_open;
    if app.page != Page::Map || is_deep {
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

/// Arrows that stand together are several keys.
fn parts(keys: &str) -> Vec<&str> {
    match keys {
        "↑↓" => vec!["↑", "↓"],
        "←→↑↓" => vec!["←", "→", "↑", "↓"],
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
        Constraint::Length(width.min(area.width)),
        Constraint::Length((rows + 2).min(area.height)),
    );
    fill(buf, sheet, LAND);
    frame(buf, Spot::of(sheet).shrink(), BUTTON);
    Rect {
        x: sheet.x + 3,
        y: sheet.y + 1,
        width: sheet.width - 6,
        height: sheet.height - 2,
    }
}

/// Asks before something is done, then says how it went.
fn question(app: &mut App, buf: &mut Buffer, area: Rect) {
    let Some(request) = &app.request else { return };
    let choices = request.choices();
    const WIDE: u16 = 62;
    let color = if request.failure().is_some() {
        WARN
    } else {
        HIGH
    };
    let mut lines: Vec<(String, Rgb)> = Vec::new();
    let mut say = |text: &str, color: Rgb| {
        lines.extend(wrap(text, WIDE - 6).into_iter().map(|line| (line, color)));
    };
    say(&request.text(), color);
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
        ("", "everywhere"),
        ("1-8  tab", "the pages"),
        ("enter", "a close look at what is picked"),
        ("esc", "one step back"),
        ("/", "find a process, a service, a line"),
        ("d  D", "next drive, the one before"),
        ("n  N", "the same for the network"),
        ("v", "show virtual adapters"),
        ("c", "the whole computer"),
        ("x", "end a process (asks first)"),
        ("r", "restart a service (asks first)"),
        ("q", "quit"),
        ("", "map"),
        ("← → ↑ ↓", "to the next block"),
        ("s  S", "area by memory, cpu, disk, network"),
        ("", "lists"),
        ("↑ ↓", "pick a row"),
        ("space  a", "fold what it belongs to, or all"),
        ("← →", "close and open"),
        ("s  S", "sort by another column"),
        ("g  t  l", "processes: programs, tree, list"),
    ],
    &[
        ("", "history"),
        ("← →", "move the cursor, the map follows"),
        ("+  -", "less time, more time"),
        ("[  ]", "earlier, later"),
        ("a", "all records"),
        ("c", "choose dates"),
        ("enter", "closer to the cursor"),
        ("p", "the peak of the sorted column"),
        ("e  E", "the event before, the next one"),
        ("o", "only problems"),
        ("pgup pgdn", "move the list of events"),
        ("0  end", "back to now"),
        ("", "alerts"),
        ("space", "switch a rule on or off"),
        ("", "colors"),
        ("■■■■■", "work: rest, some, much"),
        ("■ ", "an amount: memory, read, down"),
        ("■  ", "the other way: written, up"),
        ("■■■", "programs in History, pale"),
        ("■", "orange and red: only trouble"),
    ],
];

fn help(app: &mut App, buf: &mut Buffer, area: Rect) {
    let rows = HELP.map(|half| half.len()).into_iter().max().unwrap_or(0) as u16;
    // With room, a line of air stands above the titles.
    let is_roomy = area.height >= 30;
    let air = if is_roomy { 4 } else { 0 };
    let spot = sheet(app, buf, area, 98.min(area.width), rows + air);
    let half = spot.width / 2;
    let keys = 11;
    for (x, list) in [spot.x, spot.x + half + 1].into_iter().zip(HELP) {
        let mut y = spot.y;
        for (n, (key, what)) in list.iter().enumerate() {
            if key.is_empty() && n > 0 && is_roomy {
                y += 1;
            }
            if y >= spot.bottom() {
                break;
            }
            let colors: &[Rgb] = match *key {
                "■■■■■" => &[WORK[0], WORK[2], WORK[4], WORK[6], WORK[7]],
                "■ " => &[AMOUNT],
                "■  " => &[BACK],
                "■■■" => &CHALK[..3],
                "■" => &[WARN],
                _ => &[],
            };
            if key.is_empty() {
                bold(buf, x, y, half - 3, what, HIGH);
            } else if colors.is_empty() {
                put(buf, x, y, keys - 1, key, KEY);
            }
            for (n, color) in (0..).zip(colors) {
                fill(buf, Rect::new(x + n * 2, y, 2, 1), *color);
            }
            if !key.is_empty() {
                put(buf, x + keys, y, half.saturating_sub(keys + 1), what, TEXT);
            }
            y += 1;
        }
    }
}
