//! What is around every page: the line at the top, the keys at the bottom, sheets that lie over it, and
//! the way from a tile to its page.

use kit::Trouble;
use kit::rows::View;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Motion, Page};
use crate::model::What;
use crate::paint::{
    BAD, DIM, GOOD, GROUND, HIGH, Rgb, TEXT, WARN, bold, fill, ink_on, mix, put, right, width,
};
use crate::tile::{Tone, ring, surface};
use crate::words::{ago, hm};
use crate::{help, home, look, sheet};

/// Less than this shows nothing that is worth looking at.
const LEAST: (u16, u16) = (60, 18);

/// How much room there is around and between things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Tiny,
    Small,
    Full,
}

impl Size {
    pub fn of(area: Rect) -> Self {
        match (area.width, area.height) {
            (170.., 60..) => Self::Full,
            (96.., 38..) => Self::Small,
            _ => Self::Tiny,
        }
    }

    /// Columns and rows between two tiles.
    pub fn gap(self) -> (u16, u16) {
        if self == Self::Tiny { (1, 0) } else { (2, 1) }
    }
}

pub fn draw(app: &mut App, area: Rect, buf: &mut Buffer) {
    app.hits.clear();
    fill(buf, area, GROUND);
    if area.width < LEAST.0 || area.height < LEAST.1 {
        let text = "Pocketop needs a larger window.";
        put(buf, area.x, area.y, area.width, text, TEXT);
        return;
    }
    let motion = app.motion.map(|motion| Motion {
        step: motion.step + 1,
        ..motion
    });
    // After the last step comes the page itself. Until then another picture is due.
    let motion = motion.filter(|motion| motion.step <= Motion::STEPS);
    app.motion = motion;
    let under = motion.filter(|motion| motion.is_opening).map(|_| {
        let here = std::mem::replace(&mut app.here, crate::app::Place::new(Page::Home));
        page(app, area, buf);
        app.here = here;
        app.hits.clear();
        buf.clone()
    });
    page(app, area, buf);
    if let Some(motion) = motion {
        travel(app, buf, area, motion, under.as_ref());
    }
    if app.history.past.calendar.is_open && app.here.page == Page::History {
        sheet::calendar(app, buf, area);
    }
    if app.is_helping {
        help::draw(app, buf, area);
    }
    if app.request.is_some() {
        sheet::question(app, buf, area);
    }
}

fn page(app: &mut App, area: Rect, buf: &mut Buffer) {
    let size = Size::of(area);
    let edge = if size == Size::Tiny { 0 } else { 2 };
    let row = Rect {
        x: area.x + edge.max(1),
        width: area.width - 2 * edge.max(1),
        height: 1,
        ..area
    };
    let gap = size.gap().1;
    let body = Rect {
        x: area.x + edge,
        y: area.y + 1 + gap,
        width: area.width - 2 * edge,
        height: area.height - 2 - 2 * gap,
    };
    if app.is_home() {
        fill(buf, area, GROUND);
        home::draw(app, buf, body, size);
        home::top(app, buf, row);
    } else {
        let tone = tone(app);
        fill(buf, area, tone.page());
        top(app, buf, row, tone);
        if app.here.look.is_some() {
            look::draw(app, buf, body, size);
        } else {
            open(app, buf, body, size);
        }
    }
    let foot = Rect {
        y: area.bottom() - 1,
        ..row
    };
    keys(app, buf, foot);
}

/// The color of the page that one is on.
pub fn tone(app: &App) -> Tone {
    let program = app.here.look.and_then(|look| app.group_of(look));
    match program {
        Some(id) if app.model.groups[id].hue.is_some() => {
            Tone::from(crate::graph::shade(&app.model, id))
        }
        Some(_) => Tone::NEUTRAL,
        None => Tone::of(app.here.page),
    }
}

fn open(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let draw = match app.here.page {
        Page::Home => return,
        Page::Processor => crate::processor::page,
        Page::Memory => crate::memory::page,
        Page::Storage => crate::storage::page,
        Page::Network => crate::network::page,
        Page::Graphics => crate::graphics::page,
        Page::Heat => crate::heat::page,
        Page::Battery => crate::battery::page,
        Page::Programs => crate::programs::page,
        Page::History => crate::past::draw,
        Page::Services => crate::services::page,
        Page::Containers => crate::containers::page,
        Page::Ports => crate::ports::page,
        Page::Alerts => crate::alerts::page,
    };
    draw(app, buf, body, size);
}

/// A tile grows until it is the page, or a page shrinks until it is a tile again.
fn travel(app: &App, buf: &mut Buffer, area: Rect, motion: Motion, under: Option<&Buffer>) {
    let Some(tile) = (if motion.is_opening {
        Some(motion.tile)
    } else {
        app.tile(motion.page)
    }) else {
        return;
    };
    // Fast at first, and then slower.
    let left = 1.0 - f64::from(motion.step) / f64::from(Motion::STEPS + 1);
    let near = left * left;
    let part = if motion.is_opening { near } else { 1.0 - near };
    let between = |from: u16, to: u16| {
        (f64::from(from) + (f64::from(to) - f64::from(from)) * part).round() as u16
    };
    let (x, y) = (between(area.x, tile.x), between(area.y, tile.y));
    let grown = Rect {
        x,
        y,
        width: between(area.right(), tile.right()).saturating_sub(x),
        height: between(area.bottom(), tile.bottom()).saturating_sub(y),
    };
    if let Some(under) = under {
        buf.clone_from(under);
    }
    surface(buf, grown, Tone::of(motion.page));
}

/// The way back, the name of the page, and how the machine is.
fn top(app: &mut App, buf: &mut Buffer, row: Rect, tone: Tone) {
    let back = match app.before.last() {
        Some(place) if place.look.is_some() => "the program",
        Some(place) => place.page.name(),
        None if app.here.look.is_some() => app.here.page.name(),
        None => "Home",
    };
    let text = format!(" ‹ {back} ");
    let chip = Rect {
        width: width(&text),
        ..row
    };
    fill(buf, chip, tone.raised());
    bold(buf, row.x, row.y, chip.width, &text, HIGH);
    app.hit(chip, Hit::Back);
    let mut x = chip.right() + 2;
    let is_home_near = app.here.look.is_none() && app.before.is_empty();
    if is_home_near {
        x = bold(buf, x, row.y, 30, app.here.page.name(), HIGH) + 3;
    }
    let end = clock(app, buf, row, tone.light);
    if app.is_typing || !app.typed().is_empty() {
        found(app, buf, x, row.y, end, tone);
    } else if x + 24 < end {
        about_now(app, buf, x, row.y, end, tone.dim());
    }
}

/// One line for whatever a person should know now.
fn about_now(app: &App, buf: &mut Buffer, x: u16, y: u16, end: u16, dim: Rgb) {
    let room = end.saturating_sub(x);
    let source = &app.model.extra.source;
    if let Some(said) = &app.said {
        put(buf, x, y, room, said, HIGH);
    } else if app.has_ended {
        let text = "Pocketop has ended. This is the last picture.";
        put(buf, x, y, room, text, WARN);
    } else if let Some(problem) = source.problem.as_ref().filter(|_| !source.agent) {
        put(buf, x, y, room, problem, WARN);
    } else if let Some(alert) = app
        .alerts()
        .first()
        .filter(|_| app.here.page != Page::Alerts)
    {
        let color = color_of(Trouble::of(&alert.severity));
        let x = put(buf, x, y, 2, "● ", color);
        put(buf, x, y, room - 2, &alert.message, dim);
    }
}

/// How long it runs, and the time. Returns where they start.
pub fn clock(app: &App, buf: &mut Buffer, row: Rect, color: Rgb) -> u16 {
    let time = hm(app.model.now.time);
    right(buf, row.right(), row.y, &time, HIGH);
    let up = format!("up {}", ago(app.model.now.uptime_secs as i64));
    let end = row.right().saturating_sub(width(&time) + 3);
    if row.width < 100 {
        return end;
    }
    right(buf, end, row.y, &up, color);
    end.saturating_sub(width(&up) + 3)
}

pub fn color_of(trouble: Trouble) -> Rgb {
    match trouble {
        Trouble::Critical => BAD,
        Trouble::Warning => WARN,
        Trouble::None => TEXT,
    }
}

/// What to do about a missing agent.
pub const INSTALL: &str = if cfg!(windows) {
    "`pocketop install` as an administrator"
} else {
    "`sudo pocketop install`"
};

/// Why there is no agent, or what it would be good for.
pub fn no_agent(app: &App, missing: &str) -> String {
    match &app.model.extra.source.problem {
        Some(problem) => format!("{problem} Until that is solved, {missing}."),
        None => {
            format!("The agent of Pocketop does not run here, so {missing}. {INSTALL} sets it up.")
        }
    }
}

/// Something that can be switched. The one that is on stands out. Returns where they end.
pub fn choice(
    app: &mut App,
    buf: &mut Buffer,
    x: u16,
    y: u16,
    tone: Tone,
    all: &[(&str, bool, Hit)],
) -> u16 {
    let mut x = x;
    for (name, is_on, hit) in all {
        let text = format!(" {name} ");
        let area = Rect::new(x, y, width(&text), 1).intersection(buf.area);
        let color = if *is_on { tone.light } else { tone.raised() };
        fill(buf, area, color);
        let ink = if *is_on { ink_on(color) } else { tone.light };
        if *is_on {
            bold(buf, x, y, area.width, &text, ink);
        } else {
            put(buf, x, y, area.width, &text, ink);
        }
        app.hit(area, *hit);
        x = area.right();
    }
    x
}

/// Which drive or adapter is shown, with arrows for the one before and the next one. Returns where it
/// ends.
pub fn turner(app: &mut App, buf: &mut Buffer, at: (u16, u16), room: u16, what: What) -> u16 {
    let (x, y) = at;
    let tone = Tone::of(if what == What::Disk {
        Page::Storage
    } else {
        Page::Network
    });
    let shown = app.choice.shown(what, &app.model.now);
    let long = format!(" ‹ {} › ", shown.title);
    let text = if width(&long) > room {
        format!(
            " ‹ {} › ",
            crate::paint::fit(&shown.short, room.saturating_sub(6))
        )
    } else {
        long
    };
    let area = Rect::new(x, y, width(&text), 1);
    fill(buf, area, tone.raised());
    bold(buf, x, y, area.width, &text, HIGH);
    app.hit(area, Hit::Turn(what, 1));
    app.hit(Rect { width: 3, ..area }, Hit::Turn(what, -1));
    area.right()
}

/// What one types, or what is searched for.
fn found(app: &mut App, buf: &mut Buffer, x: u16, y: u16, end: u16, tone: Tone) {
    let is_typing = app.is_typing;
    let text = app.typed().clone();
    let x = put(buf, x, y, end.saturating_sub(x), "find ", tone.dim());
    let mark = if is_typing { "▏" } else { "" };
    let x = bold(
        buf,
        x,
        y,
        end.saturating_sub(x),
        &format!("{text}{mark}"),
        HIGH,
    ) + 2;
    if !is_typing && x + 13 <= end {
        put(buf, x, y, 13, "esc clears it", tone.dim());
    }
}

/// A tile that says why there is nothing to see. In plain words, and in the place of the thing.
pub fn missing(buf: &mut Buffer, area: Rect, tone: Tone, title: &str, texts: &[&str]) {
    surface(buf, area, tone);
    let inner = crate::tile::inside(area);
    bold(buf, inner.x, inner.y, inner.width, title, HIGH);
    let room = inner.width.min(90);
    let lines = texts.iter().flat_map(|text| {
        let mut lines = crate::paint::wrap(text, room);
        lines.push(String::new());
        lines
    });
    for (y, line) in (inner.y + 2..inner.bottom()).zip(lines) {
        put(buf, inner.x, y, room, &line, tone.light);
    }
}

/// The keys that matter here, always in the last row.
fn keys(app: &mut App, buf: &mut Buffer, row: Rect) {
    let page = app.here.page;
    let mut list: Vec<(&str, &str)> = Vec::new();
    let mut end: Vec<(&str, &str)> = vec![("?", "help"), ("q", "quit")];
    if app.is_typing {
        list.extend([("enter", "done"), ("esc", "clear")]);
        end.clear();
    } else if app.here.look.is_some() {
        if !app.list.is_empty() {
            list.extend([("↑↓", "pick"), ("enter", "open")]);
        }
        list.push(("x", "end"));
        if app.service().is_some() {
            list.push(("r", "restart"));
        }
        list.push(("esc", "back"));
    } else {
        match page {
            Page::Home => {
                list.extend([
                    ("← ↑ ↓ →", "choose"),
                    ("enter", "open"),
                    ("/", "find a program"),
                ]);
                list.extend([("d", "drive"), ("n", "network")]);
            }
            Page::Processor | Page::Memory | Page::Storage | Page::Network | Page::Programs => {
                list.extend([("↑↓", "pick"), ("enter", "open")]);
                if app.processes.view != View::List {
                    let is_folded = app.is_all_folded();
                    let all = if is_folded { "unfold all" } else { "fold all" };
                    list.extend([("space", "fold"), ("a", all)]);
                }
                match page {
                    Page::Storage => list.push(("d", "drive")),
                    Page::Network => list.extend([("n", "adapter"), ("v", "virtual ones")]),
                    Page::Programs => {
                        list.extend([("s", "sort"), ("/", "find")]);
                        if app.processes.view != View::List {
                            list.push(("l", "list"));
                        }
                    }
                    _ => {}
                }
                list.extend([("x", "end"), ("esc", "home")]);
            }
            Page::History if !app.has_agent() => {
                list.extend([("o", "only problems"), ("/", "find"), ("esc", "back")]);
            }
            Page::History => {
                list.extend([
                    ("← →", "cursor"),
                    ("+ -", "range"),
                    ("[ ]", "earlier, later"),
                ]);
                list.extend([
                    ("c", "calendar"),
                    ("e", "events"),
                    ("p", "peak"),
                    ("/", "find"),
                ]);
                list.push(("esc", "back"));
            }
            Page::Services => {
                list.extend([("↑↓", "pick"), ("enter", "open"), ("r", "restart")]);
                list.extend([("/", "find"), ("esc", "home")]);
            }
            Page::Containers | Page::Ports => {
                list.extend([("↑↓", "pick"), ("enter", "open"), ("/", "find")]);
                list.push(("esc", "home"));
            }
            Page::Alerts => {
                list.extend([("↑↓", "pick"), ("enter", "show or switch"), ("esc", "home")]);
            }
            Page::Graphics | Page::Heat | Page::Battery => list.push(("esc", "home")),
        }
    }
    let long = |list: &[(&str, &str)]| {
        let one = |(key, word): &(&str, &str)| width(key) + width(word) + 4;
        list.iter().map(one).sum::<u16>()
    };
    let last = row.right().saturating_sub(long(&end).saturating_sub(3));
    hints(buf, row.x, row.y, last.saturating_sub(2), &list);
    hints(buf, last, row.y, row.right(), &end);
}

fn hints(buf: &mut Buffer, x: u16, y: u16, end: u16, list: &[(&str, &str)]) {
    let mut x = x;
    for (key, word) in list {
        if x + width(key) + 1 + width(word) > end {
            return;
        }
        x = bold(buf, x, y, 12, key, HIGH) + 1;
        x = put(buf, x, y, 20, word, DIM) + 3;
    }
}

/// Marks the chosen tile. Without room between the tiles, its name is marked instead.
pub fn chosen(buf: &mut Buffer, area: Rect, size: Size) {
    if size == Size::Tiny {
        for y in area.y..area.bottom() {
            put(buf, area.x, y, 1, "▌", HIGH);
        }
    } else {
        ring(buf, area);
    }
}

/// A round light, for something that is on, off, or in trouble.
pub fn lamp(state: kit::ServiceState, tone: Tone) -> Rgb {
    match state {
        kit::ServiceState::Running => GOOD,
        kit::ServiceState::Failed => WARN,
        kit::ServiceState::Changing => HIGH,
        kit::ServiceState::Stopped => mix(tone.bottom, tone.light, 0.35),
    }
}
