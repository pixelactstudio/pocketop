//! How much time one sees and which, and where it lies in everything that was recorded.

use kit::{RANGES, Series, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::page::Places;
use super::picture::{slots, step_of};
use crate::app::{App, Hit};
use crate::graph::{piles, track};
use crate::grid::inside;
use crate::live::height;
use crate::model::What;
use crate::paint::{
    CURSOR, DIM, GROUND, HIGH, LIT, TEXT, TRACK, VOID, WORK, bold, ground, mix, put, ramp, right,
    width,
};
use crate::shell::{button, color_of};
use crate::words::{self, ago};

pub fn times(app: &mut App, buf: &mut Buffer, area: Rect, at: &Places) {
    let row = Rect {
        height: 1,
        ..inside(area)
    };
    let mut x = row.x;
    for (range, (name, _)) in RANGES.iter().enumerate() {
        let past = &app.history.past;
        let spot = Rect::new(x, row.y, width(name) + 2, 1);
        // One that is longer than the archive is there, but would show nothing more.
        let (color, back) = match past.fits(range) {
            _ if past.range == Some(range) => (GROUND, HIGH),
            true => (HIGH, LIT),
            false => (mix(DIM, TRACK, 0.35), TRACK),
        };
        ground(buf, spot, back);
        if past.range == Some(range) {
            bold(buf, x + 1, row.y, spot.width, name, color);
        } else {
            put(buf, x + 1, row.y, spot.width, name, color);
        }
        app.hit(spot, Hit::Range(range));
        x = spot.right();
    }
    x += 2;
    // On a narrow screen only the calendar has room. The keys of the others stand in the footer.
    if row.right() >= x + 34 {
        x = button(app, buf, x, row.y, "[", "earlier", Hit::Shift(-1)) + 1;
        x = button(app, buf, x, row.y, "]", "later", Hit::Shift(1)) + 1;
    }
    x = button(app, buf, x, row.y, "c", "calendar", Hit::Calendar) + 1;
    let past = &app.history.past;
    let is_away = !past.follows() || past.cursor.is_some();
    if is_away && x + 14 <= row.right() {
        button(app, buf, x, row.y, "0", "back to now", Hit::Back);
    }

    // The exact range in words. On a full screen it stands beside the controls.
    let past = &app.history.past;
    let is_beside = row.width >= 170;
    let y = area.y + u16::from(!is_beside);
    let (title, long) = (past.title(), words::long(past.to - past.from));
    let start = if is_beside {
        row.right().saturating_sub(width(&title) + width(&long) + 3)
    } else {
        row.x
    };
    let x = bold(buf, start, y, row.width, &title, HIGH) + 3;
    let color = if is_beside { TEXT } else { DIM };
    let x = put(buf, x, y, row.right().saturating_sub(x), &long, color);
    if let Some(cursor) = past.cursor.filter(|_| !is_beside) {
        let text = format!("cursor {} ago", ago((past.now - cursor) / 1000));
        if x + width(&text) + 2 < row.right() {
            right(buf, row.right(), y, &text, TEXT);
        }
    }
    if area.height > 2 {
        let area = Rect {
            y: area.y + 2,
            height: area.height - 2,
            ..area
        };
        whole(app, buf, area, at);
    }
}

/// The whole archive in one flat graph, and the window in it.
fn whole(app: &mut App, buf: &mut Buffer, area: Rect, at: &Places) {
    let past = &app.history.past;
    // With four rows, one of them says when there were problems.
    let marks = u16::from(area.height >= 4);
    let graph = Rect {
        x: at.chart,
        width: at.width,
        y: area.y,
        height: area.height - 1 - marks,
    };
    let labels = area.bottom() - 1;
    if marks > 0 {
        put(buf, at.x, graph.bottom(), at.words, "problems", DIM);
    }
    bold(buf, at.x, area.y, at.words - 2, "EVERYTHING", HIGH);
    if area.height > 2 {
        let since = kit::clock::text(past.oldest, "since %-d %b %Y");
        put(buf, at.x, area.y + 1, at.words - 2, &since, DIM);
    }
    let long = (past.now - past.oldest).max(1);
    let place = |time: i64| {
        let part = (time - past.oldest) as f64 / long as f64;
        (part * f64::from(at.width)).clamp(0.0, f64::from(at.width))
    };
    for (time, text) in words::ticks(past.oldest, past.now, long * 9 / i64::from(at.width.max(1))) {
        let x = place(time) as u16;
        if x + width(&text) + 5 < at.width {
            put(buf, graph.x + x, labels, 9, &text, DIM);
        }
    }
    right(buf, graph.right(), labels, "now", DIM);

    let from = (place(past.from) as u16).min(at.width.saturating_sub(1));
    let to = (place(past.to).ceil() as u16).max(from + 1);
    let series = &past.whole.series;
    let cpu: Vec<&Series> = series
        .iter()
        .filter(|one| one.metric == "cpu.used_percent")
        .collect();
    let columns = usize::from(at.width);
    let slots = slots(&cpu, past.oldest, past.now, columns, step_of(&cpu));
    // Times with trouble have its color, so one sees where to go.
    let mut worst = vec![Trouble::None; columns];
    for event in &past.whole.events {
        let column = (place(event.time) as usize).min(columns.saturating_sub(1));
        worst[column] = worst[column].max(event.trouble());
    }
    track(buf, graph);
    for (column, slot) in slots.iter().enumerate() {
        let x = graph.x + column as u16;
        let spot = Rect {
            x,
            width: 1,
            ..graph
        };
        let is_inside = (from..to).contains(&(column as u16));
        let Some((average, _)) = slot else {
            if !cpu.is_empty() {
                ground(buf, spot, VOID);
            }
            continue;
        };
        if is_inside {
            ground(buf, spot, CURSOR);
        }
        let tall = height(What::Cpu, *average, 100.0);
        let color = ramp(&WORK, tall);
        let color = if is_inside {
            mix(color, HIGH, 0.45)
        } else {
            color
        };
        piles(buf, spot, &[vec![(color, tall)]]);
        if marks > 0 && worst[column] != Trouble::None {
            put(buf, x, graph.bottom(), 1, "●", color_of(worst[column]));
        }
    }
    // The two ends of the window.
    for (x, mark) in [(graph.x + from, "▌"), (graph.x + to - 1, "▐")] {
        for y in graph.top()..graph.bottom() {
            put(buf, x, y, 1, mark, HIGH);
        }
    }
    app.hit(graph, Hit::Strip);
}
