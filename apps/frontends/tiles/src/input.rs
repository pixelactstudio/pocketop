//! What keys and the mouse do.

use kit::calendar::Press;
use kit::rows::{Key, Row, Rows, Sort, View};
use kit::wish::{Choice as Decision, Request};
use kit::{Flow, Input};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;

use crate::app::{App, Hit, Motion, Page, Pick, Place};
use crate::model::What;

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
        } else if !self.is_page_key(key) && !(self.is_past() && self.history.key(key)) {
            self.command(key.code);
        }
        Flow::Draw
    }

    /// The History page itself, and not something that was opened from it.
    fn is_past(&self) -> bool {
        self.here.page == Page::History && self.here.look.is_none()
    }

    /// The keys that stand on the tiles.
    fn is_page_key(&mut self, key: KeyEvent) -> bool {
        // There it leads back to now.
        if self.is_past() && key.code == KeyCode::Char('0') {
            return false;
        }
        let is_it = |page: &&(Page, &str, char)| key.code == KeyCode::Char(page.2);
        let page = Page::ALL.iter().find(is_it).map(|page| page.0);
        let page = page.filter(|page| self.has(*page) && !self.history.past.calendar.is_open);
        page.map(|page| self.go(page)).is_some()
    }

    fn command(&mut self, code: KeyCode) {
        let is_home = self.is_home();
        match code {
            KeyCode::Char('?') => self.is_helping = true,
            KeyCode::Tab => self.walk(1),
            KeyCode::BackTab => self.walk(-1),
            KeyCode::Char('d') => self.turn(What::Disk, 1),
            KeyCode::Char('D') => self.turn(What::Disk, -1),
            KeyCode::Char('n') => self.turn(What::Network, 1),
            KeyCode::Char('N') => self.turn(What::Network, -1),
            KeyCode::Char('v') => self.has_virtual = !self.has_virtual,
            KeyCode::Char('/') => self.find(),
            KeyCode::Up | KeyCode::Char('k') if is_home => self.steer(0, -1),
            KeyCode::Down | KeyCode::Char('j') if is_home => self.steer(0, 1),
            KeyCode::Left if is_home => self.steer(-1, 0),
            KeyCode::Right if is_home => self.steer(1, 0),
            KeyCode::Enter | KeyCode::Char(' ') if is_home => self.go(self.chosen),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(self.fits as isize),
            KeyCode::PageUp => self.step(-(self.fits as isize)),
            KeyCode::Home => self.step(-(self.list.len() as isize)),
            KeyCode::End => self.step(self.list.len() as isize),
            KeyCode::Char('s') => self.sort(self.processes.sort.next()),
            KeyCode::Char('S') => {
                // Four steps on are one step back.
                let before = 0..Sort::ALL.len() - 1;
                let sort = before.fold(self.processes.sort, |sort, _| sort.next());
                self.sort(sort);
            }
            KeyCode::Char('x') => self.end(),
            KeyCode::Char('r') => self.restart(),
            KeyCode::Char(' ') => self.unfold(Rows::toggle),
            KeyCode::Char('a') => self.fold_all(),
            KeyCode::Left => self.unfold(Rows::close),
            KeyCode::Right => self.unfold(Rows::open),
            KeyCode::Char('g') => self.show(View::Groups),
            KeyCode::Char('t') => self.show(View::Tree),
            KeyCode::Char('l') => self.show(View::List),
            KeyCode::Enter => self.open(),
            KeyCode::Esc | KeyCode::Backspace => self.leave(),
            _ => {}
        }
    }

    /// The place of a tile on the home screen.
    pub fn tile(&self, page: Page) -> Option<Rect> {
        let mut hits = self.hits.iter();
        let own = hits.find(|(_, hit)| *hit == Hit::Tile(page));
        own.map(|(area, _)| *area)
    }

    pub fn go(&mut self, page: Page) {
        if self.here.page == Page::Home && page != Page::Home {
            self.chosen = page;
            self.motion = self.tile(page).map(|tile| Motion {
                tile,
                page,
                is_opening: true,
                step: 0,
            });
        }
        self.before.clear();
        self.here = Place::new(page);
        self.filter.clear();
        self.is_typing = false;
        self.forget_row();
    }

    /// Opens something from where one gets back with one key.
    fn enter(&mut self, place: Place) {
        self.before.push(self.here);
        self.here = place;
        self.is_typing = false;
        self.forget_row();
    }

    /// To the next tile, or the next page.
    fn walk(&mut self, by: isize) {
        let all: Vec<Page> = Page::ALL.iter().map(|page| page.0).collect();
        let all: Vec<Page> = all.into_iter().filter(|page| self.has(*page)).collect();
        let is_home = self.here.page == Page::Home;
        let own = if is_home { self.chosen } else { self.here.page };
        let at = all.iter().position(|page| *page == own).unwrap_or(0) as isize;
        let next = all[(at + by).rem_euclid(all.len() as isize) as usize];
        if is_home {
            self.chosen = next;
        } else {
            self.go(next);
        }
    }

    /// To the nearest tile in one direction.
    fn steer(&mut self, dx: i32, dy: i32) {
        let Some(own) = self.tile(self.chosen) else {
            self.chosen = Page::Processor;
            return;
        };
        let ends = |area: Rect| {
            let [x, y] = [area.x, area.y].map(i32::from);
            let [right, bottom] = [area.right(), area.bottom()].map(i32::from);
            (x, right, y * 2, bottom * 2)
        };
        let own = ends(own);
        let cost = |area: Rect| {
            let other = ends(area);
            let gap = |a: (i32, i32), b: (i32, i32)| (b.0 - a.1).max(a.0 - b.1).max(0);
            let across = gap((own.0, own.1), (other.0, other.1));
            let along = gap((own.2, own.3), (other.2, other.3));
            let is_ahead = match (dx, dy) {
                (1, _) => other.0 >= own.1,
                (-1, _) => other.1 <= own.0,
                (_, 1) => other.2 >= own.3,
                _ => other.3 <= own.2,
            };
            // Of two that are as near, the one on the same line wins.
            let (near, aside, line) = if dx == 0 {
                (along, across, (other.0 - own.0).abs())
            } else {
                (across, along, (other.2 - own.2).abs())
            };
            is_ahead.then_some(near * 2 + aside * 8 + line)
        };
        let tiles = self.hits.iter().filter_map(|(area, hit)| match hit {
            Hit::Tile(page) => Some((cost(*area)?, *page)),
            _ => None,
        });
        if let Some((_, page)) = tiles.min_by_key(|tile| tile.0) {
            self.chosen = page;
        }
    }

    fn turn(&mut self, what: What, by: isize) {
        self.choice.step(what, &self.model.now, by);
    }

    fn sort(&mut self, sort: Sort) {
        self.processes.sort = sort;
        self.here.top = 0;
    }

    /// The text that one writes now.
    pub fn typed(&mut self) -> &mut String {
        if self.here.page == Page::History {
            &mut self.history.past.filter
        } else {
            &mut self.filter
        }
    }

    fn find(&mut self) {
        let has_search = matches!(
            self.here.page,
            Page::Programs
                | Page::Services
                | Page::Containers
                | Page::Ports
                | Page::History
                | Page::Alerts
        );
        if !has_search || self.here.look.is_some() {
            self.go(Page::Programs);
        }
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
        self.here.top = 0;
    }

    fn step(&mut self, by: isize) {
        let last = self.list.len().saturating_sub(1);
        let next = match self.row() {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => self.here.top.min(last),
        };
        self.here.picked = self.list.get(next).copied();
    }

    fn show(&mut self, view: View) {
        if !self.is_folding() {
            return;
        }
        // The mark stays on the same process, or goes to the heaviest one of a group.
        if view != View::Groups
            && let Some(Pick::Group(id)) = self.here.picked
        {
            let pids = self.model.row(id).map_or(&[][..], |row| &row.pids);
            let memory = |pid: &&u32| self.model.process(**pid).map_or(0, |one| one.memory);
            let heaviest = pids.iter().max_by_key(memory);
            self.here.picked = heaviest.map(|pid| Pick::Process(*pid));
        }
        self.processes.view = view;
    }

    /// The list on this page has groups or branches.
    pub fn is_folding(&self) -> bool {
        let has_list = self.here.page == Page::Programs || self.here.page.what().is_some();
        has_list && self.here.look.is_none()
    }

    /// Changes what is folded, and takes the mark along when its row goes away.
    fn unfold(&mut self, change: impl FnOnce(&mut Rows, &[Row])) {
        if !self.is_folding() {
            return;
        }
        let branches = std::mem::take(&mut self.branches);
        self.processes.picked = self.here.picked.and_then(|pick| match pick {
            Pick::Group(id) => Some(Key::Group(self.model.groups[id].name.to_string())),
            Pick::Process(pid) => Some(Key::Process(pid)),
            _ => None,
        });
        change(&mut self.processes, &branches);
        let picked = self.processes.picked.clone().and_then(|key| match key {
            Key::Group(name) => self.model.by_name(&name).map(Pick::Group),
            Key::Process(pid) => Some(Pick::Process(pid)),
        });
        self.here.picked = picked.or(self.here.picked);
        self.branches = branches;
    }

    fn fold_all(&mut self) {
        let is_tree = self.processes.view == View::Tree;
        self.unfold(|rows, branches| {
            // The first processes hold all others, so they stay open.
            let inner = branches.iter().filter(|row| !is_tree || row.depth > 0);
            rows.toggle_all(&inner.cloned().collect::<Vec<_>>());
        });
    }

    pub fn is_all_folded(&self) -> bool {
        let is_tree = self.processes.view == View::Tree;
        let mut inner = self.branches.iter().filter(|row| !is_tree || row.depth > 0);
        inner.all(|row| row.fold != Some(false))
    }

    fn open(&mut self) {
        let Some(pick) = self.here.picked else {
            return;
        };
        match pick {
            Pick::Group(_) | Pick::Process(_) => self.look_at(pick),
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
        .filter(|_| self.has_agent())
    }

    fn show_time(&mut self, time: i64) {
        self.enter(Place::new(Page::History));
        self.history.show(time);
    }

    fn look_at(&mut self, pick: Pick) {
        // Who ran only in the past has nothing to show now.
        if self.group_of(pick).is_none() {
            self.said = Some("It does not run now, so there is nothing live to show.".into());
            return;
        }
        self.enter(Place {
            look: Some(pick),
            ..Place::new(self.here.page)
        });
    }

    /// Undoes one thing at a time, and ends on the home screen.
    pub fn leave(&mut self) {
        let is_back_first = !self.before.is_empty() && !self.history.is_asking();
        if self.is_past() && !is_back_first && self.history.past.leave() {
            // One thing of the past was undone.
        } else if let Some(place) = self.before.pop() {
            if self.is_past() {
                self.history.past.back();
            }
            self.here = place;
            self.forget_row();
        } else if !self.filter.is_empty() {
            self.filter.clear();
        } else if self.here.page != Page::Home {
            let page = self.here.page;
            self.go(Page::Home);
            self.chosen = page;
            // Where the tile is, is known when the home screen has been drawn.
            self.motion = Some(Motion {
                tile: Rect::ZERO,
                page,
                is_opening: false,
                step: 0,
            });
        }
    }

    fn end(&mut self) {
        let pid = self
            .here
            .picked
            .or(self.here.look)
            .and_then(|pick| match pick {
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
                self.said = Some("Pick one process first. Enter shows those of a program.".into())
            }
        }
    }

    fn restart(&mut self) {
        match self.service() {
            Some(service) => self.request = Some(Request::restart(service)),
            None if self.here.page == Page::Services => {
                self.said = Some("Pick a service first.".into());
            }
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
                Some((area, hit @ Hit::Chart)) => {
                    self.press(hit, event.column - area.x, area.width);
                    true
                }
                Some((_, Hit::Press(Press::Day(day)))) => {
                    self.history.past.calendar.drag(day);
                    true
                }
                Some((_, Hit::Day(day))) => self.history.drag(day),
                _ => false,
            },
            // A range that was drawn with the mouse is chosen when the button goes up.
            MouseEventKind::Up(MouseButton::Left) => {
                let is_open = self.history.past.calendar.is_open;
                if is_open {
                    self.history.past.release();
                }
                self.history.drop() || is_open
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let by = if event.kind == MouseEventKind::ScrollDown {
                    1
                } else {
                    -1
                };
                let hit = hit.map(|(area, hit)| (hit, event.column - area.x, area.width));
                self.wheel(hit, by)
            }
            _ => false,
        }
    }

    /// A click on something, so many columns from its left edge.
    fn press(&mut self, hit: Hit, column: u16, width: u16) {
        match hit {
            Hit::Tile(page) => self.go(page),
            Hit::Back => self.leave_page(),
            Hit::View(view) => self.show(view),
            Hit::Sort(sort) => self.sort(sort),
            Hit::Fold(pick) => {
                self.here.picked = Some(pick);
                self.unfold(Rows::toggle);
            }
            Hit::FoldAll => self.fold_all(),
            Hit::Look(pick) => self.look_at(pick),
            Hit::Pick(pick) if self.here.picked == Some(pick) => self.open(),
            Hit::Pick(pick) => self.here.picked = Some(pick),
            Hit::Turn(what, by) => self.turn(what, by),
            Hit::Choose(what, row) => self.choice.pick(what, &self.model.now, row),
            Hit::Virtual => self.has_virtual = !self.has_virtual,
            Hit::Rule(at) => self.switch(at),
            Hit::Live(from, step) => {
                if self.has_agent() {
                    self.enter(Place::new(Page::History));
                    self.history.visit(from + i64::from(column) * step);
                }
            }
            Hit::Time(time) if self.is_past() => self.history.past.stand(time),
            Hit::Time(time) => self.show_time(time),
            Hit::Restart => self.restart(),
            Hit::End => {
                // The one that is open, and not a row below it.
                self.here.picked = None;
                self.end();
            }
            Hit::Decide(decision) => self.decide(decision),
            Hit::Sheet => {}
            Hit::Day(_)
            | Hit::Chart
            | Hit::Range(_)
            | Hit::Shift(_)
            | Hit::Calendar
            | Hit::Press(_)
            | Hit::Trail
            | Hit::Problems(_)
            | Hit::Now => self.history.press(hit, column, width),
        }
    }

    /// The way back at the top of a page. Unlike Esc, it leaves the page at once.
    fn leave_page(&mut self) {
        let depth = (self.before.len(), self.here.page);
        for _ in 0..4 {
            self.leave();
            if (self.before.len(), self.here.page) != depth {
                return;
            }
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
            _ if self.is_home() => return false,
            _ => {
                let last = self.list.len().saturating_sub(self.fits);
                self.here.top = self
                    .here
                    .top
                    .saturating_add_signed(by as isize * 3)
                    .min(last);
                // The mark would pull the list back, so it comes along.
                if let Some(at) = self.row() {
                    let end = (self.here.top + self.fits).min(self.list.len());
                    self.here.picked = Some(self.list[at.clamp(self.here.top, end - 1)]);
                }
            }
        }
        true
    }
}
