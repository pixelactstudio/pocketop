use std::io::{IsTerminal, stdout};
use std::process::ExitCode;

use clap::Parser;

/// System monitor for this machine. Run it without arguments to open the terminal interface.
#[derive(Parser)]
#[command(version)]
struct Cli {}

fn main() -> ExitCode {
    Cli::parse();
    if !stdout().is_terminal() {
        eprintln!("pocketop: the interface needs a terminal, but the output goes elsewhere");
        return ExitCode::FAILURE;
    }
    match pocketop_tui::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pocketop: {error}");
            ExitCode::FAILURE
        }
    }
}
