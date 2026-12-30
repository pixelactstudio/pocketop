//! Questions of the commands. They take a few lines of the terminal, and leave one with the answer.

use std::io::{self, IsTerminal, Write, stdin, stdout};

use ratatui::crossterm::cursor::{Hide, MoveToColumn, MoveUp, Show};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::crossterm::style::{Attribute, Print, SetAttribute};
use ratatui::crossterm::terminal::{
    self, Clear, ClearType, DisableLineWrap, EnableLineWrap, disable_raw_mode, enable_raw_mode,
};
use ratatui::crossterm::{execute, queue};

pub struct Choice {
    pub name: String,
    pub hint: String,
    /// Only counts when there can be several.
    pub is_on: bool,
}

enum Step {
    Stay,
    Done,
    Cancel,
}

struct List<'a> {
    choices: &'a mut [Choice],
    at: usize,
    several: bool,
}

/// Whether somebody is there to answer.
pub fn can_ask() -> bool {
    stdin().is_terminal() && stdout().is_terminal()
}

/// Which one, or nothing when the user does not want to go on.
pub fn one(question: &str, choices: &mut [Choice]) -> io::Result<Option<usize>> {
    ask(question, choices, false)
}

/// Sets `is_on` of each. False when the user does not want to go on.
pub fn several(question: &str, choices: &mut [Choice]) -> io::Result<bool> {
    Ok(ask(question, choices, true)?.is_some())
}

/// A line that the user types, without the spaces around it.
pub fn line(question: &str) -> io::Result<String> {
    print!("{question} ");
    stdout().flush()?;
    let mut answer = String::new();
    stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

/// Prints it in lines that fit into the terminal, and are not too long to read.
pub fn say(text: &str) {
    let columns = terminal::size().map_or(80, |(columns, _)| usize::from(columns));
    println!("{}", wrapped(text, columns.min(80)));
}

fn wrapped(text: &str, columns: usize) -> String {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            // A full line would make some terminals begin another one.
            let is_full = line.chars().count() + 1 + word.chars().count() >= columns;
            if is_full && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// The height of the terminal.
pub fn rows() -> usize {
    terminal::size().map_or(24, |(_, rows)| usize::from(rows))
}

/// A title over what belongs to one question.
pub fn title(text: &str) {
    let (bold, normal) = (
        SetAttribute(Attribute::Bold),
        SetAttribute(Attribute::Reset),
    );
    println!("{bold}{text}{normal}");
}

fn ask(question: &str, choices: &mut [Choice], several: bool) -> io::Result<Option<usize>> {
    let mut list = List {
        choices,
        at: 0,
        several,
    };
    let mode = Mode::enter()?;
    let lines = list.draw(question)?;
    let step = loop {
        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => match list.press(key) {
                Step::Stay => {}
                step => break step,
            },
            Event::Resize(..) => {}
            _ => continue,
        }
        erase(lines)?;
        list.draw(question)?;
    };
    erase(lines)?;
    drop(mode);
    if matches!(step, Step::Cancel) {
        return Ok(None);
    }
    println!("{question} {}", list.answer());
    Ok(Some(list.at))
}

impl List<'_> {
    fn press(&mut self, key: KeyEvent) -> Step {
        let last = self.choices.len() - 1;
        match key.code {
            KeyCode::Char('c' | 'd') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return Step::Cancel;
            }
            KeyCode::Esc | KeyCode::Char('q') => return Step::Cancel,
            KeyCode::Enter => return Step::Done,
            KeyCode::Up | KeyCode::Char('k') => {
                self.at = self.at.checked_sub(1).unwrap_or(last);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.at = if self.at == last { 0 } else { self.at + 1 };
            }
            KeyCode::Char(' ') if self.several => {
                let choice = &mut self.choices[self.at];
                choice.is_on = !choice.is_on;
            }
            _ => {}
        }
        Step::Stay
    }

    fn answer(&self) -> String {
        if !self.several {
            return self.choices[self.at].name.clone();
        }
        let on = self.choices.iter().filter(|choice| choice.is_on);
        let names: Vec<_> = on.map(|choice| choice.name.as_str()).collect();
        if names.is_empty() {
            "None of these".into()
        } else {
            names.join(", ")
        }
    }

    /// Returns how many lines it took.
    // shortcut: garbled when the list is longer than the terminal, scroll it when lists get long.
    fn draw(&self, question: &str) -> io::Result<u16> {
        let names = self
            .choices
            .iter()
            .map(|choice| choice.name.chars().count());
        let width = names.max().unwrap_or(0);
        let marks = if self.several { 8 } else { 4 };
        let columns = terminal::size().map_or(80, |(columns, _)| usize::from(columns));
        let room = columns.saturating_sub(width + marks);
        let mut out = stdout();
        queue!(
            out,
            SetAttribute(Attribute::Bold),
            Print(question),
            SetAttribute(Attribute::Reset),
            Print("\r\n")
        )?;
        for (index, choice) in self.choices.iter().enumerate() {
            let is_here = index == self.at;
            let mark = match (self.several, choice.is_on) {
                (false, _) => "",
                (true, false) => "[ ] ",
                (true, true) => "[x] ",
            };
            if is_here {
                queue!(out, SetAttribute(Attribute::Bold))?;
            }
            queue!(
                out,
                Print(if is_here { "> " } else { "  " }),
                Print(format!("{mark}{:<width$}", choice.name)),
                SetAttribute(Attribute::Reset),
                SetAttribute(Attribute::Dim),
                Print(format!("  {}", shortened(&choice.hint, room))),
                SetAttribute(Attribute::Reset),
                Print("\r\n")
            )?;
        }
        let keys = if self.several {
            "Up and Down to move, Space to choose, Enter to go on, Esc to stop"
        } else {
            "Up and Down to move, Enter to choose, Esc to stop"
        };
        queue!(
            out,
            SetAttribute(Attribute::Dim),
            Print(keys),
            SetAttribute(Attribute::Reset),
            Print("\r\n")
        )?;
        out.flush()?;
        Ok(self.choices.len() as u16 + 2)
    }
}

/// With a sign that something is missing.
fn shortened(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_owned();
    }
    let start: String = text.chars().take(room.saturating_sub(1)).collect();
    format!("{}…", start.trim_end())
}

fn erase(lines: u16) -> io::Result<()> {
    execute!(
        stdout(),
        MoveUp(lines),
        MoveToColumn(0),
        Clear(ClearType::FromCursorDown)
    )
}

/// Reads single keys. Gives the terminal back when it is dropped.
struct Mode;

impl Mode {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let mode = Self;
        // A line that wraps would take two.
        execute!(stdout(), Hide, DisableLineWrap)?;
        Ok(mode)
    }
}

impl Drop for Mode {
    fn drop(&mut self) {
        let _ = execute!(stdout(), Show, EnableLineWrap);
        let _ = disable_raw_mode();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_hint_shows_that_it_is_cut() {
        assert_eq!(shortened("all of it", 9), "all of it");
        assert_eq!(shortened("all of it", 8), "all of…");
        assert_eq!(shortened("all", 0), "…");
    }

    #[test]
    fn lines_break_between_words() {
        assert_eq!(wrapped("one two three", 9), "one two\nthree");
        assert_eq!(wrapped("one\n\ntwo", 9), "one\n\ntwo");
        assert_eq!(wrapped("a https://a.b/long c", 9), "a\nhttps://a.b/long\nc");
    }

    #[test]
    fn keys_move_and_choose() {
        let mut choices = ["a", "b", "c"].map(|name| Choice {
            name: name.into(),
            hint: String::new(),
            is_on: name == "a",
        });
        let mut list = List {
            choices: &mut choices,
            at: 0,
            several: true,
        };
        assert_eq!(list.answer(), "a");
        for code in [KeyCode::Char(' '), KeyCode::Up, KeyCode::Char(' ')] {
            assert!(matches!(list.press(code.into()), Step::Stay));
        }
        assert_eq!((list.at, list.answer().as_str()), (2, "c"));
        list.press(KeyCode::Down.into());
        assert_eq!(list.at, 0);
        assert!(matches!(list.press(KeyCode::Enter.into()), Step::Done));
        let stop = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(matches!(list.press(stop), Step::Cancel));

        list.several = false;
        list.press(KeyCode::Char(' ').into());
        assert_eq!(list.answer(), "a");
    }
}
