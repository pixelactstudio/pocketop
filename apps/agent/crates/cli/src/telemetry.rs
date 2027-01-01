//! Usage data and crash reports: what is sent, and whether.

use std::io::{Write, stderr};
use std::{panic, process};

use clap::ValueEnum;
use pocketop_core::protocol::{Reply, Request};
use pocketop_telemetry::{crash_of, list};

use crate::Result;
use crate::client::{call, connect, unexpected};

#[derive(Clone, Copy, PartialEq, ValueEnum)]
pub enum What {
    /// Which systems and features are used
    Usage,
    /// What went wrong, and where in the code
    Crashes,
}

pub enum Command {
    Status,
    Show,
    Set(Option<What>, bool),
}

impl Command {
    pub async fn run(self) -> Result {
        let mut agent = connect().await?;
        if let Self::Set(what, on) = self {
            let set = |this| (what != Some(this)).then_some(on);
            // The one that was not named stays.
            let request = Request::SetTelemetry {
                usage: set(What::Crashes),
                crashes: set(What::Usage),
            };
            call(&mut agent, request).await?;
        }
        let Reply::Telemetry(state) = call(&mut agent, Request::Telemetry).await? else {
            return unexpected();
        };
        if matches!(self, Self::Show) {
            let Reply::TelemetryReport(report) = call(&mut agent, Request::TelemetryReport).await?
            else {
                return unexpected();
            };
            // Apart from the report, so that another program can read that.
            eprintln!("{}\n", when(state.usage, state.crashes));
            println!("{report}");
            return Ok(());
        }

        let word = |on| if on { "on" } else { "off" };
        println!("usage data     {}", word(state.usage));
        println!("crash reports  {}", word(state.crashes));
        if !state.chosen {
            println!("\n{}", undecided(state.asks));
        }
        if !matches!(self, Self::Status) {
            return Ok(());
        }
        let list = list();
        println!("\n{}\n{}", list.why, list.safe);
        for (title, switches) in [
            ("Usage data", ["usage", "both"]),
            ("Crash reports", ["crashes", "both"]),
        ] {
            println!("\n{title}:");
            for one in &list.collected {
                let is_ours = one.from.iter().any(|from| from == "service");
                if is_ours && switches.contains(&&*one.switch) {
                    println!("  {}. {}", one.label, one.text);
                }
            }
        }
        println!("\nNever:");
        for never in &list.never {
            println!("  {never}");
        }
        println!(
            "\n`pocketop telemetry show` prints exactly what gets sent.\n\
             `pocketop telemetry off` turns it off, and `on` turns it on.\n\
             More: https://pocketop.damnlabs.com/privacy"
        );
        Ok(())
    }
}

/// After the installation, before anything is sent. Not again with each update: only as long as
/// nobody has decided and nothing was sent. An agent that does not answer is no reason to be silent.
pub async fn mention() -> Result {
    if let Ok(mut agent) = connect().await
        && let Ok(Reply::Telemetry(state)) = call(&mut agent, Request::Telemetry).await
        && (state.chosen || state.last_sent.is_some() || state.in_file.len() == 2)
    {
        return Ok(());
    }
    println!(
        "\nPocketop can send usage data and crash reports to its makers, not linked to your name. \
         Where the\nlaw wants a question first, the interface asks. Elsewhere it begins in an \
         hour.\n`pocketop telemetry` shows what is sent, `pocketop telemetry off` turns it off."
    );
    Ok(())
}

fn undecided(asks: Option<bool>) -> &'static str {
    match asks {
        Some(true) => "Nobody has decided yet, so nothing is sent.",
        Some(false) => {
            "Nobody has decided yet. It is on, except where the law wants a question first."
        }
        None => "The agent does not know its country yet. Until then, nothing is sent.",
    }
}

fn when(usage: bool, crashes: bool) -> &'static str {
    match (usage, crashes) {
        (true, true) => "This is sent once a day. Our server adds your country.",
        (true, false) => {
            "This is sent once a day. Our server adds your country. Crash reports are off."
        }
        (false, true) => {
            "Only crash reports are sent, the events with the name $exception. This is what \
             usage data would be:"
        }
        (false, false) => "Nothing is sent. This is what it would be:",
    }
}

/// `println!` panics when nobody can take the text, such as on a full disk. That is no mistake in this
/// program, so it ends with an error, and nobody hears of a crash. Call it after the other hooks.
pub fn end_without_output() {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let reason = info
            .payload_as_str()
            .and_then(|text| text.strip_prefix("failed printing to stdout: "));
        if let Some(reason) = reason {
            // Not `eprintln!`, which panics as well when that is gone, too.
            let _ = writeln!(stderr(), "pocketop: cannot write the output: {reason}");
            process::exit(1);
        }
        before(info);
    }));
}

/// The agent takes private things out, and sends it if crash reports are on. Only for a release,
/// because whoever works on this program sees its panics anyway.
pub fn report_panics() {
    if cfg!(debug_assertions) {
        return;
    }
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        before(info);
        let crash = crash_of(info);
        pocketop_ipc::tell(Request::Crashed { crash });
    }));
}
