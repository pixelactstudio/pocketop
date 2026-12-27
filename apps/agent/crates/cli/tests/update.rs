//! A program that is not the one of the agent replaces itself.

mod common;

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::{env, fs, process};

use common::{pack, serve};
use ring::digest::{SHA256, digest};

#[test]
fn a_program_replaces_itself_after_the_checksum() {
    let work = env::temp_dir().join(format!("pocketop-update-test-{}", process::id()));
    let system = match env::consts::OS {
        "windows" => "pc-windows-msvc.zip",
        "macos" => "apple-darwin.tar.gz",
        _ => "unknown-linux-gnu.tar.gz",
    };
    let archive = format!("pocketop-{}-{system}", env::consts::ARCH);
    let folder = archive.trim_end_matches(".zip").trim_end_matches(".tar.gz");
    let file = format!("pocketop{}", env::consts::EXE_SUFFIX);
    fs::create_dir_all(work.join(folder)).unwrap();
    fs::write(work.join(folder).join(&file), "new").unwrap();
    let content = pack(&work, folder, &archive);
    let hash: String = digest(&SHA256, &content)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let release = |hash: &str| {
        serve(HashMap::from([
            (format!("/{archive}"), content.clone()),
            (
                "/SHA256SUMS".into(),
                format!("{hash}  {archive}\n").into_bytes(),
            ),
        ]))
    };

    let home = work.join("home");
    fs::create_dir(&home).unwrap();
    let program = home.join(&file);
    fs::copy(env!("CARGO_BIN_EXE_pocketop"), &program).unwrap();
    let before = fs::read(&program).unwrap();
    let run = |downloads: &str, arguments: &[&str]| {
        let output = Command::new(&program)
            .arg("update")
            .args(arguments)
            .env("POCKETOP_DOWNLOADS", downloads)
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.success(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    };
    let left = |home: &Path| {
        let names = fs::read_dir(home).unwrap();
        let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        // Windows cannot delete a program while it runs.
        names.filter(|name| !name.ends_with(".old")).count()
    };

    let wrong = release(&"0".repeat(64));
    let (works, text) = run(&wrong, &[]);
    assert!(!works && text.contains("checksum"), "{text}");
    let right = release(&hash);
    let (works, text) = run(&right, &["--check"]);
    assert!(works && text.contains("999.0.0 is out"), "{text}");
    assert!(fs::read(&program).unwrap() == before, "nothing has changed");
    assert_eq!(left(&home), 1);

    let (works, text) = run(&right, &[]);
    assert!(works, "{text}");
    assert_eq!(fs::read_to_string(&program).unwrap(), "new");
    assert_eq!(left(&home), 1, "nothing else stays");
    fs::remove_dir_all(work).unwrap();
}
