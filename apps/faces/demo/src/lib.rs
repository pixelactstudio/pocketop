//! An invented computer that speaks like `pocketop api`: for tests, and for pictures that show nobody's
//! real machine. The same moment always gives the same numbers, and the programs add up to the whole.

mod load;
mod machine;
mod server;
mod stage;

pub use machine::{Kind, Machine};
pub use server::serve;
pub use stage::{SILENCE, Stage};

use std::io::{BufReader, PipeReader, PipeWriter};
use std::thread;

/// Friday, 9 January 2026, 20:15:30 UTC.
pub const MOMENT: i64 = 1_767_989_730_000;

/// Both ends for a client: where requests go, and where messages come from. The clock stands still, so
/// that there is one reading for each `watch`.
pub fn connect(machine: Machine) -> std::io::Result<(PipeWriter, PipeReader)> {
    let (requests, input) = std::io::pipe()?;
    let (messages, output) = std::io::pipe()?;
    thread::spawn(move || serve(machine, BufReader::new(requests), output, false));
    Ok((input, messages))
}
