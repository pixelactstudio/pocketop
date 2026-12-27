//! All of the memory as one bar: who has how much of it, what is free, and what was moved to the swap.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::land::{layers, split};
use crate::model::{Gid, MEMORY};
use crate::paint::*;
use crate::scene::Scene;
use crate::stage::{aired, heading, shelf};
use crate::words::{bytes, width};

/// The rows that the bar wants, with its title and the swap.
pub fn map_rows(app: &App, room: u16) -> u16 {
    let has_swap = app
        .model
        .now
        .memory
        .as_ref()
        .is_some_and(|memory| memory.swap_total > 0);
    match room {
        0..24 => 3,
        24..50 => 7 + u16::from(has_swap) * 2,
        _ => 10 + u16::from(has_swap) * 2,
    }
}

/// One stretch of the bar.
struct Piece {
    name: String,
    size: f64,
    color: Rgb,
    group: Option<Gid>,
}

pub fn map(app: &mut App, buf: &mut Buffer, area: Rect, scene: &Scene, mood: Rgb) {
    let Some(memory) = app.model.now.memory.clone() else {
        return;
    };
    let area = aired(area, 7);
    let total = memory.total.max(1) as f64;
    let title = format!("ALL {}", bytes(total));
    heading(buf, area, area.y, &title, "and who has it now", mood);
    let layers = layers(&app.model, scene, [MEMORY; 2]);
    let (own, others, system) = split(&scene.here, &layers, MEMORY);
    let surface = shelf(mood);
    let mut pieces: Vec<Piece> = Vec::new();
    for (id, size) in layers.iter().zip(own) {
        let group = &app.model.groups[*id];
        pieces.push(Piece {
            name: group.name.to_string(),
            size,
            color: hue(group.hue),
            group: Some(*id),
        });
    }
    pieces.sort_by(|a, b| b.size.total_cmp(&a.size));
    let mut say = |name: &str, size: f64, color: Rgb| {
        pieces.push(Piece {
            name: name.into(),
            size,
            color,
            group: None,
        });
    };
    say("others", others, OTHER);
    say("kernel, shared", system, SYSTEM);
    let left = (total - scene.here.total[MEMORY]).max(0.0);
    // What the system keeps of files is given back when somebody needs it.
    let cached = memory
        .cached
        .map_or(0.0, |cached| (cached as f64).min(left));
    say(
        "files, given back when needed",
        cached,
        mix(surface, mood, 0.3),
    );
    say("free", left - cached, mix(surface, mood, 0.1));

    let roomy = area.height > 6;
    let has_swap = memory.swap_total > 0 && area.height > 6;
    let bar = Rect {
        x: area.x + 2,
        y: area.y + 1 + u16::from(roomy),
        width: area.width - 4,
        height: area.height - 2 - u16::from(roomy) - u16::from(has_swap) * 2 + u16::from(!roomy),
    };
    let mut from = 0.0;
    let place = |sum: f64| ((sum / total).min(1.0) * f64::from(bar.width)).round() as u16;
    for piece in &pieces {
        let (start, end) = (place(from), place(from + piece.size));
        from += piece.size;
        let spot = Rect {
            x: bar.x + start,
            width: end - start,
            ..bar
        };
        if spot.width == 0 {
            continue;
        }
        fill(buf, spot, piece.color);
        // A thin edge tells two neighbors apart, also when their colors are close.
        if spot.width > 2 && end < bar.width {
            for y in spot.top()..spot.bottom() {
                sign(
                    buf,
                    spot.right() - 1,
                    y,
                    "▕",
                    mix(piece.color, GROUND, 0.55),
                );
            }
        }
        let ink = ink_on(piece.color);
        let room = spot.width.saturating_sub(3);
        let size = bytes(piece.size);
        let y = spot.y + (spot.height.saturating_sub(2)) / 2;
        if room >= width(&piece.name).min(5) && room >= width(&size) {
            bold(buf, spot.x + 1, y, room, &piece.name, ink);
            if spot.height > 1 {
                put(buf, spot.x + 1, y + 1, room, &size, ink);
            } else if room > width(&piece.name) + width(&size) {
                right(buf, spot.right() - 2, y, &size, ink);
            }
        }
        // Without room for the name, at least the size. The color says whose it is.
        if room < width(&piece.name).min(5) && spot.width > width(&size) + 1 {
            put(buf, spot.x + 1, y, width(&size), &size, ink);
        }
        if let Some(id) = piece.group {
            let name = app.model.groups[id].name.to_string();
            app.hit(spot, Hit::Pick(Pick::Row(kit::rows::Key::Group(name))));
        }
    }
    if has_swap {
        let used = scene.here.vitals.swap.unwrap_or(memory.swap_used as f64);
        let all = memory.swap_total as f64;
        let y = bar.bottom() + 1;
        let x = bold(buf, bar.x, y, 6, "swap", TEXT) + 2;
        let text = format!("{} of {} moved to the disk", bytes(used), bytes(all));
        let room = bar.right().saturating_sub(x + 2);
        let long = width(&text).min(room);
        let line = room - long;
        meter(
            buf,
            x,
            y,
            line,
            used / all,
            if used / all > 0.8 { WARN } else { mood },
        );
        put(buf, x + line + 2, y, long, &text, DIM);
    }
}
