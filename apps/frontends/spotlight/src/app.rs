//! What the person has chosen, and what keys and the mouse do.

use std::collections::HashSet;

use kit::calendar::Press;
use kit::rows::{Key, Row, Rows, Sort, View};
use kit::wish::{Choice, Request, Wish};
use kit::{Answer, Api, Extra, Flow, Input, Machine, Need, News, Past, Process, Service, Snapshot};
use ratatui::Frame;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use serde_json::{Value, json};

use crate::alerts;
use crate::lists;
use crate::look::Look;
use crate::model::{Gid, KERNEL, Kind, Model, unit_name};
use crate::records::Records;
use crate::scene::Axis;
use crate::sheets;

/// A part of the machine that can stand on the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Cpu,
    Memory,
    Disk,
    Network,
    Graphics,
    Heat,
    Battery,
}

impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Disk => "Disk",
            Self::Network => "Network",
            Self::Graphics => "Graphics",
            Self::Heat => "Heat",
            Self::Battery => "Battery",
        }
    }
}

/// An entry of the list, and what stands on the stage for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Now(Part),
    Processes,
    Services,
    Containers,
    Ports,
    History,
    Alerts,
}

/// The entries below the parts, with their keys.
pub const PAGES: [(Page, char, &str); 6] = [
    (Page::Processes, '2', "Processes"),
    (Page::Services, '3', "Services"),
    (Page::Containers, '4', "Containers"),
    (Page::Ports, '5', "Ports"),
    (Page::History, '6', "History"),
    (Page::Alerts, '7', "Alerts"),
];

pub const VIEWS: [(View, char, &str); 3] = [
    (View::Groups, 'g', "groups"),
    (View::Tree, 't', "tree"),
    (View::List, 'l', "list"),
];

/// A part of a page that folds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// Services or containers that do not run.
    Stopped,
    /// Ports that others can reach, and those that only this machine can.
    Open,
    Local,
}

/// Something on the stage that can be picked. It stays the same when the order changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Pick {
    /// A lane of History.
    Part(Part),
    /// A group or a process.
    Row(Key),
    /// By its full name.
    Service(String),
    Container(String),
    Port(lists::PortKey),
    Section(Section),
    Alert(usize),
    Rule(String),
    /// By its place in the trail of History.
    Event(usize),
}

/// What a click on a part of the screen means.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Page(Page),
    View(View),
    Sort(Sort),
    Pick(Pick),
    /// The arrow of a group or a branch.
    Fold(Pick),
    FoldAll,
    /// The next drive or adapter, or the one before.
    Turn(Part, i32),
    /// This drive or adapter.
    Choose(Part, usize),
    Virtuals,
    /// Gives the whole stage to the cores.
    Cores,
    /// A live graph: the time of its left edge and of one column.
    Live(i64, i64),
    /// Something that happened, and leads to its time.
    Time(i64),
    /// A word in the list of keys.
    Key(KeyCode),
    /// The answer to a question.
    Choice(Choice),
    /// Closes what lies over the page.
    Close,
    Rule(String),
    Calendar(Press),
    Range(usize),
    /// The strip of all records.
    Strip,
    /// A graph in History.
    Chart,
    Trail,
    Problems(bool),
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
    /// The part that was on the stage last, for the way back to it.
    part: Part,
    /// The part that History shows large.
    pub lane: Part,
    /// A close look at a group or a process.
    pub look: Option<Look>,
    /// Where Esc leads back to: what was looked at before, and the row that was picked.
    before: Vec<(Option<Look>, Option<Pick>)>,
    /// With nothing picked, the arrows walk through the list at the side.
    pub picked: Option<Pick>,
    /// Which processes there are to see. The order and the filter are for all pages.
    pub rows: Rows,
    pub containers: Rows,
    /// The cores have the whole stage.
    pub has_cores: bool,
    /// The rows of the last picture, for the keys that fold.
    pub shown: Vec<Row>,
    /// Everything that can be picked, from top to bottom.
    pub order: Vec<Pick>,
    /// The first row in sight of a list, and how many fit.
    pub top: usize,
    pub fits: usize,
    pub folded: HashSet<Section>,
    /// The chosen drive and adapter by name. None is all of them together.
    drive: Option<String>,
    adapter: Option<String>,
    pub has_virtuals: bool,
    /// The time that the live graphs are read at.
    pub cursor: Option<i64>,
    /// How long one column of the live graphs lasts.
    pub column: i64,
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
    /// Services, containers and ports are read once, for their numbers in the list.
    is_counting: bool,
}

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
            page: Page::Now(Part::Cpu),
            part: Part::Cpu,
            lane: Part::Cpu,
            look: None,
            before: Vec::new(),
            picked: None,
            rows,
            containers: Rows::default(),
            shown: Vec::new(),
            order: Vec::new(),
            top: 0,
            fits: 1,
            folded: HashSet::new(),
            has_cores: false,
            drive: None,
            adapter: None,
            has_virtuals: false,
            cursor: None,
            column: 1000,
            is_typing: false,
            scrolled: 0,
            hits: Vec::new(),
            request: None,
            has_help: false,
            said: None,
            has_ended: false,
            asked: Vec::new(),
            needs: Vec::new(),
            is_counting: false,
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
            _ if self.look.is_some() => needs.extend([Need::Services, Need::Ports]),
            Page::Services => needs.push(Need::Services),
            Page::Containers => needs.push(Need::Containers),
            Page::Ports => needs.push(Need::Ports),
            _ => {}
        }
        if self.is_counting {
            needs.retain(|need| !COUNTED.contains(need));
            needs.extend(COUNTED);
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

    /// The group of what is picked, which lights up in all graphs.
    pub fn lit(&self) -> Option<Gid> {
        match self.picked.as_ref()? {
            Pick::Row(key) => self.group_of(key),
            Pick::Service(name) => self.model.id(&unit_name(name)?),
            Pick::Container(name) => self.model.id(name),
            Pick::Port(port) => self.model.id_of(self.model.process(port.pid?)?),
            _ => None,
        }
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

    pub fn live_graph(&mut self, graph: Rect, axis: &Axis) {
        self.hit(graph, Hit::Live(axis.from, axis.step as i64));
    }

    /// What this machine has, in the order of the list.
    pub fn parts(&self) -> Vec<Part> {
        let now = &self.model.now;
        let all = [
            (Part::Cpu, true),
            (Part::Memory, now.memory.is_some()),
            (Part::Disk, !self.model.drives.is_empty()),
            (Part::Network, !self.model.adapters.is_empty()),
            (Part::Graphics, !now.gpus.is_empty()),
            (Part::Heat, !self.model.sensors.is_empty()),
            (Part::Battery, !now.batteries.is_empty()),
        ];
        let there = all.into_iter().filter(|one| one.1).map(|one| one.0);
        there.collect()
    }

    /// All entries of the list, from top to bottom.
    pub fn pages(&self) -> Vec<Page> {
        let parts = self.parts().into_iter().map(Page::Now);
        parts.chain(PAGES.map(|page| page.0)).collect()
    }

    fn walk(&mut self, by: isize) {
        let pages = self.pages();
        let at = pages.iter().position(|page| *page == self.page);
        let next = at.unwrap_or(0).saturating_add_signed(by);
        if let Some(page) = pages.get(next.min(pages.len() - 1)) {
            self.go(*page);
        }
    }

    /// The chosen drive or adapter, as its place in the model.
    pub fn chosen(&self, part: Part) -> Option<usize> {
        match part {
            Part::Disk => {
                let drive = self.drive.as_ref()?;
                self.model.drives.iter().position(|one| one == drive)
            }
            Part::Network => {
                let adapter = self.adapter.as_ref()?;
                let mut all = self.model.adapters.iter();
                all.position(|one| one.0 == *adapter)
            }
            _ => None,
        }
    }

    pub fn chosen_name(&self, part: Part) -> String {
        match (part, &self.drive, &self.adapter) {
            (Part::Disk, Some(name), _) | (Part::Network, _, Some(name)) => name.clone(),
            (Part::Disk, ..) if self.model.drives.len() == 1 => self.model.drives[0].clone(),
            (Part::Disk, ..) => format!("all {} drives", self.model.drives.len()),
            _ => {
                let mut real = self.model.adapters.iter().filter(|one| one.1);
                match (real.next(), real.count()) {
                    (Some(only), 0) => only.0.clone(),
                    (_, more) => format!("all {} adapters", more + 1),
                }
            }
        }
    }

    /// The next drive or adapter. From another page, this first leads to them.
    fn turn(&mut self, part: Part, by: i32) {
        match self.page {
            Page::History if self.lane != part => {
                if self.parts().contains(&part) {
                    self.lane = part;
                }
            }
            page if page != Page::History && page != Page::Now(part) => {
                if self.parts().contains(&part) {
                    self.go(Page::Now(part));
                }
            }
            _ if part == Part::Disk => {
                self.drive = next_choice(&self.model.drives, self.drive.as_deref(), by);
            }
            _ => self.turn_adapter(by),
        }
    }

    /// Goes through the adapters in sight, so the virtual ones only take part when they are shown.
    fn turn_adapter(&mut self, by: i32) {
        let names: Vec<String> = self
            .adapters()
            .map(|at| self.model.adapters[at].0.clone())
            .collect();
        self.adapter = next_choice(&names, self.adapter.as_deref(), by);
    }

    /// The adapters in sight, as places in the model: the real ones, and the virtual ones on demand.
    pub fn adapters(&self) -> impl Iterator<Item = usize> {
        let all = self.model.adapters.iter().enumerate();
        // A machine can have virtual ones only, such as a small rented server.
        let has_real = self.model.adapters.iter().any(|one| one.1);
        let has_all = self.has_virtuals || !has_real;
        let real = all.clone().filter(|one| one.1.1);
        let others = all.filter(move |one| !one.1.1 && has_all);
        real.chain(others).map(|one| one.0)
    }

    fn turn_virtuals(&mut self) {
        if self.page != Page::Now(Part::Network) {
            return self.turn(Part::Network, 1);
        }
        self.has_virtuals = !self.has_virtuals;
        let chosen = self.chosen(Part::Network);
        if !self.has_virtuals && chosen.is_some_and(|at| !self.model.adapters[at].1) {
            self.adapter = None;
        }
    }

    /// Every list calls this when its rows are known. Keeps the picked one in sight.
    pub fn scroll(&mut self, order: Vec<Pick>, fits: usize) {
        self.order = order;
        self.keep(self.place(), self.order.len(), fits);
    }

    fn place(&self) -> Option<usize> {
        let picked = self.picked.as_ref()?;
        self.order.iter().position(|one| one == picked)
    }

    /// Keeps one row of a list in sight.
    pub fn keep(&mut self, at: Option<usize>, count: usize, fits: usize) {
        self.fits = fits.max(1);
        if let Some(at) = at {
            self.top = self.top.clamp((at + 1).saturating_sub(self.fits), at);
        }
        self.top = self.top.min(count.saturating_sub(self.fits));
    }

    fn step(&mut self, by: isize) {
        let Some(last) = self.order.len().checked_sub(1) else {
            return;
        };
        let next = match self.place() {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => self.top.min(last),
        };
        self.pick(self.order[next].clone());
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
        if let Page::Now(part) = page {
            self.part = part;
        }
        (self.look, self.has_cores) = (None, false);
        self.before.clear();
        self.picked = None;
        self.cursor = None;
        self.top = 0;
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
            KeyCode::Char('1') => self.go(Page::Now(self.part)),
            KeyCode::Char(key @ '2'..='7') => {
                let page = PAGES.iter().find(|page| page.1 == key);
                page.into_iter().for_each(|page| self.go(page.0));
            }
            KeyCode::Tab => self.walk(1),
            KeyCode::BackTab => self.walk(-1),
            _ if self.page == Page::History && self.look.is_none() => self.past_key(key),
            _ => self.live_key(key),
        }
        Flow::Draw
    }

    /// The arrows walk through the list, or through the rows of the stage when one of them is picked.
    fn arrow(&mut self, by: isize) {
        if self.picked.is_some() || self.look.is_some() {
            self.step(by);
        } else {
            self.walk(by);
        }
    }

    /// The keys that work on all pages, below those that only one page has.
    fn any_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.arrow(1),
            KeyCode::Up | KeyCode::Char('k') => self.arrow(-1),
            KeyCode::Char('d') => self.turn(Part::Disk, 1),
            KeyCode::Char('D') => self.turn(Part::Disk, -1),
            KeyCode::Char('n') => self.turn(Part::Network, 1),
            KeyCode::Char('N') => self.turn(Part::Network, -1),
            KeyCode::Char('v') => self.turn_virtuals(),
            KeyCode::Char(' ') => self.fold(),
            _ => {}
        }
    }

    fn past_key(&mut self, key: KeyEvent) {
        match key.code {
            _ if self.past.calendar.is_open => _ = self.past.key(key),
            KeyCode::Char('/') => self.is_typing = true,
            KeyCode::Char('p') => {
                let metrics: &[&str] = match self.lane {
                    Part::Memory => &["memory.used_percent"],
                    Part::Disk => &["disk.read_rate", "disk.write_rate"],
                    Part::Network => &["network.down_rate", "network.up_rate"],
                    Part::Graphics => &["gpu.used_percent"],
                    Part::Heat => &["temperature.celsius"],
                    _ => &["cpu.used_percent"],
                };
                self.past.peak(metrics);
            }
            KeyCode::Enter => match self.picked {
                Some(Pick::Part(part)) => self.show_lane(part),
                Some(_) => self.closer(),
                None => self.step(1),
            },
            KeyCode::PageDown => self.scrolled += 8,
            KeyCode::PageUp => self.scrolled -= 8,
            KeyCode::Esc | KeyCode::Backspace => {
                self.scrolled = 0;
                if self.past.cursor.is_some() || self.picked.take().is_none() {
                    self.picked = None;
                    if !self.past.leave() {
                        self.go(Page::Now(self.part));
                    }
                }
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

    /// Lets a part of History take the place of the large one.
    fn show_lane(&mut self, part: Part) {
        self.lane = part;
        self.picked = Some(Pick::Part(part));
    }

    /// A shorter time with the cursor in its middle.
    fn closer(&mut self) {
        let Some(at) = self.past.cursor else {
            self.said = Some("Click on a graph first, or use ← and →.".into());
            return;
        };
        self.past.zoom(-1, Some(at));
        self.scrolled = 0;
    }

    fn live_key(&mut self, key: KeyEvent) {
        let has_time = self.look.is_some() || matches!(self.page, Page::Now(_));
        match key.code {
            KeyCode::Left | KeyCode::Right if has_time => {
                let by = if key.code == KeyCode::Left { -1 } else { 1 };
                let is_far = key.modifiers.contains(KeyModifiers::SHIFT);
                self.move_cursor(if is_far { by * 10 } else { by });
            }
            KeyCode::Left => self.close(),
            KeyCode::Right => self.open_up(),
            KeyCode::Char('h') => match self.cursor {
                Some(time) => self.show_time(time),
                None => self.said = Some("Click on a graph first, or use ← and →.".into()),
            },
            KeyCode::Char('/') => {
                let page = match self.page {
                    Page::Now(_) => Page::Processes,
                    page => page,
                };
                self.go(page);
                self.is_typing = true;
            }
            KeyCode::Char('c') => {
                // From elsewhere it leads there first, like the keys for the drives and adapters.
                if self.page != Page::Now(Part::Cpu) {
                    self.go(Page::Now(Part::Cpu));
                }
                self.turn_cores();
            }
            KeyCode::PageDown => self.step(self.fits as isize),
            KeyCode::PageUp => self.step(-(self.fits as isize)),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char(view @ ('g' | 't' | 'l')) if self.page == Page::Processes => {
                let view = VIEWS.iter().find(|one| one.1 == view);
                view.into_iter().for_each(|view| self.show(view.0));
            }
            KeyCode::Char('a') => self.fold_all(),
            KeyCode::Char('s') => self.turn_sort(1),
            KeyCode::Char('S') => self.turn_sort(Sort::ALL.len() - 1),
            KeyCode::Char('x') => self.end(),
            KeyCode::Char('r') => self.restart(),
            KeyCode::Enter => self.open(),
            KeyCode::Esc | KeyCode::Backspace => self.leave(),
            code => self.any_key(code),
        }
    }

    fn turn_cores(&mut self) {
        self.has_cores = !self.has_cores;
        (self.look, self.picked) = (None, None);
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
        (self.look, self.top) = (None, 0);
    }

    /// Lets the rows of this page do something with the one that is picked.
    fn with_rows(&mut self, act: impl FnOnce(&mut Rows, &[Row])) {
        let rows = match self.page {
            Page::Containers => &mut self.containers,
            _ => &mut self.rows,
        };
        rows.picked = match &self.picked {
            Some(Pick::Row(key)) => Some(key.clone()),
            _ => return,
        };
        act(rows, &self.shown);
        self.picked = rows.picked.clone().map(Pick::Row);
    }

    /// Folds or unfolds what the picked row belongs to. The mark goes to the row that stays.
    fn fold(&mut self) {
        match self.picked.clone() {
            Some(Pick::Section(section)) => self.fold_section(section),
            Some(Pick::Port(port)) => {
                let section = port.section();
                self.fold_section(section);
                self.picked = Some(Pick::Section(section));
            }
            Some(Pick::Rule(name)) => self.switch_rule(&name),
            Some(Pick::Row(_)) => self.with_rows(Rows::toggle),
            Some(_) => {}
            None => self.said = Some("Press enter first, then pick a row.".into()),
        }
    }

    fn fold_section(&mut self, section: Section) {
        if !self.folded.remove(&section) {
            self.folded.insert(section);
        }
    }

    /// `←` closes a group, or goes to the one that it is in.
    fn close(&mut self) {
        match self.picked.clone() {
            Some(Pick::Section(section)) => _ = self.folded.insert(section),
            Some(Pick::Port(port)) => self.picked = Some(Pick::Section(port.section())),
            _ => self.with_rows(Rows::close),
        }
    }

    /// `→` opens a group, or goes to the first row in it.
    fn open_up(&mut self) {
        match self.picked {
            Some(Pick::Section(section)) => {
                if !self.folded.remove(&section) {
                    self.step(1);
                }
            }
            _ => self.with_rows(Rows::open),
        }
    }

    /// Everything to one line each, or everything open.
    fn fold_all(&mut self) {
        match self.page {
            _ if self.look.is_some() => {}
            Page::Services => self.fold_section(Section::Stopped),
            Page::Ports => {
                let all = [Section::Open, Section::Local];
                if all.iter().all(|one| self.folded.contains(one)) {
                    all.iter().for_each(|one| _ = self.folded.remove(one));
                } else {
                    self.folded.extend(all);
                }
                self.picked = None;
            }
            Page::Processes | Page::Containers => self.fold_rows(),
            Page::Now(_) | Page::History | Page::Alerts => {}
        }
    }

    /// The tree keeps its first level: a single row would help nobody.
    fn fold_rows(&mut self) {
        let least = usize::from(self.page == Page::Processes && self.rows.view == View::Tree);
        let rows = match self.page {
            Page::Containers => &mut self.containers,
            _ => &mut self.rows,
        };
        let is_open = |row: &&Row| row.fold == Some(false) && row.depth >= least;
        let open: Vec<Key> = self
            .shown
            .iter()
            .filter(is_open)
            .map(|row| row.key.clone())
            .collect();
        if open.is_empty() {
            // Nothing is open, so this opens everything.
            rows.toggle_all(&[]);
            return;
        }
        open.iter().for_each(|key| rows.toggle_one(key));
        // The mark goes to the row that stays.
        if let Some(Pick::Row(key)) = &self.picked
            && let Some(at) = self.shown.iter().position(|row| row.key == *key)
        {
            let mut above = self.shown[..=at].iter().rev();
            let stays = above.find(|row| row.depth <= least);
            self.picked = stays.map(|row| Pick::Row(row.key.clone()));
        }
    }

    /// Whether the button that folds all would open all.
    pub fn is_all_folded(&self) -> bool {
        let least = usize::from(self.page == Page::Processes && self.rows.view == View::Tree);
        let is_open = |row: &Row| row.fold == Some(false) && row.depth >= least;
        !self.shown.iter().any(is_open)
    }

    /// Moves the cursor of the live graphs, which starts at now.
    fn move_cursor(&mut self, by: i64) {
        let last = self.model.newest();
        let at = self.cursor.unwrap_or(last) + by * self.column;
        self.cursor = Some(at.max(self.model.oldest())).filter(|at| *at < last);
    }

    /// Enter, or a second click.
    fn open(&mut self) {
        match self.picked.clone() {
            // The first Enter leads from the list to the rows of the stage.
            None if self.order.is_empty() => {
                self.said = Some("There is nothing to open here.".into());
            }
            None => self.step(1),
            Some(Pick::Row(key)) => self.look_at(key),
            Some(Pick::Section(section)) => self.fold_section(section),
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
            Some(Pick::Event(_) | Pick::Part(_)) => {}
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
        let pids = self
            .model
            .program(id)
            .map_or(Vec::new(), |one| one.pids.clone());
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
        let look = self.look.replace(Look::new(key, id));
        self.before.push((look, self.picked.take()));
        self.top = 0;
        self.watch();
    }

    /// Undoes one thing at a time, and ends at the list.
    fn leave(&mut self) {
        if self.cursor.take().is_some() {
        } else if self.look.is_some() {
            (self.look, self.picked) = self.before.pop().unwrap_or_default();
            self.watch();
        } else if self.has_cores {
            self.has_cores = false;
        } else if self.picked.take().is_some() {
            self.top = 0;
        } else if !self.rows.filter.is_empty() {
            self.rows.filter.clear();
        } else if self.drive.take().is_some() | self.adapter.take().is_some() {
        } else if !matches!(self.page, Page::Now(_)) {
            self.go(Page::Now(self.part));
        }
    }

    /// The only process that is picked or looked at.
    fn one_process(&self) -> Option<&Process> {
        let picked = match &self.picked {
            Some(Pick::Row(key)) => Some(key),
            _ => None,
        };
        let pid = match picked.or(self.look.as_ref().map(|look| &look.key))? {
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
            self.said = Some("Pick one running process first: enter, then ↑ and ↓.".into());
        }
    }

    fn restart(&mut self) {
        let picked = match &self.picked {
            Some(Pick::Service(name)) => Some(name.clone()),
            _ => None,
        };
        let of_look = || {
            let id = self.look.as_ref()?.group;
            self.service_of(id).map(|one| one.name.clone())
        };
        if let Some(name) = picked.or_else(of_look) {
            self.request = Some(Request::restart(&name));
        } else if self.page == Page::Services || self.look.is_some() {
            self.said = Some("Pick a service first: enter, then ↑ and ↓.".into());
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
            let look = self.look.as_mut();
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
                    if let Some(look) = look
                        && let Ok(details) = serde_json::from_value(details)
                    {
                        look.details = Some((pid, details));
                    }
                }
                (Asked::Log(id), Ok(log)) => {
                    if let Some(look) = look.filter(|look| look.group == id) {
                        look.log = serde_json::from_value(log).unwrap_or_default();
                        look.log.reverse();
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
            Hit::Fold(Pick::Section(section)) => self.fold_section(section),
            Hit::Fold(Pick::Row(key)) => {
                let rows = match self.page {
                    Page::Containers => &mut self.containers,
                    _ => &mut self.rows,
                };
                rows.toggle_one(&key);
            }
            Hit::Fold(_) => {}
            Hit::FoldAll => self.fold_all(),
            Hit::Turn(part, by) => self.turn(part, by),
            Hit::Cores => self.turn_cores(),
            // A second click on the chosen one shows all of them again.
            Hit::Choose(Part::Disk, at) => {
                let name = self.model.drives.get(at).cloned();
                self.drive = name.filter(|name| Some(name) != self.drive.as_ref());
            }
            Hit::Choose(_, at) => {
                let name = self.model.adapters.get(at).map(|one| one.0.clone());
                self.adapter = name.filter(|name| Some(name) != self.adapter.as_ref());
            }
            Hit::Virtuals => self.turn_virtuals(),
            Hit::Pick(Pick::Part(part)) => self.show_lane(part),
            Hit::Pick(pick) => {
                if self.picked.as_ref() == Some(&pick) && self.page != Page::History {
                    self.open();
                } else {
                    self.pick(pick);
                }
            }
            Hit::Live(from, step) => {
                let at = from + i64::from(column) * step + step / 2;
                // The newest column is now, and needs no cursor.
                self.cursor = Some(at).filter(|at| at + step <= self.model.newest());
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
            Hit::Rule(name) => {
                self.switch_rule(&name);
                self.picked = Some(Pick::Rule(name));
            }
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
            Hit::Problems(is_on) => (self.past.only_problems, self.scrolled) = (is_on, 0),
        }
        Flow::Draw
    }

    /// Zooms over the graphs of History, and moves lists. False when nothing moves.
    fn wheel(&mut self, hit: Option<(Rect, Hit)>, by: i32, x: u16) -> bool {
        match hit {
            Some((_, Hit::Close | Hit::Choice(_))) => return false,
            Some((_, Hit::Page(_))) => self.walk(by as isize),
            Some((area, Hit::Chart)) => {
                let time = self.past.time(x.saturating_sub(area.x), area.width);
                self.past.zoom(by, Some(time));
            }
            Some((_, Hit::Trail | Hit::Pick(Pick::Event(_)))) => {
                self.scrolled += by as isize * 3;
            }
            _ if self.page == Page::History && self.look.is_none() => return false,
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

/// What the list has numbers of, without a graph.
const COUNTED: [Need; 3] = [Need::Services, Need::Containers, Need::Ports];

/// The archive is asked by threads of its own. When the agent comes, they start again.
fn archive(machine: &Machine) -> (Past, Records) {
    let past = Past::new(machine);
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
                if std::mem::take(&mut self.is_counting) {
                    self.watch();
                }
            }
            News::Alerts(alerts) => self.machine.extra.alerts = alerts,
            News::Source(source) => {
                let is_new = source.agent && !self.has_agent();
                self.machine.extra.source = source;
                if is_new {
                    (self.past, self.records) = archive(&self.machine);
                }
            }
            News::Extra(extra) => {
                self.machine.extra = *extra;
                self.is_counting = true;
                self.watch();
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
        sheets::draw(self, frame.buffer_mut(), area);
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
