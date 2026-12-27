//! The home screen: tiles of different sizes, the most important one the largest.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page};
use crate::model::What;
use crate::paint::{DIM, GROUND, HIGH, TEXT, WARN, bold, put, right, width};
use crate::shell::{Size, chosen, clock, turner};
use crate::tile::{Tone, across, down, inside, round, shares, surface};

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, size: Size) {
    if app.has_agent() {
        app.history.glance();
    }
    for (page, place) in places(app, area, size) {
        surface(buf, place, tone(app, page));
        // The parts of a tile that do something of their own lie on top of it.
        app.hit(place, Hit::Tile(page));
        let inner = if size == Size::Tiny {
            Rect {
                x: place.x + 1,
                width: place.width.saturating_sub(2),
                ..place
            }
        } else {
            inside(place)
        };
        heading(app, buf, inner, page, size);
        let draw = match page {
            Page::Processor => crate::processor::tile,
            Page::Memory => {
                crate::memory::tile(app, buf, place, inner);
                round(buf, place, GROUND);
                heading(app, buf, inner, page, size);
                continue;
            }
            Page::Storage => crate::storage::tile,
            Page::Network => crate::network::tile,
            Page::Graphics => crate::graphics::tile,
            Page::Heat => crate::heat::tile,
            Page::Battery => crate::battery::tile,
            Page::Programs => crate::programs::tile,
            Page::History => crate::past::tile,
            Page::Services => crate::services::tile,
            Page::Containers => crate::containers::tile,
            Page::Ports => crate::ports::tile,
            Page::Alerts => crate::alerts::tile,
            Page::Home => continue,
        };
        draw(app, buf, inner);
    }
    if app.tile(app.chosen).is_none() {
        app.chosen = Page::Processor;
    }
    if let Some(place) = app.tile(app.chosen) {
        chosen(buf, place, size);
    }
}

fn tone(app: &App, page: Page) -> Tone {
    match page {
        Page::Alerts if !app.alerts().is_empty() => Tone::TROUBLE,
        page => Tone::of(page),
    }
}

/// The name of a tile, and the key that opens it.
fn heading(app: &mut App, buf: &mut Buffer, inner: Rect, page: Page, size: Size) {
    let tone = tone(app, page);
    let x = bold(buf, inner.x, inner.y, inner.width, page.name(), tone.light);
    if let Some(key) = page.key().filter(|_| size != Size::Tiny) {
        right(buf, inner.right(), inner.y, &key.to_string(), tone.dim());
    }
    let what = page
        .what()
        .filter(|what| matches!(what, What::Disk | What::Network));
    if let Some(what) = what.filter(|_| size != Size::Tiny) {
        let room = inner.right().saturating_sub(x + 5);
        turner(app, buf, (x + 2, inner.y), room, what);
    }
}

type Places = Vec<(Page, Rect)>;

fn places(app: &App, area: Rect, size: Size) -> Places {
    let (gap_x, gap_y) = size.gap();
    let extra = |all: &[(Page, u16)]| -> Vec<(Page, u16)> {
        let own = all.iter().filter(|page| app.has(page.0));
        own.copied().collect()
    };
    let row = |area: Rect, all: &[(Page, u16)]| -> Places {
        let ratio: Vec<u16> = all.iter().map(|page| page.1).collect();
        let areas = across(area, gap_x, &ratio);
        all.iter().map(|page| page.0).zip(areas).collect()
    };
    // The last rows are for the small tiles.
    let split = |rows: u16| {
        let main = Rect {
            height: area.height - rows - gap_y,
            ..area
        };
        let doors = Rect {
            y: area.bottom() - rows,
            height: rows,
            ..area
        };
        (main, doors)
    };
    let doors = [
        (Page::History, 64),
        (Page::Services, 38),
        (Page::Containers, 42),
        (Page::Ports, 40),
        (Page::Alerts, 34),
    ];
    if size == Size::Full {
        let (main, last) = split((area.height / 7).clamp(10, 13));
        let sides = across(main, gap_x, &[110, 104]);
        let left = down(sides[0], gap_y, &[35, 24]);
        let parts = extra(&[(Page::Graphics, 62), (Page::Heat, 42), (Page::Battery, 34)]);
        let ratio: &[u16] = if parts.is_empty() {
            &[31, 27]
        } else {
            &[31, 15, 12]
        };
        let right = down(sides[1], gap_y, ratio);
        let mut all = vec![(Page::Processor, left[0]), (Page::Programs, left[1])];
        all.extend(row(right[0], &[(Page::Memory, 43), (Page::Storage, 59)]));
        all.push((Page::Network, right[1]));
        if let Some(area) = right.get(2) {
            all.extend(row(*area, &parts));
        }
        all.extend(row(last, &doors));
        return all;
    }
    if size == Size::Small {
        let mut first = extra(&[(Page::Graphics, 36), (Page::Heat, 26), (Page::Battery, 26)]);
        first.push((Page::History, 38));
        let (main, last) = split(9 + 1);
        let sides = across(main, gap_x, &[64, 43]);
        let left = down(sides[0], gap_y, &[21, 14]);
        let right = down(sides[1], gap_y, &[9, 15, 10]);
        let last = down(last, gap_y, &[5, 4]);
        let mut all = vec![
            (Page::Processor, left[0]),
            (Page::Programs, left[1]),
            (Page::Memory, right[0]),
            (Page::Storage, right[1]),
            (Page::Network, right[2]),
        ];
        all.extend(row(last[0], &first));
        let others = [Page::Services, Page::Containers, Page::Ports, Page::Alerts];
        all.extend(row(last[1], &others.map(|page| (page, 1))));
        return all;
    }
    // The heat of the processor is on its own tile already.
    let mut small = extra(&[(Page::Graphics, 1), (Page::Battery, 1)]);
    small.extend(doors.map(|door| (door.0, 1)));
    let is_narrow = area.height >= 40;
    if is_narrow {
        let rows = down(area, 1, &[30, 16, 14, 16, 5]);
        let mut all = vec![(Page::Processor, rows[0])];
        all.extend(row(rows[1], &[(Page::Memory, 1), (Page::Storage, 1)]));
        all.extend([(Page::Network, rows[2]), (Page::Programs, rows[3])]);
        let half = small.len().div_ceil(2);
        let parts = shares(rows[4].height, 1, &[1, 1]);
        for ((start, height), pages) in parts.into_iter().zip(small.chunks(half)) {
            let area = Rect {
                y: rows[4].y + start,
                height,
                ..rows[4]
            };
            all.extend(row(area, pages));
        }
        return all;
    }
    let (main, last) = split(2);
    let sides = across(main, gap_x, &[46, 33]);
    let left = down(sides[0], gap_y, &[12, 8]);
    let right = down(sides[1], gap_y, &[6, 7, 7]);
    let mut all = vec![
        (Page::Processor, left[0]),
        (Page::Programs, left[1]),
        (Page::Memory, right[0]),
        (Page::Storage, right[1]),
        (Page::Network, right[2]),
    ];
    all.extend(row(last, &small));
    all
}

/// The name of the machine, how it is in one sentence, and the time.
pub fn top(app: &mut App, buf: &mut Buffer, row: Rect) {
    let status = &app.model.extra.status;
    let x = bold(buf, row.x, row.y, 24, &status.host_name, HIGH) + 1;
    let x = put(buf, x, row.y, 24, &status.system, DIM) + 3;
    let end = clock(app, buf, row, DIM);
    let room = end.saturating_sub(x);
    let source = &app.model.extra.source;
    if let Some(said) = &app.said {
        put(buf, x, row.y, room, said, HIGH);
        return;
    }
    if app.has_ended {
        let text = "Pocketop has ended. This is the last picture.";
        put(buf, x, row.y, room, text, WARN);
        return;
    }
    if let Some(problem) = source.problem.as_ref().filter(|_| !source.agent) {
        put(buf, x, row.y, room, problem, WARN);
        return;
    }
    let (word, who) = busy(app);
    let x = bold(buf, x, row.y, room, word, HIGH);
    if let Some(name) = who {
        let text = " Most of the work comes from ";
        if x + width(text) + width(&name) < end {
            let x = put(buf, x, row.y, room, text, TEXT);
            let x = bold(buf, x, row.y, end.saturating_sub(x), &name, HIGH);
            put(buf, x, row.y, 1, ".", TEXT);
        }
    }
}

/// How busy the machine is, and with whom.
pub fn busy(app: &App) -> (&'static str, Option<String>) {
    let usage = app.model.now.cpu.as_ref().map_or(0.0, |cpu| cpu.usage);
    let word = match usage {
        ..15.0 => "Calm.",
        ..45.0 => "Working.",
        ..85.0 => "Busy.",
        _ => "At its limit.",
    };
    let first = crate::graph::heaviest(&app.model, What::Cpu)
        .into_iter()
        .next();
    let first = first.filter(|first| first.1 >= 0.5);
    (
        word,
        first.map(|first| app.model.groups[first.0].name.to_string()),
    )
}
