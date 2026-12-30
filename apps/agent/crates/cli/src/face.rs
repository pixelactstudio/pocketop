//! Faces: programs that take the place of the terminal interface.

use std::env::{self, consts::EXE_SUFFIX};
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use pocketop_config::{Face, Ui};
use pocketop_core::protocol::{Request, VERSION};

use crate::release::{self, Release};
use crate::{Result, client, install};

/// What `pocketop face new` writes.
const STARTER: [(&str, &str, &str); 3] = [
    (
        Face::FILE,
        include_str!("../starter/face.toml"),
        "how to start it",
    ),
    (
        "main.ts",
        include_str!("../starter/main.ts"),
        "the face. Change anything",
    ),
    (
        "protocol.d.ts",
        include_str!("../starter/protocol.d.ts"),
        "all data and requests, for your editor",
    ),
];

/// The folders in `apps/faces`, with a few words that fit into a line of a list.
pub const READY_MADE: [(&str, &str); 10] = [
    (
        "blocks",
        "a map of your memory, where every program is a block",
    ),
    ("columns", "one table, with a column for each resource"),
    (
        "headline",
        "the processor on a large graph, the rest in cards",
    ),
    ("panels", "clear panels, with your programs in color"),
    (
        "split",
        "the computer on one side, your programs on the other",
    ),
    (
        "spotlight",
        "a list, and what you pick in it is shown very large",
    ),
    ("tiles", "a home screen of tiles that open into pages"),
    (
        "timeline",
        "everything on one time axis, to see what caused a peak",
    ),
    ("traces", "every part of the computer as a fine line"),
    ("tracks", "wide tracks over time, like in a video editor"),
];

/// The one to open: the one asked for, or the one in the config file.
pub fn open(asked: Option<String>) -> Result {
    if let Some(name) = asked {
        return if name == Face::DEFAULT {
            Ok(pocketop_tui::run(None)?)
        } else {
            start(&name)
        };
    }
    // The interface shows a mistake in the config file itself.
    let name = Ui::load().map_or_else(|_| Face::DEFAULT.into(), |ui| ui.face);
    let problem = if name == Face::DEFAULT {
        None
    } else {
        match start(&name) {
            Ok(()) => return Ok(()),
            // A broken face is no reason to show nothing.
            Err(error) => Some(error.to_string()),
        }
    };
    Ok(pocketop_tui::run(problem)?)
}

/// One that this version can open.
fn load(name: &str) -> Result<Face> {
    if Face::is_name(name) && Face::home().is_some_and(|home| !home.join(name).exists()) {
        return Err(format!(
            "there is no face `{name}`. If it is a ready-made one, get it with \
             `pocketop face install {name}`"
        )
        .into());
    }
    let face = Face::load(name)?;
    check_version(&face)?;
    Ok(face)
}

fn check_version(face: &Face) -> Result {
    let api = face.manifest.api;
    if api != VERSION {
        let old = if api > VERSION {
            "Pocketop"
        } else {
            "the face"
        };
        return Err(format!(
            "`{}` is made for version {api} of the data, but this Pocketop has version \
             {VERSION}. Update {old}",
            face.name
        )
        .into());
    }
    Ok(())
}

/// Becomes the face. Returns when that fails, or when a window of its own had the face.
fn start(name: &str) -> Result {
    let face = load(name)?;
    #[cfg(unix)]
    refuse_foreign_code(&face)?;
    #[cfg(windows)]
    if pocketop_ipc::is_raised() {
        return crate::unraised::open(name);
    }

    let (program, arguments) = face
        .manifest
        .run
        .split_first()
        .ok_or("run needs a program")?;
    let own = [program.clone(), format!("{program}{EXE_SUFFIX}")]
        .map(|file| face.directory.join(file))
        .into_iter()
        .find(|file| file.is_file());
    let mut command = Command::new(own.unwrap_or_else(|| PathBuf::from(program)));
    command
        .args(arguments)
        .current_dir(&face.directory)
        .env("POCKETOP", env::current_exe()?);
    // Only the names of the ready-made ones, because others can say something about their author.
    let known = pocketop_telemetry::FACES.contains(&name);
    let what = vec![format!("face {}", if known { name } else { "own" })];
    pocketop_ipc::tell(Request::Used { what });
    let failed = |error| format!("cannot start `{program}` for the face `{name}`: {error}");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(failed(command.exec()).into())
    }
    #[cfg(not(unix))]
    {
        let code = command.status().map_err(failed)?.code().unwrap_or(1);
        // Windows could not load it, or ended it. Nothing else tells the user.
        const CONTROL_C: u32 = 0xC000_013A;
        if (0xC000_0000..0xD000_0000).contains(&(code as u32)) && code as u32 != CONTROL_C {
            return Err(format!(
                "`{program}` for the face `{name}` does not run here, or has crashed: Windows says \
                 {code:#X}. `pocketop face install {name}` gets a ready-made one again"
            )
            .into());
        }
        std::process::exit(code)
    }
}

/// `sudo` can keep the home directory of the user. Then anything that can write there would get to
/// run as root. So nobody but root may be able to change the folder, or put another one in its place.
#[cfg(unix)]
fn refuse_foreign_code(face: &Face) -> Result {
    // SAFETY: geteuid cannot fail and touches no memory.
    if unsafe { libc::geteuid() } != 0 {
        return Ok(());
    }
    let directory = face.directory.canonicalize()?;
    for path in directory.ancestors().skip(1) {
        only_root_changes(path)?;
    }
    let mut waiting = vec![directory];
    while let Some(path) = waiting.pop() {
        if only_root_changes(&path)?.is_dir() {
            for entry in fs::read_dir(&path)? {
                waiting.push(entry?.path());
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn only_root_changes(path: &Path) -> Result<fs::Metadata> {
    use std::os::unix::fs::MetadataExt;

    // A link says nothing about where it leads, and its mode always allows everything.
    let found = fs::symlink_metadata(path)?;
    if found.uid() != 0 || found.mode() & 0o022 != 0 {
        return Err(format!(
            "someone else than root can change {}, so root does not run it",
            path.display()
        )
        .into());
    }
    Ok(found)
}

pub fn list() -> Result {
    let used = Ui::load().map_or_else(|_| Face::DEFAULT.into(), |ui| ui.face);
    let row = |name: &str, about: String| {
        let mark = if name == used { "*" } else { "" };
        [mark.to_owned(), name.to_owned(), about]
    };
    let mut rows = vec![row(Face::DEFAULT, "The one that is built in".into())];
    rows.extend(Face::list().into_iter().map(|(name, face)| {
        let about = match face {
            Ok(face) => client::clean(&face.manifest.description),
            Err(error) => format!("Cannot be used: {}", error.to_string().replace('\n', " ")),
        };
        row(&name, about)
    }));
    print!("{}", client::table(&rows));
    if let Some(home) = Face::home() {
        println!("\nThey are in {}.", home.display());
    }
    Ok(())
}

/// Writes it into the config file, where `Ui::load` looks first.
pub fn choose(name: &str) -> Result {
    if name != Face::DEFAULT {
        load(name)?;
    }
    let file = match env::var_os("POCKETOP_CONFIG") {
        Some(file) => file.into(),
        None => Ui::user_file().ok_or("this user has no home directory")?,
    };
    let text = match fs::read_to_string(&file) {
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        text => text.map_err(|error| format!("cannot read {}: {error}", file.display()))?,
    };
    let is_new = !Ui::is_in(&text);
    let text =
        Ui::with_face(&text, name).map_err(|error| format!("{}:\n{error}", file.display()))?;
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)?;
    }
    write(&file, &text).map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    println!(
        "`pocketop` opens {} from now on. That is in {}.",
        if name == Face::DEFAULT {
            "the built-in interface"
        } else {
            name
        },
        file.display()
    );
    let system = pocketop_config::path();
    if is_new && system != file && Ui::load_from(&system).is_ok_and(|ui| ui != Ui::default()) {
        println!(
            "This file now has a section [ui], so the one in {} does not count for you any more. \
             Copy what you want to keep.",
            system.display()
        );
    }
    Ok(())
}

/// In one step, so that a full disk leaves the old file. A link stays, because it can lead to a
/// folder with the settings of all programs.
pub fn write(file: &Path, text: &str) -> io::Result<()> {
    let file = match file.canonicalize() {
        Err(error) if error.kind() == ErrorKind::NotFound => file.to_owned(),
        file => file?,
    };
    let new = file.with_extension("new");
    let _ = fs::remove_file(&new);
    let mut content = fs::File::create_new(&new)?;
    let written = (|| {
        if let Ok(old) = fs::metadata(&file) {
            // Before the text is in it, which can hold passwords.
            content.set_permissions(old.permissions())?;
            // For `sudo` with the home directory of the user. Others may not and need not do it.
            #[cfg(unix)]
            {
                use std::os::unix::fs::{MetadataExt, fchown};
                let _ = fchown(&content, Some(old.uid()), Some(old.gid()));
            }
        }
        content.write_all(text.as_bytes())?;
        content.sync_all()?;
        fs::rename(&new, &file)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    written
}

/// The files of a ready-made one, and no others. Anything else can be the work of the user.
fn is_ready_made(name: &str, directory: &Path) -> io::Result<bool> {
    if !READY_MADE.iter().any(|(known, _)| *known == name) {
        return Ok(false);
    }
    let program = format!("{name}{EXE_SUFFIX}");
    let mut expected = ["LICENSE", "README.md", Face::FILE, &program];
    let mut found = Vec::new();
    for entry in fs::read_dir(directory)? {
        let name = entry?.file_name();
        // macOS leaves it in every folder that somebody looks at.
        if name != ".DS_Store" {
            found.push(name);
        }
    }
    found.sort_unstable();
    expected.sort_unstable();
    Ok(found == expected)
}

pub fn install(names: &[String]) -> Result {
    get(names)?;
    println!("\nTo always open it: `pocketop face use {}`", names[0]);
    Ok(())
}

pub fn get(names: &[String]) -> Result {
    let home = Face::home().ok_or("this user has no home directory")?;
    for name in names {
        check_name(name)?;
        let directory = home.join(name);
        if directory.exists() && !is_ready_made(name, &directory)? {
            return Err(format!(
                "{} is not a ready-made face, and nothing of it is overwritten. Give the folder \
                 another name first",
                directory.display()
            )
            .into());
        }
    }
    let release = Release::of_this_version()?;
    let end = format!("-{}.{}", release::target(), release::ARCHIVE);
    let archive = |name: &str| format!("pocketop-face-{name}{end}");
    let known: Vec<&str> = release
        .files()
        .filter_map(|file| file.strip_prefix("pocketop-face-")?.strip_suffix(&end))
        .collect();
    for name in names {
        if known.is_empty() {
            return Err(concat!(
                "release ",
                env!("CARGO_PKG_VERSION"),
                " has no ready-made faces for this system"
            )
            .into());
        }
        if !known.contains(&&**name) {
            return Err(format!(
                "there is no ready-made face `{name}`. These are: {}",
                known.join(", ")
            )
            .into());
        }
    }
    for name in names {
        replace(&home, name, &release.download(&archive(name))?)?;
        println!("Installed {name}. Open it with `pocketop --face {name}`.");
    }
    Ok(())
}

/// Unpacks next to the others first, so that a failure leaves the old one as it was.
fn replace(home: &Path, name: &str, archive: &[u8]) -> Result {
    struct Work(PathBuf);
    impl Drop for Work {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fs::create_dir_all(home)?;
    // No name of a face, so nothing lists it.
    let work = Work(home.join(format!(".install-{}", std::process::id())));
    fs::create_dir(&work.0)?;
    release::unpack(archive, &work.0)?;
    // A nightly build gets the files of the newest one, which can need a newer Pocketop.
    check_version(&Face::load_from(&work.0, name)?)?;

    let (place, old) = (home.join(name), work.0.join("old"));
    let replaces = place.exists();
    if replaces {
        fs::rename(&place, &old)
            .map_err(|error| format!("cannot replace {}, is it open? {error}", place.display()))?;
    }
    if let Err(error) = fs::rename(work.0.join(name), &place) {
        if replaces {
            fs::rename(&old, &place)?;
        }
        return Err(format!("cannot make {}: {error}", place.display()).into());
    }
    Ok(())
}

pub fn remove(name: &str) -> Result {
    check_name(name)?;
    let home = Face::home().ok_or("this user has no home directory")?;
    let directory = home.join(name);
    if !directory.is_dir() {
        return Err(format!("there is no {}", directory.display()).into());
    }
    if !is_ready_made(name, &directory)? {
        println!(
            "{} is not a ready-made face. This deletes everything in it.",
            directory.display()
        );
        install::confirm()?;
    }
    // All of it or nothing: Windows moves no folder with a program that is open.
    let away = home.join(format!(".remove-{}", std::process::id()));
    fs::rename(&directory, &away)
        .map_err(|error| format!("cannot delete {}, is it open? {error}", directory.display()))?;
    if Ui::load().is_ok_and(|ui| ui.face == name)
        && let Err(error) = choose(Face::DEFAULT)
    {
        fs::rename(&away, &directory)?;
        return Err(error);
    }
    // A link goes, and what it leads to stays.
    fs::remove_dir_all(&away)
        .map_err(|error| format!("cannot delete {}: {error}", away.display()))?;
    println!("Removed {name}.");
    Ok(())
}

fn check_name(name: &str) -> Result {
    if !Face::is_name(name) || name == Face::DEFAULT {
        return Err(format!(
            "`{name}` cannot be the name. Use letters, digits, - and _, but not `{}`",
            Face::DEFAULT
        )
        .into());
    }
    Ok(())
}

pub fn new(name: &str) -> Result {
    check_name(name)?;
    let home = Face::home().ok_or("this user has no home directory")?;
    let directory = home.join(name);
    fs::create_dir_all(&home)?;
    // Fails when it exists, so nothing is ever overwritten.
    fs::create_dir(&directory)
        .map_err(|error| format!("cannot make {}: {error}", directory.display()))?;
    println!("Made {}:\n", directory.display());
    for (file, text, about) in STARTER {
        fs::write(directory.join(file), text)?;
        println!("  {file:<14} {about}");
    }
    println!("\nOpen it with `pocketop --face {name}`. It needs Node.js 22.18 or newer.");
    println!("To always open it: `pocketop face use {name}`");
    println!("\nHow it works: https://pocketop.damnlabs.com/docs/faces");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "needs root"]
    fn root_only_runs_what_nobody_else_can_change() {
        use std::os::unix::fs::{PermissionsExt, chown, symlink};

        use pocketop_config::Manifest;

        // Not in /tmp, where everybody could put another folder in its place.
        let home = PathBuf::from(format!("/root/pocketop-faces-{}", std::process::id()));
        let faces = home.join("faces");
        let directory = faces.join("mine");
        let (inner, program) = (directory.join("lib"), directory.join("lib/main"));
        fs::create_dir_all(&inner).unwrap();
        fs::write(&program, "").unwrap();
        let face = Face {
            name: "mine".into(),
            directory: directory.clone(),
            manifest: Manifest {
                api: VERSION,
                run: vec!["lib/main".into()],
                description: String::new(),
            },
        };
        let check = || refuse_foreign_code(&face).map_err(|error| error.to_string());
        let mode = |path: &Path, mode| {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        };
        assert_eq!(check(), Ok(()));

        for path in [&home, &faces, &directory, &inner, &program] {
            let refused = format!("can change {},", path.display());
            chown(path, Some(1000), None).unwrap();
            assert!(check().unwrap_err().contains(&refused), "owner of {path:?}");
            chown(path, Some(0), None).unwrap();
            for writable in [0o775, 0o757] {
                mode(path, writable);
                assert!(check().unwrap_err().contains(&refused), "mode of {path:?}");
            }
            mode(path, 0o755);
            assert_eq!(check(), Ok(()));
        }
        symlink("/tmp/anything", inner.join("link")).unwrap();
        assert!(check().unwrap_err().contains("lib/link"));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn all_ready_made_ones_are_known() {
        let folders = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../faces");
        let mut names: Vec<String> = fs::read_dir(folders)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.join(Face::FILE).exists())
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        names.sort_unstable();
        assert_eq!(names, READY_MADE.map(|(name, _)| name));
    }
}
