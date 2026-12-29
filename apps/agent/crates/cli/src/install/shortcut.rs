//! `pkt`, the short name of `pocketop`: a link to it, so that it works in every shell and with sudo.
//! Another program with this name always goes first.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const NAMES: &[&str] = if cfg!(windows) {
    &["pkt.exe", "pkt.com", "pkt.cmd", "pkt.bat", "pkt.ps1"]
} else {
    &["pkt"]
};

/// Makes the link and says so. It is a convenience, so a failure stops nothing.
pub fn add(link: &Path, program: &Path) {
    let search_path = env::var_os("PATH").unwrap_or_default();
    match create(link, program, &search_path) {
        Ok(None) => println!("`pkt` is short for `pocketop`."),
        Ok(Some(other)) => println!(
            "There is another `pkt` already, {}, so only `pocketop` works.",
            other.display()
        ),
        Err(error) => println!("Could not make the short name {}: {error}", link.display()),
    }
}

/// Only removes a link to this program.
#[cfg(any(unix, test))]
pub fn remove(link: &Path) -> io::Result<()> {
    if is_link(link) {
        println!("remove {}", link.display());
        fs::remove_file(link)?;
    }
    Ok(())
}

/// Returns the other program with this name, if there is one.
fn create(link: &Path, program: &Path, search_path: &OsStr) -> io::Result<Option<PathBuf>> {
    let found = env::split_paths(search_path)
        .flat_map(|folder| NAMES.iter().map(move |name| folder.join(name)));
    let other = std::iter::once(link.to_owned())
        .chain(found)
        .find(|path| fs::symlink_metadata(path).is_ok_and(|file| !file.is_dir()) && !is_ours(path));
    if other.is_some() {
        // One that came after ours must not be hidden by it.
        if is_link(link) {
            fs::remove_file(link)?;
        }
        return Ok(other);
    }
    if fs::read_link(link).is_ok_and(|target| target == program) {
        return Ok(None);
    }
    // From the install script, before a package took over.
    if is_link(link) {
        fs::remove_file(link)?;
    }
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(program, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(program, link);
    match made {
        // It leads to this program in another way, such as the one of Homebrew.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && is_ours(link) => Ok(None),
        made => made.map(|()| None),
    }
}

/// Whether it leads to a Pocketop, also one from a package manager.
fn is_ours(path: &Path) -> bool {
    is_link(path)
        || fs::canonicalize(path).is_ok_and(|program| is_pocketop(&program))
        // Scoop has a program that reads from this file what to start.
        || fs::read_to_string(path.with_extension("shim"))
            .is_ok_and(|text| text.contains("pocketop.exe"))
}

/// Whether it is a link as [`create`] makes it. The program may be gone already.
fn is_link(path: &Path) -> bool {
    fs::read_link(path).is_ok_and(|program| is_pocketop(&program))
}

fn is_pocketop(program: &Path) -> bool {
    program.file_stem() == Some(OsStr::new("pocketop"))
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn never_takes_the_name_from_another_program() {
        let root = env::temp_dir().join(format!("pocketop-shortcut-{}", std::process::id()));
        let (own, system) = (root.join("local"), root.join("system"));
        fs::create_dir_all(&own).unwrap();
        fs::create_dir_all(&system).unwrap();
        let (link, other) = (own.join("pkt"), system.join("pkt"));
        let (program, packaged) = (own.join("pocketop"), system.join("pocketop"));
        let path = env::join_paths([&own, &system]).unwrap();
        let create = |program| create(&link, program, &path).unwrap();

        // The second time is an upgrade, and the third one a package after the install script.
        for program in [&program, &program, &packaged] {
            assert_eq!(create(program), None);
            assert_eq!(fs::read_link(&link).unwrap(), *program);
        }

        // Pocketop from a package manager is no other program.
        fs::write(&packaged, "").unwrap();
        symlink(&packaged, &other).unwrap();
        assert_eq!(create(&program), None);
        fs::remove_file(&other).unwrap();

        fs::write(&other, "theirs").unwrap();
        assert_eq!(create(&program), Some(other.clone()));
        assert!(fs::symlink_metadata(&link).is_err(), "it would hide theirs");
        fs::remove_file(&other).unwrap();

        fs::write(&link, "theirs").unwrap();
        assert_eq!(create(&program), Some(link.clone()));
        remove(&link).unwrap();
        assert_eq!(fs::read_to_string(&link).unwrap(), "theirs");
        fs::remove_file(&link).unwrap();

        assert_eq!(create(&program), None);
        remove(&link).unwrap();
        remove(&link).unwrap();
        assert!(fs::symlink_metadata(&link).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
