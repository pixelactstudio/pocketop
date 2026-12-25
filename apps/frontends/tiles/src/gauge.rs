//! How far a rule is from its limit now.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::App;
use crate::graph::bar;
use crate::paint::{BAD, HIGH, bold, put, right};
use crate::tile::Tone;
use crate::words::{bytes, count, percent};

/// What a rule looks at.
struct Reading {
    now: f64,
    limit: f64,
    /// It fires above the limit, and not below it.
    is_over: bool,
    /// The right end of the scale.
    full: f64,
    text: String,
}

/// The first part of a condition, such as `disk.used_percent > 90`, when it is one with a limit.
fn reading(app: &App, when: &str) -> Option<Reading> {
    let mut words = when.split_whitespace();
    let (metric, sign, limit) = (words.next()?, words.next()?, words.next()?);
    let is_over = match sign {
        ">" | ">=" => true,
        "<" | "<=" => false,
        _ => return None,
    };
    let limit: f64 = limit.parse().ok()?;
    let machine = &app.model.now;
    let part = |used: u64, total: u64| used as f64 / total.max(1) as f64 * 100.0;
    let first = |all: &mut dyn Iterator<Item = f64>| all.reduce(f64::max);
    let mut full = 100.0;
    let (now, text) = match metric {
        "disk.used_percent" => {
            let all = machine.disks.iter();
            let most =
                all.max_by(|a, b| part(a.used, a.total).total_cmp(&part(b.used, b.total)))?;
            let now = part(most.used, most.total);
            (now, format!("{} {}", percent(now), most.mount))
        }
        "memory.used_percent" | "swap.used_percent" => {
            let memory = machine.memory.as_ref()?;
            let now = if metric == "memory.used_percent" {
                part(memory.used, memory.total)
            } else {
                part(memory.swap_used, memory.swap_total)
            };
            (now, percent(now))
        }
        "cpu.used_percent" => {
            let now = f64::from(machine.cpu.as_ref()?.usage);
            (now, percent(now))
        }
        "temperature.celsius" => {
            let mut all = machine
                .temperatures
                .iter()
                .map(|one| f64::from(one.celsius));
            let now = first(&mut all)?;
            (now, format!("{now:.0}°"))
        }
        "gpu.celsius" => {
            let mut all = machine
                .gpus
                .iter()
                .filter_map(|card| card.celsius)
                .map(f64::from);
            let now = first(&mut all)?;
            (now, format!("{now:.0}°"))
        }
        "battery.percent" => {
            let now = f64::from(machine.batteries.first()?.percent);
            (now, percent(now))
        }
        "network.up_rate" | "network.down_rate" => {
            let real = machine.networks.iter().filter(|one| one.physical);
            let is_up = metric == "network.up_rate";
            let now = real
                .map(|one| if is_up { one.up_rate } else { one.down_rate })
                .sum();
            full = limit * 2.0;
            (now, format!("{}/s", bytes(now)))
        }
        _ => return None,
    };
    Some(Reading {
        now,
        limit,
        is_over,
        full,
        text,
    })
}

/// What rules without a limit look at.
fn plain(app: &App, when: &str) -> String {
    let now = &app.model.now;
    let what = when.split([' ', '[']).next().unwrap_or_default();
    match what {
        "service" => {
            let all = now.services.iter();
            let failed = all
                .filter(|one| one.state == kit::ServiceState::Failed)
                .count();
            format!("{failed} of {} failed", now.services.len())
        }
        "container" => {
            let run = now.containers.iter().filter(|one| one.running).count();
            format!("{run} of {} run", now.containers.len())
        }
        "port" => count(now.ports.len(), "port is open", "ports are open"),
        "battery.percent" => "no battery here".into(),
        _ => String::new(),
    }
}

/// A line that is as long as the value is high, with a mark at the limit, and the value after it.
pub fn draw(app: &App, buf: &mut Buffer, area: Rect, tone: Tone, when: &str) {
    const WORDS: u16 = 17;
    let Some(own) = reading(app, when) else {
        put(
            buf,
            area.x,
            area.y,
            area.width,
            &plain(app, when),
            tone.light,
        );
        return;
    };
    let is_firing = (own.now > own.limit) == own.is_over;
    let color = if is_firing { BAD } else { tone.main };
    let wide = area.width.saturating_sub(WORDS + 1);
    bar(
        buf,
        area.x,
        area.y,
        wide,
        own.now / own.full,
        color,
        tone.empty(),
    );
    let mark = (own.limit / own.full * f64::from(wide)) as u16;
    if wide > 0 {
        bold(buf, area.x + mark.min(wide - 1), area.y, 1, "┃", HIGH);
    }
    let ink = if is_firing { BAD } else { HIGH };
    let text = crate::paint::fit(&own.text, WORDS);
    if wide > 0 {
        put(buf, area.x + wide + 2, area.y, WORDS - 1, &text, ink);
    } else {
        right(buf, area.right(), area.y, &text, ink);
    }
}
