use kit::Trouble;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::picture::Picture;
use super::{READING, Reading, chart, is_reading, programs, strip, trail};
use crate::app::{App, Hit};
use crate::cards::selector;
use crate::graph::figures;
use crate::grid::{Stack, inside};
use crate::lead::scale;
use crate::model::What;
use crate::paint::{DIM, HIGH, PEAK, TEXT, bold, put, right_bold, width, wrap};
use crate::shell::{color_of, no_agent};

/// The parts of a panel here: words on the left, and time on the right. All panels share them.
pub struct Places {
    pub x: u16,
    pub words: u16,
    pub chart: u16,
    pub width: u16,
}

impl Places {
    fn new(body: Rect) -> Self {
        let row = inside(body);
        let words = match body.width {
            0..100 => 17,
            100..170 => 24,
            _ => 32,
        };
        Self {
            x: row.x,
            words,
            chart: row.x + words,
            width: row.width - words,
        }
    }
}

/// Asks for the records, also for other pages that show some of them.
pub fn prepare(app: &mut App, body: Rect) {
    let columns = Places::new(body).width;
    app.history.past.need(usize::from(columns));
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool) {
    let is_wide = body.width >= 170;
    let at = Places::new(body);
    prepare(app, body);
    if !app.has_agent() {
        return without_agent(app, buf, body, airy, &at);
    }
    app.history.loose.need(&app.api, &app.history.past);
    let mut others = app.history.readings();
    if !others.contains(&app.history.lead) {
        app.history.lead = others[0];
    }
    let picture = Picture::new(app, at.width);
    others.retain(|reading| *reading != app.history.lead);

    let is_small = body.height < 40;
    let mut stack = Stack::new(body, airy);
    let count = match (is_small, is_wide) {
        (true, _) => 3,
        (_, true) => 4,
        _ => 5,
    };
    let rows = body.height - Stack::extra(count, airy);
    let top = match (is_small, is_wide) {
        (true, _) => 2,
        (_, true) => 6,
        _ => 5,
    };
    let area = stack.panel(buf, top);
    strip::times(app, buf, area, &at);
    if is_small {
        let area = stack.panel(buf, (rows - top) * 3 / 5);
        lead(app, buf, area, &at, &picture);
        let area = stack.panel(buf, stack.left());
        return trail::draw(app, buf, area);
    }
    // Slim ones have two rows each, and one more between them when there is room.
    let each = if rows >= 58 { 3 } else { 2 };
    let slim = others.len() as u16 * each - (each - 2);
    let mut lists = ((rows - top - slim) * if is_wide { 48 } else { 46 } / 100).max(10);
    if is_wide {
        // Few programs leave their rows to the large graph.
        let ran = programs::lines(app, &picture).len() as u16;
        lists = lists.min((ran + 1).max(12));
    }
    let area = stack.panel(buf, rows.saturating_sub(top + slim + lists));
    lead(app, buf, area, &at, &picture);
    let area = stack.panel(buf, slim);
    for (y, reading) in (area.y..).step_by(usize::from(each)).zip(others) {
        companion(
            app,
            buf,
            Rect {
                y,
                height: 2,
                ..area
            },
            &at,
            &picture,
            reading,
        );
    }
    if is_wide {
        let cards = stack.cards(buf, stack.left(), 2);
        programs::draw(app, buf, cards[0], &picture);
        trail::draw(app, buf, cards[1]);
    } else {
        let left = stack.left() - if airy { 2 } else { 1 };
        let area = stack.panel(buf, left / 2);
        programs::draw(app, buf, area, &picture);
        let area = stack.panel(buf, stack.left());
        trail::draw(app, buf, area);
    }
}

/// What is missing, how to get it, and the log of the system, which is there anyway.
fn without_agent(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool, at: &Places) {
    let mut stack = Stack::new(body, airy);
    let area = stack.panel(buf, 2);
    strip::times(app, buf, area, at);
    let row = inside(body);
    let lines = wrap(&no_agent(app, "there is no history"), row.width);
    let area = stack.panel(buf, lines.len() as u16 + 2);
    bold(buf, row.x, area.y, row.width, "NOTHING IS RECORDED", HIGH);
    for (y, line) in (area.y + 1..).zip(&lines) {
        put(buf, row.x, y, row.width, line, TEXT);
    }
    let more = "The log of the system is there without it, and stands below.";
    put(
        buf,
        row.x,
        area.bottom().saturating_sub(1),
        row.width,
        more,
        DIM,
    );
    let area = stack.panel(buf, stack.left());
    trail::draw(app, buf, area);
}

/// The large graph.
fn lead(app: &mut App, buf: &mut Buffer, area: Rect, at: &Places, picture: &Picture) {
    if area.height < 4 {
        return;
    }
    let reading = app.history.lead;
    let marks = u16::from(area.height >= 9);
    let spot = Rect {
        x: at.chart,
        width: at.width,
        y: area.y + 1,
        height: area.height - 1 - marks,
    };
    // Where the words are narrow, they need the cells of the scale.
    let is_slim = at.words < 20;
    let mut said = chart::said(app, picture, reading);
    // Below the figure and the other numbers, with a free row between them.
    let mut who = area.y + 5 + said.more.len() as u16;
    let has_names = matches!(reading, Reading::Of(What::Cpu | What::Memory));
    if has_names && who + 4 > spot.bottom() {
        // The names of the colors matter more than most of the numbers.
        said.more.truncate(1);
        who = area.y + 5;
    }
    let own = Rect {
        x: at.x,
        y: who,
        width: at.words - if is_slim { 1 } else { 6 },
        height: spot.bottom().saturating_sub(who),
    };
    // Only so many colors as there are names for them, and as have room above each other.
    let most =
        usize::from(own.height.saturating_sub(2)).clamp(2, usize::from(spot.height / 3).max(2));
    chart::axis(app, buf, Some(area.y), spot, picture);
    let full = chart::graph(app, buf, spot, picture, reading, most);
    let (top, middle) = chart::scale(reading, full);
    scale(buf, spot, &top, if is_slim { "" } else { &middle });
    waiting(app, buf, spot);

    bold(buf, at.x, area.y, at.words - 1, said.title, HIGH);
    let x = figures(buf, at.x, area.y + 1, &said.number, HIGH);
    let x = put(buf, x, area.y + 3, 4, &said.unit, TEXT);
    let has_records = !app.history.past.window.series.is_empty();
    if !is_slim && has_records {
        let when = match picture.cursor {
            Some(_) => "at the cursor",
            None => "on average",
        };
        let room = (at.x + at.words).saturating_sub(x + 2);
        put(buf, x + 1, area.y + 3, room, when, DIM);
    }
    let mut y = area.y + 4;
    if let Reading::Of(what @ (What::Disk | What::Network)) = reading {
        let row = Rect::new(at.x, y, at.words - 1, 1);
        selector(app, buf, row, what);
        y += 1;
    }
    for (word, value, color) in &said.more {
        if y >= spot.bottom() {
            break;
        }
        // The highest values are the thin line in the graph.
        let has_line = *word == "highest" || reading == Reading::Heat;
        let x = if has_line {
            put(buf, at.x, y, 1, "─", PEAK) + 1
        } else {
            at.x
        };
        put(buf, x, y, 10, word, DIM);
        // The scale of the graph has the cells right of it.
        let has_scale = !is_slim && y == spot.y + spot.height / 2;
        let room = at.words - 11 - if has_scale { 5 } else { 1 };
        put(buf, at.x + 11, y, room, value, *color);
        y += 1;
    }
    if let Reading::Of(what @ (What::Cpu | What::Memory)) = reading
        && has_records
    {
        chart::legend(app, buf, own, picture, what, most);
    }
    if marks > 0 {
        let row = Rect {
            y: area.bottom() - 1,
            height: 1,
            ..spot
        };
        events(app, buf, row, at, picture);
    }
    app.hit(
        Rect {
            y: area.y,
            height: area.height,
            ..spot
        },
        Hit::Chart,
    );
}

/// Why there is no graph yet.
fn waiting(app: &App, buf: &mut Buffer, graph: Rect) {
    let past = &app.history.past;
    if !past.window.series.is_empty() {
        return;
    }
    let text = match &past.failure {
        Some(why) => why.as_str(),
        None if is_reading(app) => READING,
        None => "Nothing was recorded in this time.",
    };
    let x = graph.x + graph.width.saturating_sub(width(text)) / 2;
    put(buf, x, graph.y + graph.height / 2, graph.width, text, TEXT);
}

/// One dot for every column in which something was recorded.
fn events(app: &App, buf: &mut Buffer, row: Rect, at: &Places, picture: &Picture) {
    put(buf, at.x, row.y, at.words, "events", DIM);
    let mut worst: Vec<Option<Trouble>> = vec![None; picture.width];
    let past = &app.history.past;
    for event in &past.window.events {
        if let Some(column) = past.column(event.time, at.width) {
            let slot = &mut worst[usize::from(column)];
            *slot = (*slot).max(Some(event.trouble()));
        }
    }
    for (x, trouble) in (row.x..).zip(worst) {
        match trouble {
            Some(Trouble::None) => _ = put(buf, x, row.y, 1, "·", DIM),
            Some(trouble) => _ = put(buf, x, row.y, 1, "●", color_of(trouble)),
            None => {}
        }
    }
}

/// A slim graph on the same axis. A click on its name makes it the lead.
fn companion(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    at: &Places,
    picture: &Picture,
    reading: Reading,
) {
    let spot = Rect {
        x: at.chart,
        width: at.width,
        ..area
    };
    chart::axis(app, buf, None, spot, picture);
    chart::graph(app, buf, spot, picture, reading, 0);
    let said = chart::said(app, picture, reading);
    bold(buf, at.x, area.y, at.words - 2, said.title, HIGH);
    let number = format!("{}{}", said.number, said.unit);
    right_bold(buf, at.chart - 2, area.y, &number, HIGH);
    let name = Rect {
        x: at.x,
        width: at.words - 1,
        ..area
    };
    app.hit(name, Hit::Lead(reading));
    if let Reading::Of(what @ (What::Disk | What::Network)) = reading {
        let row = Rect::new(at.x, area.y + 1, at.words - 1, 1);
        selector(app, buf, row, what);
    } else if let Some((word, value, _)) = said.more.first() {
        let x = put(buf, at.x, area.y + 1, at.words, word, DIM);
        put(buf, x + 1, area.y + 1, 8, value, TEXT);
    }
    app.hit(spot, Hit::Chart);
}
