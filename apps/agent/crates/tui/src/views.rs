//! Views that the user saved from within the program. They are not in the config file, because
//! that one belongs to the user.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde::{Deserialize, Serialize};

use crate::app::Screen;
use crate::table::Table;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub name: String,
    pub tab: String,
    #[serde(default)]
    pub filter: String,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub descending: bool,
    #[serde(default)]
    pub tree: bool,
    /// Nothing for those that fit best.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

impl View {
    pub fn new(name: &str, screen: Screen, table: Option<&Table>) -> Self {
        let column = |table: &Table, index: usize| table.columns[index].name.to_owned();
        Self {
            name: name.to_owned(),
            tab: screen.title().to_owned(),
            filter: table.map_or(String::new(), |table| table.filter.clone()),
            sort: table.map_or(String::new(), |table| column(table, table.sort)),
            descending: table.is_some_and(|table| table.descending),
            tree: table.is_some_and(|table| table.tree),
            columns: table.and_then(|table| {
                let chosen = table.chosen.as_ref()?.iter();
                Some(chosen.map(|index| column(table, *index)).collect())
            }),
        }
    }

    /// Names that no longer exist are left out.
    pub fn apply(&self, table: &mut Table) {
        table.filter.clone_from(&self.filter);
        table.sort_by_name(&self.sort);
        table.descending = self.descending;
        table.tree = self.tree;
        let columns = self.columns.as_ref().map(|columns| {
            let known = columns.iter().filter_map(|name| table.column(name));
            known.collect::<Vec<_>>()
        });
        table.chosen = columns.filter(|columns| !columns.is_empty());
        table.selected = None;
        table.offset = 0;
    }
}

/// `views.json` in the state directory of the user.
pub fn path() -> Option<PathBuf> {
    Some(state_directory()?.join("views.json"))
}

/// Where this user has what the program remembers.
pub fn state_directory() -> Option<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    Some(if let Some(path) = env::var_os("POCKETOP_STATE") {
        path.into()
    } else if cfg!(windows) {
        absolute("LOCALAPPDATA")?.join("pocketop")
    } else {
        absolute("XDG_STATE_HOME")
            .or_else(|| Some(env::home_dir()?.join(".local").join("state")))?
            .join("pocketop")
    })
}

pub fn load(path: &Path) -> Result<Vec<View>, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|error| format!("{} is damaged: {error}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// Changes the file and returns what is in it now. Reads it first, because another window can
/// have saved a view, and never replaces a file that it cannot read.
pub fn change(path: &Path, change: impl FnOnce(&mut Vec<View>)) -> Result<Vec<View>, String> {
    let mut views = load(path)?;
    change(&mut views);
    let write = || -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap_or(path))?;
        // A full disk must not leave half a file behind.
        let new = path.with_extension(format!("{}.new", std::process::id()));
        fs::write(&new, serde_json::to_string_pretty(&views)?)?;
        fs::rename(&new, path)
    };
    write().map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(views)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketop_core::Process;

    fn file(name: &str) -> PathBuf {
        let directory =
            env::temp_dir().join(format!("pocketop-views-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        directory.join("deeper").join("views.json")
    }

    #[test]
    fn a_view_brings_back_the_table_as_it_was() {
        let mut table = Table::new::<Process>("MEM");
        table.descending = false;
        table.tree = true;
        table.filter = "nginx".into();
        table.chosen = Some(vec![5, 0]);
        let view = View::new("web", Screen::Processes, Some(&table));

        let path = file("round-trip");
        change(&path, |views| views.push(view.clone())).unwrap();
        let views = load(&path).unwrap();
        assert_eq!(views, [view]);

        let mut other = Table::new::<Process>("CPU%");
        views[0].apply(&mut other);
        assert_eq!((other.sort, other.descending), (table.sort, false));
        assert_eq!((other.filter.as_str(), other.tree), ("nginx", true));
        assert_eq!(other.chosen, table.chosen);
        fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn a_damaged_file_is_never_replaced() {
        let path = file("damaged");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "[{\"name\":").unwrap();
        let error = change(&path, Vec::clear).unwrap_err();
        assert!(error.contains("views.json is damaged"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "[{\"name\":");
        fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn columns_from_another_version_are_skipped() {
        let view: View = serde_json::from_str(
            r#"{"name": "old", "tab": "Processes", "sort": "GONE", "columns": ["GONE"]}"#,
        )
        .unwrap();
        let mut table = Table::new::<Process>("CPU%");
        let sort = table.sort;
        view.apply(&mut table);
        assert_eq!((table.sort, table.chosen), (sort, None));
    }
}
