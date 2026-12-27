//! The background service: records, watches, and serves clients.
//!
//! One thread reads the machine and decides about alerts, one keeps the database, and the caller
//! serves the clients. Alone, the agent wakes up only for the first two.

mod agent;
mod busiest;
mod changes;
mod clients;
mod collecting;
mod history;
mod names;
mod outside;
mod own;
mod problems;
mod recorder;
mod recording;
mod schedule;
mod settings;
mod telemetry;
#[cfg(test)]
mod tests;
mod totals;
pub mod updates;

pub use own::system_name;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{fs, io, panic, thread};

use pocketop_alerts::{Edits, Notifier};
use pocketop_ipc::{Server, Session};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use agent::Agent;
use clients::Watched;
use collecting::{Command, Outputs, Settings, Worker};
use history::History;
use own::Own;
use pocketop_core::log;
use problems::Problems;
use telemetry::Telemetry;

/// How long a last reading, and then writing it, may take.
const PATIENCE: Duration = Duration::from_secs(5);

/// Runs until `stop` is done, then writes everything that is still in memory.
///
/// Paths come from `pocketop_config::{path, state_dir}` and `pocketop_ipc::address`.
pub async fn run(stop: impl Future<Output = ()>) -> io::Result<()> {
    keep_heap_small();
    // First, because two agents must not write to one database.
    let server = match Server::open().await {
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => return Err(error),
        server => server,
    };
    let problems = Problems::default();
    let state = pocketop_config::state_dir();
    if let Err(error) = private_directory(&state) {
        problems.set("state", format!("Cannot use {}: {error}", state.display()));
    }
    let (file, in_file, problem) = settings::File::open(pocketop_config::path(), &state);
    let has_mistake = problem.is_some();
    if let Some(problem) = problem {
        problems.set("config", problem);
    }
    let changes = recording::Changes::open(&state);
    if let Some(problem) = changes.problem() {
        problems.set("recording", problem);
    }
    let config = Box::new(changes.apply(&in_file, has_mistake));
    let (edits, problem) = Edits::open(&state);
    if let Some(problem) = problem {
        problems.set("edits", problem);
    }
    let with_edits = edits.apply(&config);

    let host_name = pocketop_core::host_name();
    let history = History::start(
        state.join("history.db"),
        &config,
        own::uptime(),
        problems.clone(),
    );
    let telemetry = Telemetry::open(&state, &with_edits, has_mistake, &host_name, own::uptime());
    let telemetry = Arc::new(telemetry);
    save_on_panic(history.clone(), state.clone());
    let notifier = Arc::new(Notifier::start(&with_edits, &host_name, &state));
    let own = Arc::new(Mutex::new(Own::new()));
    let (live, live_updates) = watch::channel(None);
    let (alerts, alert_updates) = watch::channel(Vec::new());
    let (rules, rule_updates) = watch::channel(Vec::new());
    let (receivers, receiver_updates) = watch::channel(Vec::new());
    let (remote, remote_updates) = watch::channel(config.remote.clone());
    // With a mistake in the file, nobody knows whether it forbids that.
    let (updates, updates_wanted) = watch::channel(config.updates.check && !has_mistake);
    let (recording, recording_updates) = watch::channel(changes.recording(&in_file));
    let (seen_commands, commands_updates) = watch::channel(config.history.commands);
    let outputs = Outputs {
        history: history.clone(),
        notifier: notifier.clone(),
        problems: problems.clone(),
        own: own.clone(),
        telemetry: telemetry.clone(),
        live,
        alerts,
        rules,
        receivers,
        remote,
        updates,
        recording,
        commands: seen_commands,
    };
    let (commands, inbox) = channel();
    let engine = pocketop_alerts::Engine::open(&with_edits, &state);
    let settings = Settings {
        file,
        in_file,
        changes,
        used: config,
        edits,
    };
    let worker = Worker::new(settings, engine, outputs);
    thread::Builder::new()
        .name("collector".into())
        .spawn(move || worker.run(&inbox))?;

    let agent = Arc::new(Agent {
        history: history.clone(),
        notifier,
        problems: problems.clone(),
        own,
        telemetry: telemetry.clone(),
        live: live_updates,
        alerts: alert_updates,
        rules: rule_updates,
        receivers: receiver_updates,
        recording: recording_updates,
        shown_commands: commands_updates,
        commands: commands.clone(),
        watched: Watched::new(commands.clone()),
        remote: Mutex::default(),
        update: Mutex::default(),
        visitors: Mutex::default(),
        denied: Mutex::default(),
        turns: Mutex::default(),
        names: names::Names::default(),
        host_name,
        system: own::system_name(),
        kernel: pocketop_core::kernel(),
        started: pocketop_core::now(),
    });
    let (sessions, mut arrivals) = mpsc::channel(8);
    let mut servers = JoinSet::new();
    servers.spawn(serve_local(server, sessions.clone(), problems));
    servers.spawn(clients::keep_remote(
        agent.clone(),
        remote_updates,
        state,
        sessions,
    ));
    servers.spawn(telemetry::keep(agent.clone()));
    servers.spawn(updates::keep_looking(agent.clone(), updates_wanted));
    log("The agent runs");

    tokio::select! {
        () = stop => {}
        () = clients::welcome(&agent, &mut arrivals) => {}
    }

    servers.shutdown().await;
    agent.set_remote(None);
    let (done, stopped) = channel();
    // A disk that hangs can keep the collector. What it recorded before is still written.
    if commands.send(Command::Stop(done)).is_err() || stopped.recv_timeout(PATIENCE).is_err() {
        log("The last reading did not finish");
    }
    if history.close(PATIENCE) {
        log("The agent stopped");
    } else {
        log("The agent stopped, but could not write its last records");
    }
    telemetry.stopped();
    Ok(())
}

/// Without this, glibc keeps the memory of the largest answer that a client ever got. Measured
/// after some queries: 19 MB, and 4 MB with it. It has to come before the first thread.
fn keep_heap_small() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: only changes options of the allocator.
    unsafe {
        // Large blocks go back to the system at once. A fixed value stops glibc from raising it.
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 << 10);
        libc::mallopt(libc::M_ARENA_MAX, 1);
    }
}

async fn serve_local(
    mut server: io::Result<Server>,
    sessions: mpsc::Sender<Session>,
    problems: Problems,
) {
    const RETRY: Duration = Duration::from_secs(60);
    loop {
        match server {
            Ok(server) => {
                problems.clear("socket");
                return server.run(sessions).await;
            }
            Err(error) => {
                let address = pocketop_ipc::address();
                let text = format!("Cannot listen on {}: {error}", address.display());
                problems.set("socket", text);
            }
        }
        tokio::time::sleep(RETRY).await;
        server = Server::open().await;
    }
}

/// A panic ends the program at once, on any thread. The service manager starts it again, so what
/// remains is to keep the records of the last minute, and what is known about the panic.
fn save_on_panic(history: History, state: PathBuf) {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        before(info);
        Telemetry::leave(&state, info);
        if thread::current().name() != Some(history::THREAD) {
            history.close(PATIENCE);
        }
    }));
}

fn private_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}
