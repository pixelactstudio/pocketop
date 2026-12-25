//! What is the same on every page: where one can go, the keys, and the controls.

use kit::Trouble;
use kit::rows::View;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick, Sort};
use crate::paint::{
    BAD, DIM, GROUND, HIGH, LIT, PANEL, RAISED, TEXT, WARN, bold, fill, ground, mix, put, right,
    right_bold, width,
};
use crate::words::{self, ago};
use crate::{alerts, containers, help, history, look, overview, ports, processes, services};

pub fn draw(app: &mut App, area: Rect, buf: &mut Buffer) {
    app.hits.clear();
    fill(buf, area, GROUND);
    if area.width < 60 || area.height < 16 {
        put(buf, 0, 0, area.width, "A little more room, please.", TEXT);
        return;
    }
    let airy = area.height >= 44;
    let side = if area.width >= 100 { 2 } else { 1 };
    let inner = Rect {
        x: area.x + side,
        width: area.width - side * 2,
        ..area
    };
    top(app, buf, Rect { height: 1, ..area }, inner);
    let y = area.y + if airy { 1 } else { 2 };
    let body = Rect {
        y,
        height: area.bottom() - 1 - y,
        ..inner
    };
    match app.page {
        _ if app.look.is_some() => look::draw(app, buf, body, airy),
        Page::Overview => overview::draw(app, buf, body, airy),
        Page::Processes => processes::draw(app, buf, body, airy),
        Page::Services => services::draw(app, buf, body, airy),
        Page::Containers => containers::draw(app, buf, body, airy),
        Page::Ports => ports::draw(app, buf, body, airy),
        Page::History => history::draw(app, buf, body, airy),
        Page::Alerts => alerts::draw(app, buf, body, airy),
    }
    let last = Rect {
        x: inner.x + side,
        y: area.bottom() - 1,
        width: inner.width - side * 2,
        height: 1,
    };
    keys(app, buf, last);
    help::sheets(app, buf, area);
}

fn top(app: &mut App, buf: &mut Buffer, row: Rect, inner: Rect) {
    fill(buf, row, PANEL);
    let is_wide = row.width >= 110;
    let pad = u16::from(is_wide);
    let mut x = inner.x;
    if is_wide {
        let host = &app.model.extra.status.host_name;
        x = bold(buf, x + 2, row.y, 16, host, HIGH) + 2;
    }
    for (n, (page, name)) in Page::ALL.into_iter().enumerate() {
        let text = format!("{} {name}", n + 1);
        let long = width(&text) + pad * 2;
        let spot = Rect {
            x,
            width: long,
            ..row
        };
        if page == app.page {
            ground(buf, spot, HIGH);
            bold(buf, x + pad, row.y, long, &text, GROUND);
        } else {
            put(buf, x + pad, row.y, 1, &(n + 1).to_string(), DIM);
            put(buf, x + pad + 2, row.y, long, name, TEXT);
        }
        app.hit(spot, Hit::Page(page));
        x += long + 1 - pad;
        // Trouble is seen on every page.
        let alerts = &app.model.extra.alerts;
        if page == Page::Alerts && !alerts.is_empty() {
            let worst = alerts.iter().map(|alert| Trouble::of(&alert.severity));
            let color = color_of(worst.max().unwrap_or_default());
            let start = x + u16::from(page == app.page && is_wide);
            x = bold(buf, start, row.y, 4, &format!("●{}", alerts.len()), color);
        }
    }
    let end = inner.right() - pad * 2;
    let now = &app.model.now;
    if x + 10 < end {
        // A clock that stands still is not white any more.
        let color = if app.has_ended { WARN } else { HIGH };
        right_bold(buf, end, row.y, &words::hms(now.time), color);
        let up = format!("up {}", ago(now.uptime_secs as i64));
        if x + 12 + width(&up) < end {
            right(buf, end - 11, row.y, &up, DIM);
        }
    }
}

pub fn color_of(trouble: Trouble) -> crate::paint::Rgb {
    match trouble {
        Trouble::Critical => BAD,
        Trouble::Warning => WARN,
        Trouble::None => TEXT,
    }
}

/// The command that starts the agent.
pub const INSTALL: &str = if cfg!(windows) {
    "`pocketop install` as an administrator"
} else {
    "`sudo pocketop install`"
};

/// What is missing without the agent, such as `there are no alerts`, and how to get it.
pub fn no_agent(app: &App, missing: &str) -> String {
    match &app.model.extra.source.problem {
        Some(problem) => {
            let problem = problem.trim_end_matches('.');
            format!("The agent cannot be used, so {missing}: {problem}. {INSTALL} sets it up.")
        }
        None => format!("The agent does not run, so {missing}. {INSTALL} sets it up."),
    }
}

/// Controls are lighter than what they lie on.
fn raised(buf: &Buffer, x: u16, y: u16) -> crate::paint::Rgb {
    if buf.area.contains((x, y).into()) && buf[(x, y)].bg == LIT.into() {
        RAISED
    } else {
        LIT
    }
}

/// A key and what it does, to press or to click. Returns where it ends.
pub fn button(
    app: &mut App,
    buf: &mut Buffer,
    x: u16,
    y: u16,
    key: &str,
    text: &str,
    hit: Hit,
) -> u16 {
    let long = width(key) + width(text) + if key.is_empty() { 2 } else { 3 };
    let spot = Rect::new(x, y, long, 1);
    let color = raised(buf, x, y);
    ground(buf, spot, color);
    let mut at = x + 1;
    if !key.is_empty() {
        at = put(buf, at, y, long, key, mix(DIM, HIGH, 0.3)) + 1;
    }
    bold(buf, at, y, long, text, HIGH);
    app.hit(spot, hit);
    x + long
}

/// A few words of which one is on, each with its key. Returns where they end.
pub fn choice(
    app: &mut App,
    buf: &mut Buffer,
    mut x: u16,
    y: u16,
    list: &[(char, &str, bool, Hit)],
) -> u16 {
    for (key, text, is_on, hit) in list {
        let long = width(text) + if *key == ' ' { 2 } else { 4 };
        let spot = Rect::new(x, y, long, 1);
        let back = if *is_on { HIGH } else { raised(buf, x, y) };
        ground(buf, spot, back);
        let mut at = x + 1;
        if *key != ' ' {
            let color = if *is_on {
                mix(GROUND, HIGH, 0.45)
            } else {
                mix(DIM, HIGH, 0.3)
            };
            at = put(buf, at, y, 1, &key.to_string(), color) + 1;
        }
        if *is_on {
            bold(buf, at, y, long, text, GROUND);
        } else {
            put(buf, at, y, long, text, HIGH);
        }
        app.hit(spot, *hit);
        x += long;
    }
    x
}

/// What the list was searched for.
pub fn found(app: &App, buf: &mut Buffer, x: u16, row: Rect) {
    if !app.filter.is_empty() && !app.is_typing {
        let x = put(buf, x, row.y, 6, "with ", DIM);
        bold(
            buf,
            x,
            row.y,
            row.right().saturating_sub(x),
            &app.filter,
            HIGH,
        );
    }
}

fn keys(app: &mut App, buf: &mut Buffer, row: Rect) {
    if let Some(said) = &app.said {
        put(buf, row.x, row.y, row.width, said, HIGH);
        return;
    }
    if app.is_typing {
        let text = app.typed().clone();
        let x = put(buf, row.x, row.y, 6, "find ", DIM);
        let x = bold(buf, x, row.y, 40, &text, HIGH);
        let x = put(buf, x, row.y, 1, "▏", HIGH) + 3;
        return hints(buf, x, row, &[("enter", "done"), ("esc", "clear")]);
    }
    if app.has_ended {
        let text = "Pocketop has ended. This is its last picture.";
        let x = bold(buf, row.x, row.y, row.width, text, WARN) + 3;
        return hints(buf, x, row, &[("q", "quit")]);
    }
    let is_service = app.service().is_some();
    let mut list: Vec<(&str, &str)> = match app.page {
        _ if app.look.is_some() => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("s", "sort"),
            ("x", "end"),
        ],
        Page::Overview => vec![
            ("↑↓", "pick a program"),
            ("enter", "open it"),
            ("d", "drive"),
            ("n", "adapter"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Processes if app.processes.view == View::List => vec![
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
            ("a", "fold all"),
            ("s", "sort"),
            ("/", "find"),
            ("x", "end"),
        ],
        Page::Containers => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("space", "fold"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Services => vec![
            ("↑↓", "pick"),
            ("enter", "open"),
            ("s", "sort"),
            ("/", "find"),
        ],
        Page::Ports => vec![("↑↓", "pick"), ("enter", "open its program"), ("/", "find")],
        Page::History => vec![
            ("← →", "cursor"),
            ("+ -", "range"),
            ("[ ]", "earlier, later"),
            ("c", "calendar"),
            ("r", "next graph on top"),
            ("p", "peak"),
            ("e", "events"),
        ],
        Page::Alerts if !app.has_agent() => Vec::new(),
        Page::Alerts if matches!(app.picked, Some(Pick::Rule(_))) => {
            vec![("↑↓", "pick"), ("enter", "switch on or off"), ("/", "find")]
        }
        Page::Alerts => vec![("↑↓", "pick"), ("enter", "show that time"), ("/", "find")],
    };
    if is_service && app.page != Page::History && app.page != Page::Overview {
        list.push(("r", "restart"));
    }
    let is_start = app.page == Page::Overview && app.look.is_none() && app.picked.is_none();
    if !is_start {
        list.push(("esc", "back"));
    }
    list.extend([("?", "help"), ("q", "quit")]);
    hints(buf, row.x, row, &list);
}

/// As many as have room. The help is always there.
fn hints(buf: &mut Buffer, mut x: u16, row: Rect, list: &[(&str, &str)]) {
    let long = |hint: &(&str, &str)| width(hint.0) + width(hint.1) + 4;
    let kept = |hint: &(&str, &str)| matches!(hint.0, "?" | "esc");
    let end: u16 = list.iter().filter(|hint| kept(hint)).map(long).sum();
    let mut left = row.width.saturating_sub(x - row.x + end) + 3;
    for hint in list {
        if !kept(hint) {
            if long(hint) > left {
                continue;
            }
            left -= long(hint);
        }
        x = bold(buf, x, row.y, 12, hint.0, HIGH) + 1;
        x = put(buf, x, row.y, 30, hint.1, DIM) + 3;
    }
}

/// How the programs are ordered, when no column says it.
pub fn order(app: &App, buf: &mut Buffer, x: u16, y: u16) {
    if app.sort == Sort::Weight {
        put(buf, x, y, 14, "heaviest first", DIM);
    }
}

/// A sheet over the middle of the page. Returns the part for its content.
pub fn sheet(app: &mut App, buf: &mut Buffer, area: Rect, wide: u16, rows: u16) -> Rect {
    let (wide, high) = (wide.min(area.width), (rows + 2).min(area.height));
    let sheet = Rect::new(
        area.x + (area.width - wide) / 2,
        area.y + (area.height - high) / 2,
        wide,
        high,
    );
    let around = Rect::new(
        sheet.x.saturating_sub(2),
        sheet.y.saturating_sub(1),
        wide + 4,
        high + 2,
    );
    fill(buf, around.intersection(area), GROUND);
    fill(buf, sheet, LIT);
    app.hit(sheet, Hit::Sheet);
    Rect {
        x: sheet.x + 3,
        y: sheet.y + 1,
        width: wide.saturating_sub(6),
        height: high.saturating_sub(2),
    }
}
