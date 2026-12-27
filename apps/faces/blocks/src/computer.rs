//! The whole computer: the same parts as beside the map, with more room for each.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::App;
use crate::home::WIDE;
use crate::land::share;
use crate::parts::{self, Part, wants};
use crate::shell;

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let all = parts::all(app);
    if area.width >= WIDE {
        wide(app, buf, area, &all);
        return;
    }
    // Every part gets a good size, and the page moves when that is more than the window has.
    let good = |part: &Part| {
        let (least, most, _) = wants(app, *part, area.width);
        least + (most - least) / 5
    };
    let rows = all.iter().map(good).sum::<u16>() + all.len() as u16 - 1;
    shell::tall(app, buf, area, rows, |app, buf, area| {
        parts::stack(app, buf, area, &all);
    });
}

fn wide(app: &mut App, buf: &mut Buffer, area: Rect, all: &[Part]) {
    let own = |parts: &[Part]| -> Vec<Part> {
        let own = parts.iter().filter(|part| all.contains(part));
        own.copied().collect()
    };
    let cores = wants(app, Part::Cores, area.width);
    let below = [
        own(&[Part::Memory, Part::Heat, Part::Battery]),
        own(&[Part::Disk]),
        own(&[Part::Network, Part::Graphics]),
    ];
    let below: Vec<Vec<Part>> = below
        .into_iter()
        .filter(|parts| !parts.is_empty())
        .collect();
    let least = below
        .iter()
        .map(|parts| {
            let rows = parts.iter().map(|part| wants(app, *part, area.width / 3).0);
            rows.sum::<u16>() + parts.len() as u16
        })
        .max()
        .unwrap_or(1);
    let has_cores = u16::from(all.contains(&Part::Cores));
    let mut rows = share(
        area.height - 1 - has_cores,
        &[
            (6, 60, 11),
            (cores.0 * has_cores, cores.1.max(cores.0) * has_cores, 14),
            (least, 60, 27),
        ],
    );
    // Rows that the tiles cannot use go to the parts below.
    rows[1] = parts::taken(app, Part::Cores, area.width, rows[1]) * has_cores;
    let top = Rect {
        height: rows[0],
        ..area
    };
    parts::draw(app, buf, top, Part::Cpu);
    let middle = Rect {
        y: top.bottom() + 1,
        height: rows[1],
        ..area
    };
    if has_cores > 0 {
        parts::draw(app, buf, middle, Part::Cores);
    }
    let y = middle.bottom() + has_cores;
    let number = below.len() as u16;
    let edge = |n: u16| area.x + (area.width + 1) * n / number;
    for (n, parts) in (0..).zip(&below) {
        let place = Rect {
            x: edge(n),
            y,
            width: edge(n + 1) - edge(n) - 1,
            height: area.bottom() - y,
        };
        parts::stack(app, buf, place, parts);
    }
}
