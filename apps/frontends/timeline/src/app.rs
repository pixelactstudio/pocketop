//! What the person has chosen, and what keys and the mouse do.

use std::collections::HashSet;

use kit::calendar::Press;
use kit::rows::{Key, Row, Rows, Sort, View};
use kit::wish::{Choice, Request, Wish};
use kit::{
    Answer, Api, Extra, Flow, Input, Machine, Need, News, Past, Process, RANGES, Service, Snapshot,
};
use ratatui::Frame;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use serde_json::{Value, json};

use crate::alerts;
use crate::close::Close;
use crate::lists::PortKey;
use crate::model::{CPU, Gid, KERNEL, Kind, MEMORY, Model, unit_name};
use crate::records::Records;
use crate::scene::Axis;
use crate::shell;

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

pub const VIEWS: [(View, char, &str); 3] = [
    (View::Groups, 'g', "groups"),
    (View::Tree, 't', "tree"),
    (View::List, 'l', "list"),
];

/// What the graphs of programs show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Graphs {
    Both,
    Cpu,
    Memory,
}

pub const GRAPHS: [(Graphs, &str); 3] = [
    (Graphs::Both, "both"),
    (Graphs::Cpu, "cpu"),
    (Graphs::Memory, "memory"),
];

/// What one can choose a part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Disk,
    Network,
}

/// Something that can be picked. It stays the same when the order changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Pick {
    /// A group or a process.
    Row(Key),
    /// By its full name.
    Service(String),
    Container(String),
    Port(PortKey),
    Core(usize),
    Alert(usize),
    Rule(String),
    /// By its place in the trail of History.
    Event(usize),
    /// A title in the middle of a list. The mark jumps over it.
    Title,
}

/// What a click on a part of the screen means.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Page(Page),
    View(View),
    Sort(Sort),
    Graphs(Graphs),
    Pick(Pick),
    /// The arrow of a group or a branch.
    Fold(Key),
    /// The sign of a rule, which switches it.
    Switch(String),
    /// The next drive or adapter, or the one before.
    Turn(Device, i32),
    /// This one by its place, or all of them again.
    Choose(Device, usize),
    /// The sheet of time on a live page: the time of its left edge and of one column.
    Live(i64, f64),
    /// The same on the page of alerts. It leads to that time in History.
    Open(i64, f64),
    /// Something that happened, and leads to its time.
    Time(i64),
    /// A word that names a key.
    Key(KeyCode),
    /// The answer to a question.
    Choice(Choice),
    /// Closes what lies over the page.
    Close,
    Calendar(Press),
    Range(usize),
    /// The strip of all records.
    Strip,
    /// The sheet of time in History.
    Chart,
    Trail,
}

/// Questions that are on their way.
enum Asked {
    Switched,
    Rules,
    Details(u32),
    Log(Gid),
}

pub struct App {
    pub machine: Machine,
    pub model: Model,
    pub past: Past,
    pub records: Records,
    pub page: Page,
    /// A close look at a group or a process.
    pub close: Option<Close>,
    /// Where Esc leads back to: what was looked at before, and the row that was picked.
    before: Vec<(Option<Close>, Option<Pick>)>,
    pub picked: Option<Pick>,
    /// The processes to see on their page. The order and the filter are for all pages.
    pub rows: Rows,
    /// The groups that are open on the other pages.
    pub opened: HashSet<String>,
    /// The rows of the last picture, for the keys that fold.
    pub shown: Vec<Row>,
    /// Everything that can be picked, from top to bottom.
    pub order: Vec<Pick>,
    /// The first row in sight of a list, and how many fit.
    pub top: usize,
    pub fits: usize,
    /// Nothing until the person chooses: then it depends on the room.
    pub graphs: Option<Graphs>,
    /// The chosen drive and adapter by name. None is all of them together.
    drive: Option<String>,
    adapter: Option<String>,
    pub has_virtuals: bool,
    /// Every core has a graph of its own.
    pub has_cores: bool,
    /// The moment that the live pages are about. None is now.
    pub cursor: Option<i64>,
    /// How long one column of the live pages lasts.
    pub column: f64,
    /// The start of the live graphs.
    pub from: i64,
    pub is_typing: bool,
    /// How far the wheel moved the trail of History.
    pub scrolled: isize,
    hits: Vec<(Rect, Hit)>,
    pub request: Option<Request>,
    pub has_help: bool,
    /// What the last key did, when it has to be said.
    pub said: Option<String>,
    /// Pocketop has ended, and this is the last picture.
    pub has_ended: bool,
    asked: Vec<(Asked, Answer)>,
    needs: Vec<Need>,
}

const NO_MOMENT: &str = "Click on a graph first, or go there with , and .";

impl App {
    pub fn new(mut machine: Machine) -> Self {
        let model = Model::new(std::mem::take(&mut machine.past));
        let mut rows = Rows::default();
        // The threads of the kernel are many and quiet.
        rows.toggle_one(&Key::Group(KERNEL.into()));
        rows.toggle_one(&Key::Process(2));
        machine.past = vec![Snapshot {
            time: model.now.time,
            ..Snapshot::default()
        }];
        let (past, records) = archive(&machine);
        let mut app = Self {
            machine,
            model,
            past,
            records,
            page: Page::Overview,
            close: None,
            before: Vec::new(),
            picked: None,
            rows,
            opened: HashSet::new(),
            shown: Vec::new(),
            order: Vec::new(),
            top: 0,
            fits: 1,
            graphs: None,
            drive: None,
            adapter: None,
            has_virtuals: false,
            has_cores: false,
            cursor: None,
            column: 1000.0,
            from: 0,
            is_typing: false,
            scrolled: 0,
            hits: Vec::new(),
            request: None,
            has_help: false,
            said: None,
            has_ended: false,
            asked: Vec::new(),
            needs: Vec::new(),
        };
        app.watch();
        app
    }

    pub fn api(&self) -> &Api {
        &self.machine.api
    }

    pub fn extra(&self) -> &Extra {
        &self.machine.extra
    }

    pub fn has_agent(&self) -> bool {
        self.machine.extra.source.agent
    }

    /// Asks only for what is on the screen. The graphs of the last minutes go on on every page.
    fn watch(&mut self) {
        let mut needs = vec![
            Need::Cpu,
            Need::Memory,
            Need::Disks,
            Need::Networks,
            Need::Temperatures,
            Need::Batteries,
            Need::Gpus,
            Need::Processes,
        ];
        match self.page {
            _ if self.close.is_some() => needs.extend([Need::Services, Need::Ports]),
            Page::Services => needs.push(Need::Services),
            Page::Containers => needs.push(Need::Containers),
            Page::Ports => needs.push(Need::Ports),
            _ => {}
        }
        if self.needs != needs {
            self.api().watch(&needs);
            self.needs = needs;
        }
    }

    /// Reads everything again at once, to see what an action did.
    fn look_again(&mut self) {
        self.needs.clear();
        self.watch();
    }

    pub fn fits_filter(&self, texts: &[&str]) -> bool {
        let want = self.rows.filter.trim().to_lowercase();
        want.is_empty() || texts.iter().any(|text| text.to_lowercase().contains(&want))
    }

    /// The group of what is picked or looked at. Its part is shown in all graphs of the machine.
    pub fn lit(&self) -> Option<Gid> {
        let picked = match self.picked.as_ref() {
            Some(Pick::Row(key)) => self.group_of(key),
            Some(Pick::Service(name)) => self.model.id(&unit_name(name)?),
            Some(Pick::Container(name)) => self.model.id(name),
            Some(Pick::Port(port)) => self.model.id_of(self.model.process(port.pid?)?),
            _ => None,
        };
        picked.or(self.close.as_ref().map(|close| close.group))
    }

    /// Whether only one of several processes of this program is picked.
    pub fn is_part_of(&self, id: Gid) -> bool {
        let is_one = match (&self.picked, &self.close) {
            (Some(Pick::Row(key)), _) => matches!(key, Key::Process(_)),
            (None, Some(close)) => matches!(close.key, Key::Process(_)),
            _ => false,
        };
        is_one && self.model.program(id).is_some_and(|one| one.pids.len() > 1)
    }

    pub fn group_of(&self, key: &Key) -> Option<Gid> {
        match key {
            Key::Group(name) => self.model.id(name),
            Key::Process(pid) => self.model.id_of(self.model.known(*pid)?),
        }
    }

    /// The service of the system behind a group.
    pub fn service_of(&self, id: Gid) -> Option<&Service> {
        let group = &self.model.groups[id];
        if group.kind != Kind::Service {
            return None;
        }
        let mut all = self.model.now.services.iter();
        all.find(|one| unit_name(&one.name).is_some_and(|name| *name == *group.name))
    }

    pub fn hit(&mut self, area: Rect, hit: Hit) {
        self.hits.push((area, hit));
    }

    /// The sheet of a live page: a click on it chooses a moment.
    pub fn live_sheet(&mut self, area: Rect, axis: &Axis) {
        (self.column, self.from) = (axis.step, axis.from);
        self.hit(area, Hit::Live(axis.from, axis.step));
    }

    /// The chosen drive or adapter, as its place in the model.
    pub fn chosen(&self, device: Device) -> Option<usize> {
        match device {
            Device::Disk => {
                let drive = self.drive.as_ref()?;
                self.model.drives.iter().position(|one| one == drive)
            }
            Device::Network => {
                let adapter = self.adapter.as_ref()?;
                let mut all = self.model.adapters.iter();
                all.position(|one| one.0 == *adapter)
            }
        }
    }

    pub fn chosen_name(&self, device: Device) -> &str {
        match device {
            Device::Disk => self.drive.as_deref().unwrap_or("all drives"),
            Device::Network => self.adapter.as_deref().unwrap_or("all adapters"),
        }
    }

    /// The adapters to show. The virtual ones only when they are asked for.
    pub fn adapters(&self) -> Vec<usize> {
        let all = self.model.adapters.iter().enumerate();
        let has_real = self.model.adapters.iter().any(|one| one.1);
        all.filter(|(_, one)| one.1 || self.has_virtuals || !has_real)
            .map(|one| one.0)
            .collect()
    }

    /// Goes through what is in sight, so the virtual adapters only take part when they are shown.
    fn turn(&mut self, device: Device, by: i32) {
        match device {
            Device::Disk => {
                self.drive = next_choice(&self.model.drives, self.drive.as_deref(), by);
            }
            Device::Network => {
                let shown = self.adapters().into_iter();
                let names: Vec<String> =
                    shown.map(|at| self.model.adapters[at].0.clone()).collect();
                self.adapter = next_choice(&names, self.adapter.as_deref(), by);
            }
        }
    }

    /// A second click on the chosen one shows all of them again.
    fn choose(&mut self, device: Device, at: usize) {
        let (name, now) = match device {
            Device::Disk => (self.model.drives.get(at).cloned(), &mut self.drive),
            Device::Network => {
                let name = self.model.adapters.get(at).map(|one| one.0.clone());
                (name, &mut self.adapter)
            }
        };
        *now = name.filter(|name| Some(name) != now.as_ref());
    }

    fn turn_virtuals(&mut self) {
        self.has_virtuals = !self.has_virtuals;
        let chosen = self.chosen(Device::Network);
        if !self.has_virtuals && chosen.is_some_and(|at| !self.model.adapters[at].1) {
            self.adapter = None;
        }
    }

    /// Every list calls this when its rows are known. Keeps the picked one in sight.
    pub fn scroll(&mut self, order: Vec<Pick>, fits: usize) {
        self.order = order;
        self.fits = fits.max(1);
        if let Some(at) = self.place() {
            self.top = self.top.clamp((at + 1).saturating_sub(self.fits), at);
        }
        self.top = self.top.min(self.order.len().saturating_sub(self.fits));
    }

    fn place(&self) -> Option<usize> {
        let picked = self.picked.as_ref()?;
        self.order.iter().position(|one| one == picked)
    }

    fn step(&mut self, by: isize) {
        let Some(last) = self.order.len().checked_sub(1) else {
            return;
        };
        let next = match self.place() {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => (self.top.min(last)).saturating_add_signed(by - 1).min(last),
        };
        let next = match self.order[next] {
            Pick::Title if by < 0 => next.saturating_sub(1),
            Pick::Title => (next + 1).min(last),
            _ => next,
        };
        if self.order[next] != Pick::Title {
            self.pick(self.order[next].clone());
        }
    }

    fn pick(&mut self, pick: Pick) {
        // Something that happened takes the cursor to its time.
        if let Pick::Event(at) = pick {
            let time = self.past.trail().nth(at).map(|entry| entry.time);
            if let Some(time) = time {
                self.past.stand(time);
                self.scrolled = 0;
            }
        }
        self.picked = Some(pick);
    }

    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.close = None;
        self.before.clear();
        self.picked = None;
        self.top = 0;
        self.has_cores = false;
        self.rows.filter.clear();
        self.is_typing = false;
        self.past.calendar.is_open = false;
        self.watch();
    }

    /// Opens the hour of the archive in which something happened.
    fn show_time(&mut self, time: i64) {
        if !self.has_agent() {
            self.said = Some("Only the agent keeps a history.".into());
            return;
        }
        self.go(Page::History);
        self.scrolled = 0;
        self.past.show(time);
    }

    fn key(&mut self, key: KeyEvent) -> Flow {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            let is_end = key.code == KeyCode::Char('c');
            return if is_end { Flow::Quit } else { Flow::Idle };
        }
        self.said = None;
        if let Some(request) = &mut self.request {
            if request.key(key.code, &self.machine.api) {
                self.request = None;
            }
            return Flow::Draw;
        }
        if self.has_help {
            self.has_help = false;
            return Flow::Draw;
        }
        if self.is_typing {
            self.write(key.code);
            return Flow::Draw;
        }
        match key.code {
            KeyCode::Char('q') => return Flow::Quit,
            KeyCode::Char('?') => self.has_help = true,
            KeyCode::Char(page @ '1'..='7') => {
                self.go(PAGES[usize::from(page as u8 - b'1')].0);
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let at = PAGES.iter().position(|one| one.0 == self.page);
                let by = if key.code == KeyCode::Tab {
                    1
                } else {
                    PAGES.len() - 1
                };
                self.go(PAGES[(at.unwrap_or(0) + by) % PAGES.len()].0);
            }
            _ if self.page == Page::History => self.past_key(key),
            _ => self.live_key(key),
        }
        Flow::Draw
    }

    /// The keys that work on all pages, below those that only one page has.
    fn any_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Char('d') => self.turn(Device::Disk, 1),
            KeyCode::Char('D') => self.turn(Device::Disk, -1),
            KeyCode::Char('n') => self.turn(Device::Network, 1),
            KeyCode::Char('N') => self.turn(Device::Network, -1),
            KeyCode::Char('v') => self.turn_virtuals(),
            KeyCode::Char('m') => self.turn_graphs(),
            KeyCode::Char('s') => self.turn_sort(1),
            KeyCode::Char('S') => self.turn_sort(Sort::ALL.len() - 1),
            _ => {}
        }
    }

    fn past_key(&mut self, key: KeyEvent) {
        match key.code {
            _ if self.past.calendar.is_open => _ = self.past.key(key),
            KeyCode::Char('/') => self.is_typing = true,
            KeyCode::Char('p') => self.past.peak(&["cpu.used_percent"]),
            KeyCode::Enter => self.closer(),
            KeyCode::PageDown => self.scrolled += 8,
            KeyCode::PageUp => self.scrolled -= 8,
            KeyCode::Esc | KeyCode::Backspace => {
                self.scrolled = 0;
                if self.picked.take().is_none() && !self.past.leave() {
                    self.go(Page::Overview);
                }
            }
            KeyCode::Char(way @ (',' | '.')) => {
                self.past.step(if way == ',' { -1 } else { 1 });
                self.scrolled = 0;
            }
            code => {
                if self.past.key(key) {
                    self.scrolled = 0;
                } else {
                    self.any_key(code);
                }
            }
        }
    }

    /// A shorter time with the cursor in its middle.
    fn closer(&mut self) {
        let Some(at) = self.past.cursor else {
            self.said = Some(NO_MOMENT.into());
            return;
        };
        self.past.zoom(-1, Some(at));
        self.scrolled = 0;
    }

    /// Where rows have a depth, the arrows fold. Everywhere else they go back in time.
    pub fn arrows_fold(&self) -> bool {
        self.page == Page::Processes && self.close.is_none()
    }

    fn live_key(&mut self, key: KeyEvent) {
        let folds = self.arrows_fold();
        let is_live = self.page != Page::Alerts;
        let far = if key.modifiers.contains(KeyModifiers::SHIFT) {
            10
        } else {
            1
        };
        match key.code {
            KeyCode::Left if folds => self.with_rows(Rows::close),
            KeyCode::Right if folds => self.with_rows(Rows::open),
            KeyCode::Left if is_live => self.move_cursor(-far),
            KeyCode::Right if is_live => self.move_cursor(far),
            KeyCode::Char(',') if is_live => self.move_cursor(-1),
            KeyCode::Char('.') if is_live => self.move_cursor(1),
            KeyCode::Char('<') if is_live => self.move_cursor(-10),
            KeyCode::Char('>') if is_live => self.move_cursor(10),
            KeyCode::Char('0') => self.cursor = None,
            KeyCode::Char('p') if is_live => self.go_to_peak(),
            KeyCode::Char('h') if is_live => match self.cursor {
                Some(time) => self.show_time(time),
                None => self.said = Some(NO_MOMENT.into()),
            },
            KeyCode::Char('c') if self.page == Page::Overview => {
                self.has_cores = !self.has_cores;
                (self.picked, self.top) = (None, 0);
            }
            KeyCode::Char('/') => {
                let page = match self.page {
                    Page::Overview | Page::Alerts => Page::Processes,
                    page => page,
                };
                self.go(page);
                self.is_typing = true;
            }
            KeyCode::PageDown => self.step(self.fits as isize),
            KeyCode::PageUp => self.step(-(self.fits as isize)),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char(view @ ('g' | 't' | 'l')) if folds => {
                let view = VIEWS.iter().find(|one| one.1 == view);
                view.into_iter().for_each(|view| self.show(view.0));
            }
            KeyCode::Char(' ') => self.fold(),
            KeyCode::Char('a') => self.fold_all(),
            KeyCode::Char('x') => self.end(),
            KeyCode::Char('r') => self.restart(),
            KeyCode::Enter => self.open(),
            KeyCode::Esc | KeyCode::Backspace => self.leave(),
            code => self.any_key(code),
        }
    }

    fn text(&mut self) -> &mut String {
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
                self.text().clear();
            }
            KeyCode::Backspace => _ = self.text().pop(),
            KeyCode::Char(letter) => self.text().push(letter),
            KeyCode::Down | KeyCode::Up => {
                self.is_typing = false;
                self.step(1);
            }
            _ => {}
        }
        (self.top, self.scrolled) = (0, 0);
    }

    fn turn_graphs(&mut self) {
        let now = self.graphs.unwrap_or(Graphs::Both);
        let at = GRAPHS.iter().position(|one| one.0 == now).unwrap_or(0);
        self.graphs = Some(GRAPHS[(at + 1) % GRAPHS.len()].0);
    }

    fn turn_sort(&mut self, by: usize) {
        let at = Sort::ALL.iter().position(|one| *one == self.rows.sort);
        self.sort(Sort::ALL[(at.unwrap_or(0) + by) % Sort::ALL.len()]);
    }

    fn sort(&mut self, sort: Sort) {
        self.rows.sort = sort;
        self.top = 0;
    }

    fn show(&mut self, view: View) {
        // The mark stays on the largest process of a group.
        if view != View::Groups
            && let Some(Pick::Row(Key::Group(name))) = &self.picked
        {
            let program = self.model.id(name).and_then(|id| self.model.program(id));
            let size = |pid: &u32| self.model.process(*pid).map_or(0, |one| one.memory);
            let largest = program.and_then(|one| one.pids.iter().copied().max_by_key(size));
            self.picked = largest.map(|pid| Pick::Row(Key::Process(pid)));
        }
        self.rows.view = view;
        self.top = 0;
    }

    /// Lets the rows of the page do something with the one that is picked.
    fn with_rows(&mut self, act: impl FnOnce(&mut Rows, &[Row])) {
        let Some(Pick::Row(key)) = &self.picked else {
            self.said = Some("Pick a row first, with ↑ and ↓.".into());
            return;
        };
        self.rows.picked = Some(key.clone());
        act(&mut self.rows, &self.shown);
        self.picked = self.rows.picked.clone().map(Pick::Row);
    }

    /// Folds or unfolds what the picked row belongs to. The mark goes to the row that stays.
    fn fold(&mut self) {
        match self.picked.clone() {
            Some(Pick::Rule(name)) => self.switch_rule(&name),
            Some(Pick::Row(_)) if self.page == Page::Processes => self.with_rows(Rows::toggle),
            Some(Pick::Row(key)) => {
                let Some(id) = self.group_of(&key) else {
                    return;
                };
                let name = self.model.groups[id].name.to_string();
                if !self.opened.remove(&name) {
                    self.opened.insert(name.clone());
                }
                self.picked = Some(Pick::Row(match key {
                    Key::Process(_) if self.has_one_process(id) => key,
                    _ => Key::Group(name),
                }));
            }
            Some(_) => {}
            None => self.said = Some("Pick a row first, with ↑ and ↓.".into()),
        }
    }

    fn has_one_process(&self, id: Gid) -> bool {
        self.model
            .program(id)
            .is_none_or(|program| program.pids.len() < 2)
    }

    fn fold_one(&mut self, key: &Key) {
        match key {
            Key::Group(name) if self.page != Page::Processes => {
                if !self.opened.remove(name) {
                    self.opened.insert(name.clone());
                }
            }
            _ => self.rows.toggle_one(key),
        }
    }

    fn fold_all(&mut self) {
        if self.page != Page::Processes {
            if self.opened.is_empty() {
                let names = self.model.groups.iter().map(|group| group.name.to_string());
                self.opened = names.collect();
            } else {
                self.opened.clear();
                self.picked = None;
            }
            return;
        }
        // The tree keeps its first level: a single row would help nobody.
        let least = usize::from(self.rows.view == View::Tree);
        let is_open = |row: &&Row| row.fold == Some(false) && row.depth >= least;
        let open = self.shown.iter().filter(is_open);
        let open: Vec<Key> = open.map(|row| row.key.clone()).collect();
        if open.is_empty() {
            // Nothing is open, so this opens everything.
            self.rows.toggle_all(&[]);
            return;
        }
        open.iter().for_each(|key| self.rows.toggle_one(key));
        if let Some(Pick::Row(key)) = &self.picked
            && let Some(at) = self.shown.iter().position(|row| row.key == *key)
        {
            let mut above = self.shown[..=at].iter().rev();
            let stays = above.find(|row| row.depth <= least);
            self.picked = stays.map(|row| Pick::Row(row.key.clone()));
        }
    }

    /// Whether the key that folds all would open all.
    pub fn is_all_folded(&self) -> bool {
        let least = usize::from(self.rows.view == View::Tree);
        let is_open = |row: &Row| row.fold == Some(false) && row.depth >= least;
        !self.shown.iter().any(is_open)
    }

    /// Moves the cursor of the live pages, which starts at now.
    fn move_cursor(&mut self, by: i64) {
        let last = self.model.newest();
        let step = self.column as i64;
        let at = self.cursor.unwrap_or(last) + by * step;
        self.cursor = Some(at.max(self.from + step / 2)).filter(|at| *at < last);
    }

    /// To the busiest moment of the picked program, or of the whole machine.
    fn go_to_peak(&mut self) {
        let field = if self.rows.sort == Sort::Memory {
            MEMORY
        } else {
            CPU
        };
        let width = ((self.model.newest() - self.from) as f64 / self.column).ceil() as u16;
        let scene = crate::scene::Scene::live(&self.model, None, width);
        let peak = match &self.picked {
            Some(Pick::Row(Key::Process(pid))) => scene.peak(|one| one.process(*pid)[field]),
            _ => match self.lit() {
                Some(id) => scene.peak(|one| one.group(id)[field]),
                None => scene.peak(|one| one.total[field]),
            },
        };
        self.cursor = peak.map(|peak| peak.0);
    }

    /// Enter, or a second click.
    fn open(&mut self) {
        match self.picked.clone() {
            Some(Pick::Row(key)) => self.look_at(key),
            Some(Pick::Rule(name)) => self.switch_rule(&name),
            Some(Pick::Alert(at)) => {
                let time = alerts::firing(self).get(at).map(|alert| alert.since);
                time.into_iter().for_each(|time| self.show_time(time));
            }
            Some(Pick::Service(_) | Pick::Container(_) | Pick::Port(_)) => {
                let id = self.lit().filter(|id| self.model.program(*id).is_some());
                match id {
                    Some(id) => {
                        let name = self.model.groups[id].name.to_string();
                        self.look_at(Key::Group(name));
                    }
                    None => self.open_past(),
                }
            }
            Some(Pick::Event(_) | Pick::Core(_) | Pick::Title) | None => {}
        }
    }

    /// What does not run has nothing to look at, but a time when it ended.
    fn open_past(&mut self) {
        let since = match &self.picked {
            Some(Pick::Service(name)) => {
                let mut all = self.model.now.services.iter();
                all.find(|one| one.name == *name)
                    .and_then(|service| service.since)
            }
            _ => None,
        };
        match since {
            Some(since) => self.show_time(since),
            None => self.said = Some("No process of it is known.".into()),
        }
    }

    fn look_at(&mut self, key: Key) {
        let Some(id) = self.group_of(&key) else {
            return;
        };
        let program = self.model.program(id);
        let pids = program.map_or(Vec::new(), |one| one.pids.clone());
        let pid = match (&key, &pids[..]) {
            (Key::Process(pid), _) | (_, [pid]) => Some(*pid),
            _ => None,
        };
        if let Some(pid) = pid {
            self.ask(
                Asked::Details(pid),
                json!({"type": "processDetails", "pid": pid}),
            );
        }
        if let Some(unit) = self.service_of(id).map(|one| one.name.clone()) {
            let query = json!({"service": unit, "after": null, "before": null, "limit": 100});
            self.ask(Asked::Log(id), json!({"type": "logs", "query": query}));
        }
        let before = self.close.replace(Close::new(key, id));
        self.before.push((before, self.picked.take()));
        self.top = 0;
        self.watch();
    }

    /// Undoes one thing at a time, and ends on the overview.
    fn leave(&mut self) {
        if self.cursor.take().is_some() {
        } else if self.has_cores {
            self.has_cores = false;
            (self.picked, self.top) = (None, 0);
        } else if self.close.is_some() {
            (self.close, self.picked) = self.before.pop().unwrap_or_default();
            self.watch();
        } else if self.picked.take().is_some() {
            self.top = 0;
        } else if !self.rows.filter.is_empty() {
            self.rows.filter.clear();
        } else if self.drive.take().is_some() | self.adapter.take().is_some() {
        } else if self.page != Page::Overview {
            self.go(Page::Overview);
        }
    }

    /// The only process that is picked or looked at.
    fn one_process(&self) -> Option<&Process> {
        let picked = match &self.picked {
            Some(Pick::Row(key)) => Some(key),
            _ => None,
        };
        let pid = match picked.or(self.close.as_ref().map(|close| &close.key))? {
            Key::Process(pid) => *pid,
            Key::Group(name) => {
                let program = self.model.program(self.model.id(name)?)?;
                *program.pids.first().filter(|_| program.pids.len() == 1)?
            }
        };
        self.model.process(pid)
    }

    fn end(&mut self) {
        self.request = self.one_process().map(Request::end);
        if self.request.is_none() {
            let is_group = matches!(self.picked, Some(Pick::Row(Key::Group(_))));
            self.said = Some(if is_group {
                "This is a group. Open it with Space, and pick one process.".into()
            } else {
                "Pick a running process first, with ↑ and ↓.".into()
            });
        }
    }

    fn restart(&mut self) {
        let picked = match &self.picked {
            Some(Pick::Service(name)) => Some(name.clone()),
            _ => None,
        };
        let of_close = || {
            let id = self.close.as_ref()?.group;
            self.service_of(id).map(|one| one.name.clone())
        };
        if let Some(name) = picked.or_else(of_close) {
            self.request = Some(Request::restart(&name));
        } else if self.page == Page::Services || self.close.is_some() {
            self.said = Some("Pick a service first, with ↑ and ↓.".into());
        }
    }

    fn switch_rule(&mut self, name: &str) {
        let mut all = self.extra().rules.iter();
        if let Some(rule) = all.find(|rule| rule.settings.name == name) {
            let request = json!({"type": "switchRule", "name": name, "on": !rule.on});
            self.ask(Asked::Switched, request);
        }
    }

    fn ask(&mut self, what: Asked, request: Value) {
        let answer = self.api().call(request);
        self.asked.push((what, answer));
    }

    /// Takes the answers that have arrived.
    fn take_answers(&mut self) {
        for (what, answer) in std::mem::take(&mut self.asked) {
            let Some(result) = answer.poll() else {
                self.asked.push((what, answer));
                continue;
            };
            let close = self.close.as_mut();
            match (what, result) {
                (Asked::Switched, Ok(_)) => {
                    self.ask(Asked::Rules, json!({"type": "alertRules"}));
                }
                (Asked::Rules, Ok(rules)) => {
                    if let Ok(rules) = serde_json::from_value(rules) {
                        self.machine.extra.rules = rules;
                    }
                }
                (Asked::Details(pid), Ok(details)) => {
                    if let Some(close) = close
                        && let Ok(details) = serde_json::from_value(details)
                    {
                        close.details = Some((pid, details));
                    }
                }
                (Asked::Log(id), Ok(log)) => {
                    if let Some(close) = close.filter(|close| close.group == id) {
                        close.log = serde_json::from_value(log).unwrap_or_default();
                        close.log.reverse();
                    }
                }
                (Asked::Switched | Asked::Rules, Err(why)) => {
                    self.said = Some(format!("The rule stays as it is. {why}"));
                }
                // A process of someone else, or a system without a log. The page has the rest.
                (Asked::Details(_) | Asked::Log(_), Err(_)) => {}
            }
        }
    }

    fn mouse(&mut self, event: MouseEvent) -> Flow {
        let at = (event.column, event.row).into();
        let hit = self.hits.iter().rev().find(|hit| hit.0.contains(at));
        let hit = hit.cloned();
        let mut is_changed = true;
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.said = None;
                let Some((area, hit)) = hit else {
                    return Flow::Idle;
                };
                return self.press(area, hit, event.column);
            }
            MouseEventKind::Drag(MouseButton::Left) => match hit {
                Some((area, hit @ (Hit::Strip | Hit::Chart | Hit::Live(..)))) => {
                    return self.press(area, hit, event.column);
                }
                Some((_, Hit::Calendar(Press::Day(date)))) => self.past.calendar.drag(date),
                _ => is_changed = false,
            },
            MouseEventKind::Up(MouseButton::Left) => self.past.release(),
            MouseEventKind::ScrollDown => is_changed = self.wheel(hit, 1, event.column),
            MouseEventKind::ScrollUp => is_changed = self.wheel(hit, -1, event.column),
            _ => is_changed = false,
        }
        if is_changed { Flow::Draw } else { Flow::Idle }
    }

    fn press(&mut self, area: Rect, hit: Hit, x: u16) -> Flow {
        let column = x.saturating_sub(area.x);
        match hit {
            Hit::Page(page) => self.go(page),
            Hit::View(view) => self.show(view),
            Hit::Sort(sort) => self.sort(sort),
            Hit::Graphs(graphs) => self.graphs = Some(graphs),
            Hit::Fold(key) => self.fold_one(&key),
            Hit::Switch(name) => {
                self.pick(Pick::Rule(name.clone()));
                self.switch_rule(&name);
            }
            Hit::Turn(device, by) => self.turn(device, by),
            Hit::Choose(device, at) => self.choose(device, at),
            Hit::Pick(pick) => {
                if self.picked.as_ref() == Some(&pick) && self.page != Page::History {
                    self.open();
                } else {
                    self.pick(pick);
                }
            }
            Hit::Live(from, step) => {
                let at = from + ((f64::from(column) + 0.5) * step) as i64;
                // The newest column is now, and needs no cursor.
                self.cursor = Some(at).filter(|at| at + (step as i64) <= self.model.newest());
            }
            Hit::Open(from, step) => {
                self.show_time(from + ((f64::from(column) + 0.5) * step) as i64);
            }
            Hit::Time(time) => self.show_time(time),
            Hit::Key(code) => return self.key(code.into()),
            Hit::Choice(choice) => {
                if let Some(request) = &mut self.request
                    && request.choose(choice, &self.machine.api)
                {
                    self.request = None;
                }
            }
            Hit::Close => (self.has_help, self.request) = (false, None),
            Hit::Calendar(press) => self.past.press_calendar(press),
            Hit::Range(range) => self.past.choose(range),
            Hit::Strip => {
                let whole = self.past.now - self.past.oldest;
                let part = (f64::from(column) + 0.5) / f64::from(area.width.max(1));
                self.past
                    .stand(self.past.oldest + (whole as f64 * part) as i64);
                self.scrolled = 0;
            }
            Hit::Chart => {
                self.past.stand(self.past.time(column, area.width));
                self.scrolled = 0;
            }
            Hit::Trail => {}
        }
        Flow::Draw
    }

    /// Zooms over the graphs of History, and moves lists. False when nothing moves.
    fn wheel(&mut self, hit: Option<(Rect, Hit)>, by: i32, x: u16) -> bool {
        match hit {
            Some((_, Hit::Close | Hit::Choice(_))) => return false,
            Some((area, Hit::Chart)) => {
                let time = self.past.time(x.saturating_sub(area.x), area.width);
                self.past.zoom(by, Some(time));
            }
            Some((_, Hit::Trail | Hit::Pick(Pick::Event(_)))) => {
                self.scrolled += by as isize * 3;
            }
            _ => {
                let last = self.order.len().saturating_sub(self.fits);
                self.top = self.top.saturating_add_signed(by as isize * 3).min(last);
                // The mark would pull the list back.
                let seen = self.top..self.top + self.fits;
                if self.place().is_some_and(|at| !seen.contains(&at)) {
                    self.picked = None;
                }
            }
        }
        true
    }

    /// What was asked for has been done, or not.
    fn done(&mut self) {
        let Some(request) = &mut self.request else {
            return;
        };
        if request.woken() && request.failure().is_none() {
            self.said = Some(request.text());
            if matches!(request.wish, Wish::End { .. }) {
                self.picked = None;
            }
            self.request = None;
            self.look_again();
        }
    }
}

/// The archive is asked by threads of its own. When the agent comes, they start again.
fn archive(machine: &Machine) -> (Past, Records) {
    let mut past = Past::new(machine);
    if !machine.extra.source.agent {
        // Only the log of the system is there, for as long as the system keeps it.
        past.oldest = past.now - RANGES[6].1.unwrap_or(0) - 1;
    }
    let api = machine.api.clone();
    let records = Records::new(&machine.archive, move || api.wake());
    (past, records)
}

impl kit::App for App {
    fn news(&mut self, news: News) -> Flow {
        match news {
            News::Snapshot(now) => {
                self.machine.past[0].time = now.time;
                if self.past.moved_on(now.time) {
                    self.records.renew();
                }
                self.model.push(*now);
                // The moment has left the sheet.
                self.cursor = self.cursor.filter(|at| *at > self.model.oldest());
            }
            News::Alerts(alerts) => self.machine.extra.alerts = alerts,
            News::Source(source) => {
                let is_new = source.agent && !self.has_agent();
                self.machine.extra.source = source;
                if is_new {
                    (self.past, self.records) = archive(&self.machine);
                }
            }
            News::Extra(extra) => self.machine.extra = *extra,
            News::Ended => self.has_ended = true,
        }
        Flow::Draw
    }

    fn event(&mut self, event: Input) -> Flow {
        match event {
            Input::Key(key) => self.key(key),
            Input::Mouse(event) => self.mouse(event),
            Input::Paste(text) if self.is_typing => {
                let letters = text.chars().filter(|letter| !letter.is_control());
                let letters: String = letters.collect();
                self.text().push_str(&letters);
                Flow::Draw
            }
            Input::Resize(..) => Flow::Draw,
            _ => Flow::Idle,
        }
    }

    fn woken(&mut self) -> Flow {
        if self.past.woken() {
            self.records.renew();
        }
        self.records.woken(&mut self.model);
        self.take_answers();
        self.done();
        Flow::Draw
    }

    fn draw(&mut self, frame: &mut Frame) {
        self.hits.clear();
        let area = frame.area();
        shell::draw(self, frame.buffer_mut(), area);
    }
}

/// Goes through all names, with nothing chosen (all together) between the last and the first.
fn next_choice(all: &[String], now: Option<&str>, by: i32) -> Option<String> {
    let at = now.and_then(|now| all.iter().position(|one| one == now));
    let at = at.map_or(0, |at| at as i32 + 1);
    let next = (at + by).rem_euclid(all.len() as i32 + 1);
    all.get((next as usize).checked_sub(1)?).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_goes_through_all_drives_and_back_to_all() {
        let all: Vec<String> = ["/", "/boot", "/backup"].map(String::from).to_vec();
        let mut seen = Vec::new();
        let mut now = None;
        for _ in 0..4 {
            now = next_choice(&all, now.as_deref(), 1);
            seen.push(now.clone().unwrap_or("all".into()));
        }
        assert_eq!(seen, ["/", "/boot", "/backup", "all"]);
        assert_eq!(next_choice(&all, None, -1).as_deref(), Some("/backup"));
        let gone = next_choice(&all, Some("gone"), 1);
        assert_eq!(gone.as_deref(), Some("/"), "a drive can go away");
        assert_eq!(next_choice(&[], None, 1), None);
    }
}
