//! The terminal interface. A second thread collects, a third reads input, this one draws.

mod app;
mod format;
mod processes;
mod theme;
mod ui;

use std::io::{self, stdout};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use std::{panic, thread};

use pocketop_core::{Collector, Needs, Snapshot};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;

use app::App;

const INTERVAL: Duration = Duration::from_secs(1);
/// Rates and CPU usage need two readings, so the second one follows quickly.
const SECOND_READING: Duration = Duration::from_millis(250);

enum Event {
    Input(event::Event),
    Snapshot(Needs, Box<Snapshot>),
    Failed(io::Error),
}

/// Runs until the user quits, and always gives the terminal back as it was.
pub fn run() -> io::Result<()> {
    let mut terminal = ratatui::try_init()?;
    // ratatui restores the rest on a panic, but does not know about the mouse.
    let restore = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = execute!(stdout(), DisableMouseCapture);
        restore(info);
    }));
    let result = execute!(stdout(), EnableMouseCapture).and_then(|()| run_app(&mut terminal));
    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn run_app(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = App::new(pocketop_core::host_name());
    let mut needs = app.needs();
    let (events, inbox) = channel();
    let (ask, asked) = channel();

    let input = events.clone();
    thread::spawn(move || read_input(&input));
    thread::spawn(move || collect(needs, &asked, &events));

    terminal.draw(|frame| ui::draw(frame, &mut app))?;
    while !app.quit {
        let Ok(first) = inbox.recv() else { break };
        let mut changed = false;
        // Handle everything that is waiting before drawing once.
        for event in std::iter::once(first).chain(inbox.try_iter()) {
            changed |= match event {
                Event::Input(event) => app.on_input(event),
                Event::Snapshot(needs, snapshot) => {
                    app.on_snapshot(needs, *snapshot);
                    true
                }
                Event::Failed(error) => return Err(error),
            };
        }
        if app.needs() != needs {
            needs = app.needs();
            let _ = ask.send(needs);
        }
        if changed {
            terminal.draw(|frame| ui::draw(frame, &mut app))?;
        }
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

fn collect(mut needs: Needs, asked: &Receiver<Needs>, events: &Sender<Event>) {
    // Created here because Windows ties sensor access to the thread that opened it.
    let mut collector = match Collector::new() {
        Ok(collector) => collector,
        Err(error) => {
            let _ = events.send(Event::Failed(io::Error::other(error)));
            return;
        }
    };
    let mut wait = SECOND_READING;
    loop {
        let snapshot = Box::new(collector.collect(needs));
        if events.send(Event::Snapshot(needs, snapshot)).is_err() {
            return;
        }
        match asked.recv_timeout(wait) {
            Ok(changed) => {
                needs = changed;
                wait = SECOND_READING;
            }
            Err(RecvTimeoutError::Timeout) => wait = INTERVAL,
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
