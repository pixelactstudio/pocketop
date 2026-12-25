//! Takes the place of `pocketop` for one frontend: `POCKETOP=target/debug/demo target/debug/panels`.
//!
//! `DEMO` can be `busy` (default), `quiet` or `huge`. `DEMO_AGENT=no` leaves out the agent, and
//! `DEMO_NASTY=yes` adds names that try to give commands to the terminal. `DEMO_BROKEN=alertRules,events`
//! has questions that fail.

use std::io::{BufReader, stdin, stdout};
use std::time::{SystemTime, UNIX_EPOCH};

use demo::{Kind, Machine, serve};

fn main() {
    let is = |name: &str, value: &str| std::env::var(name).is_ok_and(|it| it == value);
    let kind = if is("DEMO", "quiet") {
        Kind::Quiet
    } else if is("DEMO", "huge") {
        Kind::Huge
    } else {
        Kind::Busy
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64);
    let mut machine = Machine::new(kind, now);
    machine.agent = !is("DEMO_AGENT", "no");
    machine.nasty = is("DEMO_NASTY", "yes");
    let broken = std::env::var("DEMO_BROKEN").unwrap_or_default();
    machine.broken = broken.split(',').map(Into::into).collect();
    serve(machine, BufReader::new(stdin()), stdout(), true);
}
