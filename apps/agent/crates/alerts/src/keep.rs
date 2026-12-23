//! Small files that keep something over a restart.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use pocketop_core::log;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub struct Keep {
    path: PathBuf,
    /// What the file contains, so it is only written when something changed.
    written: String,
    failing: bool,
}

impl Keep {
    /// Reads the file. A damaged one counts as empty, because alerts must work without it.
    pub fn open<T: DeserializeOwned + Default>(path: PathBuf) -> (Self, T) {
        let show = path.display();
        let written = fs::read_to_string(&path).unwrap_or_else(|error| {
            if error.kind() != io::ErrorKind::NotFound {
                log(&format!("Cannot read {show}: {error}"));
            }
            String::new()
        });
        let value = if written.is_empty() {
            T::default()
        } else {
            serde_json::from_str(&written).unwrap_or_else(|error| {
                log(&format!("Ignoring {show}, it is damaged: {error}"));
                T::default()
            })
        };
        let keep = Self {
            path,
            written,
            failing: false,
        };
        (keep, value)
    }

    /// Writes a list, if it changed. When that fails, such as on a full disk, it tries again the
    /// next time.
    pub fn save<T: Serialize>(&mut self, list: &[T]) {
        let Ok(text) = serde_json::to_string(list) else {
            return;
        };
        if text == self.written || (list.is_empty() && self.written.is_empty()) {
            return;
        }
        match write(&self.path, &text) {
            Ok(()) => {
                self.written = text;
                self.failing = false;
            }
            Err(error) => {
                if !self.failing {
                    log(&format!("Cannot write {}: {error}", self.path.display()));
                }
                self.failing = true;
            }
        }
    }
}

/// Replaces a file in one step, so a crash or a full disk leaves the old one. Only the current
/// user can read it. On Windows that comes from the directory.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    let new = path.with_extension("new");
    let _ = fs::remove_file(&new);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let write = |mut file: File| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    };
    options
        .open(&new)
        .and_then(write)
        .and_then(|()| fs::rename(&new, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
}
