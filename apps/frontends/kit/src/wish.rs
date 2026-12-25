//! Ending a process and restarting a service: asks first, then does it, and says how it went.

use ratatui::crossterm::event::KeyCode;

use crate::{Answer, Api, Failure, Process};

#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    End {
        pid: u32,
        started: u64,
        name: String,
    },
    Restart {
        service: String,
    },
}

/// What to do now that a key was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Ends the process politely, or restarts the service.
    Yes,
    /// Ends the process at once. It cannot save anything.
    Force,
    No,
}

/// A question to the person, and then what came of it. Show it as long as there is one.
pub struct Request {
    pub wish: Wish,
    state: State,
}

enum State {
    Asking,
    Working(Answer),
    Done(Result<(), Failure>),
}

impl Request {
    pub fn end(process: &Process) -> Self {
        let (pid, started, name) = (process.pid, process.started, process.name.clone());
        Self {
            wish: Wish::End { pid, started, name },
            state: State::Asking,
        }
    }

    /// `service` is its full name, such as `nginx.service`.
    pub fn restart(service: &str) -> Self {
        Self {
            wish: Wish::Restart {
                service: service.into(),
            },
            state: State::Asking,
        }
    }

    /// True while it waits for a [`Choice`].
    pub fn is_question(&self) -> bool {
        matches!(self.state, State::Asking)
    }

    pub fn failure(&self) -> Option<&str> {
        match &self.state {
            State::Done(Err(why)) => Some(why),
            _ => None,
        }
    }

    /// The question, or what happens, in one sentence.
    pub fn text(&self) -> String {
        match (&self.wish, &self.state) {
            (Wish::End { pid, name, .. }, State::Asking) => format!("End {name}, process {pid}?"),
            (Wish::End { name, .. }, State::Working(_)) => format!("Ending {name}"),
            (Wish::End { name, .. }, State::Done(Ok(()))) => format!("{name} was asked to end."),
            (Wish::End { name, .. }, State::Done(Err(why))) => format!("{name} still runs. {why}"),
            (Wish::Restart { service }, state) => {
                let service = service.trim_end_matches(".service");
                match state {
                    State::Asking => format!("Restart {service}?"),
                    State::Working(_) => format!("Restarting {service}"),
                    State::Done(Ok(())) => format!("{service} runs again."),
                    State::Done(Err(why)) => format!("{service} was not restarted. {why}"),
                }
            }
        }
    }

    /// What one can choose, with the keys. Empty when there is nothing to choose.
    pub fn choices(&self) -> &'static [(char, &'static str, Choice)] {
        match (&self.state, &self.wish) {
            (State::Asking, Wish::End { .. }) => &[
                ('y', "end it", Choice::Yes),
                ('f', "force, without saving", Choice::Force),
                ('n', "no", Choice::No),
            ],
            (State::Asking, Wish::Restart { .. }) => {
                &[('y', "restart it", Choice::Yes), ('n', "no", Choice::No)]
            }
            _ => &[],
        }
    }

    /// True when it is over and can be taken away. Enter is not a yes, because it opens things elsewhere.
    pub fn key(&mut self, code: KeyCode, api: &Api) -> bool {
        match code {
            _ if matches!(self.state, State::Done(_)) => true,
            KeyCode::Esc => true,
            KeyCode::Char(key) => {
                let choice = self
                    .choices()
                    .iter()
                    .find(|choice| choice.0 == key.to_ascii_lowercase());
                choice.is_some_and(|choice| self.choose(choice.2, api))
            }
            _ => false,
        }
    }

    /// The same for a click.
    pub fn choose(&mut self, choice: Choice, api: &Api) -> bool {
        if !self.is_question() || choice == Choice::No {
            return true;
        }
        self.state = State::Working(match &self.wish {
            Wish::End { pid, started, .. } => {
                api.end_process(*pid, *started, choice == Choice::Force)
            }
            Wish::Restart { service } => api.restart_service(service),
        });
        false
    }

    /// Call it in [`crate::App::woken`]. True when it changed.
    pub fn woken(&mut self) -> bool {
        if let State::Working(answer) = &self.state
            && let Some(result) = answer.poll()
        {
            self.state = State::Done(result.map(|_| ()));
            return true;
        }
        false
    }
}
