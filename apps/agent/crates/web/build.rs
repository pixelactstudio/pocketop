//! Puts the page into the program: every file of `apps/browser/dist` that has a gzip version
//! beside it, as a table of path, content type and the gzip bytes.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let folder = |name| PathBuf::from(env::var_os(name).expect("cargo sets it"));
    let browser = folder("CARGO_MANIFEST_DIR").join("../../../browser");
    let dist = browser.join("dist");
    // A path that is not there runs this on every build, so then watch the folder it will be in.
    let watched = if !dist.exists() && browser.exists() {
        &browser
    } else {
        &dist
    };
    println!("cargo::rerun-if-changed={}", watched.display());

    let mut files = Vec::new();
    if dist.exists() {
        collect(&dist, "", &mut files)?;
    }
    files.sort();
    let mut table = String::from("&[\n");
    for (path, file) in files {
        let kind = kind(&path);
        let _ = writeln!(table, "({path:?}, {kind:?}, include_bytes!({file:?})),");
    }
    table.push(']');
    fs::write(folder("OUT_DIR").join("files.rs"), table)
}

/// The path in the page and the file of every `.gz` below `dir`.
fn collect(dir: &Path, path: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if entry.file_type()?.is_dir() {
            collect(&entry.path(), &format!("{path}/{name}"), files)?;
        } else if let Some(name) = name.strip_suffix(".gz") {
            files.push((format!("{path}/{name}"), entry.path()));
        }
    }
    Ok(())
}

fn kind(path: &str) -> &'static str {
    match path.rsplit_once('.').map_or("", |(_, extension)| extension) {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}
