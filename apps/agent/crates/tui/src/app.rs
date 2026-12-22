//! State and input. Nothing here draws.

use std::collections::VecDeque;
use std::mem::take;

use pocketop_core::{Needs, Snapshot};
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

use crate::processes::{Column, Row, View, rows};

/// Enough readings for a graph on a very wide terminal.
const HISTORY: usize = 600;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Overview,
    Processes,
}

/// Everything a key or a click can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    Show(Screen),
    Move(isize),
    Scroll(isize),
    Select(usize),
    Sort(Column),
    NextSort(isize),
    Reverse,
    ToggleTree,
    Filter,
    Clear,
}

/// Recent readings, oldest first.
#[derive(Default)]
pub struct History {
    /// Tenths of a percent.
    pub cpu: VecDeque<u64>,
    /// Bytes per second.
    pub down: VecDeque<u64>,
    pub up: VecDeque<u64>,
}

#[derive(Default)]
pub struct App {
    pub host: String,
    pub quit: bool,
    pub screen: Screen,
    /// The first reading has arrived.
    pub ready: bool,
    pub snapshot: Snapshot,
    /// Bytes per second over physical interfaces.
    pub down_rate: f64,
    pub up_rate: f64,
    pub history: History,

    pub view: View,
    pub rows: Vec<Row>,
    /// The filter is being typed.
    pub filtering: bool,
    /// Followed by PID, so the same process stays selected when the order changes.
    pub selected: Option<u32>,
    /// Row of the selected process, and the first row on screen.
    pub cursor: usize,
    pub offset: usize,
    /// Rows that fit on screen, set while drawing.
    pub page: usize,
    /// What a click does and where, set while drawing. Later entries are on top.
    pub targets: Vec<(Rect, Action)>,
}

impl App {
    pub fn new(host: String) -> Self {
        Self {
            host,
            ..Self::default()
        }
    }

    pub fn needs(&self) -> Needs {
        let overview = self.screen == Screen::Overview;
        Needs {
            // The header shows these on every screen.
            cpu: true,
            memory: true,
            networks: true,
            disks: overview,
            temperatures: overview,
            batteries: overview,
            gpus: overview,
            processes: self.screen == Screen::Processes,
            ..Needs::default()
        }
    }

    pub fn on_snapshot(&mut self, collected: Needs, mut snapshot: Snapshot) {
        // Keep what the other screen showed, so switching back does not start empty.
        if !collected.processes {
            snapshot.processes = take(&mut self.snapshot.processes);
        }
        if !collected.disks {
            snapshot.disks = take(&mut self.snapshot.disks);
            snapshot.temperatures = take(&mut self.snapshot.temperatures);
            snapshot.batteries = take(&mut self.snapshot.batteries);
            snapshot.gpus = take(&mut self.snapshot.gpus);
        }
        let physical = || snapshot.networks.iter().filter(|network| network.physical);
        self.down_rate = physical().map(|network| network.down_rate).sum();
        self.up_rate = physical().map(|network| network.up_rate).sum();
        // The first reading has no rates yet and would draw a false zero.
        if self.ready {
            let cpu = snapshot.cpu.as_ref().map_or(0.0, |cpu| cpu.usage);
            push(&mut self.history.cpu, (cpu * 10.0) as u64);
            push(&mut self.history.down, self.down_rate as u64);
            push(&mut self.history.up, self.up_rate as u64);
        }
        self.ready = true;
        self.snapshot = snapshot;
        self.update_rows();
    }

    /// Returns whether the screen has to be drawn again.
    pub fn on_input(&mut self, event: Event) -> bool {
        match event {
            Event::Resize(..) => true,
            // Windows also reports key releases.
            Event::Key(key) if key.kind != KeyEventKind::Release => self.on_key(key),
            Event::Mouse(mouse) => {
                let action = match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) => {
                        let position = Position::new(mouse.column, mouse.row);
                        self.targets
                            .iter()
                            .rev()
                            .find(|(area, _)| area.contains(position))
                            .map(|(_, action)| *action)
                    }
                    MouseEventKind::ScrollDown => Some(Action::Scroll(3)),
                    MouseEventKind::ScrollUp => Some(Action::Scroll(-3)),
                    _ => None,
                };
                action.is_some_and(|action| self.act(action))
            }
            _ => false,
        }
    }

    fn on_key(&mut self, key: KeyEvent) -> bool {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            return self.act(Action::Quit);
        }
        if self.filtering {
            match key.code {
                KeyCode::Char(typed) if !control => self.view.filter.push(typed),
                KeyCode::Backspace => {
                    self.view.filter.pop();
                }
                KeyCode::Enter => {
                    self.filtering = false;
                    return true;
                }
                _ => return self.navigate(key.code),
            }
            self.offset = 0;
            self.update_rows();
            return true;
        }
        let action = match key.code {
            KeyCode::Char('q') => Action::Quit,
            KeyCode::Char('1') => Action::Show(Screen::Overview),
            KeyCode::Char('2') => Action::Show(Screen::Processes),
            KeyCode::Tab | KeyCode::BackTab => Action::Show(match self.screen {
                Screen::Overview => Screen::Processes,
                Screen::Processes => Screen::Overview,
            }),
            KeyCode::Char('j') => Action::Move(1),
            KeyCode::Char('k') => Action::Move(-1),
            KeyCode::Char('/') => Action::Filter,
            KeyCode::Char('t') => Action::ToggleTree,
            KeyCode::Char('r') => Action::Reverse,
            KeyCode::Left => Action::NextSort(-1),
            KeyCode::Right => Action::NextSort(1),
            code => return self.navigate(code),
        };
        self.act(action)
    }

    /// Keys that also work while typing a filter.
    fn navigate(&mut self, code: KeyCode) -> bool {
        let page = self.page.max(1) as isize;
        let end = self.rows.len() as isize;
        let action = match code {
            KeyCode::Down => Action::Move(1),
            KeyCode::Up => Action::Move(-1),
            KeyCode::PageDown => Action::Move(page),
            KeyCode::PageUp => Action::Move(-page),
            KeyCode::End => Action::Move(end),
            KeyCode::Home => Action::Move(-end),
            KeyCode::Esc => Action::Clear,
            _ => return false,
        };
        self.act(action)
    }

    fn act(&mut self, action: Action) -> bool {
        match action {
            Action::Quit => {
                self.quit = true;
                return true;
            }
            Action::Show(screen) => {
                self.screen = screen;
                self.filtering = false;
                return true;
            }
            _ if self.screen != Screen::Processes => return false,
            Action::Move(by) => {
                let row = match self.selected {
                    Some(_) => self.cursor.saturating_add_signed(by),
                    // The first press selects the top row on screen instead of skipping it.
                    None if by.abs() == 1 => self.offset,
                    None => self.offset.saturating_add_signed(by),
                };
                self.select(row);
            }
            Action::Scroll(by) => {
                self.offset = self.offset.saturating_add_signed(by);
                if self.selected.is_some() {
                    self.select(self.cursor.saturating_add_signed(by));
                }
            }
            Action::Select(row) => self.select(row),
            Action::Sort(column) if column == self.view.sort => {
                self.view.descending = !self.view.descending;
            }
            Action::Sort(column) => self.sort_by(column),
            Action::NextSort(by) => {
                let count = Column::ALL.len() as isize;
                let now = Column::ALL
                    .iter()
                    .position(|column| *column == self.view.sort)
                    .unwrap_or(0) as isize;
                self.sort_by(Column::ALL[(now + by).rem_euclid(count) as usize]);
            }
            Action::Reverse => self.view.descending = !self.view.descending,
            Action::ToggleTree => self.view.tree = !self.view.tree,
            Action::Filter => self.filtering = true,
            // Undo one thing at a time: the filter first, then the selection.
            Action::Clear if self.filtering || !self.view.filter.is_empty() => {
                self.filtering = false;
                self.view.filter.clear();
            }
            Action::Clear => {
                self.selected = None;
                self.offset = 0;
            }
        }
        self.update_rows();
        true
    }

    fn sort_by(&mut self, column: Column) {
        self.view.sort = column;
        self.view.descending = column.starts_descending();
    }

    fn select(&mut self, row: usize) {
        let row = row.min(self.rows.len().saturating_sub(1));
        self.selected = self
            .rows
            .get(row)
            .map(|row| self.snapshot.processes[row.index].pid);
        self.cursor = row;
    }

    fn update_rows(&mut self) {
        let processes = &self.snapshot.processes;
        self.rows = rows(processes, &self.view);
        if let Some(pid) = self.selected {
            match self
                .rows
                .iter()
                .position(|row| processes[row.index].pid == pid)
            {
                Some(row) => self.cursor = row,
                // The process ended or was filtered out. Stay at the same place in the list.
                None => self.select(self.cursor),
            }
        }
    }

    /// Scrolls so the selected row is on a screen of `page` rows.
    pub fn scroll_into_view(&mut self, page: usize) {
        self.page = page;
        if self.selected.is_some() {
            self.offset = self
                .offset
                .clamp((self.cursor + 1).saturating_sub(page), self.cursor);
        }
        self.offset = self.offset.min(self.rows.len().saturating_sub(page));
    }
}

fn push(values: &mut VecDeque<u64>, value: u64) {
    if values.len() == HISTORY {
        values.pop_front();
    }
    values.push_back(value);
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketop_core::{Network, Process};
    use ratatui::crossterm::event::MouseEvent;

    fn app(pids: &[u32]) -> App {
        let mut app = App::new("host".into());
        app.act(Action::Show(Screen::Processes));
        update(&mut app, pids);
        app
    }

    /// Processes with the given PIDs, busiest first.
    fn update(app: &mut App, pids: &[u32]) {
        let processes = pids
            .iter()
            .enumerate()
            .map(|(index, &pid)| Process {
                pid,
                command: format!("process {pid}"),
                cpu: 100.0 - index as f32,
                ..Process::default()
            })
            .collect();
        let snapshot = Snapshot {
            processes,
            ..Snapshot::default()
        };
        app.on_snapshot(app.needs(), snapshot);
    }

    fn press(app: &mut App, code: KeyCode) -> bool {
        app.on_input(Event::Key(KeyEvent::from(code)))
    }

    #[test]
    fn asks_only_for_what_the_screen_shows() {
        let mut app = App::default();
        assert!(app.needs().disks && !app.needs().processes);
        press(&mut app, KeyCode::Char('2'));
        assert!(app.needs().processes && !app.needs().disks);
        assert!(app.needs().cpu, "the header needs it");
    }

    #[test]
    fn selection_follows_the_process() {
        let mut app = app(&[1, 2, 3]);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.selected, Some(1), "the first press selects the top row");
        press(&mut app, KeyCode::Down);
        assert_eq!((app.selected, app.cursor), (Some(2), 1));

        update(&mut app, &[3, 1, 4, 2]);
        assert_eq!((app.selected, app.cursor), (Some(2), 3));

        update(&mut app, &[3, 1, 4]);
        assert_eq!(app.selected, Some(4), "moves to the last row when it ends");
        update(&mut app, &[]);
        assert_eq!(app.selected, None);
    }

    #[test]
    fn typing_a_filter_does_not_trigger_shortcuts() {
        let mut app = app(&[1, 22, 3]);
        press(&mut app, KeyCode::Char('/'));
        for key in "q2".chars() {
            press(&mut app, KeyCode::Char(key));
        }
        assert!(!app.quit);
        assert_eq!(app.view.filter, "q2");
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.rows.len(), 1);
        assert_eq!(app.screen, Screen::Processes);

        press(&mut app, KeyCode::Esc);
        assert_eq!(app.rows.len(), 3);
        press(&mut app, KeyCode::Char('q'));
        assert!(app.quit);
    }

    #[test]
    fn scrolls_only_as_far_as_needed() {
        let mut app = app(&(1..=50).collect::<Vec<_>>());
        app.scroll_into_view(10);
        press(&mut app, KeyCode::End);
        app.scroll_into_view(10);
        assert_eq!((app.cursor, app.offset), (49, 40));
        press(&mut app, KeyCode::PageUp);
        app.scroll_into_view(10);
        assert_eq!((app.cursor, app.offset), (39, 39));
        press(&mut app, KeyCode::Home);
        app.scroll_into_view(10);
        assert_eq!((app.cursor, app.offset), (0, 0));
        press(&mut app, KeyCode::Esc);
        app.act(Action::Scroll(1_000));
        app.scroll_into_view(10);
        assert_eq!((app.selected, app.offset), (None, 40));
    }

    #[test]
    fn clicks_run_the_topmost_target_and_moves_are_ignored() {
        let mut app = app(&[1, 2, 3]);
        app.targets = vec![
            (Rect::new(0, 0, 10, 10), Action::ToggleTree),
            (Rect::new(0, 5, 10, 1), Action::Select(2)),
        ];
        let mouse = |kind| {
            Event::Mouse(MouseEvent {
                kind,
                column: 3,
                row: 5,
                modifiers: KeyModifiers::NONE,
            })
        };
        assert!(app.on_input(mouse(MouseEventKind::Down(MouseButton::Left))));
        assert_eq!(app.selected, Some(3));
        assert!(!app.view.tree);
        assert!(!app.on_input(mouse(MouseEventKind::Moved)));
    }

    #[test]
    fn clicking_the_sorted_column_reverses_it() {
        let mut app = app(&[1, 2]);
        app.act(Action::Sort(Column::Pid));
        assert!(!app.view.descending);
        app.act(Action::Sort(Column::Pid));
        assert!(app.view.descending);
        app.act(Action::NextSort(-1));
        assert_eq!(app.view.sort, Column::Command);
    }

    #[test]
    fn totals_count_physical_interfaces_once() {
        let mut app = App::default();
        let network = |physical, down_rate| Network {
            physical,
            down_rate,
            ..Network::default()
        };
        let snapshot = Snapshot {
            networks: vec![network(true, 100.0), network(false, 100.0)],
            ..Snapshot::default()
        };
        app.on_snapshot(app.needs(), snapshot.clone());
        assert!(app.history.down.is_empty(), "the first reading has no rate");
        app.on_snapshot(app.needs(), snapshot);
        assert_eq!(app.down_rate, 100.0);
        assert_eq!(app.history.down, [100]);
    }
}
