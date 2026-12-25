//! What the person has chosen, and what keys and the mouse do.

use std::collections::{HashMap, HashSet};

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

use crate::close::Look;
use crate::land::Plan;
use crate::map::{Measure, Town};
use crate::model::{Gid, KERNEL, Kind, Model, Who, unit_name};
use crate::records::Records;
use crate::{alerts, lists, parts, shell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Map,
    Computer,
    Processes,
    Services,
    Containers,
    Ports,
    History,
    Alerts,
}

pub const PAGES: [(Page, &str); 8] = [
    (Page::Map, "Map"),
    (Page::Computer, "Computer"),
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

/// A part of a page that folds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// Services or containers that do not run.
    Stopped,
    /// Ports that others can reach, and those that only this machine can.
    Open,
    Local,
}

/// A row that can be picked. It stays the same when the order changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Pick {
    /// A group or a process.
    Row(Key),
    /// The block of all small programs, and the one of the system.
    Small,
    System,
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
    /// The arrow of a group, a branch or a part of the page.
    Fold(Pick),
    /// The next drive or adapter, or the one before.
    Drive(i32),
    DriveAt(usize),
    Adapter(i32),
    AdapterAt(usize),
    Virtuals,
    /// What the area of the blocks means.
    Measure(Measure),
    /// A live graph: the time of its left edge and of one column.
    Live(i64, i64),
    /// Something that happened, and leads to its time.
    Time(i64),
    /// A word that stands for a key.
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
    pub look: Option<Look>,
    /// Where Esc leads back to: what was looked at before, and the row that was picked.
    before: Vec<(Option<Look>, Option<Pick>)>,
    pub picked: Option<Pick>,
    /// Which processes there are to see. The order and the filter are for all pages.
    pub rows: Rows,
    pub containers: Rows,
    /// What the area of the blocks means.
    pub measure: Measure,
    /// The map shows the small programs, and nothing else.
    pub is_small_open: bool,
    /// Where the blocks stand on each map. They are kept, so that nothing jumps.
    pub plans: HashMap<Town, Plan<Who>>,
    /// The blocks of the last picture, for the arrows.
    pub blocks: Vec<(Rect, Pick)>,
    /// The block under the mouse.
    hovered: Option<Pick>,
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
            page: Page::Map,
            look: None,
            before: Vec::new(),
            picked: None,
            rows,
            containers: Rows::default(),
            measure: Measure::Memory,
            is_small_open: false,
            plans: HashMap::new(),
            blocks: Vec::new(),
            hovered: None,
            shown: Vec::new(),
            order: Vec::new(),
            top: 0,
            fits: 1,
            folded: HashSet::new(),
            drive: None,
            adapter: None,
            has_virtuals: false,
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
            _ if self.look.is_some() => needs.extend([Need::Services, Need::Ports]),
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

    /// The program of what is picked.
    pub fn picked_group(&self) -> Option<Gid> {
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

    /// The chosen drive and adapter, as their places in the model.
    pub fn chosen_drive(&self) -> Option<usize> {
        let drive = self.drive.as_ref()?;
        self.model.drives.iter().position(|one| one == drive)
    }

    pub fn chosen_adapter(&self) -> Option<usize> {
        let adapter = self.adapter.as_ref()?;
        let mut all = self.model.adapters.iter();
        all.position(|one| one.0 == *adapter)
    }

    /// For a page that is drawn on a longer sheet of paper: the places to click since then move with it.
    pub fn hits_before(&self) -> usize {
        self.hits.len()
    }

    pub fn move_hits(&mut self, since: usize, area: Rect, up: u16) {
        for (spot, _) in &mut self.hits[since..] {
            let seen = Rect {
                y: area.y + up,
                ..area
            }
            .intersection(*spot);
            *spot = Rect {
                y: seen.y.saturating_sub(up),
                ..seen
            };
        }
    }

    /// This page is a picture and has no rows to pick.
    pub fn scroll_page_only(&mut self) {
        self.order.clear();
    }

    fn turn_drive(&mut self, by: i32) {
        self.drive = next_choice(&self.model.drives, self.drive.as_deref(), by);
    }

    /// Goes through the adapters in sight, so the virtual ones only take part when they are shown.
    fn turn_adapter(&mut self, by: i32) {
        let shown = parts::adapters(self);
        let names: Vec<String> = shown
            .into_iter()
            .map(|at| self.model.adapters[at].0.clone())
            .collect();
        self.adapter = next_choice(&names, self.adapter.as_deref(), by);
    }

    fn turn_virtuals(&mut self) {
        self.has_virtuals = !self.has_virtuals;
        let chosen = self.chosen_adapter();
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
            None if by == -1 => last,
            None if by == 1 => self.top.min(last),
            None => self.top.saturating_add_signed(by).min(last),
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
            return;
        }
        self.picked = Some(pick);
    }

    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.look = None;
        self.before.clear();
        self.picked = None;
        self.is_small_open = false;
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
            KeyCode::Char(page @ '1'..='8') => {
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
            _ if self.page == Page::History && self.look.is_none() => self.past_key(key),
            _ => self.live_key(key),
        }
        Flow::Draw
    }

    /// The keys that work on all pages, below those that only one page has.
    fn any_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Char('d') => self.turn_drive(1),
            KeyCode::Char('D') => self.turn_drive(-1),
            KeyCode::Char('n') => self.turn_adapter(1),
            KeyCode::Char('N') => self.turn_adapter(-1),
            KeyCode::Char('v') => self.turn_virtuals(),
            KeyCode::Char('s') if self.has_map() => self.measure = self.measure.next(1),
            KeyCode::Char('S') if self.has_map() => self.measure = self.measure.next(3),
            KeyCode::Char('s') => self.turn_sort(1),
            KeyCode::Char('S') => self.turn_sort(Sort::ALL.len() - 1),
            _ => {}
        }
    }

    /// Whether the arrows walk over a map.
    pub fn has_map(&self) -> bool {
        match &self.look {
            Some(look) => matches!(look.key, Key::Group(_)),
            None => self.page == Page::Map,
        }
    }

    /// To the next block in a direction: the closest one, and rather straight ahead.
    fn walk(&mut self, (x, y): (i32, i32)) {
        let middle = |area: &Rect| {
            let x = i32::from(area.x) * 2 + i32::from(area.width);
            // A cell is twice as high as it is wide.
            let y = i32::from(area.y) * 4 + i32::from(area.height) * 2;
            (x, y)
        };
        let picked = self.picked.as_ref();
        let here = self.blocks.iter().find(|one| Some(&one.1) == picked);
        let Some((area, _)) = here else {
            self.picked = self.blocks.first().map(|one| one.1.clone());
            return;
        };
        let from = middle(area);
        let far = |other: &Rect| {
            let to = middle(other);
            let ahead = (to.0 - from.0) * x + (to.1 - from.1) * y;
            // How far the two are apart to the side. Those that lie side by side have none.
            let aside = if x == 0 {
                let gap = other.x.max(area.x) + 1;
                i32::from(gap) - i32::from(other.right().min(area.right()))
            } else {
                let gap = other.y.max(area.y) + 1;
                (i32::from(gap) - i32::from(other.bottom().min(area.bottom()))) * 2
            };
            (ahead > 0).then_some(ahead + aside.max(0) * 8)
        };
        let next = self
            .blocks
            .iter()
            .filter_map(|(area, pick)| Some((far(area)?, pick)));
        if let Some((_, pick)) = next.min_by_key(|one| one.0) {
            self.picked = Some(pick.clone());
        }
    }

    fn past_key(&mut self, mut key: KeyEvent) {
        match key.code {
            _ if self.past.calendar.is_open => {
                // Its rows are months and its columns are days.
                key.code = match key.code {
                    KeyCode::Up => KeyCode::PageUp,
                    KeyCode::Down => KeyCode::PageDown,
                    KeyCode::PageUp => KeyCode::Char('<'),
                    KeyCode::PageDown => KeyCode::Char('>'),
                    code => code,
                };
                self.past.key(key);
            }
            KeyCode::Char('/') => self.is_typing = true,
            KeyCode::Char('p') => self.past.peak(match self.rows.sort {
                Sort::Memory => &["memory.used_percent"],
                Sort::Disk => &["disk.read_rate", "disk.write_rate"],
                Sort::Network => &["network.down_rate", "network.up_rate"],
                Sort::Cpu | Sort::Name => &["cpu.used_percent"],
            }),
            KeyCode::Enter => match self.past.cursor {
                // A shorter time with the cursor in its middle.
                Some(at) => self.past.zoom(-1, Some(at)),
                None => self.said = Some("Click on a graph first, or use ← and →.".into()),
            },
            KeyCode::PageDown => self.scrolled += 8,
            KeyCode::PageUp => self.scrolled -= 8,
            KeyCode::Esc | KeyCode::Backspace => {
                self.scrolled = 0;
                if self.picked.take().is_none() && !self.past.leave() {
                    self.go(Page::Map);
                }
            }
            // `a` folds and opens everywhere else, but there is nothing to fold here.
            code => {
                if self.past.key(key) {
                    self.scrolled = 0;
                } else {
                    self.any_key(code);
                }
            }
        }
    }

    fn live_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Left if self.has_map() => self.walk((-1, 0)),
            KeyCode::Right if self.has_map() => self.walk((1, 0)),
            KeyCode::Up | KeyCode::Char('k') if self.has_map() => self.walk((0, -1)),
            KeyCode::Down | KeyCode::Char('j') if self.has_map() => self.walk((0, 1)),
            KeyCode::Up if self.scrolls() => self.scroll_page(-3),
            KeyCode::Down if self.scrolls() => self.scroll_page(3),
            KeyCode::PageUp if self.scrolls() => self.scroll_page(-(self.fits as isize)),
            KeyCode::PageDown if self.scrolls() => self.scroll_page(self.fits as isize),
            KeyCode::Home if self.scrolls() => self.scroll_page(isize::MIN),
            KeyCode::End if self.scrolls() => self.scroll_page(isize::MAX),
            KeyCode::Left => self.close(),
            KeyCode::Right => self.open_up(),
            KeyCode::Char('/') => {
                if self.look.is_some() || matches!(self.page, Page::Map | Page::Computer) {
                    self.go(Page::Processes);
                }
                self.is_typing = true;
            }
            KeyCode::PageDown => self.step(self.fits as isize),
            KeyCode::PageUp => self.step(-(self.fits as isize)),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char(view @ ('g' | 't' | 'l')) if self.page == Page::Processes => {
                let view = VIEWS.iter().find(|one| one.1 == view);
                view.into_iter().for_each(|view| self.show(view.0));
            }
            KeyCode::Char('c') => self.go(Page::Computer),
            KeyCode::Char(' ') => self.fold(),
            KeyCode::Char('a') => self.fold_all(),
            KeyCode::Char('x') => self.end(),
            KeyCode::Char('r') => self.restart(),
            KeyCode::Enter => self.open(),
            KeyCode::Esc | KeyCode::Backspace => self.leave(),
            code => self.any_key(code),
        }
    }

    /// Pages that are pictures and no lists move as a whole.
    fn scrolls(&self) -> bool {
        self.look.is_some() || self.page == Page::Computer
    }

    /// The page itself knows where its end is.
    fn scroll_page(&mut self, by: isize) {
        self.top = self.top.saturating_add_signed(by);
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
            None => self.said = Some("Pick a row first, with ↑ and ↓.".into()),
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
            Page::Map | Page::Computer | Page::History | Page::Alerts => {}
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

    /// Enter, or a second click.
    fn open(&mut self) {
        match self.picked.clone() {
            Some(Pick::Row(key)) => self.look_at(key),
            Some(Pick::Small) => (self.is_small_open, self.picked) = (true, None),
            Some(Pick::System) => self.go(Page::Computer),
            Some(Pick::Section(section)) => self.fold_section(section),
            Some(Pick::Rule(name)) => self.switch_rule(&name),
            Some(Pick::Alert(at)) => {
                let time = alerts::firing(self).get(at).map(|alert| alert.since);
                time.into_iter().for_each(|time| self.show_time(time));
            }
            Some(Pick::Service(_) | Pick::Container(_) | Pick::Port(_)) => {
                let id = self.picked_group();
                match id.filter(|id| self.model.program(*id).is_some()) {
                    Some(id) => {
                        let name = self.model.groups[id].name.to_string();
                        self.look_at(Key::Group(name));
                    }
                    None => self.open_past(),
                }
            }
            Some(Pick::Event(_)) | None => {}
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
        // A program with one process is that process.
        let key = match (key, pids.as_slice()) {
            (Key::Group(_), [pid]) => Key::Process(*pid),
            (key, _) => key,
        };
        // The largest process speaks for its group.
        let size = |pid: &u32| self.model.process(*pid).map_or(0, |one| one.memory);
        let main = match &key {
            Key::Process(pid) => Some(*pid),
            Key::Group(_) => pids.iter().copied().max_by_key(size),
        };
        if let Some(pid) = main {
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

    /// Undoes one thing at a time, and ends on the map.
    fn leave(&mut self) {
        if self.look.is_some() {
            (self.look, self.picked) = self.before.pop().unwrap_or_default();
            self.watch();
        } else if self.picked.take().is_some() {
            self.top = 0;
        } else if !self.rows.filter.is_empty() {
            self.rows.filter.clear();
        } else if self.is_small_open {
            (self.is_small_open, self.picked) = (false, Some(Pick::Small));
        } else if self.drive.take().is_some() | self.adapter.take().is_some() {
        } else if self.page != Page::Map {
            self.go(Page::Map);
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
            let is_group =
                matches!(self.picked, Some(Pick::Row(Key::Group(_)))) || self.look.is_some();
            self.said = Some(if is_group {
                "It has several processes. Open it with enter, and pick one.".into()
            } else {
                "Pick a program or a process first, with the arrows.".into()
            });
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
                Some((area, hit @ (Hit::Strip | Hit::Chart))) => {
                    return self.press(area, hit, event.column);
                }
                Some((_, Hit::Calendar(Press::Day(date)))) => self.past.calendar.drag(date),
                _ => is_changed = false,
            },
            MouseEventKind::Up(MouseButton::Left) => self.past.release(),
            MouseEventKind::Moved => is_changed = self.hover(hit.map(|hit| hit.1)),
            MouseEventKind::ScrollDown => is_changed = self.wheel(hit, 1, event.column),
            MouseEventKind::ScrollUp => is_changed = self.wheel(hit, -1, event.column),
            _ => is_changed = false,
        }
        if is_changed { Flow::Draw } else { Flow::Idle }
    }

    /// The mouse goes over the map and picks blocks. False when nothing changed.
    fn hover(&mut self, hit: Option<Hit>) -> bool {
        let over = match hit {
            Some(Hit::Pick(pick)) if self.has_map() => Some(pick),
            _ => None,
        };
        if over == self.hovered {
            return false;
        }
        self.hovered.clone_from(&over);
        let is_new = over.is_some() && over != self.picked && self.request.is_none();
        if is_new {
            self.picked = over;
        }
        is_new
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
            Hit::Measure(measure) => self.measure = measure,
            Hit::Drive(by) => self.turn_drive(by),
            Hit::Adapter(by) => self.turn_adapter(by),
            // A second click on the chosen one shows all of them again.
            Hit::DriveAt(at) => {
                let name = self.model.drives.get(at).cloned();
                self.drive = name.filter(|name| Some(name) != self.drive.as_ref());
            }
            Hit::AdapterAt(at) => {
                let name = self.model.adapters.get(at).map(|one| one.0.clone());
                self.adapter = name.filter(|name| Some(name) != self.adapter.as_ref());
            }
            Hit::Virtuals => self.turn_virtuals(),
            Hit::Pick(pick) => {
                if self.picked.as_ref() == Some(&pick) && self.page != Page::History {
                    self.open();
                } else {
                    self.pick(pick);
                }
            }
            Hit::Live(from, step) => {
                self.show_time(from + i64::from(column) * step + step / 2);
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
        }
        Flow::Draw
    }

    /// Zooms over the graphs of History, and moves lists. False when nothing moves.
    fn wheel(&mut self, hit: Option<(Rect, Hit)>, by: i32, x: u16) -> bool {
        match hit {
            Some((_, Hit::Close | Hit::Choice(_) | Hit::Calendar(_))) => return false,
            Some((area, Hit::Chart)) => {
                let time = self.past.time(x.saturating_sub(area.x), area.width);
                self.past.zoom(by, Some(time));
            }
            Some((_, Hit::Trail | Hit::Pick(Pick::Event(_)))) => {
                self.scrolled += by as isize * 3;
            }
            _ if self.scrolls() => self.scroll_page(by as isize * 3),
            _ if self.page == Page::Map => return false,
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
