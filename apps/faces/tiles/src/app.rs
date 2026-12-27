//! Where the person is, what is chosen, and what arrives while the program runs. Keys and the mouse are
//! in `input.rs`.

use std::time::Duration;

use kit::calendar::Press;
use kit::rows::{self, Key, Rows, Sort};
use kit::wish::{Choice as Decision, Request};
use kit::{Alert, Answer, Api, Archive, Date, Extra, Flow, Input, Machine, Need, News, Rule};
use kit::{Snapshot, Status, Trouble};
use ratatui::Frame;
use ratatui::layout::Rect;
use serde_json::json;

use crate::choice::Choice;
use crate::closer::Closer;
use crate::model::{Gid, Kind, Model, What};
use crate::past::History;
use crate::shell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Processor,
    Memory,
    Storage,
    Network,
    Graphics,
    Heat,
    Battery,
    Programs,
    History,
    Services,
    Containers,
    Ports,
    Alerts,
}

impl Page {
    /// All that a tile can open into, with the key that does the same.
    pub const ALL: [(Self, &str, char); 13] = [
        (Self::Processor, "Processor", '1'),
        (Self::Memory, "Memory", '2'),
        (Self::Storage, "Storage", '3'),
        (Self::Network, "Network", '4'),
        (Self::Programs, "Programs", '5'),
        (Self::History, "History", '6'),
        (Self::Services, "Services", '7'),
        (Self::Containers, "Containers", '8'),
        (Self::Ports, "Ports", '9'),
        (Self::Alerts, "Alerts", '0'),
        (Self::Graphics, "Graphics", 'G'),
        (Self::Heat, "Temperature", 'T'),
        (Self::Battery, "Battery", 'B'),
    ];

    pub fn name(self) -> &'static str {
        let own = Self::ALL.iter().find(|page| page.0 == self);
        own.map_or("Home", |page| page.1)
    }

    pub fn key(self) -> Option<char> {
        let own = Self::ALL.iter().find(|page| page.0 == self);
        own.map(|page| page.2)
    }

    /// What the programs on this page are sorted by.
    pub fn what(self) -> Option<What> {
        match self {
            Self::Processor => Some(What::Cpu),
            Self::Memory => Some(What::Memory),
            Self::Storage => Some(What::Disk),
            Self::Network => Some(What::Network),
            _ => None,
        }
    }
}

/// A row that can be picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Group(Gid),
    Process(u32),
    /// By its place among all services.
    Service(usize),
    /// By its place among all containers.
    Container(usize),
    Port {
        port: u16,
        is_udp: bool,
        is_open: bool,
        pid: Option<u32>,
    },
    /// By its place in the list, worst first.
    Alert(usize),
    Rule(usize),
}

/// What a click on a part of the screen means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    /// A tile, which opens into its page.
    Tile(Page),
    Back,
    View(rows::View),
    Sort(Sort),
    Pick(Pick),
    /// Opens it at once.
    Look(Pick),
    /// The arrow of a row that can be folded.
    Fold(Pick),
    FoldAll,
    /// The drive or the adapter that is shown: the next one, or the one before.
    Turn(What, isize),
    /// The one in this place of the list.
    Choose(What, usize),
    Virtual,
    Rule(usize),
    /// A graph of the last minutes: the time of its left edge, and of one column.
    Live(i64, i64),
    /// Something that happened, and leads to its time.
    Time(i64),
    Restart,
    End,
    /// The answer to a question.
    Decide(Decision),
    /// A date in the calendar that is always on the page of the past.
    Day(Date),
    /// A graph of the past.
    Chart,
    Range(usize),
    /// Half a window earlier or later.
    Shift(i32),
    Calendar,
    Press(Press),
    Trail,
    Problems(bool),
    Now,
    /// A sheet over the page. A click beside it closes it.
    Sheet,
}

/// One place to go back to.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub page: Page,
    /// A close look at a group or a process.
    pub look: Option<Pick>,
    pub picked: Option<Pick>,
    /// The first visible row.
    pub top: usize,
}

impl Place {
    pub const fn new(page: Page) -> Self {
        Self {
            page,
            look: None,
            picked: None,
            top: 0,
        }
    }
}

/// A tile on its way to become a page, or back.
#[derive(Debug, Clone, Copy)]
pub struct Motion {
    pub tile: Rect,
    pub page: Page,
    pub is_opening: bool,
    pub step: u8,
}

impl Motion {
    /// So many pictures between a tile and its page. They are plain surfaces, so they cost next to
    /// nothing, also over a slow connection.
    pub const STEPS: u8 = 2;
    const PAUSE: Duration = Duration::from_millis(38);
}

pub struct App {
    pub model: Model,
    pub history: History,
    pub api: Api,
    archive: Archive,
    pub here: Place,
    pub before: Vec<Place>,
    /// The tile that is chosen on the home screen.
    pub chosen: Page,
    pub motion: Option<Motion>,
    /// What is known about the one that is open.
    pub closer: Closer,
    pub choice: Choice,
    pub processes: Rows,
    /// The rows of the list that folds, as they were drawn.
    pub branches: Vec<rows::Row>,
    pub filter: String,
    pub is_typing: bool,
    /// Virtual adapters have rows of their own.
    pub has_virtual: bool,
    /// All rows of the list, in the order of the screen, and how many fit.
    pub list: Vec<Pick>,
    pub fits: usize,
    /// Where the mark was, in case its row goes away.
    at: usize,
    /// What can be clicked. The last one lies on top.
    pub hits: Vec<(Rect, Hit)>,
    pub request: Option<Request>,
    /// One sentence about what happened last.
    pub said: Option<String>,
    pub is_helping: bool,
    /// A rule that is being switched, and then the new list of rules.
    switching: Option<Answer>,
    rules: Option<Answer>,
    needs: Vec<Need>,
    /// Nothing new will come.
    pub has_ended: bool,
}

impl App {
    pub fn new(machine: Machine) -> Self {
        let history = History::new(&machine);
        let mut processes = Rows::default();
        // The threads of the kernel are many and quiet.
        processes.toggle_one(&Key::Group("kernel".into()));
        processes.toggle_one(&Key::Process(2));
        let mut app = Self {
            model: Model::new(machine.extra, machine.past),
            history,
            api: machine.api,
            archive: machine.archive,
            here: Place::new(Page::Home),
            before: Vec::new(),
            chosen: Page::Processor,
            motion: None,
            closer: Closer::default(),
            choice: Choice::default(),
            processes,
            branches: Vec::new(),
            filter: String::new(),
            is_typing: false,
            has_virtual: false,
            list: Vec::new(),
            fits: 1,
            at: 0,
            hits: Vec::new(),
            request: None,
            said: None,
            is_helping: false,
            switching: None,
            rules: None,
            needs: Vec::new(),
            has_ended: false,
        };
        app.watch();
        app
    }

    /// Asks only for what is on the screen. All graphs need the first ones, also later.
    pub fn watch(&mut self) {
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
        let page = self.here.page;
        let is_all = page == Page::Home || self.here.look.is_some();
        for (need, owner) in [
            (Need::Services, Page::Services),
            (Need::Containers, Page::Containers),
            (Need::Ports, Page::Ports),
        ] {
            if is_all || page == owner {
                needs.push(need);
            }
        }
        if needs != self.needs {
            self.api.watch(&needs);
            self.needs = needs;
        }
    }

    pub fn is_wanted(&self, texts: &[&str]) -> bool {
        let want = self.filter.to_lowercase();
        want.is_empty() || texts.iter().any(|text| text.to_lowercase().contains(&want))
    }

    pub fn has_agent(&self) -> bool {
        self.model.extra.source.agent
    }

    /// The home screen itself, and not a program that was opened from there.
    pub fn is_home(&self) -> bool {
        self.here.page == Page::Home && self.here.look.is_none()
    }

    /// Whether this machine has what a page shows.
    pub fn has(&self, page: Page) -> bool {
        let now = &self.model.now;
        match page {
            Page::Graphics => !now.gpus.is_empty(),
            Page::Heat => !now.temperatures.is_empty(),
            Page::Battery => !now.batteries.is_empty(),
            _ => true,
        }
    }

    /// The alerts that are firing, worst first.
    pub fn alerts(&self) -> Vec<Alert> {
        let mut all = self.model.extra.alerts.clone();
        all.sort_by_key(|alert| {
            let trouble = Trouble::of(&alert.severity);
            std::cmp::Reverse((trouble, alert.since))
        });
        all.retain(|alert| self.is_wanted(&[&alert.rule, &alert.subject, &alert.message]));
        all
    }

    /// The group that a row stands for or belongs to, if it is in the graphs.
    pub fn group_of(&self, pick: Pick) -> Option<Gid> {
        let model = &self.model;
        let of_process = |pid| model.known(pid).and_then(|process| model.group(process));
        let id = match pick {
            Pick::Group(id) => Some(id),
            Pick::Process(pid) => of_process(pid),
            Pick::Service(at) => model.of_unit(&model.now.services.get(at)?.name),
            Pick::Container(at) => model.by_name(&model.now.containers.get(at)?.name),
            Pick::Port { pid, .. } => of_process(pid?),
            _ => None,
        };
        id.filter(|id| model.row(*id).is_some())
    }

    pub fn hit(&mut self, area: Rect, hit: Hit) {
        self.hits.push((area, hit));
    }

    /// Keeps the picked row in sight. Every list calls it when its rows are known.
    pub fn scroll(&mut self, list: Vec<Pick>, fits: usize) {
        self.list = list;
        self.fits = fits.max(1);
        let last = self.list.len().saturating_sub(1);
        if self.here.page != Page::History && self.row().is_none() {
            self.here.picked = self.list.get(self.at.min(last)).copied();
        }
        if let Some(at) = self.row() {
            self.at = at;
            self.here.top = self.here.top.clamp((at + 1).saturating_sub(self.fits), at);
        }
        self.here.top = self.here.top.min(self.list.len().saturating_sub(self.fits));
    }

    /// Where the picked row stands.
    pub fn row(&self) -> Option<usize> {
        let picked = self.here.picked?;
        self.list.iter().position(|row| *row == picked)
    }

    /// Another page has another list.
    pub fn forget_row(&mut self) {
        self.at = 0;
        self.list.clear();
        self.branches.clear();
    }

    /// The full name of the service that one looks at.
    pub fn service(&self) -> Option<&str> {
        match self.here.look.or(self.here.picked)? {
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

    /// Switches a rule on, or off. The same again undoes it.
    pub fn switch(&mut self, at: usize) {
        if let Some(rule) = self.model.extra.rules.get(at) {
            let (name, on) = (&rule.settings.name, !rule.on);
            let request = json!({"type": "switchRule", "name": name, "on": on});
            self.switching = Some(self.api.call(request));
        }
    }

    /// The answers about rules. True when there was one.
    fn hear_of_rules(&mut self) -> bool {
        if let Some(result) = self.switching.as_ref().and_then(Answer::poll) {
            self.switching = None;
            match result {
                Ok(_) => self.rules = Some(self.api.call(json!({"type": "alertRules"}))),
                Err(why) => self.said = Some(format!("The rule was not switched. {why}")),
            }
            return true;
        }
        if let Some(result) = self.rules.as_ref().and_then(Answer::poll) {
            self.rules = None;
            let rules = result.ok().map(serde_json::from_value::<Vec<Rule>>);
            if let Some(Ok(rules)) = rules {
                self.model.extra.rules = rules;
            }
            return true;
        }
        false
    }

    /// A failure stays until someone has seen it. What went well needs only a sentence.
    fn hear_of_request(&mut self) -> bool {
        let Some(request) = &mut self.request else {
            return false;
        };
        if !request.woken() {
            return false;
        }
        if request.failure().is_none() {
            self.said = Some(request.text());
            self.request = None;
        }
        true
    }

    fn agent_changed(&mut self, extra: Extra) {
        self.model.extra = extra;
        let machine = Machine {
            api: self.api.clone(),
            archive: self.archive.clone(),
            extra: self.model.extra.clone(),
            past: vec![Snapshot {
                time: self.model.now.time,
                ..Snapshot::default()
            }],
        };
        self.history = History::new(&machine);
    }
}

impl kit::App for App {
    fn news(&mut self, news: News) -> Flow {
        match news {
            News::Snapshot(now) => {
                self.model.push(*now);
                self.history.past.moved_on(self.model.now.time);
            }
            News::Alerts(alerts) => self.model.extra.alerts = alerts,
            News::Source(source) => {
                let had = self.has_agent();
                self.model.extra.source = source;
                if had && !self.has_agent() {
                    // Nobody follows them any more.
                    let extra = &self.model.extra;
                    self.agent_changed(Extra {
                        source: extra.source.clone(),
                        status: Status {
                            oldest: None,
                            ..extra.status.clone()
                        },
                        ..Extra::default()
                    });
                }
            }
            News::Extra(extra) => {
                let is_new = extra.source.agent && self.model.extra.status.oldest.is_none();
                if is_new {
                    self.agent_changed(*extra);
                } else {
                    self.model.extra = *extra;
                }
            }
            News::Ended => self.has_ended = true,
        }
        Flow::Draw
    }

    fn event(&mut self, event: Input) -> Flow {
        let flow = self.input(event);
        self.watch();
        flow
    }

    fn woken(&mut self) -> Flow {
        let is_new = [
            self.hear_of_request(),
            self.hear_of_rules(),
            self.closer.woken(),
            self.history.woken(&mut self.model),
        ];
        if is_new.contains(&true) {
            Flow::Draw
        } else {
            Flow::Idle
        }
    }

    fn pause(&self) -> Option<Duration> {
        self.motion.map(|_| Motion::PAUSE)
    }

    fn draw(&mut self, frame: &mut Frame) {
        shell::draw(self, frame.area(), frame.buffer_mut());
    }
}
