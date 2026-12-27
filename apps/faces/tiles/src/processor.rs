//! The processor is a house at night. Every core is a window, lit as far up as the core is busy.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::draft::{columns, digits};
use crate::graph::{self, Axis, Live};
use crate::home::busy;
use crate::model::{Column, What};
use crate::paint::{HIGH, Rgb, bold, ink_on, mix, put, right, width};
use crate::programs;
use crate::shell::Size;
use crate::tile::{Tone, above, below, beside, down, facts, inside, section, surface};
use crate::words::percent;

/// Cells for a window with its number and its percent, such as `128 100%`.
const FLAT: u16 = 7;

/// How the windows are arranged.
#[derive(Clone, Copy)]
struct Plan {
    across: u16,
    wide: u16,
    /// With the row for its number.
    tall: u16,
    gap: u16,
}

/// The largest windows that fit. The rows are full when that is possible, because holes look like
/// cores that are missing.
fn plan(count: u16, area: Rect) -> Option<Plan> {
    let fit = |across: u16| {
        let rows = count.div_ceil(across);
        let wide = ((area.width + 1) / across).checked_sub(1)?;
        let tall = area.height / rows;
        // The room below a window is part of its height when there is enough.
        let gap = u16::from(tall >= 4);
        if wide < FLAT || tall == 0 {
            return None;
        }
        // About as wide as high, which is twice as many cells as rows. Bars are for little room only.
        let glass = if tall >= 3 { tall - 1 - gap } else { 1 };
        let shape = f64::from(wide.min(glass * 5)).min(f64::from(glass * 4));
        let is_full = count.is_multiple_of(across);
        let score = shape
            * f64::from(glass)
            * if is_full { 1.6 } else { 1.0 }
            * if tall >= 3 { 10.0 } else { 1.0 };
        let plan = Plan {
            across,
            wide,
            tall: if tall >= 3 { tall - gap } else { 1 },
            gap: if tall >= 3 { gap } else { 0 },
        };
        Some((score, plan))
    };
    let all = (1..=count.max(1)).filter_map(fit);
    all.max_by(|a, b| a.0.total_cmp(&b.0)).map(|plan| plan.1)
}

/// The light in a window: the more there is to do, the brighter.
fn light(tone: Tone, part: f64) -> Rgb {
    if part < 0.5 {
        mix(mix(tone.top, tone.main, 0.62), tone.main, part * 2.0)
    } else {
        mix(tone.main, Rgb(248, 236, 255), part * 2.0 - 1.0)
    }
}

/// Rows that the windows need at this width.
fn rows_for(count: u16, wide: u16) -> u16 {
    let most = ((wide + 1) / (FLAT + 1)).max(1);
    // Rather one or two rows more than a hole in the last one.
    let mut full = (most * 3 / 4..=most).rev().filter(|across| *across > 0);
    let across = full.find(|across| count.is_multiple_of(*across));
    let flat = count.div_ceil(across.unwrap_or(most));
    if flat <= 16 {
        flat
    } else {
        count.div_ceil((wide.saturating_sub(4) / 3).max(1))
    }
}

/// One window for each core. With columns, a window shows the last minutes of its core.
fn house(app: &App, buf: &mut Buffer, area: Rect, tone: Tone, over_time: bool) {
    let cores = match &app.model.now.cpu {
        Some(cpu) => cpu.cores.clone(),
        None => return,
    };
    let count = cores.len() as u16;
    // One or two cores do not need the whole width.
    let area = Rect {
        width: area.width.min(count.saturating_mul(36)),
        ..area
    };
    if count == 0 || area.is_empty() {
        return;
    }
    let Some(plan) = plan(count, area) else {
        return tiny(buf, area, tone, &cores);
    };
    let live = over_time.then(|| Live::new(&app.model, plan.wide));
    for (at, core) in cores.iter().enumerate() {
        let (column, row) = (at as u16 % plan.across, at as u16 / plan.across);
        let window = Rect {
            x: area.x + column * (plan.wide + 1),
            y: area.y + row * (plan.tall + plan.gap),
            width: plan.wide,
            height: plan.tall,
        };
        let part = f64::from(*core) / 100.0;
        let past = live.as_ref().map(|live| &live.columns[..]);
        pane(buf, window, tone, at, part, past);
    }
}

fn pane(
    buf: &mut Buffer,
    window: Rect,
    tone: Tone,
    core: usize,
    part: f64,
    past: Option<&[Column]>,
) {
    let number = (core + 1).to_string();
    let value = format!("{:.0}%", part * 100.0);
    if window.height == 1 {
        // The light falls in from the left, behind the words.
        let lit = (part * f64::from(window.width)).round() as u16;
        let color = light(tone, part);
        columns(buf, window, |x, _| {
            Some(if x < lit { color } else { tone.empty() })
        });
        // When both of them just fit, the free cell is better between them than after them.
        let is_tight = width(&number) + width(&value) + 1 >= window.width;
        let end = window.right() - u16::from(!is_tight);
        let start = end.saturating_sub(width(&value));
        for (x, text) in [(window.x, &number), (start, &value)] {
            for (x, letter) in (x..window.right()).zip(text.chars()) {
                let ground = if x < window.x + lit {
                    color
                } else {
                    tone.empty()
                };
                let letter = letter.encode_utf8(&mut [0; 4]).to_owned();
                if text == &value {
                    bold(buf, x, window.y, 1, &letter, ink_on(ground));
                } else {
                    put(
                        buf,
                        x,
                        window.y,
                        1,
                        &letter,
                        mix(ink_on(ground), ground, 0.25),
                    );
                }
            }
        }
        return;
    }
    put(buf, window.x, window.y, window.width, &number, tone.dim());
    let start = window.right().saturating_sub(width(&value));
    bold(buf, start, window.y, window.width, &value, HIGH);
    let glass = below(window, 1);
    let steps = f64::from(glass.height) * 8.0;
    let high = |part: f64| (part.clamp(0.0, 1.0) * steps).round() as u16;
    let whole = glass.height * 8;
    match past {
        Some(past) => {
            let own: Vec<(u16, Rgb)> = past
                .iter()
                .map(|column| {
                    let part = column.cores.get(core).map_or(0.0, |core| f64::from(*core));
                    (high(part / 100.0), light(tone, part / 100.0))
                })
                .collect();
            columns(buf, glass, |x, y| {
                let (high, color) = own[usize::from(x)];
                Some(if y + high >= whole {
                    color
                } else {
                    tone.empty()
                })
            });
        }
        None => {
            let (high, color) = (high(part), light(tone, part));
            columns(buf, glass, |_, y| {
                Some(if y + high >= whole {
                    color
                } else {
                    tone.empty()
                })
            });
        }
    }
}

/// Many cores in little room: only the percent of each, and at the left the number of the first one.
fn tiny(buf: &mut Buffer, area: Rect, tone: Tone, cores: &[f32]) {
    let wide = if cores.len() > usize::from((area.width.max(7) - 4) / 3 * area.height) {
        2
    } else {
        3
    };
    let across = usize::from((area.width.saturating_sub(4) / wide).max(1));
    for (y, (row, own)) in (area.y..area.bottom()).zip(cores.chunks(across).enumerate()) {
        right(
            buf,
            area.x + 3,
            y,
            &(row * across + 1).to_string(),
            tone.dim(),
        );
        for (at, core) in own.iter().enumerate() {
            let color = light(tone, f64::from(*core) / 100.0);
            let color = mix(tone.empty(), color, 0.25 + f64::from(*core) / 130.0);
            let place = Rect::new(area.x + 4 + at as u16 * wide, y, wide, 1);
            crate::paint::fill(buf, place, color);
            let text = format!("{:.0}", core.min(99.0));
            right(buf, place.right(), y, &text, ink_on(color));
        }
    }
}

/// More about the processor, as far as this machine says it.
fn about(app: &App) -> Vec<(String, String, Rgb)> {
    let mut all = Vec::new();
    let mut say = |word: &str, value: String| all.push((word.to_owned(), value, HIGH));
    let Some(cpu) = &app.model.now.cpu else {
        return all;
    };
    if let Some(heat) = app.model.heat() {
        say("temperature", format!("{heat:.0}°"));
    }
    if let Some([one, five, fifteen]) = cpu.load {
        say("load 1 min", format!("{one:.1}"));
        say("load 5 min", format!("{five:.1}"));
        say("load 15 min", format!("{fifteen:.1}"));
    }
    if let Some(mhz) = cpu.mhz.as_ref().filter(|mhz| !mhz.is_empty()) {
        let mean = mhz.iter().map(|one| f64::from(*one)).sum::<f64>() / mhz.len() as f64;
        say("clock speed", format!("{:.1} GHz", mean / 1000.0));
    }
    if let Some(watts) = cpu.watts {
        say("power", format!("{watts:.0} W"));
    }
    all
}

fn highest(live: &Live) -> f64 {
    let known = live.columns.iter().filter(|column| column.seconds > 0);
    known.map(|column| column.total[0]).fold(0.0, f64::max)
}

/// The programs that kept the processor busy, over the last minutes.
fn over_time(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) {
    let graph = graph::room(area);
    if graph.is_empty() {
        return;
    }
    let live = Live::new(&app.model, graph.width);
    let piles = graph::stacked(&app.model, What::Cpu, &live, graph.height);
    graph::draw(buf, graph, tone, &piles);
    Axis::live(tone, &live, "100%".into(), "50%".into()).draw(buf, graph);
    if app.here.page != Page::Home {
        app.hit(graph, Hit::Live(live.from, live.step));
    }
}

fn number(app: &App) -> String {
    let usage = app.model.now.cpu.as_ref().map(|cpu| cpu.usage);
    usage.map_or("–".into(), |usage| format!("{usage:.0}"))
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::of(Page::Processor);
    let cores = app.model.cores as u16;
    let (word, who) = busy(app);
    let sentence = match who {
        Some(name) => format!("{} Mostly {name}.", word),
        None => word.into(),
    };
    if area.width >= 90 && area.height >= 26 {
        let (left, right) = beside(area, 28, 4);
        let end = digits(buf, left.x, left.y + 2, 6, &number(app), HIGH);
        bold(buf, end + 1, left.y + 7, 1, "%", HIGH);
        put(buf, left.x, left.y + 9, left.width, &sentence, tone.light);
        let y = facts(buf, below(left, 11), tone, &about(app));
        let list = below(left, y + 1 - left.y);
        section(buf, list, tone, "Who keeps it busy", "");
        for (spot, id) in graph::who(buf, below(list, 1), &app.model, What::Cpu, tone) {
            app.hit(spot, Hit::Look(Pick::Group(id)));
        }
        let model = app.model.now.cpu.as_ref().map(|cpu| cpu.model.clone());
        let note = "each window is one, lit as far as it is busy";
        section(buf, right, tone, &format!("{cores} cores"), note);
        // The windows get as much as they need to look like some, and the graph gets the rest.
        let high = (right.height * 58 / 100).max(rows_for(cores, right.width));
        let (house_area, rest) = (above(below(right, 2), high - 2), below(right, high + 1));
        house(app, buf, house_area, tone, false);
        let title = Rect { height: 1, ..rest };
        section(
            buf,
            title,
            tone,
            "Over time",
            model.as_deref().unwrap_or_default(),
        );
        over_time(app, buf, below(rest, 1), tone);
        return;
    }
    let text = number(app);
    if area.width >= 50 && area.height >= 15 {
        let (left, right) = beside(area, 16, 2);
        let end = digits(buf, left.x, left.y + 1, 4, &text, HIGH);
        bold(buf, end + 1, left.y + 4, 1, "%", HIGH);
        let high = rows_for(cores, right.width).max(7).min(area.height - 8);
        let all = about(app);
        facts(
            buf,
            above(below(left, 6), high.saturating_sub(4)),
            tone,
            &all,
        );
        let note = "each window is one";
        let name = format!("{cores} cores");
        let head = Rect {
            width: right.width - 2,
            ..right
        };
        section(buf, head, tone, &name, note);
        house(app, buf, above(below(right, 1), high), tone, false);
        let rest = below(area, high + 2);
        legend(app, buf, above(rest, 1), tone);
        over_time(app, buf, below(rest, 1), tone);
        return;
    }
    let x = area.x + 11;
    let x = bold(buf, x, area.y, 6, &format!("{text}%"), HIGH) + 1;
    put(
        buf,
        x,
        area.y,
        area.right().saturating_sub(x),
        &sentence,
        tone.light,
    );
    let high = rows_for(cores, area.width).min(area.height - 1);
    house(app, buf, above(below(area, 1), high), tone, false);
    let rest = below(area, high + 1);
    if rest.height >= 3 {
        over_time(app, buf, rest, tone);
    }
}

/// Who has which color in the graph, and how much each one uses now, in one row.
fn legend(app: &mut App, buf: &mut Buffer, row: Rect, tone: Tone) {
    let mut x = row.x;
    for (id, used) in graph::heaviest(&app.model, What::Cpu) {
        let name = app.model.groups[id].name.to_string();
        let text = percent(used);
        let long = 4 + width(&name) + 1 + width(&text);
        if x + long > row.right() || app.model.groups[id].hue.is_none() {
            return;
        }
        graph::icon(buf, x, row.y, &app.model, id);
        let end = put(buf, x + 4, row.y, long, &name, tone.light) + 1;
        bold(buf, end, row.y, 5, &text, HIGH);
        let area = Rect::new(x, row.y, long, 1);
        app.hit(area, Hit::Look(Pick::Group(id)));
        x += long + 3;
    }
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Processor);
    let cores = app.model.cores as u16;
    let rows = match size {
        // More than 64 windows need more rows.
        Size::Full if cores > 64 => down(body, 1, &[20, 28, 20]),
        Size::Full => down(body, 1, &[25, 23, 20]),
        Size::Small => down(body, 1, &[15, 16, 13]),
        Size::Tiny => {
            let house = rows_for(cores, body.width - 2).clamp(1, 8) + 1;
            down(body, 0, &[8, house, 14 - house])
        }
    };
    // The graph with its numbers.
    surface(buf, rows[0], tone);
    let area = inside(rows[0]);
    let text = number(app);
    let (word, _) = busy(app);
    let wide = if size == Size::Full { 28 } else { 18 };
    let (left, right) = beside(area, wide, 2);
    let mut all = about(app);
    let live = Live::new(&app.model, graph::room(right).width);
    all.push(("highest".to_owned(), percent(highest(&live)), HIGH));
    if area.height >= 11 {
        let tall = if size == Size::Full { 7 } else { 4 };
        let end = digits(buf, left.x, left.y, tall, &text, HIGH);
        bold(buf, end + 1, left.y + tall - 1, 1, "%", HIGH);
        put(buf, left.x, left.y + tall + 1, wide, word, tone.light);
        facts(buf, below(left, tall + 3), tone, &all);
    } else {
        bold(buf, left.x, left.y, wide, &format!("{text}% {word}"), HIGH);
        facts(buf, below(left, 1), tone, &all);
    }
    legend(app, buf, above(right, 1), tone);
    over_time(app, buf, below(right, 1), tone);

    surface(buf, rows[1], tone);
    let area = inside(rows[1]);
    let note = format!("each window shows the last {}, up to 100%", live.long());
    section(buf, area, tone, &format!("{cores} cores"), &note);
    house(
        app,
        buf,
        below(area, 1 + u16::from(size == Size::Full)),
        tone,
        true,
    );

    programs::list(app, buf, rows[2], tone);
}
