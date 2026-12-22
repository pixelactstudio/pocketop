//! Widgets are drawn in roles such as `TEXT` or `BAD`. At the very end, the theme turns those into
//! the colors of the terminal, so nothing else has to know which theme is in use.

use std::collections::BTreeMap;
use std::env;

use pocketop_config::Ui;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

// Positions in `Ui::ROLES`.
pub const TEXT: Color = Color::Indexed(1);
pub const DIM: Color = Color::Indexed(2);
pub const BORDER: Color = Color::Indexed(3);
pub const ACCENT: Color = Color::Indexed(4);
pub const SELECTED: Color = Color::Indexed(5);
pub const GOOD: Color = Color::Indexed(6);
pub const WARN: Color = Color::Indexed(7);
pub const BAD: Color = Color::Indexed(8);
pub const DOWN: Color = Color::Indexed(9);
pub const UP: Color = Color::Indexed(10);

const ROLES: usize = Ui::ROLES.len();

/// Color for a load, where 1.0 is the limit.
pub fn load(ratio: f64) -> Color {
    match ratio {
        ..0.6 => GOOD,
        ..0.85 => WARN,
        _ => BAD,
    }
}

/// How much of a color is left in its shades, in percent. The rest is the background.
const SHADES: [u16; 8] = [100, 92, 84, 76, 68, 60, 52, 44];

/// A calmer version of a color, for the lower parts of a graph. 1.0 is the color itself.
pub fn shade(role: Color, strength: f64) -> Color {
    let shade = (1.0 - strength.clamp(0.0, 1.0)) * (SHADES.len() - 1) as f64;
    match role {
        Color::Indexed(role) => Color::Indexed(role + shade.round() as u8 * ROLES as u8),
        other => other,
    }
}

/// In the order of `Ui::ROLES`.
type Colors = [&'static str; ROLES];

const DARK: Colors = [
    "none", "252", "244", "238", "80", "237", "114", "221", "203", "75", "176",
];
const LIGHT: Colors = [
    "#fafafa", "#24292f", "#656d76", "#c4cad1", "#0a6c74", "#dbe9f9", "#1a7f37", "#9a6700",
    "#cf222e", "#0969da", "#8250df",
];
const CONTRAST: Colors = [
    "#000000", "#ffffff", "#d7d7d7", "#a8a8a8", "#00ffff", "#0000af", "#00ff00", "#ffff00",
    "#ff8787", "#87d7ff", "#ffafff",
];
const CATPPUCCIN: Colors = [
    "#1e1e2e", "#cdd6f4", "#9399b2", "#45475a", "#cba6f7", "#313244", "#a6e3a1", "#f9e2af",
    "#f38ba8", "#89b4fa", "#f5c2e7",
];
const GRUVBOX: Colors = [
    "#282828", "#ebdbb2", "#a89984", "#504945", "#fe8019", "#3c3836", "#b8bb26", "#fabd2f",
    "#fb4934", "#83a598", "#d3869b",
];
/// Numbers below 16 are what the user made of them.
const TERMINAL: Colors = [
    "none", "none", "none", "none", "6", "none", "2", "3", "1", "12", "5",
];

/// How many colors the terminal can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Full,
    Palette,
    /// The user set `NO_COLOR`.
    None,
}

impl Depth {
    pub fn detect() -> Self {
        let set = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
        if set("NO_COLOR") {
            return Self::None;
        }
        let full =
            env::var("COLORTERM").is_ok_and(|value| value == "truecolor" || value == "24bit");
        // Every console since Windows 10 knows them, but does not say so.
        if full || cfg!(windows) {
            Self::Full
        } else {
            Self::Palette
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    background: Color,
    /// What to change in a cell: for each role, then for each role in the next shade.
    styles: [Style; ROLES * SHADES.len()],
}

impl Theme {
    /// A theme that comes with Pocketop, or one from the config file, which has checked it.
    pub fn new(name: &str, own: &BTreeMap<String, BTreeMap<String, String>>, depth: Depth) -> Self {
        let changes = own.get(name);
        let base = changes.and_then(|colors| colors.get("base"));
        let colors = builtin(base.map_or(name, String::as_str));
        let color = |role: usize| {
            let text = changes.and_then(|colors| colors.get(Ui::ROLES[role]));
            parse(text.map_or(colors[role], String::as_str)).filter(|_| depth != Depth::None)
        };

        let shown = |color: Color| match color {
            Color::Rgb(r, g, b) if depth != Depth::Full => nearest([r, g, b]),
            color => color,
        };
        let background = color(0);
        // Without a background of its own, guess that of the terminal from the text on it.
        let behind = background.and_then(rgb).unwrap_or_else(|| {
            let dark_text = color(1).and_then(rgb).is_some_and(|text| text[1] < 100);
            if dark_text { [250; 3] } else { [18; 3] }
        });
        let mut styles = [Style::new(); ROLES * SHADES.len()];
        for (shade, part) in SHADES.into_iter().enumerate() {
            for role in 1..ROLES {
                let style = &mut styles[shade * ROLES + role];
                let Some(color) = color(role) else {
                    *style = style.add_modifier(without_color(Color::Indexed(role as u8)));
                    continue;
                };
                let mixed = rgb(color).filter(|_| shade > 0).map_or(color, |color| {
                    let [r, g, b] = [0, 1, 2].map(|index| {
                        let (front, back) = (u16::from(color[index]), u16::from(behind[index]));
                        ((front * part + back * (100 - part)) / 100) as u8
                    });
                    Color::Rgb(r, g, b)
                });
                *style = style.fg(shown(mixed));
            }
        }
        Self {
            background: background.map_or(Color::Reset, shown),
            styles,
        }
    }

    pub fn apply(&self, buffer: &mut Buffer) {
        for cell in &mut buffer.content {
            let role = match cell.fg {
                Color::Indexed(role) => role,
                _ => 1,
            };
            let style = self.styles[role as usize];
            cell.fg = style.fg.unwrap_or(Color::Reset);
            cell.modifier |= style.add_modifier;
            cell.bg = match cell.bg {
                Color::Indexed(role) => {
                    let style = self.styles[role as usize];
                    cell.modifier |= style.add_modifier;
                    style.fg.unwrap_or(self.background)
                }
                _ => self.background,
            };
        }
    }
}

fn builtin(name: &str) -> &'static Colors {
    match name {
        "light" => &LIGHT,
        "contrast" => &CONTRAST,
        "catppuccin" => &CATPPUCCIN,
        "gruvbox" => &GRUVBOX,
        "terminal" => &TERMINAL,
        _ => &DARK,
    }
}

/// What still sets a role apart when it has no color.
fn without_color(role: Color) -> Modifier {
    match role {
        DIM | BORDER => Modifier::DIM,
        ACCENT | BAD => Modifier::BOLD,
        SELECTED => Modifier::REVERSED,
        _ => Modifier::empty(),
    }
}

fn parse(text: &str) -> Option<Color> {
    match text.strip_prefix('#') {
        Some(hex) => {
            let hex = u32::from_str_radix(hex, 16).ok()?;
            Some(Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8))
        }
        None => text.parse().ok().map(Color::Indexed),
    }
}

const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// Nothing for the first 16 colors, because every terminal shows them differently.
fn rgb(color: Color) -> Option<[u8; 3]> {
    match color {
        Color::Rgb(r, g, b) => Some([r, g, b]),
        Color::Indexed(index @ 16..232) => {
            let level = |divisor| LEVELS[((index - 16) / divisor % 6) as usize];
            Some([level(36), level(6), level(1)])
        }
        Color::Indexed(index @ 232..) => Some([8 + (index - 232) * 10; 3]),
        _ => None,
    }
}

fn nearest(wanted: [u8; 3]) -> Color {
    let distance = |index: u8| -> u32 {
        let color = rgb(Color::Indexed(index)).unwrap_or_default();
        (0..3)
            .map(|part| u32::from(color[part].abs_diff(wanted[part])).pow(2))
            .sum()
    };
    Color::Indexed(
        (16..=255)
            .min_by_key(|index| distance(*index))
            .unwrap_or(16),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn themed(name: &str, own: &str, depth: Depth) -> Vec<(Color, Color, Modifier)> {
        let config = pocketop_config::Config::parse(&format!("[ui.themes.my]\n{own}")).unwrap();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 4, 1));
        buffer[(0, 0)].fg = TEXT;
        buffer[(1, 0)].fg = ACCENT;
        buffer[(2, 0)].bg = SELECTED;
        Theme::new(name, &config.ui.themes, depth).apply(&mut buffer);
        let cells = buffer.content.iter();
        cells
            .map(|cell| (cell.fg, cell.bg, cell.modifier))
            .collect()
    }

    #[test]
    fn the_config_and_the_colors_agree() {
        for (role, color) in [("text", TEXT), ("selected", SELECTED), ("up", UP)] {
            let place = Ui::ROLES.iter().position(|name| *name == role).unwrap();
            assert_eq!(color, Color::Indexed(place as u8));
        }
        let themes: Vec<&Colors> = Ui::THEMES.iter().map(|name| builtin(name)).collect();
        assert_eq!(themes.iter().filter(|theme| ***theme == DARK).count(), 1);
        for color in themes.iter().copied().flatten() {
            assert!(*color == "none" || parse(color).is_some(), "{color}");
        }
    }

    #[test]
    fn own_colors_replace_those_of_the_base() {
        let own = "base = \"gruvbox\"\naccent = \"#010203\"\nbackground = \"none\"";
        let cells = themed("my", own, Depth::Full);
        assert_eq!(cells[0].0, Color::Rgb(0xeb, 0xdb, 0xb2));
        assert_eq!(cells[1].0, Color::Rgb(1, 2, 3));
        assert_eq!(cells[3].1, Color::Reset);
    }

    #[test]
    fn a_terminal_without_full_color_gets_the_nearest_ones() {
        let cells = themed("light", "", Depth::Palette);
        assert_eq!(cells[3].1, Color::Indexed(231));
        assert_eq!(nearest([95, 135, 175]), Color::Indexed(67));
        assert_eq!(nearest([8, 8, 8]), Color::Indexed(232));
    }

    #[test]
    fn without_color_the_selection_still_shows() {
        for (name, depth) in [("dark", Depth::None), ("light", Depth::None)] {
            for (fg, bg, _) in themed(name, "", depth) {
                assert_eq!((fg, bg), (Color::Reset, Color::Reset));
            }
        }
        let cells = themed("dark", "", Depth::None);
        assert_eq!(cells[1].2, Modifier::BOLD);
        assert_eq!(cells[2].2, Modifier::REVERSED);
        let cells = themed("terminal", "", Depth::Full);
        assert_eq!(cells[1].0, Color::Indexed(6));
        assert_eq!(cells[2].2, Modifier::REVERSED);
    }
}
