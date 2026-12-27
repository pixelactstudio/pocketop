//! Every sensor is a thermometer from 0 to 100 degrees.

use kit::{Series, Temperature};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Page};
use crate::draft::{Draft, is_corner};
use crate::graph::{self, Axis};
use crate::model::is_of_processor;
use crate::paint::{BAD, HIGH, Rgb, bold, put, right};
use crate::shell::Size;
use crate::tile::{Tone, above, below, beside, down, inner, section, surface};

/// What a person calls the thing that a sensor sits on.
fn name(label: &str) -> &str {
    const KNOWN: [(&str, &str); 12] = [
        ("nvme", "drive"),
        ("drivetemp", "drive"),
        ("r8169", "network"),
        ("igb", "network"),
        ("iwlwifi", "wireless"),
        ("mt7", "wireless"),
        ("ath", "wireless"),
        ("amdgpu", "graphics"),
        ("nouveau", "graphics"),
        ("acpitz", "mainboard"),
        ("nct", "mainboard"),
        ("bat", "battery"),
    ];
    if is_of_processor(label) {
        return "processor";
    }
    let small = label.to_lowercase();
    let known = KNOWN.iter().find(|known| small.starts_with(known.0));
    let first = label.split(' ').next().unwrap_or(label);
    known.map_or(first, |known| known.1)
}

/// The most important sensor of each thing first, and then the hottest.
fn sensors(app: &App) -> Vec<Temperature> {
    let mut all = app.model.now.temperatures.clone();
    all.sort_by(|a, b| {
        let own = |one: &Temperature| is_of_processor(&one.label);
        let order = own(b).cmp(&own(a));
        order.then(b.celsius.total_cmp(&a.celsius))
    });
    all
}

/// One sensor for each thing, for a small place.
fn first(app: &App) -> Vec<Temperature> {
    let mut seen: Vec<String> = Vec::new();
    let mut all = sensors(app);
    all.retain(|one| {
        let name = name(&one.label).to_owned();
        let is_new = !seen.contains(&name);
        seen.push(name);
        is_new
    });
    all
}

fn past<'a>(app: &'a App, label: &str) -> Option<&'a Series> {
    let mut all = app.model.extra.history.iter();
    all.find(|one| one.metric == "temperature.celsius" && one.label == label)
}

/// The highest value of the last 24 hours, as old thermometers mark it.
fn highest(app: &App, label: &str) -> Option<f64> {
    let points = &past(app, label)?.points;
    points.iter().map(|point| point.peak).reduce(f64::max)
}

fn is_hot(one: &Temperature) -> bool {
    one.celsius >= one.critical.unwrap_or(95.0).min(95.0) - 5.0
}

/// The tube with its bulb, and a mark at the highest value.
fn tube(buf: &mut Buffer, area: Rect, tone: Tone, celsius: f64, mark: Option<f64>, color: Rgb) {
    let tall = f64::from(area.height) * 2.0;
    let middle = f64::from(area.width) / 2.0;
    let (half, bulb) = (1.0, middle.min(2.0));
    let foot = tall - bulb * 2.0;
    let place = |celsius: f64| foot - (celsius / 100.0).clamp(0.0, 1.0) * foot;
    let level = place(celsius);
    let mark = mark.map(place);
    let empty = tone.empty();
    let mut draft = Draft::new(buf, area);
    draft.shape(|x, y| {
        let dx = (x - middle).abs();
        if y >= foot {
            let at = (x - middle + bulb, y - foot);
            let is_bulb = dx < bulb && !is_corner(at, (bulb * 2.0, bulb * 2.0));
            return is_bulb.then_some(color);
        }
        if dx > half {
            return None;
        }
        // Half a row, for which there is a letter.
        let is_mark = mark.is_some_and(|mark| mark.floor() == y.floor() && mark + 1.0 < level);
        Some(if y >= level {
            color
        } else if is_mark {
            HIGH
        } else {
            empty
        })
    });
    draft.show(buf);
}

/// Thermometers beside each other, with the scale before the first one.
fn row_of(app: &App, buf: &mut Buffer, area: Rect, tone: Tone, all: &[Temperature]) {
    const SCALE: u16 = 5;
    let wide = 4;
    let each = ((area.width - SCALE) / (all.len() as u16).max(1)).clamp(1, 34);
    // The bulb and the round end are not part of the scale.
    let (first, last) = (area.y, area.bottom().saturating_sub(3));
    for (y, text) in [(first, "100°"), (first.midpoint(last), "50°"), (last, "0°")] {
        right(buf, area.x + SCALE - 1, y, text, tone.dim());
    }
    for (at, one) in all.iter().enumerate() {
        let x = area.x + SCALE + at as u16 * each;
        let celsius = f64::from(one.celsius);
        let color = if is_hot(one) { BAD } else { tone.main };
        let mark = highest(app, &one.label);
        let place = Rect {
            x,
            width: wide.min(each),
            ..area
        };
        tube(buf, place, tone, celsius, mark, color);
        // Beside it, or below it when there is no room for a name.
        let (side, room) = (x + wide, each.saturating_sub(wide + 1));
        let is_beside = room >= 9;
        let y = area.y + area.height / 2 - 1;
        bold(buf, side, y, room, &format!("{celsius:.0}°"), HIGH);
        if let Some(mark) = mark {
            let y = y + 1 + u16::from(is_beside);
            put(buf, side, y, room, &format!("⌃{mark:.0}°"), tone.dim());
        }
        let name = name(&one.label);
        if is_beside {
            put(buf, side, y + 1, room, name, tone.light);
        } else {
            put(buf, x, area.bottom(), each - 1, name, tone.light);
        }
    }
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Heat);
    let all = first(app);
    if area.height < 8 {
        for (y, one) in (area.y + 1..area.bottom()).zip(&all) {
            let part = f64::from(one.celsius) / 100.0;
            let color = if is_hot(one) { BAD } else { tone.main };
            put(buf, area.x, y, 9, name(&one.label), tone.light);
            let long = area.width.saturating_sub(15);
            graph::bar(buf, area.x + 10, y, long, part, color, tone.empty());
            right(buf, area.right(), y, &format!("{:.0}°", one.celsius), HIGH);
        }
        return;
    }
    let fits = usize::from((area.width - 5) / 11).max(1);
    let shown = &all[..all.len().min(fits)];
    let area = below(area, 2);
    let mut tubes = above(area, area.height.saturating_sub(1));
    if app.has_agent() {
        let text = "⌃ highest in 24 hours";
        let room = area.width.saturating_sub(15);
        put(buf, area.x + 13, area.y - 2, room, text, tone.dim());
        // With few other tiles beside it, there is room for a graph.
        let (left, side) = beside(area, 5 + 15 * shown.len() as u16, 2);
        if let Some(one) = shown.first().filter(|_| side.width >= 30) {
            tubes.width = left.width;
            let text = format!("{}, last 24 hours", name(&one.label));
            put(buf, side.x + 5, area.y - 2, side.width, &text, tone.dim());
            let place = Rect {
                y: side.y - 1,
                ..side
            };
            let graph = graph::room(place);
            recorded(app, buf, graph, tone, past(app, &one.label), 100.0);
            hours(app, buf, graph, tone, ["100°", "50°"]);
        }
    }
    row_of(app, buf, tubes, tone, shown);
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Heat);
    let all = sensors(app);
    if all.is_empty() {
        let text = "No sensor of this machine can be read.";
        return crate::shell::missing(buf, body, tone, "No temperatures", &[text]);
    }
    let shown = first(app);
    let count = shown.len() as u16;
    // Few of them are as high as the window, with their graphs beside them.
    let rows = match size {
        Size::Full if count <= 4 => {
            let (left, right) = beside(body, 11 + count * 18, 2);
            vec![left, right]
        }
        Size::Full => down(body, 1, &[26, 43]),
        Size::Small => down(body, 1, &[18, 27]),
        Size::Tiny => down(body, 0, &[9, 13]),
    };
    surface(buf, rows[0], tone);
    let area = inner(rows[0], size);
    let note = if app.has_agent() {
        "⌃ highest in 24 hours"
    } else {
        ""
    };
    section(buf, area, tone, "Now", note);
    let fits = usize::from((area.width - 5) / 12).min(shown.len());
    let place = below(area, 2);
    // Without room beside the tubes, their names stand in the last row.
    let place = above(place, place.height - u16::from(size == Size::Tiny));
    row_of(app, buf, place, tone, &shown[..fits]);

    surface(buf, rows[1], tone);
    let area = inner(rows[1], size);
    if !app.has_agent() {
        section(buf, area, tone, "All sensors", "");
        let text = crate::shell::no_agent(app, "the temperatures of the past are not kept");
        for (y, line) in (area.y + 2 + all.len() as u16..area.bottom())
            .zip(crate::paint::wrap(&text, area.width.min(90)))
        {
            put(buf, area.x, y + 1, area.width, &line, tone.dim());
        }
        for (y, one) in (area.y + 1..area.bottom()).zip(&all) {
            put(buf, area.x, y, 24, name(&one.label), HIGH);
            put(buf, area.x + 14, y, 40, &one.label, tone.dim());
            right(buf, area.x + 62, y, &format!("{:.0}°", one.celsius), HIGH);
        }
        return;
    }
    section(
        buf,
        area,
        tone,
        "The last 24 hours",
        "every sensor from 0 to 100 degrees",
    );
    let count = (all.len() as u16).min((area.height - 2) / 2).max(1);
    let lanes = down(
        below(area, 2),
        u16::from(area.height > 20),
        &vec![1; usize::from(count)],
    );
    for (at, (lane, one)) in lanes.into_iter().zip(&all).enumerate() {
        lane_of(app, buf, lane, tone, one, at == 0);
    }
}

/// The last 24 hours of one sensor.
fn lane_of(app: &App, buf: &mut Buffer, lane: Rect, tone: Tone, one: &Temperature, is_first: bool) {
    const NAMES: u16 = 26;
    put(buf, lane.x, lane.y, NAMES, name(&one.label), HIGH);
    let text = format!("{:.0}°", one.celsius);
    right(buf, lane.x + NAMES - 2, lane.y, &text, HIGH);
    if lane.height > 1 {
        put(buf, lane.x, lane.y + 1, NAMES - 2, &one.label, tone.dim());
    }
    if let Some(mark) = highest(app, &one.label).filter(|_| lane.height > 2) {
        put(
            buf,
            lane.x,
            lane.y + 2,
            NAMES,
            &format!("highest {mark:.0}°"),
            tone.dim(),
        );
    }
    let graph = Rect {
        x: lane.x + NAMES,
        width: lane.width.saturating_sub(NAMES),
        ..lane
    };
    recorded(app, buf, graph, tone, past(app, &one.label), 100.0);
    if is_first {
        hours(app, buf, graph, tone, ["", ""]);
    }
}

/// The times of the last 24 hours above a graph, and the top and the middle of its scale beside it.
pub fn hours(app: &App, buf: &mut Buffer, graph: Rect, tone: Tone, scale: [&str; 2]) {
    let [top, middle] = scale.map(Into::into);
    let step = kit::clock::DAY / i64::from(graph.width.max(1));
    let axis = Axis {
        tone,
        from: app.model.now.time - kit::clock::DAY,
        step,
        last: "now",
        top,
        middle,
    };
    axis.draw(buf, graph);
}

/// A series of the last 24 hours, up to this value.
pub fn recorded(
    app: &App,
    buf: &mut Buffer,
    graph: Rect,
    tone: Tone,
    series: Option<&Series>,
    full: f64,
) {
    let long = kit::clock::DAY;
    let from = app.model.now.time - long;
    let mut values: Vec<Option<f64>> = vec![None; usize::from(graph.width)];
    let points = series.map_or(&[][..], |one| &one.points);
    let place = |time: i64| (time - from) * i64::from(graph.width) / long;
    for (at, point) in points.iter().enumerate() {
        // A record holds until the next one, but not through a time without records.
        let next = points
            .get(at + 1)
            .map_or(app.model.now.time, |next| next.time);
        let next = next.min(point.time + 20 * kit::clock::MINUTE);
        for column in place(point.time).max(0)..place(next).max(place(point.time) + 1) {
            if let Some(value) = values.get_mut(column as usize) {
                *value = Some(value.unwrap_or(0.0).max(point.average / full));
            }
        }
    }
    let piles = graph::hill(tone, graph.height, values.into_iter());
    graph::draw(buf, graph, tone, &piles);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensors_have_names_for_people() {
        for (label, expected) in [
            ("k10temp Tctl", "processor"),
            ("nvme Composite", "drive"),
            ("r8169 temp1", "network"),
            ("Something else", "Something"),
            ("", ""),
        ] {
            assert_eq!(name(label), expected);
        }
    }
}
