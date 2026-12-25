//! Sheets over the page: a question, the keys and colors, and the calendar.

use kit::wish::{Request, Wish};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page};
use crate::history;
use crate::paint::{HIGH, HUES, IN, OUT, REST, Rgb, SYSTEM, TEXT, WARN, WORK, bold, put, wrap};
use crate::shell::{button, sheet};

pub fn sheets(app: &mut App, buf: &mut Buffer, area: Rect) {
    if app.history.past.calendar.is_open {
        let below = Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        };
        history::draw_calendar(app, buf, below);
    }
    if app.is_helping {
        help(app, buf, area);
    }
    if app.request.is_some() {
        question(app, buf, area);
    }
}

/// What will happen, before it does, and why it did not work.
fn question(app: &mut App, buf: &mut Buffer, area: Rect) {
    const WIDE: u16 = 66;
    let Some(request) = &app.request else { return };
    let text = request.text();
    let is_failure = request.failure().is_some();
    let choices = request.choices();
    let more = if request.is_question() {
        explain(app, request)
    } else {
        String::new()
    };
    let title = wrap(&text, WIDE - 6);
    let more = wrap(&more, WIDE - 6);
    let gap = u16::from(!more.is_empty());
    let rows = (title.len() + more.len()) as u16 + gap + 2;
    let s = sheet(app, buf, area, WIDE, rows);
    let mut y = s.y;
    for line in &title {
        bold(
            buf,
            s.x,
            y,
            s.width,
            line,
            if is_failure { WARN } else { HIGH },
        );
        y += 1;
    }
    y += gap;
    for line in &more {
        put(buf, s.x, y, s.width, line, TEXT);
        y += 1;
    }
    y += 1;
    let mut x = s.x;
    for (key, text, choice) in choices {
        x = button(app, buf, x, y, &key.to_string(), text, Hit::Decide(*choice)) + 1;
    }
    if is_failure {
        put(buf, s.x, y, s.width, "Any key closes this.", TEXT);
    }
}

fn explain(app: &App, request: &Request) -> String {
    match &request.wish {
        Wish::End { pid, .. } => {
            let Some(process) = app.model.process(*pid) else {
                return "It has ended by itself.".into();
            };
            let group = app.model.group(process);
            let group = group.map_or("", |id| &*app.model.groups[id].name);
            let of = if group.is_empty() || group == process.name {
                String::new()
            } else {
                format!("It is part of {group} and runs as {}. ", process.user)
            };
            format!("{of}First it is only asked to stop, so it can still save its work.")
        }
        Wish::Restart { .. } => "For a moment, it does not answer anyone who uses it.".into(),
    }
}

const KEYS: [(&str, &str); 17] = [
    ("Everywhere", ""),
    ("1 to 7, tab", "the pages"),
    ("↑ ↓  enter  esc", "pick a row, open it, back"),
    ("/", "find by name or number"),
    ("s  S", "sort by another column"),
    ("d  D", "next drive, one before"),
    ("n  N", "next adapter, one before"),
    ("x", "end a process, asks first"),
    ("r", "restart a service, asks first"),
    ("q", "quit"),
    ("Processes, containers", ""),
    ("g  t  l", "as groups, tree or list"),
    ("space", "fold the group, or unfold"),
    ("←  →", "fold, unfold"),
    ("a", "fold or unfold all"),
    ("Alerts", ""),
    ("enter", "show that time, switch a rule"),
];

const COLORS: [(Rgb, &str); 7] = [
    (HUES[0], "a program, the same everywhere"),
    (REST, "all other programs"),
    (SYSTEM, "system: used by no program"),
    (WORK[1], "how busy a core or card is"),
    (IN[1], "read from a disk, or received"),
    (OUT[1], "written to a disk, or sent"),
    (WARN, "trouble, and nothing else"),
];

const PAST: [(&str, &str); 18] = [
    ("History", ""),
    ("+  -", "shorter range, longer one"),
    ("[  ]", "earlier, later"),
    ("a", "everything there is"),
    ("c", "the calendar"),
    ("←  →", "the cursor, shift is faster"),
    ("r  R", "another graph on top"),
    ("p", "the highest peak"),
    ("e  E", "event before, next event"),
    ("o", "only problems"),
    ("0  esc", "back to now"),
    ("In the calendar", ""),
    ("← → ↑ ↓", "another day"),
    ("[  ]  <  >", "another month, another year"),
    ("enter", "show this day, or the range"),
    ("space", "first day of a range"),
    ("m  y", "the whole month or year"),
    ("The mouse works everywhere.", ""),
];

fn help(app: &mut App, buf: &mut Buffer, area: Rect) {
    let is_wide = area.width >= 104;
    if is_wide {
        let s = sheet(app, buf, area, 100, 28);
        let half = s.width / 2;
        let left = Rect { width: half, ..s };
        let right = Rect {
            x: s.x + half + 2,
            width: half - 2,
            ..s
        };
        let y = list(buf, left, &KEYS, true);
        colors(
            buf,
            Rect {
                y: y + 1,
                height: s.bottom().saturating_sub(y + 1),
                ..left
            },
        );
        list(buf, right, &PAST, true);
        return;
    }
    // On a narrow screen only what helps on this page.
    if app.page == Page::History {
        let s = sheet(app, buf, area, 54, PAST.len() as u16);
        list(buf, s, &PAST, false);
    } else {
        let rows = (KEYS.len() + COLORS.len()) as u16;
        let is_high = area.height > rows + 2;
        let s = sheet(
            app,
            buf,
            area,
            54,
            if is_high { rows + 1 } else { KEYS.len() as u16 },
        );
        let y = list(buf, s, &KEYS, false);
        if is_high {
            colors(
                buf,
                Rect {
                    y,
                    height: s.bottom().saturating_sub(y),
                    ..s
                },
            );
        }
    }
}

/// Returns the row after the last one. A line without an explanation is a title.
fn list(buf: &mut Buffer, area: Rect, lines: &[(&str, &str)], is_airy: bool) -> u16 {
    let mut y = area.y;
    for (key, what) in lines {
        let is_title = what.is_empty();
        if is_title && is_airy && y > area.y {
            y += 1;
        }
        if y >= area.bottom() {
            break;
        }
        if is_title {
            bold(buf, area.x, y, area.width, key, HIGH);
        } else {
            put(buf, area.x, y, 17, key, HIGH);
            put(
                buf,
                area.x + 17,
                y,
                area.width.saturating_sub(17),
                what,
                TEXT,
            );
        }
        y += 1;
    }
    y
}

fn colors(buf: &mut Buffer, area: Rect) {
    if area.height == 0 {
        return;
    }
    bold(buf, area.x, area.y, area.width, "Colors", HIGH);
    for (y, (color, what)) in (area.y + 1..area.bottom()).zip(COLORS) {
        put(buf, area.x, y, 2, "██", color);
        put(buf, area.x + 3, y, area.width.saturating_sub(3), what, TEXT);
    }
}
