//! Graphs with one column per value and eight steps per line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::theme;

const STEPS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
/// From the bottom of a line to its top.
const DOTS: [&str; 4] = ["⣀", "⠤", "⠒", "⠉"];

/// One column, with 1.0 up to the top. The higher, the brighter, so peaks stand out and the rest
/// stays calm.
pub fn draw_bar(frame: &mut Frame, area: Rect, column: u16, ratio: f64, color: Color) {
    if column >= area.width || area.height == 0 || ratio <= 0.0 {
        return;
    }
    // Something that is there never looks like nothing.
    let height = steps(ratio, usize::from(area.height) * 8).max(1);
    let edge = (height - 1) / 8;
    for line in 0..=edge {
        let symbol = if line == edge {
            STEPS[(height - 1) % 8]
        } else {
            "█"
        };
        let strength = (line as f64 + 0.5) / f64::from(area.height);
        let y = area.bottom() - 1 - line as u16;
        frame.buffer_mut()[(area.x + column, y)]
            .set_symbol(symbol)
            .set_fg(theme::shade(color, strength));
    }
}

/// A dotted line at a height, unless a bar is already there.
pub fn draw_dots(frame: &mut Frame, area: Rect, column: u16, ratio: f64, color: Color) {
    if column >= area.width || area.height == 0 || ratio <= 0.0 {
        return;
    }
    let step = steps(ratio, usize::from(area.height) * 4).max(1) - 1;
    let y = area.bottom() - 1 - (step / 4) as u16;
    let cell = &mut frame.buffer_mut()[(area.x + column, y)];
    if cell.symbol() == " " {
        cell.set_symbol(DOTS[step % 4]).set_fg(color);
    }
}

fn steps(ratio: f64, most: usize) -> usize {
    ((ratio * most as f64).round() as usize).min(most)
}

/// Shape of a load in a single character.
pub fn block(ratio: f64) -> &'static str {
    STEPS[steps(ratio, 7)]
}
