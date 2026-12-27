use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use kit::{Api, App, Flow, Input, News, Wake};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use crate::{MOMENT, Machine};

/// Longer than a thread needs from one question to the next, also on a busy machine in CI. Nobody
/// knows that it still works on an answer. Each step of a test takes at least this long.
pub const SILENCE: Duration = Duration::from_millis(250);

/// A face on an invented computer and a terminal without a window, to use it in tests.
pub struct Stage<A> {
    pub app: A,
    terminal: Terminal<TestBackend>,
    news: Receiver<News>,
    woken: Receiver<()>,
    api: Api,
    pub has_quit: bool,
}

impl<A: App> Stage<A> {
    pub fn new(machine: Machine, size: (u16, u16), new: impl FnOnce(kit::Machine) -> A) -> Self {
        let (requests, messages) = crate::connect(machine).expect("no pipe");
        let (machine, news) =
            kit::Machine::connect(requests, messages, MOMENT).expect("no first reading");
        let (to, woken) = channel();
        machine.wake_with(Wake::new(move || _ = to.send(())));
        let Ok(terminal) = Terminal::new(TestBackend::new(size.0, size.1));
        let mut stage = Self {
            api: machine.api.clone(),
            app: new(machine),
            terminal,
            news,
            woken,
            has_quit: false,
        };
        stage.settle();
        stage
    }

    /// Waits until everything has arrived that the face asked for, and draws.
    pub fn settle(&mut self) -> String {
        self.draw();
        loop {
            if self.woken.recv_timeout(SILENCE).is_ok() {
                self.woken.try_iter().for_each(drop);
                let flow = self.app.woken();
                self.follow(flow);
            } else if !self.api.is_waiting() {
                break;
            }
        }
        while let Ok(news) = self.news.try_recv() {
            let flow = self.app.news(news);
            self.follow(flow);
        }
        self.draw()
    }

    fn follow(&mut self, flow: Flow) {
        self.has_quit |= flow == Flow::Quit;
        self.draw();
    }

    /// What is on the screen, one line per row.
    pub fn draw(&mut self) -> String {
        let Ok(_) = self.terminal.draw(|frame| self.app.draw(frame));
        let buffer = self.terminal.backend().buffer();
        let width = usize::from(buffer.area.width).max(1);
        let rows = buffer.content().chunks(width);
        let mut text = String::new();
        for row in rows {
            for cell in row {
                let symbol = cell.symbol();
                assert!(
                    !symbol.chars().any(char::is_control),
                    "{symbol:?} would reach the terminal"
                );
                text.push_str(symbol);
            }
            text.push('\n');
        }
        text
    }

    /// Presses keys with spaces between them, such as `2 Down Enter /`, and draws after each.
    pub fn keys(&mut self, keys: &str) -> String {
        for key in keys.split_whitespace() {
            let code = match key {
                "Up" => KeyCode::Up,
                "Down" => KeyCode::Down,
                "Left" => KeyCode::Left,
                "Right" => KeyCode::Right,
                "Enter" => KeyCode::Enter,
                "Esc" => KeyCode::Esc,
                "Tab" => KeyCode::Tab,
                "Space" => KeyCode::Char(' '),
                "Backspace" => KeyCode::Backspace,
                "PageUp" => KeyCode::PageUp,
                "PageDown" => KeyCode::PageDown,
                "Home" => KeyCode::Home,
                "End" => KeyCode::End,
                _ => {
                    let mut letters = key.chars();
                    let letter = letters.next().expect("no key");
                    assert_eq!(letters.next(), None, "there is no key {key}");
                    KeyCode::Char(letter)
                }
            };
            let flow = self
                .app
                .event(Input::Key(KeyEvent::new(code, KeyModifiers::NONE)));
            self.follow(flow);
        }
        self.settle()
    }

    pub fn click(&mut self, column: u16, row: u16) -> String {
        for kind in [
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Up(MouseButton::Left),
        ] {
            let modifiers = KeyModifiers::NONE;
            let flow = self.app.event(Input::Mouse(MouseEvent {
                kind,
                column,
                row,
                modifiers,
            }));
            self.follow(flow);
        }
        self.settle()
    }

    /// Clicks on the first place where this text stands.
    pub fn click_on(&mut self, text: &str) -> String {
        let screen = self.draw();
        let (row, column) = screen
            .lines()
            .enumerate()
            .find_map(|(row, line)| Some((row, line[..line.find(text)?].chars().count())))
            .unwrap_or_else(|| panic!("{text:?} is not on the screen:\n{screen}"));
        self.click(column as u16, row as u16)
    }

    /// Clicks everywhere, to find what cannot stand it.
    pub fn click_around(&mut self) {
        let area = self.terminal.backend().buffer().area;
        for row in (0..area.height).step_by(3) {
            for column in (row % 7..area.width).step_by(11) {
                let modifiers = KeyModifiers::NONE;
                for kind in [
                    MouseEventKind::Down(MouseButton::Left),
                    MouseEventKind::Up(MouseButton::Left),
                    MouseEventKind::ScrollDown,
                ] {
                    let flow = self.app.event(Input::Mouse(MouseEvent {
                        kind,
                        column,
                        row,
                        modifiers,
                    }));
                    self.follow(flow);
                }
            }
        }
        self.settle();
    }

    pub fn resize(&mut self, width: u16, height: u16) -> String {
        self.terminal.backend_mut().resize(width, height);
        let flow = self.app.event(Input::Resize(width, height));
        self.follow(flow);
        self.settle()
    }
}
