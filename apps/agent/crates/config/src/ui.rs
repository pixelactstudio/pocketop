use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde::Deserialize;

use crate::{Error, Face};

/// The terminal interface.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
    /// The program that `pocketop` opens. `default` is the one that is built in.
    pub face: String,
    pub theme: String,
    /// Colors by role, on top of the theme that `base` names.
    pub themes: BTreeMap<String, BTreeMap<String, String>>,
    pub overview: Overview,
}

/// Which panels the first screen shows, from top to bottom.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Overview {
    /// Over the full width.
    pub top: Vec<String>,
    pub left: Vec<String>,
    pub right: Vec<String>,
    /// Width of the left side in percent.
    pub split: u16,
    /// Fixed heights in lines. The other panels share the rest.
    pub heights: BTreeMap<String, u16>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            face: Face::DEFAULT.into(),
            theme: "dark".into(),
            themes: BTreeMap::new(),
            overview: Overview::default(),
        }
    }
}

impl Default for Overview {
    fn default() -> Self {
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Self {
            top: names(&["cpu"]),
            left: names(&["memory", "battery", "network"]),
            right: names(&["disks", "gpu", "temperatures"]),
            split: 50,
            heights: BTreeMap::new(),
        }
    }
}

#[derive(Deserialize)]
struct OnlyUi {
    ui: Option<Ui>,
}

impl Ui {
    pub const THEMES: &[&str] = &[
        "dark",
        "light",
        "contrast",
        "catppuccin",
        "gruvbox",
        "terminal",
    ];
    /// What a theme gives a color to.
    pub const ROLES: &[&str] = &[
        "background",
        "text",
        "dim",
        "border",
        "accent",
        "selected",
        "good",
        "warn",
        "bad",
        "down",
        "up",
    ];
    pub const PANELS: &[&str] = &[
        "cpu",
        "memory",
        "battery",
        "network",
        "disks",
        "gpu",
        "temperatures",
        "processes",
    ];

    /// The settings of the current user, or those of the system when the user has none.
    pub fn load() -> Result<Self, Error> {
        if env::var_os("POCKETOP_CONFIG").is_none()
            && let Some(path) = Self::user_file()
        {
            match fs::read_to_string(&path) {
                Ok(text) => {
                    if let Some(ui) = Self::parse(&text).map_err(|error| inside(&path, error))? {
                        return Ok(ui);
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(Error::Read(path, error)),
            }
        }
        Self::load_from(&crate::path())
    }

    /// The settings in the file of the system.
    pub fn load_from(path: &Path) -> Result<Self, Error> {
        match fs::read_to_string(path) {
            Ok(text) => {
                let ui = Self::parse(&text).map_err(|error| inside(path, error))?;
                Ok(ui.unwrap_or_default())
            }
            // It can hold secrets of the agent, so it may be closed to other users.
            Err(error)
                if [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied]
                    .contains(&error.kind()) =>
            {
                Ok(Self::default())
            }
            Err(error) => Err(Error::Read(path.to_owned(), error)),
        }
    }

    /// `config.toml` of the current user.
    pub fn user_file() -> Option<PathBuf> {
        let absolute = |name| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let directory = if cfg!(windows) {
            absolute("APPDATA")?
        } else {
            absolute("XDG_CONFIG_HOME").or_else(|| Some(env::home_dir()?.join(".config")))?
        };
        Some(directory.join("pocketop").join("config.toml"))
    }

    /// Reads only the `[ui]` section. The rest is for the agent.
    fn parse(text: &str) -> Result<Option<Self>, Error> {
        let file: OnlyUi =
            toml::from_str(text).map_err(|error| Error::Invalid(error.to_string()))?;
        let Some(ui) = file.ui else { return Ok(None) };
        let mut problems = Vec::new();
        ui.check(&mut problems);
        if problems.is_empty() {
            Ok(Some(ui))
        } else {
            Err(Error::Invalid(problems.join("\n")))
        }
    }

    /// Whether the text of a config file has a `[ui]` section.
    pub fn is_in(text: &str) -> bool {
        matches!(Self::parse(text), Ok(Some(_)))
    }

    /// The text of a config file, with this face as the one to open. The rest stays as it is.
    pub fn with_face(text: &str, name: &str) -> Result<String, Error> {
        #[derive(Deserialize)]
        struct File {
            ui: Option<Section>,
        }
        #[derive(Deserialize)]
        struct Section {
            face: Option<toml::Spanned<String>>,
        }
        let expected = Self {
            face: name.into(),
            ..Self::parse(text)?.unwrap_or_default()
        };
        let file: File = toml::from_str(text).map_err(|error| Error::Invalid(error.to_string()))?;

        let mut text = text.to_owned();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        let mut end = 0;
        let below_header = text.split_inclusive('\n').find_map(|line| {
            end += line.len();
            // Some editors of Windows begin a file with this mark.
            let code = line.trim_start_matches('\u{feff}').split('#').next()?;
            (code.trim() == "[ui]").then_some(end)
        });
        if let Some(face) = file.ui.and_then(|ui| ui.face) {
            text.replace_range(face.span(), &format!("\"{name}\""));
        } else if let Some(place) = below_header {
            text.insert_str(place, &format!("face = \"{name}\"\n"));
        } else {
            let gap = if text.is_empty() { "" } else { "\n" };
            text.push_str(&format!("{gap}[ui]\nface = \"{name}\"\n"));
        }
        // TOML has more ways to write a section than the ones above.
        match Self::parse(&text) {
            Ok(Some(ui)) if ui == expected => Ok(text),
            _ => Err(Error::Invalid(format!(
                "the section ui is written in a way that only you can change. Put this into it: \
                 face = \"{name}\""
            ))),
        }
    }

    pub(crate) fn check(&self, problems: &mut Vec<String>) {
        if !Face::is_name(&self.face) {
            problems.push(format!(
                "ui.face: `{}` is no name of a face. `pocketop face list` shows them",
                self.face
            ));
        }
        if !Self::THEMES.contains(&&*self.theme) && !self.themes.contains_key(&self.theme) {
            let known: Vec<&str> = Self::THEMES
                .iter()
                .copied()
                .chain(self.themes.keys().map(String::as_str))
                .collect();
            problems.push(format!(
                "ui.theme: there is no theme `{}`. Themes: {}",
                self.theme,
                known.join(", ")
            ));
        }
        for (name, colors) in &self.themes {
            let place = format!("ui.themes.{name}");
            if Self::THEMES.contains(&&**name) {
                problems.push(format!("{place}: this name is taken, choose another one"));
            }
            for (role, color) in colors {
                if role == "base" {
                    if !Self::THEMES.contains(&&**color) {
                        problems.push(format!(
                            "{place}.base: there is no theme `{color}`. Themes: {}",
                            Self::THEMES.join(", ")
                        ));
                    }
                } else if !Self::ROLES.contains(&&**role) {
                    problems.push(format!(
                        "{place}: there is no color `{role}`. Colors: base, {}",
                        Self::ROLES.join(", ")
                    ));
                } else if !is_color(color) {
                    problems.push(format!(
                        "{place}.{role}: `{color}` is no color such as `#ff8800`, `208` or `none`"
                    ));
                }
            }
        }
        self.overview.check(problems);
    }
}

impl Overview {
    fn check(&self, problems: &mut Vec<String>) {
        let mut seen = Vec::new();
        for (side, panels) in [
            ("top", &self.top),
            ("left", &self.left),
            ("right", &self.right),
        ] {
            for panel in panels {
                if !Ui::PANELS.contains(&&**panel) {
                    problems.push(format!(
                        "ui.overview.{side}: there is no panel `{panel}`. Panels: {}",
                        Ui::PANELS.join(", ")
                    ));
                } else if seen.contains(&panel) {
                    problems.push(format!("ui.overview.{side}: `{panel}` is there twice"));
                }
                seen.push(panel);
            }
        }
        if seen.is_empty() {
            problems.push("ui.overview needs at least one panel".into());
        }
        if !(20..=80).contains(&self.split) {
            problems.push("ui.overview.split must be between 20 and 80".into());
        }
        for (panel, height) in &self.heights {
            if !Ui::PANELS.contains(&&**panel) {
                problems.push(format!(
                    "ui.overview.heights: there is no panel `{panel}`. Panels: {}",
                    Ui::PANELS.join(", ")
                ));
            } else if !(3..=100).contains(height) {
                problems.push(format!(
                    "ui.overview.heights.{panel} must be between 3 and 100"
                ));
            }
        }
    }
}

/// Several files can have this section, so say which one is wrong.
fn inside(path: &Path, error: Error) -> Error {
    match error {
        Error::Invalid(text) => Error::Invalid(format!("{}:\n{text}", path.display())),
        other => other,
    }
}

/// `#rrggbb`, a number of the 256-color palette, or `none` for what the terminal uses.
fn is_color(text: &str) -> bool {
    match text.strip_prefix('#') {
        Some(hex) => hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()),
        None => text == "none" || text.parse::<u8>().is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    #[test]
    fn wrong_names_are_named_with_the_right_ones() {
        for (text, expected) in [
            ("face = \"../mine\"", "`../mine` is no name of a face"),
            ("theme = \"drak\"", "no theme `drak`. Themes: dark, light"),
            ("themes.my.base = \"drak\"", "ui.themes.my.base"),
            ("themes.my.acent = \"1\"", "no color `acent`. Colors: base"),
            ("themes.my.text = \"#12\"", "`#12` is no color such as"),
            ("themes.my.text = \"256\"", "`256` is no color"),
            ("themes.dark.text = \"1\"", "ui.themes.dark"),
            ("overview.left = [\"cpus\"]", "no panel `cpus`. Panels: cpu"),
            ("overview.left = [\"cpu\"]", "`cpu` is there twice"),
            ("overview.split = 90", "ui.overview.split"),
            ("overview.heights.cpu = 1", "ui.overview.heights.cpu"),
            ("overview.heights.cpus = 9", "no panel `cpus`"),
            ("overview = { top = [], left = [], right = [] }", "at least"),
            ("teme = \"dark\"", "teme"),
        ] {
            let text = format!("[ui]\n{text}");
            for error in [
                Config::parse(&text).unwrap_err(),
                Ui::parse(&text).unwrap_err(),
            ] {
                let error = error.to_string();
                assert!(error.contains(expected), "{text}: {error}");
            }
        }
    }

    #[test]
    fn own_themes_and_layouts_work() {
        let ui = Ui::parse(
            "[ui]\ntheme = \"my\"\n[ui.themes.my]\nbase = \"light\"\naccent = \"#ff8800\"\n\
             text = \"16\"\nbackground = \"none\"\n[ui.overview]\nright = [\"processes\"]",
        )
        .unwrap()
        .unwrap();
        assert_eq!(ui.themes["my"]["accent"], "#ff8800");
        assert_eq!(ui.overview.right, ["processes"]);
        assert_eq!(ui.overview.top, ["cpu"], "the rest keeps its default");
    }

    #[test]
    fn a_face_is_put_into_the_file_that_is_there() {
        for (before, after) in [
            ("", "[ui]\nface = \"new\"\n"),
            ("[history]", "[history]\n\n[ui]\nface = \"new\"\n"),
            (
                "[ui] # mine\r\ntheme = \"light\"\r\n[history]\r\n",
                "[ui] # mine\r\nface = \"new\"\ntheme = \"light\"\r\n[history]\r\n",
            ),
            (
                "[ui]\n# face = \"a\"\nface = 'old' # best\n[ui.overview]\nsplit = 40\n",
                "[ui]\n# face = \"a\"\nface = \"new\" # best\n[ui.overview]\nsplit = 40\n",
            ),
            (
                "[ui.overview]\nsplit = 40\n",
                "[ui.overview]\nsplit = 40\n\n[ui]\nface = \"new\"\n",
            ),
            ("ui.face = \"old\"\n", "ui.face = \"new\"\n"),
            (
                "\u{feff}[ui]\ntheme = \"light\"\n",
                "\u{feff}[ui]\nface = \"new\"\ntheme = \"light\"\n",
            ),
        ] {
            assert_eq!(Ui::with_face(before, "new").unwrap(), after, "{before}");
        }
        for text in [
            "ui = { theme = \"light\" }",
            "ui.theme = \"light\"",
            "[ui.overview]\n[history]\nraw = \"\"\"\n[ui]\n\"\"\"",
            "[ui",
        ] {
            assert!(Ui::with_face(text, "new").is_err(), "{text}");
        }
    }

    #[test]
    fn mistakes_in_other_sections_do_not_matter_here() {
        assert_eq!(Ui::parse("[sampling]\nlive = 7").unwrap(), None);
        assert!(Ui::parse("[ui").is_err());
    }
}
