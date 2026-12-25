//! The battery looks like one, and is as full as it is.

use kit::Battery;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Page};
use crate::draft::{columns, digits};
use crate::graph;
use crate::heat::{hours, recorded};
use crate::paint::{BAD, HIGH, Rgb, bold, put};
use crate::shell::Size;
use crate::tile::{Tone, above, below, beside, down, facts, inner, section, surface};
use crate::words::ago;

fn is_low(battery: &Battery) -> bool {
    battery.percent < 10.0 && battery.state != "charging"
}

/// Its walls are one cell thick, and half a row at the top and at the bottom, which looks the same.
fn picture(buf: &mut Buffer, area: Rect, tone: Tone, battery: &Battery) {
    if area.width < 6 || area.height == 0 {
        return;
    }
    let (wide, tall) = (area.width - 1, area.height * 8);
    let color = if is_low(battery) { BAD } else { tone.main };
    let part = f64::from(battery.percent / 100.0).clamp(0.0, 1.0);
    let level = 1 + (f64::from(wide - 2) * part).round() as u16;
    columns(buf, area, |x, y| {
        if x == wide {
            // The pole at its end.
            let is_pole = (tall / 3 / 4 * 4..tall - tall / 3 / 4 * 4).contains(&y);
            return is_pole.then_some(tone.light);
        }
        let is_wall = x == 0 || x + 1 == wide || y < 4 || y + 4 >= tall;
        Some(match is_wall {
            true => tone.light,
            false if x < level => color,
            false => tone.empty(),
        })
    });
}

fn about(battery: &Battery) -> Vec<(String, String, Rgb)> {
    let mut all = vec![("state".to_owned(), battery.state.clone(), HIGH)];
    if let Some(left) = battery.seconds_left {
        let word = if battery.state == "charging" {
            "full in"
        } else {
            "lasts for"
        };
        all.push((word.into(), ago(left as i64), HIGH));
    }
    if let Some(watts) = battery.watts {
        all.push(("power".into(), format!("{watts:.1} W"), HIGH));
    }
    all
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Battery);
    let Some(battery) = app.model.now.batteries.first().cloned() else {
        return;
    };
    let text = format!("{:.0}%", battery.percent);
    if area.height < 8 {
        let x = if area.height > 2 { area.x + 9 } else { area.x };
        let y = if area.height > 2 { area.y } else { area.y + 1 };
        bold(
            buf,
            x,
            y,
            5,
            &text,
            if is_low(&battery) { BAD } else { HIGH },
        );
        if area.height > 3 {
            picture(buf, above(below(area, 1), 2), tone, &battery);
            facts(buf, below(area, 3), tone, &about(&battery));
        }
        return;
    }
    let (left, right) = beside(below(area, 2), 28.min(area.width / 2), 3);
    picture(
        buf,
        above(left, (left.width / 4).min(left.height)),
        tone,
        &battery,
    );
    bold(buf, right.x, right.y, right.width, &text, HIGH);
    facts(buf, below(right, 1), tone, &about(&battery));
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Battery);
    let Some(battery) = app.model.now.batteries.first().cloned() else {
        let text = "This machine runs from the mains.";
        return crate::shell::missing(buf, body, tone, "No battery", &[text]);
    };
    let gap = size.gap().1;
    let high = if size == Size::Tiny { 9 } else { 14 };
    let rows = down(body, gap, &[high, body.height - high - gap]);
    surface(buf, rows[0], tone);
    let area = inner(rows[0], size);
    let (left, right) = beside(area, 28, 4);
    let end = digits(
        buf,
        left.x,
        left.y,
        5,
        &format!("{:.0}", battery.percent),
        HIGH,
    );
    bold(buf, end + 1, left.y + 4, 1, "%", HIGH);
    facts(buf, below(left, 6), tone, &about(&battery));
    picture(buf, right, tone, &battery);
    surface(buf, rows[1], tone);
    let area = inner(rows[1], size);
    section(buf, area, tone, "The last 24 hours", "from empty to full");
    if app.has_agent() {
        let mut all = app.model.extra.history.iter();
        let series = all.find(|one| one.metric == "battery.percent");
        let graph = graph::room(below(area, 1));
        recorded(app, buf, graph, tone, series, 100.0);
        hours(app, buf, graph, tone, ["100%", "50%"]);
    } else {
        let text = crate::shell::no_agent(app, "nothing is known about the past");
        for (y, line) in
            (area.y + 2..area.bottom()).zip(crate::paint::wrap(&text, area.width.min(90)))
        {
            put(buf, area.x, y, area.width, &line, tone.light);
        }
    }
}
