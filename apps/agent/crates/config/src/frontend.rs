//! Programs that take the place of the terminal interface. Each is a folder with a `frontend.toml`
//! that says how to start it.

use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Deserialize;

use crate::{Error, Ui};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontend {
    pub name: String,
    pub directory: PathBuf,
    pub manifest: Manifest,
}

/// `frontend.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The version of the messages it was made for.
    pub api: u32,
    /// Program and arguments. The program is a file in the folder, or one that the system finds.
    pub run: Vec<String>,
    /// For the list.
    #[serde(default)]
    pub description: String,
}

impl Frontend {
    /// The name of the one that is built in.
    pub const DEFAULT: &str = "default";
    pub const FILE: &str = "frontend.toml";

    /// Where the folders of the current user are.
    pub fn home() -> Option<PathBuf> {
        Some(Ui::user_file()?.with_file_name("frontends"))
    }

    /// Whether it can be the name of a folder, and nothing else such as a path.
    pub fn is_name(name: &str) -> bool {
        let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
        !name.is_empty() && name.len() <= 64 && name.bytes().all(allowed)
    }

    pub fn load(name: &str) -> Result<Self, Error> {
        let home = Self::home().ok_or_else(|| {
            Error::Invalid("this user has no home directory to look for frontends in".into())
        })?;
        Self::load_from(&home, name)
    }

    fn load_from(home: &Path, name: &str) -> Result<Self, Error> {
        if !Self::is_name(name) {
            return Err(Error::Invalid(format!("`{name}` is no name of a frontend")));
        }
        let directory = home.join(name);
        let file = directory.join(Self::FILE);
        let text = fs::read_to_string(&file).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => Error::Invalid(format!(
                "there is no frontend `{name}`, because there is no {}",
                file.display()
            )),
            _ => Error::Read(file.clone(), error),
        })?;
        let manifest: Manifest = toml::from_str(&text)
            .map_err(|error| Error::Invalid(format!("{}:\n{error}", file.display())))?;
        if manifest.run.first().is_none_or(String::is_empty) {
            return Err(Error::Invalid(format!(
                "{}: run needs a program, such as run = [\"node\", \"main.ts\"]",
                file.display()
            )));
        }
        Ok(Self {
            name: name.into(),
            directory,
            manifest,
        })
    }

    /// All folders by name, with the ones that have a mistake.
    pub fn list() -> Vec<(String, Result<Self, Error>)> {
        let folders = Self::home().and_then(|home| fs::read_dir(home).ok());
        let mut names: Vec<String> = folders
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| Self::is_name(name))
            .collect();
        names.sort_unstable();
        let load = |name: String| {
            let frontend = Self::load(&name);
            (name, frontend)
        };
        names.into_iter().map(load).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_read_and_mistakes_are_named() {
        let home = std::env::temp_dir().join(format!("pocketop-frontends-{}", std::process::id()));
        let write = |name: &str, text: &str| {
            fs::create_dir_all(home.join(name)).unwrap();
            fs::write(home.join(name).join(Frontend::FILE), text).unwrap();
        };
        write("good", "api = 1\nrun = [\"node\", \"main.ts\"]");
        write("empty", "api = 1\nrun = []");
        write("typo", "api = 1\nrunn = [\"a\"]");

        let good = Frontend::load_from(&home, "good").unwrap();
        assert_eq!(good.manifest.run, ["node", "main.ts"]);
        assert_eq!(good.directory, home.join("good"));
        for (name, expected) in [
            ("empty", "run needs a program"),
            ("typo", "runn"),
            ("missing", "there is no frontend `missing`"),
            ("../good", "is no name"),
            ("", "is no name"),
        ] {
            let error = Frontend::load_from(&home, name).unwrap_err().to_string();
            assert!(error.contains(expected), "{name}: {error}");
        }
        fs::remove_dir_all(home).unwrap();
    }
}
