//! What the person has chosen, and what arrives while the program runs. Keys and the mouse are in
//! `input.rs`.

use kit::calendar::Press;
use kit::rows::{self, Key, Rows};
use kit::wish::{Choice as Decision, Request};
use kit::{Answer, Api, Archive, Extra, Flow, Input, Machine, Need, News, Rule, Snapshot, Status};
use ratatui::Frame;
use ratatui::layout::Rect;
use serde_json::json;

use crate::choice::Choice;
use crate::closer::Closer;
use crate::history::{History, Reading};
use crate::model::{Gid, Model, What};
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

impl Page {
    pub const ALL: [(Self, &str); 7] = [
        (Self::Overview, "Overview"),
        (Self::Processes, "Processes"),
        (Self::Services, "Services"),
        (Self::Containers, "Containers"),
        (Self::Ports, "Ports"),
        (Self::History, "History"),
        (Self::Alerts, "Alerts"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// What matters most to the machine, over all resources and the visible time.
    Weight,
    By(What),
    Name,
}

impl Sort {
    pub const ALL: [Self; 6] = [
        Self::Weight,
        Self::By(What::Cpu),
        Self::By(What::Memory),
        Self::By(What::Disk),
        Self::By(What::Network),
        Self::Name,
    ];
}

/// A row that can be picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Group(Gid),
    Process(u32),
    /// By its place among all services.
    Service(usize),
    /// One without processes that we know, by its place among all containers.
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
    /// The line of the quiet programs on the overview.
    Quiet,
}

/// What a click on a part of the screen means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    Page(Page),
    View(rows::View),
    Sort(Sort),
    Pick(Pick),
    /// The arrow of a row that can be folded.
    Fold(Pick),
    FoldAll,
    /// The drive or the adapter that the graphs show: the next one, or the one before.
    Turn(What, isize),
    /// The one in this row of the list.
    Choose(What, usize),
    Rule(usize),
    /// A graph of the last minutes: the time of its left edge and of one column.
    Live(i64, i64),
    /// Something that happened, and leads to its time.
    Time(i64),
    Restart,
    End,
    /// The answer to a question.
    Decide(Decision),
    /// The strip of the whole archive.
    Strip,
    /// A graph of the past.
    Chart,
    Range(usize),
    /// Half a window earlier or later.
    Shift(i32),
    Calendar,
    Press(Press),
    Lead(Reading),
    Trail,
    Problems(bool),
    Back,
    /// A sheet over the page. A click beside it closes it.
    Sheet,
}

pub struct App {
    pub model: Model,
    pub history: History,
    pub api: Api,
    archive: Archive,
    pub page: Page,
    /// A close look at a group or a process.
    pub look: Option<Pick>,
    /// What is known about the one that is picked or open.
    pub closer: Closer,
    /// What happened lately to all that stand on this page.
    pub lately: Closer,
    /// Where one comes from: what was looked at before, and the row that was picked.
    pub before: Vec<(Option<Pick>, Option<Pick>)>,
    /// The page with the event whose time History shows.
    pub came_from: Option<Page>,
    pub sort: Sort,
    pub choice: Choice,
    pub processes: Rows,
    pub containers: Rows,
    /// The rows of the list that folds, as they were drawn.
    pub branches: Vec<rows::Row>,
    pub filter: String,
    pub is_typing: bool,
    pub picked: Option<Pick>,
    /// All rows of the list, in the order of the screen.
    pub list: Vec<Pick>,
    /// The first visible row, and how many fit.
    pub top: usize,
    pub fits: usize,
    /// Where the mark was, in case its row goes away.
    at: usize,
    /// What can be clicked. The last one lies on top.
    pub hits: Vec<(Rect, Hit)>,
    pub request: Option<Request>,
    /// One sentence about what happened last.
    pub said: Option<String>,
    pub is_helping: bool,
    /// The quiet programs of the overview are open.
    pub is_quiet_open: bool,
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
            page: Page::Overview,
            look: None,
            closer: Closer::default(),
            lately: Closer::default(),
            before: Vec::new(),
            came_from: None,
            sort: Sort::Weight,
            choice: Choice::default(),
            processes,
            containers: Rows::default(),
            branches: Vec::new(),
            filter: String::new(),
            is_typing: false,
            picked: None,
            list: Vec::new(),
            top: 0,
            fits: 1,
            at: 0,
            hits: Vec::new(),
            request: None,
            said: None,
            is_helping: false,
            is_quiet_open: false,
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
        let is_list = matches!(
            self.page,
            Page::Processes | Page::Services | Page::Containers | Page::Ports
        );
        if is_list || self.look.is_some() {
            needs.push(Need::Ports);
        }
        if self.page == Page::Services || self.look.is_some() {
            needs.push(Need::Services);
        }
        if self.page == Page::Containers || self.look.is_some() {
            needs.push(Need::Containers);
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

    /// The group that a row stands for or belongs to, if it is in the graphs.
    pub fn group_of(&self, pick: Pick) -> Option<Gid> {
        let model = &self.model;
        let of_process = |pid| model.known(pid).and_then(|process| model.group(process));
        let id = match pick {
            Pick::Group(id) => Some(id),
            Pick::Process(pid) => of_process(pid),
            Pick::Service(at) => model.of_unit(&model.now.services.get(at)?.name),
            Pick::Port { pid, .. } => of_process(pid?),
            _ => None,
        };
        id.filter(|id| model.row(*id).is_some())
    }

    /// The group that lights up in all graphs.
    pub fn lit(&self) -> Option<Gid> {
        self.group_of(self.look.or(self.picked)?)
    }

    pub fn hit(&mut self, area: Rect, hit: Hit) {
        self.hits.push((area, hit));
    }

    /// Keeps the picked row in sight. Every list calls it when its rows are known.
    pub fn scroll(&mut self, list: Vec<Pick>, fits: usize) {
        self.list = list;
        self.fits = fits.max(1);
        // Below the lists stands what is picked, so there is always one.
        let always = !matches!(self.page, Page::Overview | Page::History) && self.look.is_none();
        let last = self.list.len().saturating_sub(1);
        if always && self.place().is_none() {
            self.picked = self.list.get(self.at.min(last)).copied();
        }
        if let Some(at) = self.place() {
            self.at = at;
            self.top = self.top.clamp((at + 1).saturating_sub(self.fits), at);
        }
        self.top = self.top.min(self.list.len().saturating_sub(self.fits));
    }

    /// Where the picked row stands.
    pub fn place(&self) -> Option<usize> {
        let picked = self.picked?;
        self.list.iter().position(|row| *row == picked)
    }

    /// The rows that the last list with folding was made of.
    pub fn folding(&mut self) -> &mut Rows {
        if self.page == Page::Containers {
            &mut self.containers
        } else {
            &mut self.processes
        }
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
            self.lately.woken(),
            self.history.woken(&mut self.model),
        ];
        if is_new.contains(&true) {
            Flow::Draw
        } else {
            Flow::Idle
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        shell::draw(self, frame.area(), frame.buffer_mut());
    }
}
