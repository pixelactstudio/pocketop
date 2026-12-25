//! What is the same on every page: where one can go, how the computer is, and the keys.

use kit::Need;
use kit::rows::View;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, PAGES, Page};
use crate::history::KEYS;
use crate::paint::{self, *};
use crate::parts::*;
use crate::time::{self, ago};
use crate::{alerts, close, containers, history, overview, ports, processes, services};

/// What a page needs every second. The graphs are the same on all of them.
pub fn needs(page: Page) -> &'static [Need] {
    macro_rules! with {
        ($($more:ident)*) => {
            &[
                Need::Cpu,
                Need::Memory,
                Need::Disks,
                Need::Networks,
                Need::Temperatures,
                Need::Batteries,
                Need::Gpus,
                Need::Processes,
                $(Need::$more,)*
            ]
        };
    }
    match page {
        Page::Services => with!(Services),
        Page::Containers => with!(Containers),
        Page::Ports => with!(Ports),
        _ => with!(),
    }
}

pub fn draw(app: &mut App, area: Rect, buf: &mut Buffer) {
    fill(buf, area, BG);
    if area.width < 60 || area.height < 16 {
        put(
            buf,
            area.x,
            area.y,
            area.width,
            "A little more room, please.",
            TEXT,
        );
        put(
            buf,
            area.x,
            area.y + 1,
            area.width,
            "60 columns and 16 rows, or q to quit.",
            DIM,
        );
        return;
    }
    let is_roomy = area.height >= 34;
    let side = u16::from(area.width >= 100);
    let inner = Rect {
        x: area.x + side,
        width: area.width - side * 2,
        ..area
    };
    pages(app, buf, Rect { height: 1, ..area }, inner);
    let line = area.y + if area.height >= 60 { 2 } else { 1 };
    let tools = Rect {
        y: line,
        height: 1,
        ..inner
    };
    match app.page {
        _ if app.look.is_some() => close::title(app, buf, tools),
        Page::Overview => overview::sentence(app, buf, tools),
        Page::Processes => processes::tools(app, buf, tools),
        Page::Services => services::tools(app, buf, tools),
        Page::Containers => containers::tools(app, buf, tools),
        Page::Ports => ports::tools(app, buf, tools),
        Page::History => history::tools(app, buf, tools),
        Page::Alerts => alerts::tools(app, buf, tools),
    }
    let foot = Rect {
        y: area.bottom() - 1,
        height: 1,
        ..area
    };
    fill(buf, foot, PANEL);
    keys(
        app,
        buf,
        Rect {
            y: foot.y,
            height: 1,
            ..inner
        },
    );
    let top = line + if is_roomy { 2 } else { 1 };
    let body = Rect {
        y: top,
        height: foot.y - u16::from(is_roomy) - top,
        ..inner
    };
    match app.page {
        _ if app.look.is_some() => close::draw(app, buf, body),
        Page::Overview => overview::draw(app, buf, body),
        Page::Processes => processes::draw(app, buf, body),
        Page::Services => services::draw(app, buf, body),
        Page::Containers => containers::draw(app, buf, body),
        Page::Ports => ports::draw(app, buf, body),
        Page::History => history::draw(app, buf, body),
        Page::Alerts => alerts::draw(app, buf, body),
    }
    if app.is_help {
        help(app, buf, area);
    }
    if app.request.is_some() {
        question(app, buf, area);
    }
}

fn pages(app: &mut App, buf: &mut Buffer, row: Rect, inner: Rect) {
    fill(buf, row, PANEL);
    let is_wide = row.width >= 100;
    let pad = u16::from(is_wide);
    let mut x = inner.x;
    if row.width >= 110 {
        let host = &app.model.extra.status.host_name;
        x = bold(buf, x + 2, row.y, 16, host, HIGH) + 2;
    }
    let alerts = app.model.extra.alerts.iter();
    let worst = alerts.map(|alert| kit::Trouble::of(&alert.severity)).max();
    for (at, (page, name)) in PAGES.into_iter().enumerate() {
        let number = (at + 1).to_string();
        let long = width(name) + 2 + pad * 2;
        let spot = Rect {
            x,
            width: long,
            ..row
        };
        if page == app.page {
            fill(buf, spot, HIGH);
            bold(buf, x + pad, row.y, long, &format!("{number} {name}"), BG);
        } else {
            put(buf, x + pad, row.y, 1, &number, DIM);
            put(buf, x + pad + 2, row.y, long, name, TEXT);
        }
        app.hit(spot, Hit::Page(page));
        x += long + 1 - pad;
        // Trouble is seen on every page.
        if page == Page::Alerts
            && let Some(worst) = worst
        {
            let color = history::color_of(worst).unwrap_or(AQUA);
            let count = app.model.extra.alerts.len();
            x = bold(buf, x, row.y, 4, &format!("●{count}"), color);
        }
    }
    let end = inner.right() - pad * 2;
    // History is not drawn every second.
    let now = if app.page == Page::History {
        time::hm(app.model.now.time)
    } else {
        time::hms(app.model.now.time)
    };
    if x + 10 < end {
        let color = if app.has_ended { WARN } else { HIGH };
        right_bold(buf, end, row.y, &now, color);
        let up = format!("up {}", ago(app.model.now.uptime_secs as i64));
        if x + 12 + width(&up) < end {
            right(buf, end - 11, row.y, &up, DIM);
        }
    }
}

/// In the place of something that only the agent knows: why it is not there, and how to get it. Takes the
/// rows that it needs from the top of the area.
pub fn no_agent(app: &App, buf: &mut Buffer, left: &mut Rect, title: &str, what: &str) {
    let source = &app.model.extra.source;
    let (why, command) = match &source.problem {
        Some(problem) => (
            format!("The agent is there, but cannot be used: {problem}"),
            None,
        ),
        None if cfg!(windows) => (
            "This comes with the agent of Pocketop, which does not run here. Install it as an administrator:".into(),
            Some("pocketop install"),
        ),
        None => (
            "This comes with the agent of Pocketop, which does not run here. Install it with".into(),
            Some("sudo pocketop install"),
        ),
    };
    let width = inside(*left).width.min(110);
    let (why, what) = (wrap(&why, width), wrap(what, width));
    let rows = 1 + why.len() + usize::from(command.is_some()) + what.len();
    let area = take(left, rows as u16);
    let mut body = card(buf, area, title);
    let mut line = |text: &str, color: Rgb, is_command: bool| {
        if body.height == 0 {
            return;
        }
        if is_command {
            let spot = Rect::new(body.x, body.y, paint::width(text) + 2, 1);
            fill(buf, spot, WELL);
            bold(buf, spot.x + 1, spot.y, spot.width, text, color);
        } else {
            put(buf, body.x, body.y, body.width, text, color);
        }
        body.y += 1;
        body.height -= 1;
    };
    why.iter().for_each(|text| line(text, TEXT, false));
    command.iter().for_each(|text| line(text, HIGH, true));
    what.iter().for_each(|text| line(text, DIM, false));
}

/// The last line: what one can do here, or what there is to say.
fn keys(app: &mut App, buf: &mut Buffer, row: Rect) {
    let mut x = row.x + pad(row);
    if let Some(said) = &app.said {
        put(buf, x, row.y, row.width, said, HIGH);
        return;
    }
    if app.is_typing {
        let is_past = app.page == Page::History;
        let text = if is_past {
            &app.past.filter
        } else {
            &app.rows.filter
        };
        x = put(buf, x, row.y, 6, "find ", DIM);
        // Of a long text, the end is where one writes.
        x = bold(buf, x, row.y, 40, &end(text, 40), HIGH);
        x = put(buf, x, row.y, 1, "▏", HIGH) + 3;
        hints(buf, x, row, &[("enter", "done"), ("esc", "clear")]);
        return;
    }
    if app.has_ended {
        let text = "Pocketop has ended. This is the last picture.";
        x = bold(buf, x, row.y, row.width, text, WARN) + 3;
        hints(buf, x, row, &[("q", "quit")]);
        return;
    }
    let list: &[(&str, &str)] = match app.page {
        _ if app.look.is_some() => &[("↑↓", "pick"), ("enter", "open"), ("x", "end")],
        Page::History if app.past.calendar.is_open => &[
            ("← → ↑ ↓", "day"),
            ("[ ]", "month"),
            ("< >", "year"),
            ("enter", "this day"),
            ("m", "whole month"),
            ("y", "whole year"),
            ("space", "from here"),
        ],
        Page::History if !app.has_agent() => &[("↑↓", "pick"), ("o", "problems"), ("/", "find")],
        Page::History => KEYS,
        Page::Overview => &[
            ("c m d n", "choose a part"),
            ("↑↓", "pick"),
            ("enter", "open"),
            ("s", "sort"),
            ("/", "find"),
            ("x", "end"),
        ],
        Page::Processes if app.rows.view == View::List => &[
            ("↑↓", "pick"),
            ("enter", "open"),
            ("x", "end"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Processes | Page::Containers => &[
            ("↑↓", "pick"),
            ("enter", "open"),
            ("space", "fold"),
            ("a", "all"),
            ("x", "end"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Services => &[
            ("↑↓", "pick"),
            ("enter", "open"),
            ("r", "restart"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Ports => &[("↑↓", "pick"), ("enter", "open its program"), ("/", "find")],
        Page::Alerts if !app.has_agent() => &[],
        Page::Alerts => &[
            ("↑↓", "pick"),
            ("space", "rule on or off"),
            ("enter", "show that time"),
            ("/", "find"),
        ],
    };
    // Help and the way out are always there, and the others as far as they fit.
    let end = row.right().saturating_sub(18);
    let next = hints(
        buf,
        x,
        Rect {
            width: end - row.x,
            ..row
        },
        list,
    );
    let is_home = app.page == Page::Overview && app.look.is_none();
    if !is_home || app.rows.picked.is_some() || app.focus.is_some() {
        x = hints(
            buf,
            next,
            Rect {
                width: end - row.x,
                ..row
            },
            &[("esc", "back")],
        );
    } else {
        x = next;
    }
    hints(buf, x, row, &[("?", "help"), ("q", "quit")]);
    app.hit(Rect::new(x, row.y, 6, 1), Hit::Help);
}

/// Returns where the next one would stand.
fn hints(buf: &mut Buffer, mut x: u16, row: Rect, list: &[(&str, &str)]) -> u16 {
    for (key, what) in list {
        if x + width(key) + width(what) + 1 > row.right() {
            break;
        }
        x = bold(buf, x, row.y, 12, key, HIGH) + 1;
        x = put(buf, x, row.y, 30, what, DIM) + 3;
    }
    x
}

/// A sheet over the middle of the page.
fn sheet(app: &mut App, buf: &mut Buffer, area: Rect, width: u16, rows: u16) -> Rect {
    let (width, height) = (width.min(area.width), (rows + 2).min(area.height));
    let sheet = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let around = Rect::new(
        sheet.x.saturating_sub(2),
        sheet.y.saturating_sub(1),
        width + 4,
        height + 2,
    );
    fill(buf, around, BG);
    fill(buf, sheet, LIT);
    app.hit(area, Hit::Nothing);
    let pad = if width == area.width { 1 } else { 3 };
    Rect {
        x: sheet.x + pad,
        y: sheet.y + 1,
        width: width - pad * 2,
        height: rows.min(height - 1),
    }
}

/// Asks before something is done, and then says how it went.
fn question(app: &mut App, buf: &mut Buffer, area: Rect) {
    let body = sheet(app, buf, area, 62, 7);
    let Some(request) = &app.request else { return };
    let choices = request.choices();
    let is_failed = request.failure().is_some();
    let lines = wrap(&request.text(), body.width);
    let color = if is_failed { WARN } else { HIGH };
    for (y, line) in (body.y..body.bottom() - 2).zip(&lines) {
        bold(buf, body.x, y, body.width, line, color);
    }
    let mut y = body.y + lines.len() as u16 + 1;
    let (text, more) = match &request.wish {
        kit::wish::Wish::End { pid, .. } => {
            let process = app.model.process(*pid);
            let who = process.map(|process| format!("It runs as {}.", process.user));
            let text = "It is asked to stop, so it can still save its work.";
            (text, who.unwrap_or_default())
        }
        kit::wish::Wish::Restart { .. } => ("Whoever uses it now is cut off.", String::new()),
    };
    if request.is_question() {
        put(buf, body.x, y, body.width, text, TEXT);
        put(buf, body.x, y + 1, body.width, &more, TEXT);
        y = body.bottom() - 1;
        let mut x = body.x;
        for (key, text, choice) in choices {
            let text = format!("{key} {text}");
            let spot = Rect::new(x, y, width(&text) + 2, 1);
            fill(buf, spot, BG);
            let next = bold(buf, x + 1, y, 1, &key.to_string(), HIGH);
            put(buf, next, y, spot.width, &text[1..], TEXT);
            app.hit(spot, Hit::Choose(*choice));
            x = spot.right() + 2;
        }
    } else if !lines.is_empty() {
        // What still goes on is no whole sentence.
        let is_done = is_failed || request.text().ends_with('.');
        let text = if is_done {
            "Any key goes on."
        } else {
            "Please wait."
        };
        put(buf, body.x, body.bottom() - 1, body.width, text, DIM);
    }
}

const HELP: [&[(&str, &str)]; 2] = [
    &[
        ("Everywhere", ""),
        ("1 to 7, tab", "the pages"),
        ("↑ ↓  j k", "pick a row"),
        ("home end pg↕", "first, last, by pages"),
        ("enter  esc", "open it, go back"),
        ("/", "find by name or number"),
        ("s  S", "sort by another number"),
        ("x", "end a process, asks first"),
        ("?  q", "this help, quit"),
        ("", ""),
        ("Overview", ""),
        ("c  m", "processor, memory"),
        ("d  D", "next drive, one before"),
        ("n  N", "next adapter, one before"),
        ("v", "show virtual adapters"),
        ("space", "show quiet programs"),
        ("", ""),
        ("Lists", ""),
        ("g  t  l", "groups, tree or list"),
        ("space  ← →", "fold, from any row"),
        ("a", "fold or unfold all"),
        ("r", "restart a service, asks"),
        ("space", "alert rule on or off"),
    ],
    &[
        ("History", ""),
        ("+  -", "closer, wider"),
        ("[  ]", "earlier, later"),
        ("← →", "cursor, shift is faster"),
        ("p", "to the highest peak"),
        ("e  E", "event before, next event"),
        ("↑ ↓", "through what happened"),
        ("o", "only problems"),
        ("d  n", "next drive, next adapter"),
        ("w", "light up one program"),
        ("a  0  esc", "all records, back to now"),
        ("", ""),
        ("Calendar, opened with c", ""),
        ("← → ↑ ↓", "another day"),
        ("[ ]  < >", "another month, year"),
        ("enter  m  y", "show day, month, year"),
        ("space", "start a range of days"),
        ("", ""),
        ("Colors", ""),
        ("", "A program has one color everywhere."),
        ("", "Aqua is the computer, gray the rest."),
        ("", "Orange and red only mean trouble."),
        ("", "The small graphs of a list share a scale."),
    ],
];

fn help(app: &mut App, buf: &mut Buffer, area: Rect) {
    let body = sheet(app, buf, area, 92, HELP[0].len() as u16);
    let half = body.width / 2;
    for (at, column) in (0..).zip(HELP) {
        let x = body.x + at * half;
        for (y, (key, what)) in (body.y..body.bottom()).zip(column) {
            if what.is_empty() {
                bold(buf, x, y, half - 1, key, HIGH);
                continue;
            }
            let next = if key.is_empty() { x } else { x + 13 };
            put(buf, x, y, 13, key, HIGH);
            put(
                buf,
                next,
                y,
                (x + half - 1).saturating_sub(next),
                what,
                TEXT,
            );
        }
    }
}
