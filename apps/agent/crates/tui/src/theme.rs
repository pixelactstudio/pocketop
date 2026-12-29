//! Widgets are drawn in roles such as `TEXT` or `BAD`. At the very end, the theme turns those into
//! the colors of the terminal, so nothing else has to know which theme is in use.

use std::collections::BTreeMap;
use std::env;

use pocketop_config::Ui;
use ratatui::buffer::{Buffer, Cell};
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
// Each part of the computer has a color of its own, on every screen. `WARN` and `BAD` are for nothing
// but what needs a look.
pub const CPU: Color = Color::Indexed(11);
pub const MEMORY: Color = Color::Indexed(12);
pub const DISK: Color = Color::Indexed(13);
pub const GPU: Color = Color::Indexed(14);

const ROLES: usize = Ui::ROLES.len();

/// A cell of a graph can have two colors, with the lower part in the first. Leaves only one.
pub fn flatten(cell: &mut Cell) {
    if !matches!(cell.bg, Color::Reset | SELECTED) {
        cell.set_symbol("█");
    }
    cell.bg = Color::Reset;
}

/// The color of something until its load needs a look, where 1.0 is the limit.
pub fn status(color: Color, ratio: f64) -> Color {
    match ratio {
        ..0.75 => color,
        ..0.9 => WARN,
        _ => BAD,
    }
}

/// Color for a number with a limit. It is plain text for as long as all is well.
pub fn level(ratio: f64) -> Color {
    status(TEXT, ratio)
}

/// How much of a color is left in each of its shades, in percent. The rest is the background.
const SHADES: [u16; 3] = [100, 80, 22];
/// After the shades come the steps of `ramp`.
const STEPS: usize = 6;
const VERSIONS: usize = SHADES.len() + STEPS;

fn shade(role: Color, shade: usize) -> Color {
    match role {
        Color::Indexed(role) => Color::Indexed(role % ROLES as u8 + (shade * ROLES) as u8),
        other => other,
    }
}

/// A calmer version of a color, for the lines of the boxes and for what does not have the focus.
pub fn faded(role: Color) -> Color {
    shade(role, 1)
}

/// What is left of a color in the large area below the edge of a graph.
pub fn area(role: Color) -> Color {
    shade(role, 2)
}

/// From a deep version of a color at 0.0 to the color itself at 1.0, for the height in a graph.
fn ramp(role: Color, height: f64) -> Color {
    let step = (height * STEPS as f64) as usize;
    shade(role, SHADES.len() + step.min(STEPS - 1))
}

/// The same for a load, where only what is over the limit has the color of a problem.
pub fn load(role: Color, height: f64, load: f64) -> Color {
    const LIMIT: f64 = 0.75;
    match height {
        ..LIMIT => ramp(role, height / LIMIT),
        _ => status(ramp(role, 1.0), load),
    }
}

/// In the order of `Ui::ROLES`.
type Colors = [&'static str; ROLES];

/// Shades of gray and one warm light, so that yellow and red stand out. In the palette, because the
/// same is then on every screen.
const DARK: Colors = [
    "none", "253", "245", "240", "223", "237", "223", "220", "203", "223", "223", "223", "223",
    "223", "223",
];
const LIGHT: Colors = [
    "#fafafa", "#24292f", "#656d76", "#c4cad1", "#1f5fbf", "#dbe9f9", "#1a7f37", "#9a6700",
    "#cf222e", "#0284c7", "#bf3989", "#0969da", "#a626a4", "#0e7c86", "#6f5bd0",
];
const CONTRAST: Colors = [
    "#000000", "#ffffff", "#d7d7d7", "#a8a8a8", "#00ffff", "#0000af", "#00ff00", "#ffff00",
    "#ff8787", "#87d7ff", "#ffafff", "#5fafff", "#ff87ff", "#5fffff", "#c9b0ff",
];
const CATPPUCCIN: Colors = [
    "#1e1e2e", "#cdd6f4", "#9399b2", "#45475a", "#b4befe", "#313244", "#a6e3a1", "#f9e2af",
    "#f38ba8", "#74c7ec", "#f5c2e7", "#89b4fa", "#cba6f7", "#89dceb", "#94e2d5",
];
const GRUVBOX: Colors = [
    "#282828", "#ebdbb2", "#a89984", "#504945", "#fe8019", "#3c3836", "#b8bb26", "#fabd2f",
    "#fb4934", "#83a598", "#d3869b", "#83a598", "#d3869b", "#8ec07c", "#b16286",
];
/// Numbers below 16 are what the user made of them.
const TERMINAL: Colors = [
    "none", "none", "none", "none", "6", "none", "2", "3", "1", "12", "5", "12", "13", "14", "5",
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
    /// What to change in a cell: for each role, then for each role in its other shades.
    styles: [Style; ROLES * VERSIONS],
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
        let mut styles = [Style::new(); ROLES * VERSIONS];
        for version in 0..VERSIONS {
            for role in 1..ROLES {
                let style = &mut styles[version * ROLES + role];
                let step = version.checked_sub(SHADES.len());
                let Some(color) = color(role) else {
                    *style = style.add_modifier(match version {
                        2 => Modifier::DIM,
                        _ => without_color(Color::Indexed(role as u8)),
                    });
                    continue;
                };
                // Nobody knows what the first 16 colors look like, so they stay as they are.
                let mixed = rgb(color).filter(|_| version > 0).map_or(color, |color| {
                    let [r, g, b] = match step {
                        Some(step) => deep(color, step as f64 / (STEPS - 1) as f64),
                        None => mix(color, behind, SHADES[version]),
                    };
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
                    if style.fg.is_none() {
                        flatten(cell);
                        // On a reversed line, some words would have a background of their own.
                        cell.modifier.remove(Modifier::DIM);
                    }
                    style.fg.unwrap_or(self.background)
                }
                _ => self.background,
            };
        }
    }
}

/// So much of a color in percent, and the rest of another.
fn mix(color: [u8; 3], other: [u8; 3], left: u16) -> [u8; 3] {
    [0, 1, 2].map(|index| {
        let (front, back) = (u16::from(color[index]), u16::from(other[index]));
        ((front * left + back * (100 - left)) / 100) as u8
    })
}

/// Stronger and a bit darker the lower it is, such as copper for cream. Mixed with the background
/// instead, the lower half of a graph would be gray.
fn deep(color: [u8; 3], height: f64) -> [u8; 3] {
    let (strength, light) = (3.4 - 2.4 * height, 0.72 + 0.28 * height);
    color.map(|part| ((f64::from(part) / 255.0).powf(strength) * light * 255.0).round() as u8)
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
    let spread = |[r, g, b]: [u8; 3]| r.max(g).max(b) - r.min(g).min(b);
    // The nearest of a dark green is a gray, and that of a dark blue a violet. But a graph should
    // have one color from top to bottom. What is almost gray may be gray.
    let needs_color = spread(wanted) >= 30;
    let distance = |color: [u8; 3]| -> f64 {
        let parts = color.into_iter().zip(wanted);
        let plain: f64 = parts.map(|(a, b)| f64::from(a.abs_diff(b)).powi(2)).sum();
        plain
            + if needs_color {
                other_hue(color, wanted) * 20_000.0
            } else {
                0.0
            }
    };
    let colors = (16..=255).filter_map(|index| Some((index, rgb(Color::Indexed(index))?)));
    colors
        .filter(|(_, color)| !needs_color || spread(*color) >= 40)
        .min_by(|(_, a), (_, b)| distance(*a).total_cmp(&distance(*b)))
        .map_or(Color::Indexed(16), |(index, _)| Color::Indexed(index))
}

/// 0.0 for the same hue, and 2.0 for the opposite one. Not for grays, which have none.
fn other_hue(a: [u8; 3], b: [u8; 3]) -> f64 {
    let [a, b] = [a, b].map(|color| {
        let color = color.map(f64::from);
        let gray = color.iter().sum::<f64>() / 3.0;
        color.map(|part| part - gray)
    });
    let product = |a: [f64; 3], b: [f64; 3]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
    1.0 - product(a, b) / (product(a, a) * product(b, b)).sqrt()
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
        for (role, color) in [("text", TEXT), ("selected", SELECTED), ("gpu", GPU)] {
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
        // A dark green is no gray.
        assert_eq!(nearest([69, 104, 69]), Color::Indexed(65));
        // A dark blue is no violet.
        assert_eq!(nearest([64, 112, 160]), Color::Indexed(67));
        assert_eq!(nearest([58, 99, 141]), Color::Indexed(67));
    }

    #[test]
    fn graphs_keep_their_hue_in_256_colors() {
        let shown = |theme: &str, roles: &[Color]| -> Vec<u8> {
            let mut buffer = Buffer::empty(Rect::new(0, 0, roles.len() as u16, 1));
            for (cell, role) in buffer.content.iter_mut().zip(roles) {
                cell.fg = *role;
            }
            Theme::new(theme, &BTreeMap::new(), Depth::Palette).apply(&mut buffer);
            let cells = buffer.content.iter();
            let indexes = cells.map(|cell| match cell.fg {
                Color::Indexed(index) => index,
                _ => 0,
            });
            indexes.collect()
        };
        let roles = [GOOD, WARN, BAD, DOWN, UP, CPU, MEMORY, DISK, GPU];
        assert_eq!(
            shown("catppuccin", &roles.map(faded)),
            [108, 180, 168, 74, 182, 68, 140, 74, 109]
        );
        // One light, sand where it is fainter, and gray below the edge. Only red stays red.
        let roles = [ACCENT, faded(CPU), area(CPU), area(BAD)];
        assert_eq!(shown("dark", &roles), [223, 180, 237, 52]);
    }

    #[test]
    fn a_graph_changes_its_color_with_the_height() {
        let steps = |name: &str, depth| -> Vec<Color> {
            let heights = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
            let mut buffer = Buffer::empty(Rect::new(0, 0, 6, 1));
            for (cell, height) in buffer.content.iter_mut().zip(heights) {
                cell.fg = ramp(CPU, height);
            }
            Theme::new(name, &BTreeMap::new(), depth).apply(&mut buffer);
            buffer.content.iter().map(|cell| cell.fg).collect()
        };
        for depth in [Depth::Full, Depth::Palette] {
            for name in ["dark", "light", "contrast", "catppuccin", "gruvbox"] {
                let mut steps = steps(name, depth);
                steps.dedup();
                assert!(steps.len() >= 4, "{name} {depth:?}: {steps:?}");
            }
        }
        // Each step is brighter than the one below, also in the few colors of the palette.
        let palette = steps("dark", Depth::Palette);
        assert_eq!(palette, [130, 173, 173, 179, 216, 223].map(Color::Indexed));
        let same = steps("terminal", Depth::Full);
        assert!(same.iter().all(|color| *color == same[0]));

        assert_eq!(load(CPU, 0.9, 0.95), BAD);
        assert_eq!(load(CPU, 0.8, 0.85), WARN);
        assert_eq!(load(CPU, 0.1, 0.95), ramp(CPU, 0.1 / 0.75), "only the tip");
    }

    #[test]
    fn a_cell_with_two_colors_has_no_hole_without_them() {
        let paint = |depth| {
            let mut buffer = Buffer::empty(Rect::new(0, 0, 2, 1));
            buffer[(0, 0)].set_symbol("▄").set_fg(area(CPU)).set_bg(CPU);
            buffer[(1, 0)].set_symbol("a").set_bg(SELECTED);
            Theme::new("dark", &BTreeMap::new(), depth).apply(&mut buffer);
            [0, 1].map(|x| buffer[(x, 0)].symbol().to_owned())
        };
        assert_eq!(paint(Depth::Full), ["▄", "a"]);
        assert_eq!(paint(Depth::None), ["█", "a"]);
    }

    #[test]
    fn parts_have_their_own_colors_until_they_need_a_look() {
        for name in ["light", "contrast", "catppuccin"] {
            let colors = builtin(name);
            let mut parts = [9, 10, 11, 12, 13, 14].map(|role| colors[role]).to_vec();
            parts.sort_unstable();
            parts.dedup();
            assert_eq!(parts.len(), 6, "{name}");
        }
        // This one has a single light for all of them, and nothing else is yellow or red.
        let others = [4, 9, 10, 11, 12, 13, 14].map(|role| DARK[role]);
        assert!(others.iter().all(|color| *color == DARK[4]));
        assert!(![DARK[7], DARK[8]].contains(&DARK[4]) && DARK[7] != DARK[8]);
        let colors = [0.7, 0.8, 0.95].map(|load| status(CPU, load));
        assert_eq!(colors, [CPU, WARN, BAD]);
        assert_eq!(level(0.1), TEXT);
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
