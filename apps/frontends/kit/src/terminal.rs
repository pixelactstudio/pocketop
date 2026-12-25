use std::io::{self, Write, stdout};
use std::mem::ManuallyDrop;
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use std::{panic, thread};

use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyEventKind,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::{DefaultTerminal, Frame, Terminal};

use crate::{Failure, Input, Machine, News, Wake};

/// What to do after something happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// Nothing on the screen changed.
    Idle,
    Draw,
    Quit,
}

/// One frontend. It is only called when something happened, so it costs nothing while nothing does.
pub trait App {
    fn news(&mut self, news: News) -> Flow;

    /// Keys, the mouse and a new size. Keys arrive only when they go down.
    fn event(&mut self, event: Input) -> Flow;

    fn draw(&mut self, frame: &mut Frame);

    /// An [`crate::Answer`] has arrived, or a thread called [`crate::Api::wake`].
    fn woken(&mut self) -> Flow {
        Flow::Idle
    }

    /// When to call [`App::tick`] next, such as for a moving picture. Nothing means never.
    fn pause(&self) -> Option<Duration> {
        None
    }

    fn tick(&mut self) -> Flow {
        Flow::Draw
    }
}

enum Incoming {
    News(News),
    Event(Event),
    Wake,
    Quit,
}

/// The whole life of a frontend: connects, takes the terminal, and always gives it back as it was.
pub fn run<A: App>(new: impl FnOnce(Machine) -> A) -> ExitCode {
    match start(new) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            // Not `eprintln`, which panics when nobody can read it any more.
            let _ = writeln!(io::stderr(), "{problem}");
            ExitCode::FAILURE
        }
    }
}

fn start<A: App>(new: impl FnOnce(Machine) -> A) -> Result<(), Failure> {
    let (machine, news, mut child) = Machine::open()?;
    let (to, inbox) = channel();
    let wake = to.clone();
    machine
        .api
        .wake_with(Wake::new(move || _ = wake.send(Incoming::Wake)));
    let feed = to.clone();
    thread::spawn(move || {
        for news in news {
            if feed.send(Incoming::News(news)).is_err() {
                return;
            }
        }
    });
    let mut app = new(machine);
    let result =
        show(&mut app, to, &inbox).map_err(|error| format!("The terminal failed: {error}."));
    // It ends by itself with its input, but a slow answer is not worth waiting for.
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn show(app: &mut impl App, to: Sender<Incoming>, inbox: &Receiver<Incoming>) -> io::Result<()> {
    let say = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        give_back();
        say(info);
    }));
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen)?;
    // It must not clean up by itself: like `ratatui::restore`, it prints when that fails.
    let mut terminal = ManuallyDrop::new(Terminal::new(CrosstermBackend::new(stdout()))?);
    // A pasted text is one event then, and not many keys. Old consoles cannot do that.
    let _ = execute!(stdout(), EnableBracketedPaste);
    let result = execute!(stdout(), EnableMouseCapture).and_then(|()| {
        end_on_signals(&to)?;
        thread::spawn(move || {
            while let Ok(event) = event::read() {
                if to.send(Incoming::Event(event)).is_err() {
                    return;
                }
            }
            let _ = to.send(Incoming::Quit);
        });
        turn(&mut terminal, app, inbox)
    });
    give_back();
    result
}

/// Not `ratatui::restore`: that prints when something fails, which is a panic of its own when the
/// window is already closed.
fn give_back() {
    let _ = execute!(stdout(), DisableBracketedPaste);
    let _ = execute!(stdout(), DisableMouseCapture);
    let _ = disable_raw_mode();
    let _ = execute!(stdout(), LeaveAlternateScreen, Show);
}

/// When someone ends the program from outside, the terminal is given back too.
#[cfg(unix)]
fn end_on_signals(to: &Sender<Incoming>) -> io::Result<()> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

    let mut signals = signal_hook::iterator::Signals::new([SIGHUP, SIGINT, SIGTERM])?;
    let to = to.clone();
    thread::spawn(move || {
        for _ in &mut signals {
            let _ = to.send(Incoming::Quit);
        }
    });
    Ok(())
}

#[cfg(not(unix))]
fn end_on_signals(_: &Sender<Incoming>) -> io::Result<()> {
    Ok(())
}

fn turn(
    terminal: &mut DefaultTerminal,
    app: &mut impl App,
    inbox: &Receiver<Incoming>,
) -> io::Result<()> {
    let mut last = Instant::now();
    terminal.draw(|frame| app.draw(frame))?;
    loop {
        let next = match app.pause() {
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(pause) => inbox.recv_timeout(pause.saturating_sub(last.elapsed())),
        };
        let mut is_changed = false;
        let mut input = match next {
            Ok(input) => Some(input),
            Err(RecvTimeoutError::Timeout) => {
                last = Instant::now();
                match app.tick() {
                    Flow::Idle => {}
                    Flow::Draw => is_changed = true,
                    Flow::Quit => return Ok(()),
                }
                None
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        // One picture for everything that waits, so that a slow terminal does not fall behind.
        while let Some(this) = input.take() {
            let flow = match this {
                Incoming::News(news) => app.news(news),
                Incoming::Event(Event::Key(key)) if key.kind == KeyEventKind::Release => Flow::Idle,
                Incoming::Event(event) => app.event(event),
                Incoming::Wake => app.woken(),
                Incoming::Quit => Flow::Quit,
            };
            match flow {
                Flow::Idle => {}
                Flow::Draw => is_changed = true,
                Flow::Quit => return Ok(()),
            }
            input = inbox.try_recv().ok();
        }
        if is_changed {
            terminal.draw(|frame| app.draw(frame))?;
        }
    }
}
