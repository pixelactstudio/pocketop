//! What the person has chosen, and what keys and the mouse do.

use kit::rows::{self, Key, Rows, View};
use kit::wish::{Choice, Request};
use kit::{Api, Archive, Flow, Input, LogLine, Machine, News, Past, ProcessDetails, Snapshot};
use ratatui::Frame;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;

use crate::background::{Background, Told};
use crate::history::Spot;
use crate::model::{Gid, KERNEL, Model, What};
use crate::overview::quiet_key;
use crate::processes::VIEWS;
use crate::table::Entry;
use crate::time;
use crate::{alerts, ports, services, shell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Processes,
    Services,
    Containers,
    Ports,
    History,
    Alerts,
}

pub const PAGES: [(Page, &str); 7] = [
    (Page::Overview, "Overview"),
    (Page::Processes, "Processes"),
    (Page::Services, "Services"),
    (Page::Containers, "Containers"),
    (Page::Ports, "Ports"),
    (Page::History, "History"),
    (Page::Alerts, "Alerts"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// What matters most to the computer, over all resources and the visible time.
    Weight,
    By(What),
    Name,
}

/// What a click on a part of the screen means.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Page(Page),
    View(View),
    Sort(Sort),
    NextSort,
    /// The first click picks a row, the second opens it.
    Pick(Key),
    /// The arrow of a row that folds.
    Fold(Key),
    FoldAll,
    Scroll(isize),
    /// A part of the computer. The programs are sorted by it.
    Focus(What),
    /// The next drive or adapter, or the one before.
    Switch(What, isize),
    /// This drive or adapter. Nothing is all of them.
    Device(What, Option<usize>),
    /// Shows or hides the virtual adapters.
    Virtual,
    /// Opens the picked row.
    Open,
    Back,
    End,
    Restart,
    /// Turns an alert rule on or off.
    Rule(String),
    Choose(Choice),
    Help,
    /// A graph of the live minutes: the time of its left edge and of one column.
    Live(i64, i64),
    /// Something that happened, and leads to its time.
    Time(i64),
    /// A program of the past lights up in the graphs.
    Light(Gid),
    History(Spot),
    /// Covers what is below it.
    Nothing,
}

/// A row without anything below it.
pub fn row(key: Key) -> rows::Row {
    rows::Row {
        key,
        name: String::new(),
        group: String::new(),
        branch: String::new(),
        depth: 0,
        fold: None,
        pids: Vec::new(),
        load: rows::Load::default(),
        fits: true,
    }
}

pub fn pickable(entry: &Entry) -> rows::Row {
    row(entry.key.clone())
}

/// What a page shows closely, and the row that was picked before.
type Step = (Option<Key>, Option<Key>);

pub struct App {
    pub model: Model,
    pub past: Past,
    pub background: Background,
    api: Api,
    archive: Archive,
    pub page: Page,
    /// A process or a program that has the page for itself.
    pub look: Option<Key>,
    /// Where one comes back to from it.
    before: Vec<Step>,
    /// The picked row, what is folded, and the filter, for all lists.
    pub rows: Rows,
    /// The rows of the list on the screen, in their order.
    pub list: Vec<rows::Row>,
    pub sort: Sort,
    /// The part of the computer that was chosen.
    pub focus: Option<What>,
    /// The drive and the adapter in the graphs, by their place in the model. Nothing is all of them.
    pub drive: Option<usize>,
    pub adapter: Option<usize>,
    pub virtuals: bool,
    /// Whether the quiet programs are shown. Nothing means as there is room.
    pub quiet: Option<bool>,
    pub is_typing: bool,
    /// The first row in sight, and how many fit.
    pub top: usize,
    fits: usize,
    hits: Vec<(Rect, Hit)>,
    pub request: Option<Request>,
    /// Something to say, until the next key.
    pub said: Option<String>,
    pub is_help: bool,
    pub has_ended: bool,
    /// The program that stands out in History, and those that it can be.
    pub past_lit: Option<Gid>,
    pub past_rows: Vec<Gid>,
    /// First line in sight of what happened, away from the cursor.
    pub scrolled: isize,
    /// The part below the processor in a small History, which has no room for more.
    pub second: Option<What>,
    /// What was chosen in History is still on its way.
    pub is_loading: bool,
    /// Whether the archive could be asked when History was set up.
    knew_agent: bool,
    /// What the archive told about the process that is looked at.
    pub details: Option<(u32, ProcessDetails)>,
    /// What a service wrote, newest first.
    pub lines: (String, Vec<LogLine>),
    width: u16,
}

impl App {
    pub fn new(machine: Machine) -> Self {
        let mut rows = Rows::default();
        // The threads of the kernel are many and quiet.
        rows.toggle_one(&Key::Group(KERNEL.into()));
        rows.toggle_one(&Key::Process(2));
        let past = Past::new(&machine);
        let mut app = Self {
            model: Model::new(machine.extra, &machine.past),
            past,
            background: Background::new(&machine.api, &machine.archive),
            api: machine.api,
            archive: machine.archive,
            page: Page::Overview,
            look: None,
            before: Vec::new(),
            rows,
            list: Vec::new(),
            sort: Sort::Weight,
            focus: None,
            drive: None,
            adapter: None,
            virtuals: false,
            quiet: None,
            is_typing: false,
            top: 0,
            fits: 1,
            hits: Vec::new(),
            request: None,
            said: None,
            is_help: false,
            has_ended: false,
            past_lit: None,
            past_rows: Vec::new(),
            scrolled: 0,
            second: None,
            is_loading: false,
            knew_agent: false,
            details: None,
            lines: Default::default(),
            width: 0,
        };
        app.go(Page::Overview);
        app.meet_agent();
        app
    }

    pub fn has_agent(&self) -> bool {
        self.model.extra.source.agent
    }

    /// The archive is there now, or it is gone.
    fn meet_agent(&mut self) {
        let last = Snapshot {
            time: self.model.now.time,
            ..Snapshot::default()
        };
        self.past = Past::new(&Machine {
            api: self.api.clone(),
            archive: self.archive.clone(),
            extra: self.model.extra.clone(),
            past: vec![last],
        });
        self.background.forget();
        self.knew_agent = self.has_agent();
        if self.knew_agent {
            self.background.ask_events(self.past.oldest, self.past.now);
        } else {
            // There is still the log of the system.
            self.past.oldest = self.past.now - kit::clock::DAY;
        }
    }

    /// Whether a text of the list fits what the person looks for.
    pub fn is_wanted(&self, texts: &[&str]) -> bool {
        let want = self.rows.filter.trim().to_lowercase();
        want.is_empty() || texts.iter().any(|text| text.to_lowercase().contains(&want))
    }

    /// The program that stands out in all graphs.
    pub fn lit(&self) -> Option<Gid> {
        if self.page == Page::History {
            return self.past_lit;
        }
        match self.look.as_ref().or(self.rows.picked.as_ref())? {
            Key::Process(pid) => Some(self.model.seen.get(pid)?.group),
            Key::Group(name) => match self.page {
                Page::Ports if self.look.is_none() => ports::program(self, name),
                Page::Services if self.look.is_none() => self.model.of_service(name),
                _ => self.model.by_name(name),
            },
        }
    }

    pub fn is_picked(&self, entry: &Entry) -> bool {
        !entry.is_heading && self.rows.picked.as_ref() == Some(&entry.key)
    }

    pub fn hit(&mut self, area: Rect, hit: Hit) {
        self.hits.push((area, hit));
    }

    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.look = None;
        self.before.clear();
        self.rows.picked = None;
        self.rows.filter.clear();
        self.list.clear();
        self.top = 0;
        self.is_typing = false;
        self.api.watch(shell::needs(page));
    }

    /// The rows of a page with a close look. One of them is always picked: when it is gone, the one that
    /// took its place.
    pub fn show(&mut self, list: Vec<rows::Row>) {
        if self.rows.place(&list).is_none() {
            let at = self.rows.place(&self.list).unwrap_or(0);
            let next = list.get(at.min(list.len().saturating_sub(1)));
            self.rows.picked = next.map(|row| row.key.clone());
        }
        self.list = list;
    }

    /// Keeps the picked row in sight. Tables call it when they know how many rows fit.
    pub fn scroll(&mut self, picked: Option<usize>, count: usize, fits: usize) {
        self.fits = fits.max(1);
        if let Some(at) = picked {
            let first = (at + 1).saturating_sub(self.fits);
            self.top = self.top.clamp(first, at);
        }
        self.top = self.top.min(count.saturating_sub(self.fits));
    }

    fn step(&mut self, by: isize) {
        self.rows.step(&self.list, by);
    }

    fn turn_sort(&mut self, by: isize) {
        let mut all = vec![Sort::Weight];
        let known = What::ALL.into_iter().filter(|what| self.is_known(*what));
        all.extend(known.map(Sort::By));
        all.push(Sort::Name);
        self.sort = next(&all, &self.sort, by);
        self.top = 0;
    }

    fn key(&mut self, key: KeyEvent) -> Flow {
        let is_control = key.modifiers.contains(KeyModifiers::CONTROL);
        if is_control && key.code == KeyCode::Char('c') {
            return Flow::Quit;
        }
        self.said = None;
        if let Some(request) = &mut self.request {
            if request.key(key.code, &self.api) {
                self.request = None;
            }
        } else if self.is_help {
            if key.code == KeyCode::Char('q') {
                return Flow::Quit;
            }
            self.is_help = false;
        } else if self.is_typing {
            self.write(key.code);
        } else {
            return self.command(key);
        }
        Flow::Draw
    }

    fn command(&mut self, key: KeyEvent) -> Flow {
        match key.code {
            KeyCode::Char('q') => return Flow::Quit,
            KeyCode::Char('?') => self.is_help = true,
            KeyCode::Char(c @ '1'..='7') => {
                self.go(PAGES[usize::from(c as u8 - b'1')].0);
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let pages = PAGES.map(|page| page.0);
                let by = if key.code == KeyCode::Tab { 1 } else { -1 };
                self.go(next(&pages, &self.page, by));
            }
            _ if self.page == Page::History => self.history_key(key),
            _ => self.list_key(key.code),
        }
        Flow::Draw
    }

    fn list_key(&mut self, code: KeyCode) {
        let page = self.page;
        let is_list = self.look.is_none();
        let can_fold = is_list && matches!(page, Page::Processes | Page::Containers);
        match code {
            KeyCode::Char('/') => {
                if page == Page::Overview {
                    self.go(Page::Processes);
                }
                self.look = None;
                self.before.clear();
                self.is_typing = true;
            }
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(self.fits as isize),
            KeyCode::PageUp => self.step(-(self.fits as isize)),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('s') => self.turn_sort(1),
            KeyCode::Char('S') => self.turn_sort(-1),
            KeyCode::Char('d') => self.switch(What::Disk, 1),
            KeyCode::Char('D') => self.switch(What::Disk, -1),
            KeyCode::Char('n') => self.switch(What::Network, 1),
            KeyCode::Char('N') => self.switch(What::Network, -1),
            KeyCode::Char('x') => self.end(),
            KeyCode::Char('r') => self.restart(),
            KeyCode::Enter => self.open(),
            KeyCode::Esc | KeyCode::Backspace => self.leave(),
            KeyCode::Char(' ') if can_fold => self.rows.toggle(&self.list),
            KeyCode::Left if can_fold => self.rows.close(&self.list),
            KeyCode::Right if can_fold => self.rows.open(&self.list),
            KeyCode::Char('a') if can_fold => self.rows.toggle_all(&self.list),
            _ if !is_list => {}
            KeyCode::Char(' ') if page == Page::Alerts => self.switch_rule(None),
            KeyCode::Char(c) if page == Page::Processes => {
                if let Some(view) = VIEWS.iter().find(|view| view.1 == c) {
                    self.view(view.0);
                }
            }
            _ if page == Page::Overview => match code {
                KeyCode::Char('c') => self.choose(What::Cpu),
                KeyCode::Char('m') => self.choose(What::Memory),
                KeyCode::Char('v') => self.virtuals = !self.virtuals,
                KeyCode::Char(' ' | 'a') | KeyCode::Left | KeyCode::Right => self.fold_quiet(),
                _ => {}
            },
            _ => {}
        }
    }

    fn filter(&mut self) -> &mut String {
        if self.page == Page::History {
            &mut self.past.filter
        } else {
            &mut self.rows.filter
        }
    }

    fn write(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => self.is_typing = false,
            KeyCode::Esc => {
                self.is_typing = false;
                self.filter().clear();
            }
            KeyCode::Backspace => _ = self.filter().pop(),
            KeyCode::Char(letter) => self.filter().push(letter),
            KeyCode::Down | KeyCode::Up if self.page != Page::History => {
                self.is_typing = false;
                self.step(if code == KeyCode::Down { 1 } else { -1 });
            }
            _ => {}
        }
        (self.top, self.scrolled) = (0, 0);
    }

    fn view(&mut self, view: View) {
        // The mark stays on the same process, or goes to the largest one of a group.
        if view != View::Groups
            && let Some(Key::Group(name)) = &self.rows.picked
        {
            let id = self.model.by_name(name);
            let row = id.and_then(|id| self.model.row(id));
            let memory = |pid: &&u32| self.model.process(**pid).map_or(0, |p| p.memory);
            let largest = row.and_then(|row| row.pids.iter().max_by_key(memory));
            self.rows.picked = largest.map(|pid| Key::Process(*pid));
        }
        self.rows.view = view;
        self.top = 0;
    }

    fn fold_quiet(&mut self) {
        let is_open = self.quiet.unwrap_or(crate::parts::is_wide(self.width));
        self.quiet = Some(!is_open);
        // The mark must not stay on something that cannot be seen any more.
        if is_open && self.rows.picked.is_some() {
            self.rows.picked = Some(quiet_key());
        }
    }

    /// Chooses a part of the computer, and sorts the programs by it.
    fn choose(&mut self, what: What) {
        self.focus = Some(what);
        self.sort = if self.is_known(what) {
            Sort::By(what)
        } else {
            Sort::Weight
        };
        self.top = 0;
    }

    /// Whether there are numbers for each program.
    fn is_known(&self, what: What) -> bool {
        what != What::Network || self.model.knows_network()
    }

    pub fn switch(&mut self, what: What, by: isize) {
        if self.page == Page::Overview && self.look.is_none() {
            self.choose(what);
        }
        if self.page == Page::Overview || self.page == Page::History {
            self.turn_device(what, by);
        }
    }

    /// All together, then one after the other: the real adapters first, then the virtual ones.
    fn turn_device(&mut self, what: What, by: isize) {
        let mut all = vec![None];
        if what == What::Disk {
            all.extend((0..self.model.drives.len()).map(Some));
        } else {
            let adapters = &self.model.adapters;
            for is_real in [true, false] {
                let own = (0..adapters.len()).filter(|at| adapters[*at].1 == is_real);
                all.extend(own.map(Some));
            }
        }
        let place = self.device(what);
        *place = next(&all, place, by);
    }

    fn device(&mut self, what: What) -> &mut Option<usize> {
        if what == What::Disk {
            &mut self.drive
        } else {
            &mut self.adapter
        }
    }

    /// Which drive or adapter the graphs show, in words.
    pub fn device_name(&self, what: What) -> String {
        if what == What::Disk {
            let name = self.drive.map(|at| self.model.drives[at].clone());
            name.unwrap_or_else(|| "all drives".into())
        } else {
            let name = self.adapter.map(|at| self.model.adapters[at].0.clone());
            name.unwrap_or_else(|| "all adapters".into())
        }
    }

    fn open(&mut self) {
        let Some(key) = self.rows.picked.clone() else {
            return;
        };
        let name = match &key {
            Key::Group(name) if self.look.is_none() => name,
            _ => return self.look_at(key),
        };
        match self.page {
            Page::Overview if key == quiet_key() => self.fold_quiet(),
            Page::Overview | Page::Processes => self.look_at(key),
            Page::Alerts => match alerts::time_of(self, name) {
                Some(time) => self.go_to(time),
                None => self.switch_rule(None),
            },
            // What runs has a page of its own, and what does not leads to the time when it stopped.
            page => {
                let id = match page {
                    Page::Ports => ports::program(self, name),
                    Page::Services => self.model.of_service(name),
                    _ => self.model.by_name(name),
                };
                let id = id.filter(|id| self.model.row(*id).is_some());
                if let Some(id) = id {
                    let name = self.model.groups[id].name.clone();
                    self.look_at(Key::Group(name));
                } else if let Some(time) = services::time_of(self, name) {
                    self.go_to(time);
                } else {
                    self.said = Some("Nothing more is known about it.".into());
                }
            }
        }
    }

    fn look_at(&mut self, key: Key) {
        if let Key::Process(pid) = key {
            self.background.ask_details(pid);
        }
        self.before
            .push((self.look.replace(key), self.rows.picked.take()));
        self.list.clear();
        self.top = 0;
    }

    /// Shows the time of something in History.
    fn go_to(&mut self, time: i64) {
        if !self.has_agent() {
            self.said = Some("Without the agent there is no history of that time.".into());
            return;
        }
        self.go(Page::History);
        self.past.show(time);
        self.is_loading = true;
    }

    /// Undoes one thing at a time, and ends on the overview.
    fn leave(&mut self) {
        if self.look.is_some() {
            (self.look, self.rows.picked) = self.before.pop().unwrap_or_default();
        } else if !self.rows.filter.is_empty() {
            self.rows.filter.clear();
        } else if self.page != Page::Overview {
            self.go(Page::Overview);
        } else if self.rows.picked.is_some() {
            self.rows.picked = None;
            self.top = 0;
        } else {
            (self.focus, self.sort) = (None, Sort::Weight);
        }
    }

    /// The process that is looked at, or picked. A program with only one process is that process.
    pub fn process_at_hand(&self) -> Option<u32> {
        let picked = self.rows.picked.as_ref();
        let id = match picked.or(self.look.as_ref())? {
            Key::Process(pid) => return self.model.process(*pid).map(|process| process.pid),
            Key::Group(_) => self.lit()?,
        };
        match self.model.row(id)?.pids[..] {
            [one] => Some(one),
            _ => None,
        }
    }

    fn end(&mut self) {
        let process = self.process_at_hand();
        match process.and_then(|pid| self.model.process(pid)) {
            Some(process) => self.request = Some(Request::end(process)),
            None => self.said = Some("Pick one process first.".into()),
        }
    }

    fn restart(&mut self) {
        if self.page != Page::Services {
            return;
        }
        match (&self.rows.picked, &self.look) {
            (Some(Key::Group(name)), None) => self.request = Some(Request::restart(name)),
            _ => self.said = Some("Pick a service first.".into()),
        }
    }

    /// Turns a rule on or off. That needs no question, because the same key undoes it.
    fn switch_rule(&mut self, name: Option<&str>) {
        let name = match (name, &self.rows.picked) {
            (Some(name), _) => name.to_owned(),
            (None, Some(Key::Group(name))) => name.clone(),
            _ => return,
        };
        let mut rules = self.model.extra.rules.iter();
        match rules.find(|rule| rule.settings.name == name) {
            Some(rule) => self.background.switch_rule(&name, !rule.on),
            None => self.said = Some("Pick a rule to turn it on or off.".into()),
        }
    }

    fn mouse(&mut self, event: MouseEvent) -> Flow {
        let at = (event.column, event.row).into();
        let mut hits = self.hits.iter().rev();
        let hit = hits.find(|(area, _)| area.contains(at)).cloned();
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.said = None;
                if self.is_help {
                    self.is_help = false;
                    return Flow::Draw;
                }
                match (hit, &mut self.request) {
                    (Some((_, Hit::Choose(choice))), Some(request)) => {
                        if request.choose(choice, &self.api) {
                            self.request = None;
                        }
                    }
                    // A click beside a question is no answer. One beside its result takes it away.
                    (_, Some(request)) if !request.is_question() => self.request = None,
                    (_, Some(_)) | (None, None) => return Flow::Idle,
                    (Some((area, hit)), None) => self.press(hit, area, event.column),
                }
                Flow::Draw
            }
            MouseEventKind::Drag(MouseButton::Left) => match hit {
                Some((area, Hit::History(spot))) if self.request.is_none() => {
                    self.history_drag(spot, area, event.column);
                    Flow::Draw
                }
                _ => Flow::Idle,
            },
            MouseEventKind::Up(MouseButton::Left) => {
                self.past.calendar.first = None;
                Flow::Idle
            }
            MouseEventKind::ScrollDown => self.wheel(hit, event.column, 1),
            MouseEventKind::ScrollUp => self.wheel(hit, event.column, -1),
            _ => Flow::Idle,
        }
    }

    fn wheel(&mut self, hit: Option<(Rect, Hit)>, column: u16, by: isize) -> Flow {
        if self.request.is_some() || self.is_help {
            return Flow::Idle;
        }
        if let Some((area, Hit::History(spot))) = hit {
            self.history_wheel(spot, area, column, by);
            return Flow::Draw;
        }
        if self.page == Page::History {
            return Flow::Idle;
        }
        self.scroll_by(by * 3);
        Flow::Draw
    }

    fn scroll_by(&mut self, by: isize) {
        let last = self.list.len().saturating_sub(self.fits);
        self.top = self.top.saturating_add_signed(by).min(last);
        // The mark would pull the list back.
        let seen = self.top..self.top + self.fits;
        let at = self.rows.place(&self.list);
        if at.is_some_and(|at| !seen.contains(&at)) {
            let next = if by > 0 { seen.start } else { seen.end - 1 };
            self.rows.picked = self.list.get(next).map(|row| row.key.clone());
        }
    }

    fn press(&mut self, hit: Hit, area: Rect, column: u16) {
        match hit {
            Hit::Page(page) => self.go(page),
            Hit::View(view) => self.view(view),
            Hit::Sort(Sort::By(what)) if self.page == Page::Overview => self.choose(what),
            Hit::Sort(sort) => self.sort = sort,
            Hit::NextSort => self.turn_sort(1),
            Hit::Fold(key) if key == quiet_key() => self.fold_quiet(),
            Hit::Fold(key) => {
                self.rows.toggle_one(&key);
                self.rows.picked = Some(key);
            }
            Hit::FoldAll => self.rows.toggle_all(&self.list),
            Hit::Scroll(by) => self.scroll_by(by),
            Hit::Focus(what) => self.choose(what),
            Hit::Switch(what, by) => self.switch(what, by),
            Hit::Device(what, which) => {
                self.choose(what);
                *self.device(what) = which;
            }
            Hit::Virtual => {
                self.choose(What::Network);
                self.virtuals = !self.virtuals;
            }
            Hit::Open => self.open(),
            Hit::Back => self.leave(),
            Hit::End => self.end(),
            Hit::Restart => self.restart(),
            Hit::Rule(name) => {
                self.rows.picked = Some(Key::Group(name.clone()));
                self.switch_rule(Some(&name));
            }
            Hit::Help => self.is_help = true,
            Hit::Light(id) => {
                self.past_lit = Some(id).filter(|id| self.past_lit != Some(*id));
            }
            Hit::Pick(key) if key == quiet_key() => self.fold_quiet(),
            Hit::Pick(key) if self.rows.picked.as_ref() == Some(&key) => self.open(),
            Hit::Pick(key) => self.rows.picked = Some(key),
            Hit::Live(from, step) => {
                let time = from + i64::from(column - area.x) * step;
                self.go_to(time.min(self.model.now.time));
                if self.page == Page::History {
                    self.past.back();
                    self.past.choose(0);
                    self.past.stand(time);
                }
            }
            Hit::Time(time) => self.go_to(time),
            Hit::History(spot) => self.history_press(spot, area, column),
            Hit::Choose(_) | Hit::Nothing => {}
        }
    }
}

/// The next one of some things after this one, and round again.
fn next<T: Clone + PartialEq>(all: &[T], now: &T, by: isize) -> T {
    let at = all.iter().position(|one| one == now).unwrap_or(0) as isize;
    all[(at + by).rem_euclid(all.len() as isize) as usize].clone()
}

impl kit::App for App {
    fn news(&mut self, news: News) -> Flow {
        match news {
            News::Snapshot(snapshot) => {
                let minute = time::hm(self.model.now.time);
                self.model.push(*snapshot);
                let now = self.model.now.time;
                let is_new = self.past.moved_on(now);
                // The past does not change every second.
                if self.page == Page::History && !is_new && time::hm(now) == minute {
                    return Flow::Idle;
                }
            }
            News::Alerts(alerts) => self.model.extra.alerts = alerts,
            News::Source(source) => {
                self.model.extra.source = source;
                if !self.has_agent() {
                    self.model.extra.alerts.clear();
                }
            }
            News::Extra(extra) => {
                self.model.learn_events(&extra.events);
                self.model.extra = *extra;
                if self.knew_agent != self.has_agent() {
                    self.meet_agent();
                }
            }
            News::Ended => self.has_ended = true,
        }
        Flow::Draw
    }

    fn event(&mut self, event: Input) -> Flow {
        match event {
            Input::Key(key) => self.key(key),
            Input::Mouse(event) => self.mouse(event),
            Input::Paste(text) if self.is_typing => {
                let line = text.lines().next().unwrap_or_default().to_owned();
                self.filter().push_str(&line);
                Flow::Draw
            }
            Input::Resize(..) => Flow::Draw,
            _ => Flow::Idle,
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        self.width = area.width;
        self.hits.clear();
        shell::draw(self, area, frame.buffer_mut());
    }

    fn woken(&mut self) -> Flow {
        let mut is_new = self.request.as_mut().is_some_and(Request::woken);
        while let Some(told) = self.background.poll() {
            is_new = true;
            match told {
                Told::Rules(Ok(rules)) => self.model.extra.rules = rules,
                Told::Rules(Err(why)) => {
                    self.said = Some(format!("The rule did not change. {why}"));
                }
                Told::Events(events) => self.model.events = events,
                Told::Details(pid, details) => self.details = Some((pid, details)),
                Told::Lines(service, lines) => self.lines = (service, lines),
                Told::Loose(part, processes) => {
                    self.model.learn_programs(&processes);
                    self.background.put_loose(part);
                }
            }
        }
        is_new |= self.past.woken();
        if self.is_loading && !self.api.is_waiting() {
            self.is_loading = false;
            is_new = true;
        }
        if is_new { Flow::Draw } else { Flow::Idle }
    }
}
