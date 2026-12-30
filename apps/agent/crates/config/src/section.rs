//! The sections that the programs of a user read for themselves, `[ui]` and `[web]`. Each user can
//! have their own, which then replaces the one of the system.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde::de::DeserializeOwned;

use crate::{Error, Ui};

/// Reads one section from the text of a config file. Nothing if it is not there.
type Parse<T> = fn(&str) -> Result<Option<T>, Error>;

/// The section of the current user, or that of the system when the user has none.
pub fn load<T: Default>(parse: Parse<T>) -> Result<T, Error> {
    let own: Option<PathBuf> = env::var_os("POCKETOP_CONFIG")
        .is_none()
        .then(Ui::user_file)
        .flatten();
    first(own.as_deref(), &crate::path(), parse)
}

pub fn first<T: Default>(own: Option<&Path>, system: &Path, parse: Parse<T>) -> Result<T, Error> {
    if let Some(path) = own {
        match fs::read_to_string(path) {
            Ok(text) => {
                if let Some(section) = parse(&text).map_err(|error| inside(path, error))? {
                    return Ok(section);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::Read(path.to_owned(), error)),
        }
    }
    load_from(system, parse)
}

/// The section in the file of the system.
pub fn load_from<T: Default>(path: &Path, parse: Parse<T>) -> Result<T, Error> {
    match fs::read_to_string(path) {
        Ok(text) => {
            let section = parse(&text).map_err(|error| inside(path, error))?;
            Ok(section.unwrap_or_default())
        }
        // It can hold secrets of the agent, so it may be closed to other users.
        Err(error)
            if [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied]
                .contains(&error.kind()) =>
        {
            Ok(T::default())
        }
        Err(error) => Err(Error::Read(path.to_owned(), error)),
    }
}

/// Reads only one section. The rest is for others. `File` has that section alone.
pub fn parse<File: DeserializeOwned, T>(
    text: &str,
    section: fn(File) -> Option<T>,
    check: fn(&T, &mut Vec<String>),
) -> Result<Option<T>, Error> {
    let file: File = toml::from_str(text).map_err(|error| Error::Invalid(error.to_string()))?;
    let Some(section) = section(file) else {
        return Ok(None);
    };
    let mut problems = Vec::new();
    check(&section, &mut problems);
    if problems.is_empty() {
        Ok(Some(section))
    } else {
        Err(Error::Invalid(problems.join("\n")))
    }
}

/// Several files can have these sections, so say which one is wrong.
fn inside(path: &Path, error: Error) -> Error {
    match error {
        Error::Invalid(text) => Error::Invalid(format!("{}:\n{text}", path.display())),
        other => other,
    }
}
