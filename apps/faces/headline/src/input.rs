//! What keys and the mouse do.

use kit::calendar::Press;
use kit::rows::{Key, Row, Rows, View};
use kit::wish::{Choice as Decision, Request};
use kit::{Flow, Input};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use crate::app::{App, Hit, Page, Pick, Sort};
use crate::model::{Gid, Kind, What};
use crate::processes::VIEWS;

impl App {
    pub fn input(&mut self, event: Input) -> Flow {
        match event {
            Input::Key(key) => return self.key(key),
            Input::Mouse(mouse) if !self.mouse(mouse) => return Flow::Idle,
            Input::Paste(text) if self.is_typing => {
                let text = text.chars().filter(|letter| !letter.is_control());
                self.typed().extend(text);
            }
            Input::Mouse(_) | Input::Resize(..) => {}
            _ => return Flow::Idle,
        }
        Flow::Draw
    }

    fn key(&mut self, key: KeyEvent) -> Flow {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            let is_quit = key.code == KeyCode::Char('c');
            return if is_quit { Flow::Quit } else { Flow::Idle };
        }
        self.said = None;
        if let Some(request) = &mut self.request {
            if request.key(key.code, &self.api) {
                self.request = None;
            }
        } else if self.is_helping {
            self.is_helping = false;
        } else if self.is_typing {
            self.write(key.code);
        } else if key.code == KeyCode::Char('q') {
            return Flow::Quit;
        } else if !(self.is_past() && self.history.key(key)) {
            self.command(key.code);
        }
        Flow::Draw
    }

    /// The History page itself, and not something that was opened from it.
    fn is_past(&self) -> bool {
        self.page == Page::History && self.look.is_none()
    }

    fn command(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('?') => self.is_helping = true,
            KeyCode::Char(key @ '1'..='7') => {
                self.go(Page::ALL[key as usize - '1' as usize].0);
            }
            KeyCode::Tab => self.walk(1),
            KeyCode::BackTab => self.walk(Page::ALL.len() - 1),
            KeyCode::Char('d') => self.turn(What::Disk, 1),
            KeyCode::Char('D') => self.turn(What::Disk, -1),
            KeyCode::Char('n') => self.turn(What::Network, 1),
            KeyCode::Char('N') => self.turn(What::Network, -1),
            KeyCode::Char('/') => self.find(),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(self.fits as isize),
            KeyCode::PageUp => self.step(-(self.fits as isize)),
            KeyCode::Home => self.step(-(self.list.len() as isize)),
            KeyCode::End => self.step(self.list.len() as isize),
            KeyCode::Char('s') => self.sort_by(1),
            KeyCode::Char('S') => self.sort_by(Sort::ALL.len() - 1),
            KeyCode::Char('x') => self.end(),
            KeyCode::Char('r') => self.restart(),
            KeyCode::Char(' ') => self.fold(),
            KeyCode::Char('a') => self.fold_all(),
            KeyCode::Left => self.unfold(Rows::close),
            KeyCode::Right => self.unfold(Rows::open),
            KeyCode::Enter => self.open(),
            KeyCode::Esc | KeyCode::Backspace => self.leave(),
            KeyCode::Char(key) if self.page == Page::Processes && self.look.is_none() => {
                if let Some(view) = VIEWS.iter().find(|view| view.1 == key) {
                    self.show(view.0);
                }
            }
            _ => {}
        }
    }

    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.look = None;
        self.came_from = None;
        self.before.clear();
        self.picked = None;
        self.top = 0;
        self.branches.clear();
        self.filter.clear();
        self.is_typing = false;
    }

    fn walk(&mut self, by: usize) {
        let at = Page::ALL.iter().position(|page| page.0 == self.page);
        let next = (at.unwrap_or(0) + by) % Page::ALL.len();
        self.go(Page::ALL[next].0);
    }

    fn turn(&mut self, what: What, by: isize) {
        self.choice.step(what, &self.model.now, by);
    }

    fn sort_by(&mut self, by: usize) {
        let at = Sort::ALL.iter().position(|sort| *sort == self.sort);
        self.sort = Sort::ALL[(at.unwrap_or(0) + by) % Sort::ALL.len()];
        self.top = 0;
    }

    /// The text that one writes now.
    pub fn typed(&mut self) -> &mut String {
        if self.page == Page::History {
            &mut self.history.past.filter
        } else {
            &mut self.filter
        }
    }

    fn find(&mut self) {
        if self.page == Page::Overview {
            self.go(Page::Processes);
        }
        self.look = None;
        self.before.clear();
        self.picked = None;
        self.is_typing = true;
    }

    fn write(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter | KeyCode::Down | KeyCode::Up => self.is_typing = false,
            KeyCode::Esc => {
                self.is_typing = false;
                self.typed().clear();
            }
            KeyCode::Backspace => _ = self.typed().pop(),
            KeyCode::Char(letter) => self.typed().push(letter),
            _ => {}
        }
        self.top = 0;
    }

    fn step(&mut self, by: isize) {
        let last = self.list.len().saturating_sub(1);
        let next = match self.place() {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => self.top.min(last),
        };
        self.picked = self.list.get(next).copied();
    }

    fn show(&mut self, view: View) {
        // The mark stays on the same process, or goes to the heaviest one of a group.
        if view != View::Groups
            && let Some(Pick::Group(id)) = self.picked
        {
            let pids = self.model.row(id).map_or(&[][..], |row| &row.pids);
            let memory = |pid: &&u32| self.model.process(**pid).map_or(0, |one| one.memory);
            let heaviest = pids.iter().max_by_key(memory);
            self.picked = heaviest.map(|pid| Pick::Process(*pid));
        }
        self.processes.view = view;
    }

    fn is_folding(&self) -> bool {
        matches!(self.page, Page::Processes | Page::Containers) && self.look.is_none()
    }

    /// Changes what is folded, and takes the mark along when its row goes away.
    fn unfold(&mut self, change: impl FnOnce(&mut Rows, &[Row])) {
        if !self.is_folding() {
            return;
        }
        let branches = std::mem::take(&mut self.branches);
        let key = self.picked.and_then(|pick| match pick {
            Pick::Group(id) => Some(Key::Group(self.model.groups[id].name.to_string())),
            Pick::Process(pid) => Some(Key::Process(pid)),
            _ => None,
        });
        let rows = self.folding();
        rows.picked = key;
        change(rows, &branches);
        let picked = rows.picked.clone().and_then(|key| match key {
            Key::Group(name) => self.model.by_name(&name).map(Pick::Group),
            Key::Process(pid) => Some(Pick::Process(pid)),
        });
        self.picked = picked.or(self.picked);
        self.branches = branches;
    }

    fn fold(&mut self) {
        if self.page == Page::Overview && self.look.is_none() {
            self.open_quiet();
        } else {
            self.unfold(Rows::toggle);
        }
    }

    fn fold_all(&mut self) {
        let is_tree = self.is_tree();
        self.unfold(|rows, branches| {
            // The first processes hold all others, so they stay open.
            let inner = branches.iter().filter(|row| !is_tree || row.depth > 0);
            rows.toggle_all(&inner.cloned().collect::<Vec<_>>());
        });
    }

    pub fn is_tree(&self) -> bool {
        self.page == Page::Processes && self.processes.view == View::Tree
    }

    pub fn is_all_folded(&self) -> bool {
        let is_tree = self.is_tree();
        let mut inner = self.branches.iter().filter(|row| !is_tree || row.depth > 0);
        inner.all(|row| row.fold != Some(false))
    }

    /// Opens or closes the quiet programs of the overview.
    fn open_quiet(&mut self) {
        self.is_quiet_open = !self.is_quiet_open;
        // Their line goes to the top, so that one sees what is below it.
        let line = self.list.iter().position(|row| *row == Pick::Quiet);
        self.top = line.filter(|_| self.is_quiet_open).unwrap_or(0);
    }

    fn open(&mut self) {
        let Some(pick) = self.picked else { return };
        match pick {
            Pick::Group(_) | Pick::Process(_) => self.look_at(pick),
            Pick::Quiet => self.open_quiet(),
            Pick::Rule(at) => self.switch(at),
            _ => {
                if let Some(id) = self.group_of(pick) {
                    self.look_at(Pick::Group(id));
                } else if let Some(time) = self.time_of(pick) {
                    self.show_time(time);
                }
            }
        }
    }

    /// The time that a row stands for, when it has no processes to look at.
    pub fn time_of(&self, pick: Pick) -> Option<i64> {
        match pick {
            Pick::Service(at) => self.model.now.services.get(at)?.since,
            Pick::Alert(at) => Some(self.alerts().get(at)?.since),
            _ => None,
        }
    }

    fn show_time(&mut self, time: i64) {
        self.go_to_past();
        self.history.show(time);
    }

    /// Opens History, from where one gets back with one key.
    fn go_to_past(&mut self) {
        let from = self.page;
        self.go(Page::History);
        self.came_from = Some(from).filter(|page| *page != Page::History);
    }

    fn look_at(&mut self, pick: Pick) {
        // Who ran only in the past has nothing to show now.
        if self.group_of(pick).is_none() {
            self.said = Some("It does not run now, so there is nothing live to show.".into());
            return;
        }
        self.before.push((self.look, self.picked));
        self.look = Some(pick);
        self.picked = None;
        self.top = 0;
    }

    /// Undoes one thing at a time, and ends on the overview.
    pub fn leave(&mut self) {
        if self.look.is_some() {
            (self.look, self.picked) = self.before.pop().unwrap_or_default();
        } else if let Some(page) = self.came_from.filter(|_| !self.history.is_asking()) {
            self.history.past.back();
            self.go(page);
        } else if self.is_past() && self.picked.is_none() && self.history.past.leave() {
            // One thing of the past was undone.
        } else if matches!(self.page, Page::Overview | Page::History) && self.picked.is_some() {
            self.picked = None;
            self.top = 0;
        } else if !self.filter.is_empty() {
            self.filter.clear();
        } else {
            self.go(Page::Overview);
        }
    }

    fn end(&mut self) {
        let pid = self.picked.or(self.look).and_then(|pick| match pick {
            Pick::Process(pid) => Some(pid),
            Pick::Port { pid, .. } => pid,
            // Only when it is clear which one is meant.
            _ => match &self.model.row(self.group_of(pick)?)?.pids[..] {
                [one] => Some(*one),
                _ => None,
            },
        });
        match pid.and_then(|pid| self.model.process(pid)) {
            Some(process) => self.request = Some(Request::end(process)),
            None => {
                self.said = Some("Pick one process first. Enter shows those of a group.".into())
            }
        }
    }

    /// The full name of the service that one looks at.
    pub fn service(&self) -> Option<&str> {
        match self.look.or(self.picked)? {
            Pick::Service(at) => {
                let service = self.model.now.services.get(at);
                service.map(|service| service.name.as_str())
            }
            Pick::Group(id) => self.service_of(id),
            _ => None,
        }
    }

    /// The service that a group is.
    pub fn service_of(&self, group: Gid) -> Option<&str> {
        let mut services = self.model.now.services.iter();
        let is_service = self.model.groups[group].kind == Kind::Service;
        let is_it = |name: &str| self.model.of_unit(name) == Some(group);
        services
            .find(|service| is_service && is_it(&service.name))
            .map(|service| service.name.as_str())
    }

    fn restart(&mut self) {
        match self.service() {
            Some(service) => self.request = Some(Request::restart(service)),
            None if self.page == Page::Services => self.said = Some("Pick a service first.".into()),
            None => {}
        }
    }

    fn decide(&mut self, decision: Decision) {
        if let Some(request) = &mut self.request
            && request.choose(decision, &self.api)
        {
            self.request = None;
        }
    }

    /// True when something changed.
    fn mouse(&mut self, event: MouseEvent) -> bool {
        let at = (event.column, event.row).into();
        let hits = self.hits.iter().rev();
        let hit = hits.copied().find(|(area, _)| area.contains(at));
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let is_open =
                    self.is_helping || self.request.is_some() || self.history.past.calendar.is_open;
                let is_on_sheet = |hit| matches!(hit, Hit::Sheet | Hit::Decide(_) | Hit::Press(_));
                self.said = None;
                if is_open && !hit.is_some_and(|(_, hit)| is_on_sheet(hit)) {
                    // A click beside a sheet closes it.
                    self.is_helping = false;
                    self.decide(Decision::No);
                    self.history.past.press_calendar(Press::Close);
                    return true;
                }
                hit.is_some_and(|(area, hit)| {
                    self.press(hit, event.column.saturating_sub(area.x), area.width);
                    true
                })
            }
            MouseEventKind::Drag(MouseButton::Left) => match hit {
                Some((area, hit @ (Hit::Strip | Hit::Chart))) => {
                    self.press(hit, event.column - area.x, area.width);
                    true
                }
                Some((_, Hit::Press(Press::Day(day)))) => {
                    self.history.past.calendar.drag(day);
                    true
                }
                _ => false,
            },
            // A range that was drawn with the mouse is chosen when the button goes up.
            MouseEventKind::Up(MouseButton::Left) if self.history.past.calendar.is_open => {
                self.history.past.release();
                true
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let by = if event.kind == MouseEventKind::ScrollDown {
                    1
                } else {
                    -1
                };
                self.wheel(
                    hit.map(|(area, hit)| (hit, event.column - area.x, area.width)),
                    by,
                )
            }
            _ => false,
        }
    }

    /// A click on something, so many columns from its left edge.
    fn press(&mut self, hit: Hit, column: u16, width: u16) {
        match hit {
            Hit::Page(page) => self.go(page),
            Hit::View(view) => self.show(view),
            Hit::Sort(sort) => self.sort = sort,
            // This line has nothing to show but the others.
            Hit::Pick(Pick::Quiet) | Hit::Fold(Pick::Quiet) => {
                self.picked = Some(Pick::Quiet);
                self.open_quiet();
            }
            Hit::Fold(pick) => {
                self.picked = Some(pick);
                self.unfold(Rows::toggle);
            }
            Hit::FoldAll => self.fold_all(),
            Hit::Pick(pick) if self.picked == Some(pick) => self.open(),
            Hit::Pick(pick) => self.picked = Some(pick),
            Hit::Turn(what, by) => self.turn(what, by),
            Hit::Choose(what, row) => self.choice.pick(what, &self.model.now, row),
            Hit::Rule(at) => self.switch(at),
            Hit::Live(from, step) => {
                self.go_to_past();
                self.history.visit(from + i64::from(column) * step);
            }
            Hit::Time(time) if self.is_past() => self.history.past.stand(time),
            Hit::Time(time) => self.show_time(time),
            Hit::Restart => self.restart(),
            Hit::End => {
                // The one that is open, and not a row below it.
                self.picked = None;
                self.end();
            }
            Hit::Decide(decision) => self.decide(decision),
            Hit::Sheet => {}
            Hit::Strip
            | Hit::Chart
            | Hit::Range(_)
            | Hit::Shift(_)
            | Hit::Calendar
            | Hit::Press(_)
            | Hit::Lead(_)
            | Hit::Trail
            | Hit::Problems(_)
            | Hit::Back => self.history.press(hit, column, width),
        }
    }

    fn wheel(&mut self, hit: Option<(Hit, u16, u16)>, by: i32) -> bool {
        match hit {
            _ if self.request.is_some() || self.is_helping => return false,
            _ if self.history.past.calendar.is_open => {
                self.history.past.press_calendar(Press::Turn(by));
            }
            Some((Hit::Choose(what, _) | Hit::Turn(what, _), ..)) => self.turn(what, by as isize),
            Some((Hit::Chart, column, width)) => {
                let time = self.history.past.time(column, width);
                self.history.past.zoom(by, Some(time));
            }
            Some((Hit::Trail | Hit::Time(_), ..)) if self.is_past() => {
                self.history.scrolled += by as isize * 3;
            }
            _ => {
                let last = self.list.len().saturating_sub(self.fits);
                self.top = self.top.saturating_add_signed(by as isize * 3).min(last);
                // The mark would pull the list back, so it comes along.
                if let Some(at) = self.place() {
                    let end = (self.top + self.fits).min(self.list.len());
                    self.picked = Some(self.list[at.clamp(self.top, end - 1)]);
                }
            }
        }
        true
    }
}
