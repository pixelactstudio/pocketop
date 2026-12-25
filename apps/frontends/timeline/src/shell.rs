//! What surrounds every page: the state of the machine above, the pages below, and what lies over it.

use kit::wish::Request;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::alerts;
use crate::app::{App, Hit, PAGES, Page};
use crate::paint::*;
use crate::words::{self, short, width, wrap};
use crate::{calendar, close, history, lists, overview};

/// How the agent is installed.
pub const INSTALL: &str = if cfg!(windows) {
    "pocketop install"
} else {
    "sudo pocketop install"
};

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    fill(buf, area, GROUND);
    if area.width < 44 || area.height < 10 {
        for (line, y) in wrap(
            "This window is too small for a sheet of time.",
            area.width.max(1),
        )
        .iter()
        .zip(area.top()..area.bottom())
        {
            put(buf, area.x, y, area.width, line, TEXT);
        }
        return;
    }
    let page = Rect {
        y: area.y + 1,
        height: area.height - 2,
        ..area
    };
    (app.shown, app.order) = (Vec::new(), Vec::new());
    match app.page {
        _ if app.close.is_some() => close::draw(app, buf, page),
        Page::Overview => overview::draw(app, buf, page),
        Page::Processes => overview::processes(app, buf, page),
        Page::Services | Page::Containers | Page::Ports => lists::draw(app, buf, page),
        Page::History => history::draw(app, buf, page),
        Page::Alerts => alerts::draw(app, buf, page),
    }
    state(app, buf, Rect { height: 1, ..area });
    let last = Rect {
        y: area.bottom() - 1,
        height: 1,
        ..area
    };
    pages(app, buf, last);
    if app.past.calendar.is_open && app.page == Page::History {
        calendar::draw(app, buf, page);
    }
    if let Some(said) = app.said.clone() {
        let line = Rect {
            y: last.y - 1,
            ..last
        };
        fill(buf, line, HIGH);
        bold(buf, line.x + 1, line.y, line.width - 2, &said, GROUND);
        app.hit(line, Hit::Close);
    }
    if app.has_help {
        help(app, buf, page);
    }
    if app.request.is_some() {
        question(app, buf, page);
    }
}

/// One line: whose machine it is, what is wrong with it, and the time.
fn state(app: &mut App, buf: &mut Buffer, line: Rect) {
    let now = &app.model.now;
    let status = &app.extra().status;
    let mut x = bold(buf, line.x + 1, line.y, 24, &status.host_name, HIGH) + 2;
    let mut end = line.right() - 1;
    let time = words::to_seconds(now.time);
    right_bold(buf, end, line.y, &time, HIGH);
    end -= width(&time) + 2;
    if line.width >= 100 {
        let up = format!("up {}", short(now.uptime_secs as i64));
        right(buf, end, line.y, &up, DIM);
        end -= width(&up) + 2;
    }
    if let Some(battery) = now.batteries.first() {
        let left = battery.seconds_left.filter(|_| line.width >= 130);
        let left = left.map_or(String::new(), |left| {
            format!(", {} left", short(left as i64))
        });
        let text = format!("battery {:.0}% {}{left}", battery.percent, battery.state);
        let is_low = battery.percent < 15.0 && battery.state == "discharging";
        right(buf, end, line.y, &text, if is_low { WARN } else { DIM });
        end -= width(&text) + 2;
    }
    if app.has_ended {
        let text = " Pocketop has ended. This is the last picture. ";
        ground(buf, Rect::new(x, line.y, width(text).min(end - x), 1), BAD);
        bold(buf, x, line.y, end - x, text, GROUND);
        return;
    }
    let source = &app.extra().source;
    if !source.agent {
        let room = end.saturating_sub(x);
        if let Some(problem) = &source.problem {
            let text = format!("the agent cannot be used: {problem}");
            put(buf, x, line.y, room, &text, WARN);
        } else {
            let texts = [
                format!("no agent, so no history and no alerts: {INSTALL}"),
                format!("no history, no alerts: {INSTALL}"),
                format!("no agent: {INSTALL}"),
                "no agent".into(),
            ];
            if let Some(text) = texts.iter().find(|text| width(text) <= room) {
                put(buf, x, line.y, room, text, TEXT);
            }
        }
        app.hit(line, Hit::Page(Page::Alerts));
        return;
    }
    let firing = alerts::firing(app);
    if firing.is_empty() {
        put(
            buf,
            x,
            line.y,
            end.saturating_sub(x),
            "nothing is wrong",
            KEY,
        );
    }
    let mut hits = Vec::new();
    for (n, alert) in firing.iter().enumerate() {
        let text = alerts::sentence(alert);
        let long = width(&text) + 2;
        if x + long > end {
            let more = format!("+{} more", firing.len() - n);
            // The first one is said in any case, if only in part.
            if n == 0 {
                put(
                    buf,
                    x,
                    line.y,
                    end.saturating_sub(x),
                    &format!("● {text}"),
                    trouble(alerts::severity(alert)),
                );
            } else {
                put(buf, x, line.y, end.saturating_sub(x), &more, DIM);
            }
            break;
        }
        let color = trouble(alerts::severity(alert));
        let next = put(buf, x, line.y, long, &format!("● {text}"), color);
        hits.push(Rect::new(x, line.y, next - x, 1));
        x = next + 3;
    }
    for spot in hits {
        app.hit(spot, Hit::Page(Page::Alerts));
    }
}

/// The pages, and the keys that work everywhere.
fn pages(app: &mut App, buf: &mut Buffer, line: Rect) {
    fill(buf, line, BAND);
    let mut hints: Vec<(&str, &str, KeyCode)> = Vec::new();
    if app.arrows_fold() {
        hints.push((", .", "time", KeyCode::Char(',')));
    } else if app.page != Page::Alerts {
        hints.push(("← →", "time", KeyCode::Left));
    }
    if app.page != Page::Alerts {
        hints.push(("p", "peak", KeyCode::Char('p')));
    }
    hints.push(("?", "keys", KeyCode::Char('?')));
    hints.push(("q", "quit", KeyCode::Char('q')));
    let long = |hint: &(&str, &str, KeyCode)| width(hint.0) + width(hint.1) + 3;
    // In a narrow window they move together, and then lose their ends.
    let names: u16 = PAGES.iter().map(|page| width(page.1)).sum();
    let gap = if names + 7 * 4 > line.width { 3 } else { 4 };
    let is_short = names + 7 * gap > line.width;
    let mut x = line.x;
    for (n, (page, name)) in PAGES.iter().enumerate() {
        let is_on = app.page == *page;
        let name = name.get(..4).filter(|_| is_short).unwrap_or(name);
        let spot = Rect::new(x, line.y, width(name) + gap, 1).intersection(line);
        if is_on {
            fill(buf, spot, HIGH);
        }
        let (key, ink) = if is_on { (GROUND, GROUND) } else { (KEY, TEXT) };
        let next = bold(buf, x + 1, line.y, 1, &(n + 1).to_string(), key) + u16::from(gap > 3);
        if is_on {
            bold(buf, next, line.y, 12, name, ink);
        } else {
            put(buf, next, line.y, 12, name, ink);
        }
        app.hit(spot, Hit::Page(*page));
        x = spot.right();
    }
    let mut end = line.right() - 1;
    // The last ones matter most.
    let mut shown: Vec<_> = hints.iter().rev().collect();
    while shown.iter().map(|hint| long(hint)).sum::<u16>() > end.saturating_sub(x) {
        shown.pop();
    }
    for (key, what, code) in shown {
        let long = width(key) + 1 + width(what);
        let x = end - long;
        hint(buf, x, line.y, end, key, what);
        app.hit(Rect::new(x, line.y, long, 1), Hit::Key(*code));
        end = x.saturating_sub(2);
    }
}

/// A card in the middle of the page. Returns the place inside of it.
pub fn card(app: &mut App, buf: &mut Buffer, page: Rect, size: (u16, u16), title: &str) -> Rect {
    // A click beside it closes it.
    app.hit(page, Hit::Close);
    let (long, high) = (size.0.min(page.width), size.1.min(page.height));
    let area = Rect::new(
        page.x + (page.width - long) / 2,
        page.y + (page.height - high) / 2,
        long,
        high,
    );
    fill(buf, area, BAND);
    fill(buf, Rect { height: 1, ..area }, HIGH);
    bold(
        buf,
        area.x + 2,
        area.y,
        long.saturating_sub(4),
        title,
        GROUND,
    );
    Rect::new(
        area.x + 2,
        area.y + 2,
        long.saturating_sub(4),
        high.saturating_sub(3),
    )
}

/// Asks before something is ended or started again, and says why it did not work.
fn question(app: &mut App, buf: &mut Buffer, page: Rect) {
    let Some(request) = &app.request else { return };
    let (text, choices) = (request.text(), request.choices());
    let has_failed = request.failure().is_some();
    let title = match (request.is_question(), has_failed) {
        (true, _) => "ARE YOU SURE?",
        (_, true) => "THAT DID NOT WORK",
        _ => "ONE MOMENT",
    };
    let lines = wrap(&text, 52);
    let size = (60, lines.len() as u16 + 6);
    let inner = card(app, buf, page, size, title);
    app.hit(inner, Hit::Trail);
    let mut y = inner.y;
    for line in &lines {
        bold(buf, inner.x, y, inner.width, line, HIGH);
        y += 1;
    }
    let mut x = inner.x;
    for (key, words, choice) in choices {
        let spot = button(buf, x, y + 1, &format!("{key}  {words}"), false);
        app.hit(spot, Hit::Choice(*choice));
        x = spot.right() + 1;
    }
    if has_failed || !app.request.as_ref().is_some_and(Request::is_question) {
        put(
            buf,
            inner.x,
            y + 1,
            inner.width,
            "any key closes this",
            TEXT,
        );
        app.hit(inner, Hit::Close);
    }
}

/// All keys.
fn help(app: &mut App, buf: &mut Buffer, page: Rect) {
    const PARTS: [(&str, &[(&str, &str)]); 4] = [
        (
            "TIME",
            &[
                ("← →  , .", "a moment earlier or later"),
                ("shift  < >", "ten moments"),
                ("p", "the busiest moment, of the picked program too"),
                ("0  esc", "back to now"),
                ("h", "that moment in History"),
            ],
        ),
        (
            "ON EVERY PAGE",
            &[
                ("1 to 7  tab", "the pages"),
                ("↑ ↓  enter", "pick a row, look at it closely"),
                ("d D  n N  v", "drive, network adapter, virtual ones"),
                ("m", "graphs of programs: cpu, memory or both"),
                ("s S  /", "another order, find a name"),
                ("space  a", "open or close a group, or all of them"),
                ("c", "a graph of each core"),
                ("x  r", "end a process, restart a service. Asks first"),
                ("?  q", "these keys, quit"),
            ],
        ),
        (
            "PROCESSES",
            &[
                ("g  t  l", "as groups, as a tree, as a list"),
                ("← →", "close and open, instead of time"),
            ],
        ),
        (
            "HISTORY",
            &[
                ("+ -  a", "less time, more time, everything"),
                ("[ ]", "earlier, later"),
                ("c", "choose dates"),
                ("e E  o", "event before, next one, only problems"),
                ("enter", "closer to the cursor"),
                ("pgup pgdn", "move the list of events"),
            ],
        ),
    ];
    let reading = [
        "Everything on a page stands on the same time. A peak stands right",
        "above the program that caused it, and a click marks one moment",
        "everywhere: all numbers and words are about it then.",
        "The scale is at the left. Where it says so, half of the height is",
        "only a quarter, so that small programs can be seen as well.",
        "Orange and red only mean trouble.",
    ];
    let is_wide = page.width >= 140;
    // Title and gap of each part, and the card around all of them.
    let rows = |parts: &[usize]| -> usize { parts.iter().map(|at| PARTS[*at].1.len() + 2).sum() };
    let high = if is_wide {
        rows(&[0, 1])
    } else {
        rows(&[0, 1, 2, 3])
    };
    let high = (reading.len() + high + 4) as u16;
    let has_room = page.height >= high;
    // In a low window, the keys of this page have to do.
    let parts = match app.page {
        _ if has_room => vec![0, 1, 2, 3],
        Page::History => vec![3, 1, 0],
        _ => vec![0, 1, 2],
    };
    let size = (if is_wide { 136 } else { 72 }, high);
    let inner = card(app, buf, page, size, "HOW TO READ AND USE IT");
    app.hit(page, Hit::Close);
    let mut y = inner.y;
    if has_room {
        for line in reading {
            put(buf, inner.x, y, inner.width, line, TEXT);
            y += 1;
        }
        y += 1;
    }
    let top = y;
    let long = if is_wide { 66 } else { inner.width };
    let mut x = inner.x;
    for (n, (title, keys)) in parts.into_iter().map(|at| PARTS[at]).enumerate() {
        if is_wide && n == 2 {
            (x, y) = (inner.x + 68, inner.y);
        }
        if y + 1 >= inner.bottom() {
            break;
        }
        bold(buf, x, y, long, title, HIGH);
        for (key, what) in keys {
            y += 1;
            if y < inner.bottom() {
                bold(buf, x, y, 13, key, KEY);
                put(buf, x + 14, y, long.saturating_sub(14), what, TEXT);
            }
        }
        y += if top == inner.y { 1 } else { 2 };
    }
}

/// Words for a page that has nothing to show without the agent.
pub fn without_agent(app: &App, buf: &mut Buffer, area: Rect, what: &str) -> u16 {
    let mut y = area.y;
    let mut say = |text: &str, color: Rgb| {
        for line in wrap(text, area.width.min(90)) {
            if y < area.bottom() {
                put(buf, area.x, y, area.width, &line, color);
            }
            y += 1;
        }
    };
    if let Some(problem) = &app.extra().source.problem {
        say(&format!("The agent cannot be used: {problem}"), WARN);
    }
    say(what, HIGH);
    say(
        &format!("The agent is a small service that comes with Pocketop: {INSTALL}"),
        TEXT,
    );
    y
}
