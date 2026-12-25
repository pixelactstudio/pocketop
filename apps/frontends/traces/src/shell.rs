//! What is the same on every page: where one can go, how the machine is, the keys, and the sheets that
//! lie over a page.

use kit::Trouble;
use kit::rows::View;
use kit::wish::Wish;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, PAGES, Page};
use crate::model::{CPU, Gid, KERNEL, MEMORY, totals};
use crate::paint::*;
use crate::words::{count, short, to_seconds, width, wrap};
use crate::{alerts, history, lists, look, overview, processes};

/// Less than this cannot show anything well.
const LEAST: (u16, u16) = (60, 16);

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
    let row = |y: u16| Rect {
        y,
        height: 1,
        ..area
    };
    head(app, buf, row(area.y));
    let bottom = area.bottom() - 1;
    let end = pages(app, buf, row(bottom));
    // The keys have a row of their own, except where both fit into one, or where every row counts.
    let is_wide = area.width >= 170;
    let has_row = !is_wide && area.height >= 30;
    let line = if has_row {
        row(bottom - 1)
    } else {
        row(bottom)
    };
    let from = if has_row { area.x } else { end + 2 };
    if has_row {
        fill(buf, line, BAR);
    }
    let rest = Rect {
        x: from + 1,
        width: (area.right() - 1).saturating_sub(from + 1),
        ..line
    };
    keys(app, buf, rest);

    let page = if app.look.is_some() {
        None
    } else {
        Some(app.page)
    };
    let is_roomy = area.height >= 40;
    let tools = Rect {
        x: area.x + 1,
        width: area.width - 2,
        ..row(area.y + if is_roomy { 2 } else { 1 })
    };
    match page {
        None => look::title(app, buf, tools),
        Some(Page::Overview) => {}
        Some(Page::Processes) => processes::tools(app, buf, tools),
        Some(Page::History) => history::tools(app, buf, tools),
        Some(Page::Alerts) => alerts::tools(app, buf, tools),
        Some(_) => lists::tools(app, buf, tools),
    }
    // History has a second line, with the exact time in words.
    let top = match page {
        Some(Page::Overview) => area.y + 1,
        Some(Page::History) => tools.y + 2,
        _ => tools.y + 1 + u16::from(is_roomy),
    };
    let body = Rect {
        y: top,
        height: line.y - top,
        ..area
    };
    match page {
        None => look::draw(app, buf, body),
        Some(Page::Overview) => overview::draw(app, buf, body),
        Some(Page::Processes) => processes::draw(app, buf, body),
        Some(Page::Services) => lists::services(app, buf, body),
        Some(Page::Containers) => lists::containers(app, buf, body),
        Some(Page::Ports) => lists::ports_page(app, buf, body),
        Some(Page::History) => history::draw(app, buf, body),
        Some(Page::Alerts) => alerts::draw(app, buf, body),
    }
    if app.has_help {
        help(app, buf, area);
    }
    if app.request.is_some() {
        question(app, buf, area);
    }
}

/// The pages, in the last row. Returns where they end.
fn pages(app: &mut App, buf: &mut Buffer, row: Rect) -> u16 {
    fill(buf, row, BAR);
    /// For a narrow window, in the same order. There the open page has no long name either, or all others
    /// would jump aside.
    const SHORT: [&str; 7] = ["Over", "Proc", "Serv", "Cont", "Ports", "Hist", "Alerts"];
    let is_narrow = row.width < 100;
    let mut x = row.x;
    for (n, (page, name)) in (1_usize..).zip(PAGES) {
        let is_here = page == app.page;
        let name = if is_narrow { SHORT[n - 1] } else { name };
        let spot = Rect {
            x,
            width: width(name) + 4,
            ..row
        };
        let (number, word) = if is_here {
            (GROUND, GROUND)
        } else {
            (KEY, TEXT)
        };
        if is_here {
            fill(buf, spot, KEY);
        }
        put(buf, x + 1, row.y, 1, &n.to_string(), number);
        if is_here {
            bold(buf, x + 3, row.y, spot.width, name, word);
        } else {
            put(buf, x + 3, row.y, spot.width, name, word);
        }
        app.hit(spot, Hit::Page(page));
        x = spot.right();
        // Trouble is seen on every page.
        let alerts = &app.extra().alerts;
        let severities = alerts.iter().map(|alert| Trouble::of(&alert.severity));
        if let Some(worst) = severities.max().filter(|_| page == Page::Alerts) {
            x = bold(
                buf,
                x,
                row.y,
                4,
                &format!("●{}", alerts.len()),
                trouble(worst),
            );
        }
    }
    x
}

/// Whose machine it is, how it is in words, and the time. With a cursor: which moment one looks at.
fn head(app: &mut App, buf: &mut Buffer, row: Rect) {
    fill(buf, row, BAR);
    let y = row.y;
    let now = &app.model.now;
    let mut end = row.right() - 1;
    right_bold(buf, end, y, &to_seconds(now.time), HIGH);
    end -= 10;
    if row.width >= 130 {
        let up = format!("up {}", short(now.uptime_secs as i64));
        right(buf, end, y, &up, DIM);
        end -= width(&up) + 2;
    }
    let room = |x: u16| end.saturating_sub(x);
    let mut x = bold(buf, row.x + 1, y, 20, &app.extra().status.host_name, HIGH) + 2;
    if let Some(at) = app.cursor {
        let ago = short((now.time - at) / 1000);
        x = bold(
            buf,
            x,
            y,
            room(x),
            &format!("as it was at {}", to_seconds(at)),
            KEY,
        );
        x = put(buf, x, y, room(x), &format!(", {ago} ago"), TEXT) + 3;
        for (text, code) in [
            ("esc back to now", KeyCode::Esc),
            ("h show in History", KeyCode::Char('h')),
        ] {
            if x + width(text) + 2 < end {
                let spot = button(buf, x, y, text, false);
                app.hit(spot, Hit::Key(code));
                x = spot.right() + 1;
            }
        }
        return;
    }
    let model = &app.model;
    let total = totals(&model.now);
    let memory = model.now.memory.as_ref();
    let memory = memory.map_or(0.0, |memory| total[MEMORY] / memory.total.max(1) as f64);
    let (mood, color) = match total[CPU] {
        _ if memory > 0.92 => ("is nearly out of memory", WARN),
        cpu if cpu > 90.0 => ("works at its limit", WARN),
        cpu if cpu > 40.0 => ("is busy", TEXT),
        cpu if cpu > 12.0 => ("is working", TEXT),
        _ => ("is calm", TEXT),
    };
    x = put(buf, x - 1, y, room(x), mood, color);
    if row.width >= 100 {
        x = work(
            app,
            buf,
            x,
            Rect {
                width: end - row.x,
                ..row
            },
            total[CPU],
        );
    }
    x += 3;
    if let Some(why) = &app.extra().source.problem {
        let text = format!("● The agent does not work: {why}");
        bold(buf, x, y, room(x), &text, WARN);
        return;
    }
    if !app.has_agent() {
        // In place of the alerts, because it is the agent that finds them.
        let texts = [
            format!("Without the agent there are no alerts and no history: {INSTALL}"),
            format!("No agent, no alerts: {INSTALL}"),
            "No agent, no alerts.".into(),
        ];
        if let Some(text) = texts.iter().find(|text| width(text) <= room(x)) {
            put(buf, x, y, room(x), text, DIM);
        }
        return;
    }
    let mut alerts: Vec<_> = app.extra().alerts.iter().collect();
    alerts.sort_by_key(|alert| std::cmp::Reverse((Trouble::of(&alert.severity), alert.since)));
    let Some(worst) = alerts.first() else {
        put(buf, x, y, room(x), "nothing needs a look", DIM);
        return;
    };
    let color = trouble(Trouble::of(&worst.severity));
    let number = count(alerts.len(), "thing needs a look", "things need a look");
    let from = x;
    x = bold(buf, x, y, room(x), &format!("● {number}"), color) + 2;
    // The same trouble twice is one thing to read.
    let mut said: Vec<(String, Rgb, usize)> = Vec::new();
    for alert in alerts {
        let text = alerts::plain(alert);
        match said.iter_mut().find(|one| one.0 == text) {
            Some(one) => one.2 += 1,
            None => said.push((text, trouble(Trouble::of(&alert.severity)), 1)),
        }
    }
    for (text, color, times) in said {
        let text = if times > 1 {
            format!("{text} {times} times")
        } else {
            text
        };
        // Half a sentence helps nobody, except when it is the first.
        if width(&text) > room(x) && x > row.x + row.width * 2 / 3 {
            break;
        }
        x = put(buf, x, y, room(x), &text, color) + 3;
    }
    app.hit(Rect::new(from, y, room(from), 1), Hit::Page(Page::Alerts));
}

/// Who keeps the processor busy now. When nobody does, who did in the time of the graphs.
fn work(app: &App, buf: &mut Buffer, x: u16, row: Rect, total: f64) -> u16 {
    let model = &app.model;
    let room = |x: u16| row.right().saturating_sub(x);
    let mut say = |before: &str, id: Gid, after: &str| {
        let group = &model.groups[id];
        let x = put(buf, x, row.y, room(x), before, TEXT);
        let x = bold(buf, x, row.y, 26, &group.name, name(group.hue));
        put(buf, x, row.y, room(x), after, TEXT)
    };
    let named = model.programs.iter();
    let named = named.filter(|one| &*model.groups[one.id].name != KERNEL);
    let most = named.max_by(|a, b| a.now[CPU].total_cmp(&b.now[CPU]));
    if let Some(most) = most.filter(|one| total >= 8.0 && one.now[CPU] >= total * 0.1) {
        return say(", most of it for ", most.id, "");
    }
    let Some((time, id)) = model.last_busy() else {
        return x;
    };
    match (model.now.time - time) / 1000 {
        0..10 => say(", ", id, " was busy just now"),
        seconds => say(", ", id, &format!(" was busy {} ago", short(seconds))),
    }
}

/// Says why a page is empty, and how to change that. Returns where the free room begins.
pub fn no_agent(app: &App, buf: &mut Buffer, body: Rect, title: &str) -> u16 {
    let room = body.width.saturating_sub(4).min(76);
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
        height: (lines.len() as u16 + 2).min(body.height),
        ..body
    };
    for y in area.top()..area.bottom() {
        sign(buf, area.x + 1, y, "│", KEY);
    }
    for (y, (n, (line, color))) in (area.y + 1..area.bottom()).zip(lines.iter().enumerate()) {
        if n == 0 {
            bold(buf, area.x + 3, y, room, line, *color);
        } else {
            put(buf, area.x + 3, y, room, line, *color);
        }
    }
    (area.bottom() + 1).min(body.bottom())
}

/// The keys of this page, with what they do.
fn page_keys(app: &App) -> Vec<(&'static str, &'static str)> {
    match app.page {
        _ if app.look.is_some() => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("← →", "time"),
            ("x", "end"),
            ("r", "restart"),
        ],
        Page::Overview => vec![
            ("↑↓", "pick"),
            ("d", "drive"),
            ("n", "network"),
            ("← →", "time"),
            ("s", "sort"),
            ("enter", "open"),
        ],
        Page::Processes if app.rows.view == View::List => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("s", "sort"),
            ("/", "find"),
            ("x", "end"),
        ],
        Page::Processes => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("space", "fold"),
            ("a", "all"),
            ("s", "sort"),
            ("/", "find"),
            ("x", "end"),
        ],
        Page::History if app.past.calendar.is_open => vec![
            ("← ↑ ↓ →", "date"),
            ("pgup pgdn", "month"),
            ("< >", "year"),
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
            ("d", "drive"),
            ("n", "network"),
            ("↑↓", "pick"),
        ],
        Page::Alerts if !app.has_agent() => Vec::new(),
        Page::Alerts => vec![
            ("↑↓", "pick"),
            ("space", "switch a rule"),
            ("enter", "show its time"),
            ("/", "find"),
        ],
        Page::Services => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("r", "restart"),
            ("a", "fold"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Containers | Page::Ports => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("space", "fold"),
            ("a", "all"),
            ("/", "find"),
        ],
    }
}

fn keys(app: &mut App, buf: &mut Buffer, row: Rect) {
    // The way out is always there, at the end.
    let last = [("?", "help"), ("q", "quit")];
    let long: u16 = last
        .iter()
        .map(|(key, what)| width(key) + width(what) + 1)
        .sum();
    let end = row.right().saturating_sub(long + 4);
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
    let mut list = page_keys(app);
    let is_deep = app.look.is_some() || app.picked.is_some() || app.cursor.is_some();
    if app.page != Page::Overview || is_deep {
        list.push(("esc", "back"));
    }
    hints(app, buf, row, &list);
}

/// Keys with their words. A click on one of them is the same as the key.
fn hints(app: &mut App, buf: &mut Buffer, row: Rect, list: &[(&str, &str)]) {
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
    let around = Rect {
        x: sheet.x.saturating_sub(2),
        y: sheet.y.saturating_sub(1),
        width: sheet.width + 4,
        height: sheet.height + 2,
    };
    fill(buf, around.intersection(area), GROUND);
    fill(buf, sheet, BAR);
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
        let button = button(buf, x, spot.bottom() - 1, &format!("{key} {what}"), false);
        app.hit(button, Hit::Choice(*choice));
        x = button.right() + 1;
    }
}

/// All keys, in two halves. An empty key makes a title out of the words.
const HELP: [&[(&str, &str)]; 2] = [
    &[
        ("", "Everywhere"),
        ("1-7  tab", "the pages"),
        ("↑ ↓", "pick a row, or a part"),
        ("enter", "open it, see it closely"),
        ("esc", "back"),
        ("space", "fold, or unfold"),
        ("a", "fold all, or unfold all"),
        ("d  D", "next drive, the one before"),
        ("n  N", "the same for the network"),
        ("v", "show virtual adapters"),
        ("s  S", "sort by another number"),
        ("/", "find by name, user, number"),
        ("← →", "back in time, shift: faster"),
        ("h", "show that time in History"),
        ("x", "end a process (asks first)"),
        ("r", "restart a service (asks)"),
        ("q", "quit"),
    ],
    &[
        ("", "Processes"),
        ("g  t  l", "groups, a tree, a list"),
        ("← →", "fold and unfold"),
        ("", "History"),
        ("← →", "move the cursor"),
        ("+  -", "less time, more time"),
        ("[  ]", "earlier, later"),
        ("a", "all records"),
        ("c", "choose dates"),
        ("enter", "closer to the cursor"),
        ("p", "the peak of the picked part"),
        ("e  E", "the event before, the next"),
        ("o", "only problems"),
        ("pgup pgdn", "move the list of events"),
        ("0  end", "back to now"),
        ("", "Colors"),
        ("●", "a program, on every page"),
        ("○", "orange and red: trouble"),
    ],
];

fn help(app: &mut App, buf: &mut Buffer, area: Rect) {
    let rows = HELP.map(|half| half.len()).into_iter().max().unwrap_or(0) as u16;
    // With room, a line of air stands above the titles.
    let is_roomy = area.height >= 28;
    let air = if is_roomy { 2 } else { 0 };
    let spot = sheet(app, buf, area, 82, rows + air);
    let half = spot.width / 2;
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
                bold(buf, x, y, half, what, HIGH);
            } else {
                let color = match *key {
                    "●" => HUES[0],
                    "○" => WARN,
                    _ => KEY,
                };
                put(buf, x, y, 10, key, color);
                put(buf, x + 10, y, half.saturating_sub(10), what, TEXT);
            }
            y += 1;
        }
    }
}
