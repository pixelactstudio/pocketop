//! The terminal interface. This thread draws and never waits for anything but events. One thread
//! has the data, from the agent or from the system, one reads input, and slow jobs get their own.

pub mod api;
mod app;
mod commands;
/// The machine of `examples/demo`.
#[cfg(test)]
#[path = "../examples/demo/data.rs"]
mod demo;
mod entries;
mod form;
mod format;
mod fuzzy;
mod logs;
mod lookup;
mod palette;
mod past;
mod processes;
mod programs;
pub mod prompt;
mod source;
mod steady;
mod suggest;
mod table;
mod theme;
mod ui;
mod views;

use std::io::{self, Stdout, stdout};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;
use std::{panic, thread};

use pocketop_config::Ui;
use pocketop_core::protocol::{Alert, Reply, Update};
use pocketop_core::{Needs, Snapshot, actions};
use pocketop_lean::Output;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use ratatui::crossterm::execute;

use app::{App, Done, Job, Source};
use lookup::Ask;
use theme::Depth;
pub use views::state_directory;

enum Event {
    Input(event::Event),
    /// Everything that was collected or watched.
    Snapshot(Needs, Box<Snapshot>),
    /// Only what changed.
    Update(Needs, Box<Update>),
    Source(Source),
    Reply(u32, Reply),
    Alerts(Vec<Alert>),
    Done(Done),
    /// Someone asked the program to end from outside.
    #[cfg_attr(not(unix), allow(dead_code))]
    Quit,
    Failed(io::Error),
}

/// Runs until the user quits, and always gives the terminal back as it was. `face` says why this
/// opens and not the face that the user chose.
pub fn run(face: Option<String>) -> io::Result<()> {
    pocketop_lean::keep_heap_small();
    // A mistake in the config file is no reason to show nothing.
    let (config, problem) = match Ui::load() {
        Ok(config) => (config, None),
        Err(error) => (Ui::default(), Some(error.to_string())),
    };
    let mut app = App::new(pocketop_core::host_name(), config, Depth::detect());
    app.use_views(views::path());
    if let Some(problem) = face {
        app.message(
            "This is the built-in interface",
            format!("The face cannot be used: {problem}."),
        );
    }
    if let Some(problem) = problem {
        let text = format!("{problem}\n\nUntil that is fixed, this uses the default settings.");
        app.message("The config file has a mistake", text);
    }

    let terminal = ratatui::try_init()?;
    // ratatui restores the rest on a panic, but does not know about the mouse and pasting.
    let restore = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = execute!(stdout(), DisableBracketedPaste);
        let _ = execute!(stdout(), DisableMouseCapture);
        restore(info);
    }));
    // A pasted text is one event then, and not many keys. Old consoles cannot do that.
    let _ = execute!(stdout(), EnableBracketedPaste);
    let result = execute!(stdout(), EnableMouseCapture)
        .and_then(|()| Output::new(terminal))
        .and_then(|mut output| run_app(&mut output, &mut app));
    let _ = execute!(stdout(), DisableBracketedPaste);
    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn run_app(output: &mut Output<CrosstermBackend<Stdout>>, app: &mut App) -> io::Result<()> {
    let mut needs = app.needs();
    let (events, inbox) = channel();
    let (ask, asked) = tokio::sync::mpsc::unbounded_channel();

    let input = events.clone();
    thread::spawn(move || read_input(&input));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let feed = events.clone();
    thread::spawn(move || {
        runtime.block_on(async {
            tokio::select! {
                () = source::run(needs, asked, feed.clone()) => {}
                () = stopped() => {
                    let _ = feed.send(Event::Quit);
                }
            }
        });
    });

    output.draw(|frame| ui::draw(frame, app))?;
    while !app.quit {
        let mut changed = false;
        let first = match inbox.recv_timeout(Duration::from_secs(1)) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => {
                changed |= app.on_time();
                None
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Handle everything that is waiting before drawing once.
        for event in first.into_iter().chain(inbox.try_iter()) {
            changed |= match event {
                Event::Input(event) => app.on_input(event),
                other => {
                    handle(app, other)?;
                    true
                }
            };
        }
        if app.needs() != needs {
            needs = app.needs();
            let _ = ask.send(Ask::Watch(needs));
        }
        if changed {
            output.draw(|frame| ui::draw(frame, app))?;
            pocketop_lean::give_back_memory();
        }
        // After drawing, because the questions depend on the size of what was drawn.
        app.ask();
        for question in app.outbox.asks.drain(..) {
            let _ = ask.send(question);
        }
        for job in app.jobs.drain(..) {
            let events = events.clone();
            thread::spawn(move || {
                let _ = events.send(Event::Done(work(job)));
            });
        }
    }
    Ok(())
}

fn handle(app: &mut App, event: Event) -> io::Result<()> {
    match event {
        Event::Snapshot(needs, snapshot) => app.on_snapshot(needs, *snapshot),
        Event::Update(needs, update) => app.on_update(needs, *update),
        Event::Source(source) => app.on_source(source),
        Event::Reply(id, reply) => app.on_reply(id, reply),
        Event::Alerts(alerts) => app.on_alerts(alerts),
        Event::Done(done) => app.on_done(done),
        Event::Input(event) => _ = app.on_input(event),
        Event::Quit => app.quit = true,
        Event::Failed(error) => return Err(error),
    }
    Ok(())
}

fn read_input(events: &Sender<Event>) {
    loop {
        let event = match event::read() {
            Ok(event) => Event::Input(event),
            Err(error) => Event::Failed(error),
        };
        let failed = matches!(event, Event::Failed(_));
        if events.send(event).is_err() || failed {
            return;
        }
    }
}

fn work(job: Job) -> Done {
    match job {
        Job::Look(pid, started) => {
            let more = pocketop_core::process_details(pid, Some(started));
            Done::Look(pid, more.map(Box::new))
        }
        Job::Logs(query) => {
            let lines = pocketop_core::logs(&query);
            Done::Logs(query, lines)
        }
        Job::End { target, force } => {
            let result = actions::end_process(target.pid, target.started, force);
            let what = match (&result, force) {
                (Ok(()), false) => "Asked to end",
                (Ok(()), true) => "Ended by force",
                (Err(_), _) => "Could not end",
            };
            Done::Acted(
                format!("{what}: {}, PID {}", target.name, target.pid),
                result,
            )
        }
        Job::Signal { target, signal } => {
            let result = actions::send_signal(target.pid, target.started, signal);
            let what = if result.is_ok() {
                "Sent"
            } else {
                "Could not send"
            };
            let (signal, name, pid) = (signal.name(), target.name, target.pid);
            Done::Acted(format!("{what} {signal} to {name}, PID {pid}"), result)
        }
        Job::Priority { target, nice } => {
            let result = actions::set_priority(target.pid, target.started, nice);
            let what = if result.is_ok() {
                "Set"
            } else {
                "Could not set"
            };
            let (name, pid) = (target.name, target.pid);
            let priority = actions::priority_name(nice).to_lowercase();
            let text = format!("{what} {priority} for {name}, PID {pid}");
            Done::Acted(text, result)
        }
        Job::Restart(name) => {
            let result = actions::restart_service(&name);
            let what = match &result {
                Ok(()) => "Restarted",
                Err(_) => "Could not restart",
            };
            Done::Acted(format!("{what} {name}"), result)
        }
    }
}

/// Done when the system asks the program to end. Raw mode already turns Ctrl-C into a key.
async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let handlers = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
            signal(SignalKind::interrupt()),
            signal(SignalKind::quit()),
        );
        if let (Ok(mut terminate), Ok(mut hangup), Ok(mut interrupt), Ok(mut quit)) = handlers {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = hangup.recv() => {}
                _ = interrupt.recv() => {}
                _ = quit.recv() => {}
            }
            return;
        }
    }
    // Windows ends the program together with its window.
    std::future::pending::<()>().await;
}
