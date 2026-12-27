//! Files of the release that this program comes from.

use std::env::consts::ARCH;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use pocketop_daemon::updates::{self, RELEASES};
use ring::digest::{SHA256, digest};

use crate::Result;

/// Archives are what the system can open without other programs.
pub const ARCHIVE: &str = if cfg!(windows) { "zip" } else { "tar.gz" };

/// Whether this is a build of some night, and not a release.
pub const NIGHTLY: bool = !env!("CARGO_PKG_VERSION_PRE").is_empty();

const TIMEOUT: Duration = Duration::from_secs(300);
/// Far more than any file has, so that a wrong answer cannot fill the memory.
const LARGEST: u64 = 100_000_000;

/// What this program was built for, as in the names of the files. See `build.yml`.
pub fn target() -> String {
    let system = if cfg!(windows) {
        "pc-windows-msvc"
    } else if cfg!(target_os = "macos") {
        "apple-darwin"
    } else {
        "unknown-linux-gnu"
    };
    format!("{ARCH}-{system}")
}

pub struct Release {
    from: String,
    /// `SHA256SUMS`: a hash and a name in each line.
    sums: String,
}

impl Release {
    /// The same version, so that its files fit to this program.
    pub fn of_this_version() -> Result<Self> {
        Self::of(if NIGHTLY {
            "nightly"
        } else {
            concat!("v", env!("CARGO_PKG_VERSION"))
        })
    }

    pub fn of(tag: &str) -> Result<Self> {
        let from =
            updates::other_releases().unwrap_or_else(|| format!("{RELEASES}/download/{tag}"));
        let sums = String::from_utf8(get(&format!("{from}/SHA256SUMS"))?)?;
        Ok(Self { from, sums })
    }

    fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.sums.lines().filter_map(|line| {
            let (hash, name) = line.split_once(char::is_whitespace)?;
            Some((hash, name.trim_start_matches([' ', '*'])))
        })
    }

    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.entries().map(|(_, name)| name)
    }

    /// The content of a file, after its checksum was compared.
    pub fn download(&self, name: &str) -> Result<Vec<u8>> {
        let (expected, _) = self
            .entries()
            .find(|(_, file)| *file == name)
            .ok_or_else(|| format!("the release has no {name}"))?;
        println!("Downloading {name}");
        let content = get(&format!("{}/{name}", self.from))?;
        let found: String = digest(&SHA256, &content)
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if !found.eq_ignore_ascii_case(expected) {
            return Err(format!("the checksum of {name} is wrong. Nothing was installed").into());
        }
        Ok(content)
    }
}

fn get(address: &str) -> Result<Vec<u8>> {
    let failed = |reason: String| format!("cannot download {address}: {reason}");
    // GitHub sends the way to another server.
    let mut response = pocketop_alerts::http(TIMEOUT, 5)
        .get(address)
        .call()
        .map_err(|error| failed(error.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(failed(status.to_string()).into());
    }
    let content = response
        .body_mut()
        .with_config()
        .limit(LARGEST)
        .read_to_vec();
    Ok(content.map_err(|error| failed(error.to_string()))?)
}

/// Every supported system comes with a `tar`, and the one of Windows opens a .zip as well.
pub fn unpack(archive: &[u8], directory: &Path) -> Result {
    let file = directory.join(format!("download.{ARCHIVE}"));
    fs::write(&file, archive)?;
    // Not one that another program brought along, such as Git: that one opens no .zip. Windows says
    // where its own is, because users can change `SystemRoot` for their programs.
    #[cfg(windows)]
    let program =
        crate::install::known_folder(&windows::Win32::UI::Shell::FOLDERID_System)?.join("tar.exe");
    #[cfg(not(windows))]
    let program = std::path::PathBuf::from("tar");
    let mut command = Command::new(&program);
    command.arg("-xf").arg(&file).arg("-C").arg(directory);
    if cfg!(unix) {
        // Root would give the files to the user of the build machine.
        command.arg("--no-same-owner");
    }
    let output = command
        .output()
        .map_err(|error| format!("cannot start {}: {error}", program.display()))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("cannot unpack the download: {}", reason.trim()).into());
    }
    fs::remove_file(&file)?;
    Ok(())
}
