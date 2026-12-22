//! The one dark theme for now. 256-color codes work in more terminals than RGB does.

use ratatui::style::Color;

pub const TEXT: Color = Color::Indexed(252);
pub const DIM: Color = Color::Indexed(244);
pub const BORDER: Color = Color::Indexed(238);
pub const ACCENT: Color = Color::Indexed(80);
pub const SELECTED: Color = Color::Indexed(237);
pub const DOWN: Color = Color::Indexed(75);
pub const UP: Color = Color::Indexed(176);
const GOOD: Color = Color::Indexed(114);
const WARN: Color = Color::Indexed(221);
const BAD: Color = Color::Indexed(203);

/// Color for a load, where 1.0 is the limit.
pub fn load(ratio: f64) -> Color {
    match ratio {
        ..0.6 => GOOD,
        ..0.85 => WARN,
        _ => BAD,
    }
}
