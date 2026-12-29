use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde::Deserialize;

use crate::values::set;
use crate::{Error, Face, Period};

/// The terminal interface.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
    /// The program that `pocketop` opens. `default` is the one that is built in.
    pub face: String,
    pub theme: String,
    /// Colors by role, on top of the theme that `base` names.
    pub themes: BTreeMap<String, BTreeMap<String, String>>,
    /// How often the lists of processes change. They show the average of that time.
    pub every: Period,
    pub overview: Overview,
}

/// Which panels the first screen shows, from top to bottom.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "WrittenOverview")]
pub struct Overview {
    /// Over the full width.
    pub top: Vec<String>,
    /// Next to each other, in boxes of the same size.
    pub row: Vec<String>,
    pub left: Vec<String>,
    pub right: Vec<String>,
    /// Over the full width, below all others.
    pub bottom: Vec<String>,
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
            every: Period::seconds(3),
            overview: Overview::default(),
        }
    }
}

impl Default for Overview {
    fn default() -> Self {
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Self {
            top: names(&["cpu"]),
            row: names(&["memory", "disks", "network", "hardware"]),
            left: Vec::new(),
            right: Vec::new(),
            bottom: names(&["processes"]),
            split: 50,
            heights: BTreeMap::new(),
        }
    }
}

/// What the file says about the overview, where a part can be missing.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct WrittenOverview {
    top: Option<Vec<String>>,
    row: Option<Vec<String>>,
    left: Option<Vec<String>>,
    right: Option<Vec<String>>,
    bottom: Option<Vec<String>>,
    split: Option<u16>,
    heights: BTreeMap<String, u16>,
}

impl From<WrittenOverview> for Overview {
    fn from(written: WrittenOverview) -> Self {
        let mut default = Self::default();
        // Files from when there were only a top and two sides keep what they had then.
        let is_old = written.top.is_some() || written.left.is_some() || written.right.is_some();
        if is_old && written.row.is_none() && written.bottom.is_none() {
            let names = |names: [&str; 3]| names.map(str::to_owned).into();
            default.row.clear();
            default.bottom.clear();
            default.left = names(["memory", "battery", "network"]);
            default.right = names(["disks", "gpu", "temperatures"]);
        }
        Self {
            top: written.top.unwrap_or(default.top),
            row: written.row.unwrap_or(default.row),
            left: written.left.unwrap_or(default.left),
            right: written.right.unwrap_or(default.right),
            bottom: written.bottom.unwrap_or(default.bottom),
            split: written.split.unwrap_or(default.split),
            heights: written.heights,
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
        "cpu",
        "memory",
        "disk",
        "gpu",
    ];
    pub const PANELS: &[&str] = &[
        "cpu",
        "memory",
        "battery",
        "network",
        "disks",
        "gpu",
        "temperatures",
        "hardware",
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
        let expected = Self {
            face: name.into(),
            ..Self::parse(text)?.unwrap_or_default()
        };
        let text = set(text, "ui", "face", &format!("\"{name}\""))?;
        // TOML has more ways to write a section than `set` knows.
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
        if !(1_000..=60_000).contains(&self.every.millis()) {
            problems.push("ui.every must be between 1s and 60s".into());
        }
        self.overview.check(problems);
    }
}

impl Overview {
    fn check(&self, problems: &mut Vec<String>) {
        let mut seen = Vec::new();
        for (side, panels) in [
            ("top", &self.top),
            ("row", &self.row),
            ("left", &self.left),
            ("right", &self.right),
            ("bottom", &self.bottom),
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
            ("every = \"0s\"", "ui.every must be between"),
            ("every = \"2m\"", "ui.every must be between"),
            ("overview.heights.cpu = 1", "ui.overview.heights.cpu"),
            ("overview.heights.cpus = 9", "no panel `cpus`"),
            ("overview = { top = [], row = [], bottom = [] }", "at least"),
            ("overview.bottom = [\"cpu\"]", "`cpu` is there twice"),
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
        assert_eq!(ui.overview.left, ["memory", "battery", "network"]);
        assert!(
            ui.overview.row.is_empty(),
            "a file from before stays as it was"
        );
        let ui = Ui::parse("[ui.overview]\nrow = [\"memory\", \"gpu\"]")
            .unwrap()
            .unwrap();
        assert_eq!(ui.overview.row, ["memory", "gpu"]);
        assert_eq!(ui.overview.bottom, ["processes"]);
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
