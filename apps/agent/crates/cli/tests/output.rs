//! What the program does when nobody can take what it prints.
#![cfg(target_os = "linux")]

use std::fs::File;
use std::process::Command;

#[test]
fn a_full_disk_is_an_error_and_not_a_crash() {
    for arguments in [["config", "path"], ["completions", "bash"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_pocketop"))
            .args(arguments)
            .stdout(File::create("/dev/full").unwrap())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            "pocketop: cannot write the output: No space left on device (os error 28)\n"
        );
    }
}
