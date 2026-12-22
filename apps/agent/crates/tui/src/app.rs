//! State and input. Nothing here draws, and nothing here waits: slow work goes into `outbox` for
//! the agent, or into `jobs` for a thread of its own.

use std::collections::{HashMap, VecDeque};
use std::mem::take;
use std::path::PathBuf;

use pocketop_config::Ui;
use pocketop_core::protocol::{Alert, Reply, Request, Status, Update};
use pocketop_core::{
    Container, Event as Recorded, EventKind, GroupBy, HistoryQuery, LogLine, LogQuery, Metric,
    Needs, Port, Process, ProcessDetails, Series, Service, Severity, Snapshot, TimeRange,
};
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

use crate::commands::{self, COMMANDS};
use crate::entries::Rule;
use crate::logs::Logs;
use crate::lookup::{Lookup, Outbox};
use crate::palette::{Item, Palette};
use crate::past::{self, GROUPS, Moment, PANES, Pane, Past, SPANS};
use crate::processes::key;
use crate::table::{Entry, Table, hash};
use crate::theme::{Depth, Theme};
use crate::views::{self, View};

/// Enough readings for a graph on a very wide terminal.
const HISTORY: usize = 600;
/// Readings of every process, to show where it comes from when someone looks closely.
const TREND: usize = 180;
const HOUR: i64 = 3_600_000;
/// How long a message stays in the footer.
const NOTICE: i64 = 8_000;
/// Time between two close looks at the same process.
const LOOK: i64 = 3_000;
/// How far the history of one process goes back, and in how many steps.
const PAST: i64 = 24 * HOUR;
const PAST_STEPS: i64 = 48;
/// How often the agent looks at processes when nobody is watching, unless the config says more.
const SCAN: i64 = 30_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Overview,
    Processes,
    Services,
    Containers,
    Ports,
    History,
    Alerts,
    Logs,
    /// A close look at one process, on top of the others. Not a tab.
    Details,
}

impl Screen {
    pub const TABS: [Self; 8] = [
        Self::Overview,
        Self::Processes,
        Self::Services,
        Self::Containers,
        Self::Ports,
        Self::History,
        Self::Alerts,
        Self::Logs,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Processes => "Processes",
            Self::Services => "Services",
            Self::Containers => "Containers",
            Self::Ports => "Ports",
            Self::History => "History",
            Self::Alerts => "Alerts",
            Self::Logs => "Logs",
            Self::Details => "Process",
        }
    }
}

/// Everything a key, a click or the palette can do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Quit,
    Show(Screen),
    NextTab(isize),
    /// History at a moment, with a look at one of `CHARTS`.
    GoBack(i64, Option<usize>),
    /// An item of a table, by its key.
    Reveal(Screen, u64),

    Move(isize),
    Page(isize),
    Scroll(isize),
    Select(usize),
    Sort(usize),
    NextSort(isize),
    Reverse,
    ToggleTree,
    Columns,
    Column(usize),
    FitColumns,
    Filter,
    Clear,
    Open,

    End,
    Restart,
    /// Does what the dialog asks about, by force if true.
    Confirm(bool),
    ItsLogs,
    ItsProcesses,
    ItsHistory,

    Follow,
    NextSeverity,
    AllLogs,

    Step(isize),
    Zoom(isize),
    Span(usize),
    Pan(isize),
    Peak,
    Chart(usize),
    NextChart,
    Now,
    Group(usize),
    NextGroup,
    /// The addresses that the selected program talked to.
    Addresses,
    Pane(usize),
    NextPane,

    Palette,
    /// An item of the palette, by its place in the list.
    Choose(usize),
    Help,
    About,
    Close,
    Theme(usize),
    SaveView,
    View(usize),
    ForgetView(usize),
}

/// Slow work that runs on a thread of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Look(u32),
    Logs(LogQuery),
    End { target: Target, force: bool },
    Restart(String),
}

/// What came out of a job.
pub enum Done {
    Look(u32, Option<Box<ProcessDetails>>),
    Logs(LogQuery, Result<Vec<LogLine>, String>),
    /// What was tried, and how it went.
    Acted(String, Result<(), String>),
}

/// The process that a dialog is about. The start time tells it from a later one with its PID.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub pid: u32,
    pub started: u64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    End {
        target: Target,
        /// It ended while the dialog was open.
        gone: bool,
    },
    Restart(String),
}

/// What is on top of the screen and gets all input.
pub enum Overlay {
    Palette(Palette),
    /// The name for a view is being typed.
    Name(String),
    /// Scrolled by this many lines.
    Help(usize),
    About,
    Confirm(Confirm),
    Message {
        title: String,
        text: String,
    },
}

/// Where the numbers come from.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Source {
    #[default]
    Starting,
    /// This process, because there is no agent or it cannot be reached for this reason.
    Here(Option<String>),
    Agent {
        /// It has not said anything for a while.
        silent: bool,
    },
}

/// One reading for the live graphs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reading {
    pub time: i64,
    /// Percent.
    pub cpu: f64,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
}

/// What a process used recently, oldest first.
#[derive(Default)]
pub struct Trend {
    pub cpu: VecDeque<f64>,
    pub memory: VecDeque<f64>,
    seen: i64,
}

/// A close look at one process.
pub struct Details {
    pub process: Process,
    /// Nothing until the process list has said so.
    pub alive: Option<bool>,
    /// The start time is known, so this is one certain process and not whatever has its PID.
    certain: bool,
    pub more: Option<Box<ProcessDetails>>,
    looking: bool,
    looked: i64,
    /// CPU and memory over the last day or since it started, oldest first. Nothing where it was
    /// not recorded.
    pub past: Vec<Option<(f64, f64)>>,
    /// The end of that day.
    until: i64,
    sample: Lookup<()>,
    pub offset: usize,
}

impl Details {
    /// The time that `past` covers.
    pub fn past_range(&self) -> TimeRange {
        let started = i64::try_from(self.process.started).unwrap_or(0) * 1000;
        TimeRange {
            from: started.max(self.until - PAST).min(self.until),
            to: self.until,
        }
    }

    /// shortcut: takes the whole process list at some moments, because the agent has no question
    /// for a single process. Use that one when the protocol gets it.
    fn ask(&mut self, now: i64, outbox: &mut Outbox) {
        if !self.certain {
            return;
        }
        if self.until == 0 {
            self.until = now;
        }
        let range = self.past_range();
        let steps = ((range.to - range.from) / SCAN).min(PAST_STEPS);
        let next = self.past.len() as i64;
        if next >= steps {
            return;
        }
        let time = range.from + (range.to - range.from) * (next * 2 + 1) / (steps * 2);
        self.sample.ask(Request::ProcessesAt { time }, outbox);
    }

    fn on_moment(&mut self, id: u32, processes: &[Process]) {
        let own = self.process.key();
        let own = processes.iter().find(|process| process.key() == own);
        self.past
            .push(own.map(|process| (process.cpu.into(), process.memory as f64)));
        self.sample.settle(id, Ok(()));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertPane {
    Firing,
    History,
    Rules,
}

pub const ALERT_PANES: [(&str, AlertPane); 3] = [
    ("Firing", AlertPane::Firing),
    ("History", AlertPane::History),
    ("Rules", AlertPane::Rules),
];

pub struct Alerts {
    pub firing: Vec<Alert>,
    /// When the list of firing alerts changed, because then the history did as well.
    changed: i64,
    pub pane: AlertPane,
    pub events: Lookup<Vec<Recorded>>,
    pub rules: Lookup<Vec<Rule>>,
    pub firing_table: Table,
    pub events_table: Table,
    pub rules_table: Table,
}

impl Alerts {
    fn table(&mut self) -> &mut Table {
        match self.pane {
            AlertPane::Firing => &mut self.firing_table,
            AlertPane::History => &mut self.events_table,
            AlertPane::Rules => &mut self.rules_table,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Cpu,
    Memory,
    Battery,
    Network,
    Disks,
    Gpus,
    Temperatures,
    Processes,
}

/// Panels of the overview and their fixed heights.
pub struct Layout {
    pub top: Vec<(Panel, Option<u16>)>,
    pub left: Vec<(Panel, Option<u16>)>,
    pub right: Vec<(Panel, Option<u16>)>,
    pub split: u16,
}

impl Layout {
    fn new(config: &pocketop_config::Ui) -> Self {
        let config = &config.overview;
        let panels = |names: &[String]| {
            let known = names.iter().filter_map(|name| {
                let panel = match name.as_str() {
                    "cpu" => Panel::Cpu,
                    "memory" => Panel::Memory,
                    "battery" => Panel::Battery,
                    "network" => Panel::Network,
                    "disks" => Panel::Disks,
                    "gpu" => Panel::Gpus,
                    "temperatures" => Panel::Temperatures,
                    "processes" => Panel::Processes,
                    _ => return None,
                };
                Some((panel, config.heights.get(name).copied()))
            });
            known.collect()
        };
        Self {
            top: panels(&config.top),
            left: panels(&config.left),
            right: panels(&config.right),
            split: config.split,
        }
    }

    pub fn has(&self, wanted: Panel) -> bool {
        let mut all = self.top.iter().chain(&self.left).chain(&self.right);
        all.any(|(panel, _)| *panel == wanted)
    }
}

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
    /// Oldest first.
    pub history: VecDeque<Reading>,
    /// What the agent recorded before, so the live graphs do not start empty.
    recent: Lookup<Vec<Series>>,
    pub trends: HashMap<u64, Trend>,

    pub source: Source,
    pub outbox: Outbox,
    pub jobs: Vec<Job>,
    pub status: Lookup<Status>,

    pub processes: Table,
    pub services: Table,
    pub containers: Table,
    pub ports: Table,
    pub past: Past,
    pub alerts: Alerts,
    pub logs: Logs,
    pub details: Option<Details>,

    /// The filter is being typed.
    pub filtering: bool,
    pub overlay: Option<Overlay>,
    /// For the footer, with the time it appeared and whether it is a problem.
    pub notice: Option<(i64, String, bool)>,

    config: Ui,
    depth: Depth,
    pub theme: Theme,
    pub layout: Layout,
    pub views: Vec<View>,
    /// Where views are saved.
    views_file: Option<PathBuf>,

    /// What a click does and where, set while drawing. Later entries are on top.
    pub targets: Vec<(Rect, Action)>,
}

impl App {
    pub fn new(host: String, config: Ui, depth: Depth) -> Self {
        Self {
            host,
            quit: false,
            screen: Screen::Overview,
            ready: false,
            snapshot: Snapshot::default(),
            down_rate: 0.0,
            up_rate: 0.0,
            history: VecDeque::new(),
            recent: Lookup::default(),
            trends: HashMap::new(),
            source: Source::Starting,
            outbox: Outbox::default(),
            jobs: Vec::new(),
            status: Lookup::default(),
            processes: Table::new::<Process>("CPU%"),
            services: Table::new::<Service>("STATE"),
            containers: Table::new::<Container>("STATE"),
            ports: Table::new::<Port>("PORT"),
            past: Past::new(),
            alerts: Alerts {
                firing: Vec::new(),
                changed: 0,
                pane: AlertPane::Firing,
                events: Lookup::default(),
                rules: Lookup::default(),
                firing_table: Table::new::<Alert>("LEVEL"),
                events_table: Table::new::<Recorded>("TIME"),
                rules_table: Table::new::<Rule>("LEVEL"),
            },
            logs: Logs::new(),
            details: None,
            filtering: false,
            overlay: None,
            notice: None,
            theme: Theme::new(&config.theme, &config.themes, depth),
            layout: Layout::new(&config),
            config,
            depth,
            views: Vec::new(),
            views_file: None,
            targets: Vec::new(),
        }
    }

    /// Reads the saved views, and saves new ones there.
    pub fn use_views(&mut self, file: Option<PathBuf>) {
        let Some(file) = file else { return };
        match views::load(&file) {
            Ok(views) => self.views = views,
            Err(problem) => self.message("Saved views", problem),
        }
        self.views_file = Some(file);
    }

    pub fn message(&mut self, title: &str, text: String) {
        self.overlay = Some(Overlay::Message {
            title: title.into(),
            text,
        });
    }

    fn notify(&mut self, text: impl Into<String>, problem: bool) {
        self.notice = Some((self.snapshot.time, text.into(), problem));
    }

    /// What gets the keys: a tab, or the close look at a process on top of it.
    pub fn place(&self) -> Screen {
        if self.details.is_some() {
            Screen::Details
        } else {
            self.screen
        }
    }

    pub fn has_agent(&self) -> bool {
        matches!(self.source, Source::Agent { .. })
    }

    pub fn needs(&self) -> Needs {
        let screen = self.place();
        let shows = |panel| screen == Screen::Overview && self.layout.has(panel);
        let searching = matches!(self.overlay, Some(Overlay::Palette(_)));
        Needs {
            // The header shows these on every screen.
            cpu: true,
            memory: true,
            networks: true,
            disks: shows(Panel::Disks),
            temperatures: shows(Panel::Temperatures),
            batteries: shows(Panel::Battery),
            gpus: shows(Panel::Gpus),
            processes: [Screen::Processes, Screen::Details].contains(&screen)
                || shows(Panel::Processes)
                || searching,
            services: screen == Screen::Services || searching,
            containers: screen == Screen::Containers,
            ports: screen == Screen::Ports,
        }
    }

    // ---- What arrives ----

    /// Everything that was collected, instead of what was there before.
    pub fn on_snapshot(&mut self, collected: Needs, mut snapshot: Snapshot) {
        // Keep what the other screens showed, so switching back does not start empty.
        let old = &mut self.snapshot;
        macro_rules! keep {
            ($($part:ident)*) => {$(
                if !collected.$part {
                    snapshot.$part = take(&mut old.$part);
                }
            )*};
        }
        keep!(disks temperatures batteries gpus processes services containers ports);
        self.snapshot = snapshot;
        self.on_data(collected);
    }

    /// Only what changed.
    pub fn on_update(&mut self, watched: Needs, update: Update) {
        update.apply(&mut self.snapshot);
        self.on_data(watched);
    }

    fn on_data(&mut self, fresh: Needs) {
        let snapshot = &self.snapshot;
        let physical = || snapshot.networks.iter().filter(|network| network.physical);
        self.down_rate = physical().map(|network| network.down_rate).sum();
        self.up_rate = physical().map(|network| network.up_rate).sum();
        // The first reading has no rates yet and would draw a false zero.
        if self.ready {
            if self.history.len() == HISTORY {
                self.history.pop_front();
            }
            self.history.push_back(Reading {
                time: snapshot.time,
                cpu: snapshot.cpu.as_ref().map_or(0.0, |cpu| cpu.usage.into()),
                down: self.down_rate,
                up: self.up_rate,
            });
        }
        self.ready = true;
        self.past.now = snapshot.time;

        if fresh.processes {
            for process in &snapshot.processes {
                let trend = self.trends.entry(process.key()).or_default();
                trend.seen = snapshot.time;
                for (values, value) in [
                    (&mut trend.cpu, f64::from(process.cpu)),
                    (&mut trend.memory, process.memory as f64),
                ] {
                    if values.len() == TREND {
                        values.pop_front();
                    }
                    values.push_back(value);
                }
            }
            self.trends.retain(|_, trend| trend.seen == snapshot.time);
            self.check_details();
            if let Some(Overlay::Confirm(Confirm::End { target, gone })) = &mut self.overlay {
                let wanted = key(target.pid, target.started);
                let processes = &self.snapshot.processes;
                *gone = !processes.iter().any(|process| process.key() == wanted);
            }
        }
        self.complete_palette(fresh);
        self.on_time();
        self.update_rows();
    }

    fn check_details(&mut self) {
        let Some(details) = &mut self.details else {
            return;
        };
        let wanted = details.process.key();
        let pid = details.process.pid;
        let found = self.snapshot.processes.iter().find(|process| {
            if details.certain {
                process.key() == wanted
            } else {
                process.pid == pid
            }
        });
        details.alive = Some(found.is_some());
        if let Some(process) = found {
            details.process = process.clone();
            details.certain = true;
        }
    }

    /// Things that are due after some time. Returns whether something on screen changed.
    pub fn on_time(&mut self) -> bool {
        let now = self.snapshot.time;
        if let Some(details) = &mut self.details
            && details.alive == Some(true)
            && !details.looking
            && now.saturating_sub(details.looked) >= LOOK
        {
            details.looking = true;
            details.looked = now;
            self.jobs.push(Job::Look(details.process.pid));
        }
        if self.screen == Screen::Logs
            && let Some(query) = self.logs.ask(now)
        {
            self.jobs.push(Job::Logs(query));
        }
        let over = |notice: &(i64, String, bool)| now - notice.0 > NOTICE;
        self.notice.take_if(|notice| over(notice)).is_some()
    }

    pub fn on_source(&mut self, source: Source) {
        let before = self.has_agent();
        self.source = source;
        if self.has_agent() == before {
            return;
        }
        self.past.forget();
        if self.recent.answer.is_none() {
            self.recent.forget();
        }
        if let Some(details) = &mut self.details {
            details.sample.forget();
        }
        self.status.forget();
        self.alerts.events.forget();
        self.alerts.rules.forget();
        self.alerts.firing.clear();
        self.update_rows();
    }

    pub fn on_alerts(&mut self, alerts: Vec<Alert>) {
        self.alerts.firing = alerts;
        self.alerts.changed = self.snapshot.time;
        self.update_rows();
    }

    pub fn on_reply(&mut self, id: u32, reply: Reply) {
        match reply {
            Reply::History(series) if self.recent.is_for(id) => {
                self.fill_history(&series);
                self.recent.settle(id, Ok(series));
            }
            Reply::History(series) => _ = self.past.series.settle(id, Ok(series)),
            Reply::ProcessesAt(at) => {
                let moment = Moment::from(at);
                match &mut self.details {
                    Some(details) if details.sample.is_for(id) => {
                        details.on_moment(id, &moment.processes);
                    }
                    _ => _ = self.past.moment.settle(id, Ok(moment)),
                }
            }
            Reply::Usage(totals) => _ = self.past.usage.settle(id, Ok(totals)),
            Reply::Events(events) => {
                if self.alerts.events.is_for(id) {
                    self.alerts.events.settle(id, Ok(events));
                } else {
                    self.past.events.settle(id, Ok(events));
                }
            }
            Reply::AlertRules(rules) => {
                let rules = rules.into_iter().map(Rule::from).collect();
                self.alerts.rules.settle(id, Ok(rules));
            }
            Reply::Status(status) => {
                self.host.clone_from(&status.host_name);
                self.status.settle(id, Ok(status));
            }
            Reply::Failed(problem) => self.on_problem(id, &problem),
            Reply::Denied => self.on_problem(id, "The agent does not permit this"),
            Reply::Alerts(alerts) => self.on_alerts(alerts),
            Reply::Done | Reply::Pairing(_) | Reply::Devices(_) => {}
        }
        self.update_rows();
    }

    fn on_problem(&mut self, id: u32, problem: &str) {
        if let Some(details) = &mut self.details
            && details.sample.is_for(id)
        {
            // Nothing was recorded then.
            details.on_moment(id, &[]);
            return;
        }
        let problem = || problem.to_owned();
        let _ = self.recent.settle(id, Err(problem()))
            || self.past.series.settle(id, Err(problem()))
            || self.past.moment.settle(id, Err(problem()))
            || self.past.usage.settle(id, Err(problem()))
            || self.past.events.settle(id, Err(problem()))
            || self.alerts.events.settle(id, Err(problem()))
            || self.alerts.rules.settle(id, Err(problem()))
            || self.status.settle(id, Err(problem()));
    }

    pub fn on_done(&mut self, done: Done) {
        match done {
            Done::Look(pid, more) => {
                if let Some(details) = &mut self.details {
                    details.looking = false;
                    if details.process.pid == pid && more.is_some() {
                        details.more = more;
                    }
                }
            }
            Done::Logs(query, lines) => {
                self.logs.on_lines(&query, lines);
                self.update_rows();
            }
            Done::Acted(what, Ok(())) => self.notify(what, false),
            Done::Acted(what, Err(problem)) => {
                self.message("That did not work", format!("{what}\n\n{problem}"));
            }
        }
    }

    /// Puts what was recorded before the first live reading in front of it, one per second.
    fn fill_history(&mut self, series: &[Series]) {
        let first = self
            .history
            .front()
            .map_or(self.snapshot.time, |first| first.time);
        let range = TimeRange {
            from: first - HISTORY as i64 * 1000,
            to: first,
        };
        let [cpu, down, up] = [Metric::CpuUsed, Metric::NetworkDown, Metric::NetworkUp]
            .map(|metric| past::bars(series, metric, range, HISTORY));
        // Nothing can have been recorded yet at the end, so it takes the value before.
        let mut last = None;
        let mut before = Vec::new();
        for (second, ((cpu, down), up)) in cpu.into_iter().zip(down).zip(up).enumerate() {
            if let Some(cpu) = cpu {
                last = Some(Reading {
                    time: 0,
                    cpu: cpu.average,
                    down: down.map_or(0.0, |down| down.average),
                    up: up.map_or(0.0, |up| up.average),
                });
            }
            let time = range.from + second as i64 * 1000;
            before.extend(last.map(|last| Reading { time, ..last }));
        }
        for reading in before.into_iter().rev() {
            if self.history.len() < HISTORY {
                self.history.push_front(reading);
            }
        }
    }

    /// Asks the agent for what the screen needs. Call it after everything that changes the state.
    pub fn ask(&mut self) {
        if !self.has_agent() {
            return;
        }
        self.status.ask(Request::Status, &mut self.outbox);
        let wanted = self.recent.answer.is_none() && self.recent.problem.is_none();
        if wanted && !self.recent.is_waiting() && self.ready {
            let to = self.snapshot.time;
            let query = HistoryQuery {
                range: TimeRange {
                    from: to - HISTORY as i64 * 1000,
                    to,
                },
                points: HISTORY as u32,
                metrics: vec![Metric::CpuUsed, Metric::NetworkDown, Metric::NetworkUp],
            };
            self.recent
                .ask(Request::History { query }, &mut self.outbox);
        }
        match self.place() {
            Screen::History => self.past.ask(&mut self.outbox),
            Screen::Details => {
                if let Some(details) = &mut self.details {
                    details.ask(self.snapshot.time, &mut self.outbox);
                }
            }
            Screen::Alerts if self.ready => {
                self.alerts.rules.ask(Request::AlertRules, &mut self.outbox);
                if self.alerts.changed == 0 {
                    self.alerts.changed = self.snapshot.time;
                }
                let events = Request::Events {
                    range: TimeRange {
                        from: 0,
                        to: self.alerts.changed + HOUR,
                    },
                    kinds: vec![EventKind::AlertFiring, EventKind::AlertResolved],
                    limit: 500,
                };
                self.alerts.events.ask(events, &mut self.outbox);
            }
            _ => {}
        }
    }

    // ---- Input ----

    /// Returns whether the screen has to be drawn again.
    pub fn on_input(&mut self, event: Event) -> bool {
        match event {
            Event::Resize(..) => true,
            // Windows also reports key releases.
            Event::Key(key) if key.kind != KeyEventKind::Release => self.on_key(key),
            Event::Mouse(mouse) => self.on_mouse(mouse),
            _ => false,
        }
    }

    fn on_mouse(&mut self, mouse: MouseEvent) -> bool {
        let position = Position::new(mouse.column, mouse.row);
        let on_plot = self.place() == Screen::History
            && self.overlay.is_none()
            && self.past.plot.contains(position);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if on_plot => {
                self.past.press(mouse.column);
                true
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let target = self.targets.iter().rev();
                let hit = target
                    .into_iter()
                    .find(|(area, _)| area.contains(position))
                    .map(|(_, action)| *action);
                match hit {
                    // A second click on a row opens it.
                    Some(Action::Select(row)) if self.is_selected(row) => self.act(Action::Open),
                    Some(action) => self.act(action),
                    None => false,
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => self.past.drag_to(mouse.column),
            MouseEventKind::Up(MouseButton::Left) => {
                self.past.release();
                false
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let down = mouse.kind == MouseEventKind::ScrollDown;
                if on_plot {
                    let moment = self.past.time_at(mouse.column);
                    self.past.zoom(if down { -1 } else { 1 }, Some(moment));
                    return true;
                }
                self.act(Action::Scroll(if down { 3 } else { -3 }))
            }
            _ => false,
        }
    }

    fn is_selected(&mut self, row: usize) -> bool {
        self.table().is_some_and(|table| {
            table.selected.is_some() && table.cursor == row && table.selected_item().is_some()
        })
    }

    fn on_key(&mut self, event: KeyEvent) -> bool {
        let control = commands::is_control(event);
        if control && event.code == KeyCode::Char('c') {
            return self.act(Action::Quit);
        }
        let had_notice = self.notice.take().is_some();
        let changed = if self.overlay.is_some() {
            self.on_overlay_key(event)
        } else if self.filtering {
            self.on_filter_key(event)
        } else {
            commands::find(event, self.place()).is_some_and(|action| self.act(action))
        };
        changed || had_notice
    }

    fn on_filter_key(&mut self, event: KeyEvent) -> bool {
        let action = commands::find(event, self.place());
        let Some(table) = self.table() else {
            return false;
        };
        match event.code {
            KeyCode::Char(typed) if !commands::is_control(event) => table.filter.push(typed),
            KeyCode::Backspace => _ = table.filter.pop(),
            KeyCode::Enter => {
                self.filtering = false;
                return true;
            }
            _ => {
                return match action {
                    Some(action @ (Action::Move(_) | Action::Page(_) | Action::Clear)) => {
                        self.act(action)
                    }
                    _ => false,
                };
            }
        }
        table.offset = 0;
        self.update_rows();
        true
    }

    fn on_overlay_key(&mut self, event: KeyEvent) -> bool {
        let control = commands::is_control(event);
        let by = match event.code {
            KeyCode::Up => -1,
            KeyCode::Down => 1,
            KeyCode::PageUp => -10,
            KeyCode::PageDown => 10,
            _ => 0,
        };
        if event.code == KeyCode::Esc {
            return self.act(Action::Close);
        }
        match self.overlay.as_mut() {
            Some(Overlay::Palette(palette)) => match event.code {
                KeyCode::Enter => {
                    let place = palette.cursor;
                    return self.act(Action::Choose(place));
                }
                KeyCode::Char('p') if control => return self.act(Action::Close),
                KeyCode::Char(typed) if !control => palette.typed(|text| text.push(typed)),
                KeyCode::Backspace => palette.typed(|text| _ = text.pop()),
                _ => palette.move_by(by),
            },
            Some(Overlay::Name(name)) => match event.code {
                KeyCode::Enter => {
                    let name = name.trim().to_owned();
                    self.overlay = None;
                    if !name.is_empty() {
                        self.save_view(&name);
                    }
                }
                KeyCode::Char(typed) if !control && name.len() < 60 => name.push(typed),
                KeyCode::Backspace => _ = name.pop(),
                _ => return false,
            },
            Some(Overlay::Help(offset)) if by != 0 => {
                *offset = offset.saturating_add_signed(by);
            }
            Some(Overlay::Confirm(_)) => match event.code {
                KeyCode::Char('y') => return self.act(Action::Confirm(false)),
                KeyCode::Char('f') => return self.act(Action::Confirm(true)),
                KeyCode::Char('n' | 'q') => return self.act(Action::Close),
                _ => return false,
            },
            _ => return self.act(Action::Close),
        }
        true
    }

    // ---- Actions ----

    fn table(&mut self) -> Option<&mut Table> {
        match self.screen {
            Screen::Processes => Some(&mut self.processes),
            Screen::Services => Some(&mut self.services),
            Screen::Containers => Some(&mut self.containers),
            Screen::Ports => Some(&mut self.ports),
            Screen::History => Some(self.past.table()),
            Screen::Alerts => Some(self.alerts.table()),
            Screen::Logs => Some(&mut self.logs.table),
            Screen::Overview | Screen::Details => None,
        }
    }

    pub fn act(&mut self, action: Action) -> bool {
        match action {
            Action::Quit => self.quit = true,
            Action::Show(screen) => self.show(screen),
            Action::NextTab(by) => {
                let tabs = Screen::TABS.len() as isize;
                let now = Screen::TABS.iter().position(|tab| *tab == self.screen);
                let next = (now.unwrap_or(0) as isize + by).rem_euclid(tabs);
                self.show(Screen::TABS[next as usize]);
            }
            Action::GoBack(time, chart) => {
                self.show(Screen::History);
                self.past.go_to(time, HOUR);
                if let Some(chart) = chart {
                    self.past.focus_on(chart);
                }
            }
            Action::Reveal(screen, key) => {
                self.overlay = None;
                self.show(screen);
                if let Some(table) = self.table() {
                    table.reveal(key);
                }
            }

            Action::Scroll(by) => match (&mut self.overlay, &mut self.details) {
                (Some(Overlay::Palette(palette)), _) => palette.move_by(by.signum()),
                (Some(Overlay::Help(offset)), _) => *offset = offset.saturating_add_signed(by),
                (Some(_), _) => return false,
                (None, Some(details)) => {
                    details.offset = details.offset.saturating_add_signed(by);
                }
                (None, None) => return self.move_table(|table| table.scroll(by)),
            },
            Action::Move(by) => return self.move_by(by),
            Action::Page(pages) => {
                let page = self.table().map_or(10, |table| table.page.max(1));
                return self.move_by(pages * page as isize);
            }
            Action::Select(row) => return self.move_table(|table| table.select(row)),
            Action::Sort(column) => return self.change_table(|table| table.click_title(column)),
            Action::NextSort(by) => return self.change_table(|table| table.next_sort(by)),
            Action::Reverse => {
                return self.change_table(|table| table.descending = !table.descending);
            }
            Action::ToggleTree => return self.change_table(|table| table.tree = !table.tree),
            Action::Columns => self.open_palette("column "),
            Action::Column(column) => {
                self.change_table(|table| table.toggle_column(column));
                self.refresh_palette();
            }
            Action::FitColumns => {
                self.overlay = None;
                self.change_table(|table| table.chosen = None);
            }
            Action::Filter => self.filtering = self.table().is_some(),
            Action::Clear => return self.clear(),
            Action::Open => return self.open(),

            Action::End => self.ask_to_end(),
            Action::Restart => {
                if let Some(service) = self.selected_service() {
                    let name = service.name.clone();
                    self.overlay = Some(Overlay::Confirm(Confirm::Restart(name)));
                }
            }
            Action::Confirm(force) => self.confirm(force),
            Action::ItsLogs => {
                let process = match &self.details {
                    Some(details) => Some(&details.process),
                    None => self.selected_process(),
                };
                match process.map(|process| process.service.clone()) {
                    Some(Some(service)) => self.open_logs(Some(service)),
                    Some(None) => self.notify("This process belongs to no service", false),
                    None => return false,
                }
            }
            Action::ItsHistory => {
                let Some(details) = &self.details else {
                    return false;
                };
                let name = details.process.name.clone();
                self.past.moment_table.filter = name;
                self.past.pane = Pane::Moment;
                self.show(Screen::History);
            }
            Action::ItsProcesses => {
                let Some(service) = self.selected_service() else {
                    return false;
                };
                let name = service.name.clone();
                self.show_processes_of(name);
            }

            Action::Follow => {
                self.logs.set_follow(!self.logs.follow);
                self.update_rows();
                self.on_time();
            }
            Action::NextSeverity => {
                return self.change_table(|table| {
                    table.least = match table.least {
                        Severity::Info => Severity::Warning,
                        Severity::Warning => Severity::Critical,
                        Severity::Critical => Severity::Info,
                    };
                });
            }
            Action::AllLogs => self.open_logs(None),

            Action::Step(by) => self.past.step_cursor(by),
            Action::Zoom(by) => self.past.zoom(by, None),
            Action::Span(span) => self.past.set_span(SPANS[span].1, None),
            Action::Pan(by) => self.past.pan(by),
            Action::Peak => self.past.go_to_peak(),
            Action::Chart(chart) => {
                self.past.focus_on(chart);
                self.update_rows();
            }
            Action::NextChart => {
                self.past.next_chart();
                self.update_rows();
            }
            Action::Now => self.past.back_to_now(),
            Action::Group(group) => {
                self.past.group = group;
                self.past.app = None;
            }
            Action::Addresses => return self.addresses(),
            Action::NextGroup => {
                self.past.pane = Pane::Totals;
                self.past.group = (self.past.group + 1) % GROUPS.len();
                self.past.app = None;
            }
            Action::Pane(pane) => self.set_pane(pane),
            Action::NextPane => {
                let pane = match self.screen {
                    Screen::Alerts => ALERT_PANES
                        .iter()
                        .position(|(_, pane)| *pane == self.alerts.pane),
                    _ => PANES.iter().position(|(_, pane)| *pane == self.past.pane),
                };
                self.set_pane(pane.map_or(0, |pane| (pane + 1) % PANES.len()));
            }

            Action::Palette => self.open_palette(""),
            Action::Choose(place) => {
                let Some(Overlay::Palette(palette)) = &mut self.overlay else {
                    return false;
                };
                palette.cursor = place;
                let Some(action) = palette.selected() else {
                    return false;
                };
                // Several columns can be changed in one go.
                if !matches!(action, Action::Column(_)) {
                    self.overlay = None;
                }
                self.act(action);
            }
            Action::Help => self.overlay = Some(Overlay::Help(0)),
            Action::About => {
                self.status.refresh();
                self.overlay = Some(Overlay::About);
            }
            Action::Close => self.overlay = None,
            Action::Theme(theme) => self.set_theme(theme),
            Action::SaveView => self.overlay = Some(Overlay::Name(String::new())),
            Action::View(view) => {
                if let Some(view) = self.views.get(view).cloned() {
                    self.show_view(&view);
                }
            }
            Action::ForgetView(view) => {
                if let Some(view) = self.views.get(view) {
                    let name = view.name.clone();
                    self.change_views(format!("Deleted the view {name}"), |views| {
                        views.retain(|view| view.name != name);
                    });
                }
            }
        }
        true
    }

    fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.details = None;
        self.filtering = false;
        self.on_time();
        self.update_rows();
    }

    fn change_table(&mut self, change: impl FnOnce(&mut Table)) -> bool {
        let Some(table) = self.table() else {
            return false;
        };
        change(table);
        self.update_rows();
        true
    }

    fn move_table(&mut self, change: impl FnOnce(&mut Table)) -> bool {
        let logs = self.screen == Screen::Logs;
        if logs {
            self.logs.before_move();
        }
        let Some(table) = self.table() else {
            return false;
        };
        change(table);
        if logs {
            self.logs.after_move();
        }
        self.update_rows();
        true
    }

    fn move_by(&mut self, by: isize) -> bool {
        if let Some(details) = &mut self.details {
            details.offset = details.offset.saturating_add_signed(by);
            return true;
        }
        self.move_table(|table| table.move_by(by))
    }

    /// Undoes one thing at a time.
    fn clear(&mut self) -> bool {
        if self.details.take().is_some() {
            self.update_rows();
            return true;
        }
        let filtering = take(&mut self.filtering);
        let Some(table) = self.table() else {
            return false;
        };
        if filtering || !table.filter.is_empty() {
            table.filter.clear();
        } else if table.selected.is_some() {
            table.selected = None;
            table.offset = 0;
        } else if self.screen == Screen::History && self.past.app.is_some() {
            self.past.app = None;
            self.past.group = 0;
        } else if self.screen == Screen::History {
            self.past.back_to_now();
        }
        self.update_rows();
        true
    }

    fn update_rows(&mut self) {
        let snapshot = &self.snapshot;
        let now = snapshot.time;
        match self.screen {
            Screen::Processes => self.processes.update(&snapshot.processes, now),
            Screen::Services => self.services.update(&snapshot.services, now),
            Screen::Containers => self.containers.update(&snapshot.containers, now),
            Screen::Ports => self.ports.update(&snapshot.ports, now),
            Screen::History => self.past.update_rows(),
            Screen::Alerts => {
                let alerts = &mut self.alerts;
                // The first and the others are on screen together.
                alerts.firing_table.update(&alerts.firing, now);
                let events = alerts.events.answer.as_deref().unwrap_or_default();
                alerts.events_table.update(events, now);
                let rules = alerts.rules.answer.as_deref().unwrap_or_default();
                alerts.rules_table.update(rules, now);
            }
            Screen::Logs => self.logs.update_rows(),
            Screen::Overview | Screen::Details => {}
        }
    }

    fn selected_process(&self) -> Option<&Process> {
        match self.screen {
            Screen::Processes => self.snapshot.processes.get(self.processes.selected_item()?),
            Screen::History if self.past.pane == Pane::Moment => {
                let moment = self.past.moment.answer.as_ref()?;
                moment
                    .processes
                    .get(self.past.moment_table.selected_item()?)
            }
            _ => None,
        }
    }

    fn selected_service(&self) -> Option<&Service> {
        self.snapshot.services.get(self.services.selected_item()?)
    }

    fn open(&mut self) -> bool {
        match self.screen {
            Screen::Processes => {
                let Some(process) = self.selected_process().cloned() else {
                    return false;
                };
                self.look_at(process, true);
            }
            Screen::Ports => {
                let selected = self.ports.selected_item();
                let Some(port) = selected.and_then(|port| self.snapshot.ports.get(port)) else {
                    return false;
                };
                let Some(pid) = port.pid else {
                    self.notify("The system does not say which process this is", true);
                    return true;
                };
                let process = Process {
                    pid,
                    name: port.process.clone().unwrap_or_default(),
                    ..Process::default()
                };
                self.look_at(process, false);
            }
            Screen::Services => {
                let Some(service) = self.selected_service() else {
                    return false;
                };
                let name = service.name.clone();
                self.open_logs(Some(name));
            }
            Screen::Containers => {
                let selected = self.containers.selected_item();
                let container = selected.and_then(|index| self.snapshot.containers.get(index));
                let Some(container) = container else {
                    return false;
                };
                let name = container.name.clone();
                self.show_processes_of(name);
            }
            Screen::History => return self.open_past(),
            Screen::Alerts => {
                let time = match self.alerts.pane {
                    AlertPane::Firing => {
                        let index = self.alerts.firing_table.selected_item();
                        index.map(|index| self.alerts.firing[index].since)
                    }
                    AlertPane::History => {
                        let index = self.alerts.events_table.selected_item();
                        let events = self.alerts.events.answer.as_ref();
                        index.and_then(|index| Some(events?.get(index)?.time))
                    }
                    AlertPane::Rules => None,
                };
                let Some(time) = time else { return false };
                self.act(Action::GoBack(time, None));
            }
            Screen::Overview | Screen::Logs | Screen::Details => return false,
        }
        true
    }

    fn open_past(&mut self) -> bool {
        match self.past.pane {
            Pane::Moment => {
                let Some(process) = self.selected_process().cloned() else {
                    return false;
                };
                self.look_at(process, true);
            }
            Pane::Totals => {
                // From a total to the processes behind it.
                let selected = self.past.usage_table.selected_item();
                let totals = self.past.usage.answer.as_ref();
                let Some(total) = selected.and_then(|index| totals?.get(index)) else {
                    return false;
                };
                self.past.moment_table.filter.clone_from(&total.name);
                self.past.pane = Pane::Moment;
            }
            Pane::Events => {
                let selected = self.past.events_table.selected_item();
                let events = self.past.events.answer.as_ref();
                let Some(event) = selected.and_then(|index| events?.get(index)) else {
                    return false;
                };
                self.past.cursor = Some(event.time);
                self.past.pane = Pane::Moment;
            }
        }
        self.update_rows();
        true
    }

    fn addresses(&mut self) -> bool {
        let past = &mut self.past;
        let selected = past.usage_table.selected_item();
        let totals = past.usage.answer.as_ref();
        let total = selected.and_then(|index| totals?.get(index));
        let (Pane::Totals, GroupBy::App, Some(total)) = (past.pane, GROUPS[past.group].1, total)
        else {
            self.notify("Select an app in the totals first", false);
            return true;
        };
        past.app = Some(total.name.clone());
        past.group = GROUPS.len() - 1;
        past.usage_table.selected = None;
        self.update_rows();
        true
    }

    fn look_at(&mut self, process: Process, certain: bool) {
        self.filtering = false;
        self.details = Some(Details {
            process,
            alive: None,
            certain,
            more: None,
            looking: false,
            looked: i64::MIN,
            past: Vec::new(),
            until: 0,
            sample: Lookup::default(),
            offset: 0,
        });
        // The list can be old on other screens, so wait for the next one there.
        if self.screen == Screen::Processes {
            self.check_details();
            self.on_time();
        }
    }

    fn open_logs(&mut self, service: Option<String>) {
        self.logs.open(service);
        self.show(Screen::Logs);
    }

    fn show_processes_of(&mut self, name: String) {
        self.show(Screen::Processes);
        self.processes.filter = name;
        self.processes.selected = None;
        self.processes.offset = 0;
        self.update_rows();
    }

    fn set_pane(&mut self, pane: usize) {
        match self.screen {
            Screen::Alerts => self.alerts.pane = ALERT_PANES[pane].1,
            _ => self.past.pane = PANES[pane].1,
        }
        self.filtering = false;
        self.update_rows();
    }

    fn ask_to_end(&mut self) {
        let process = match &self.details {
            // Of a process from the past, first make sure that it still runs.
            Some(details) if details.alive == Some(true) => Some(&details.process),
            Some(_) => None,
            None => self.selected_process(),
        };
        let Some(process) = process else {
            let text = if self.details.is_some() {
                "This process has ended"
            } else {
                "Select a process first"
            };
            self.notify(text, true);
            return;
        };
        let target = Target {
            pid: process.pid,
            started: process.started,
            name: process.name.clone(),
        };
        let gone = false;
        self.overlay = Some(Overlay::Confirm(Confirm::End { target, gone }));
    }

    fn confirm(&mut self, force: bool) {
        match self.overlay.take() {
            Some(Overlay::Confirm(Confirm::End {
                target,
                gone: false,
            })) => self.jobs.push(Job::End { target, force }),
            Some(Overlay::Confirm(Confirm::Restart(name))) if !force => {
                self.notify(format!("Restarting {name}…"), false);
                self.jobs.push(Job::Restart(name));
            }
            other => self.overlay = other,
        }
    }

    // ---- Palette, themes and views ----

    fn open_palette(&mut self, typed: &str) {
        self.filtering = false;
        // Without the lists of these screens, wait until they arrive.
        let palette = Palette::new(typed, self.items(), false);
        self.overlay = Some(Overlay::Palette(palette));
    }

    fn refresh_palette(&mut self) {
        let items = self.items();
        if let Some(Overlay::Palette(palette)) = &mut self.overlay {
            palette.replace(items);
        }
    }

    /// Adds processes and services once they have arrived. Later ones would make the list jump.
    fn complete_palette(&mut self, fresh: Needs) {
        if let Some(Overlay::Palette(palette)) = &mut self.overlay
            && !palette.complete
            && fresh.processes
            && fresh.services
        {
            palette.complete = true;
            self.refresh_palette();
        }
    }

    pub fn themes(&self) -> impl Iterator<Item = &str> {
        let own = self.config.themes.keys().map(String::as_str);
        Ui::THEMES.iter().copied().chain(own)
    }

    fn items(&mut self) -> Vec<Item> {
        let item = |kind, text: String, action| Item {
            kind,
            text,
            keys: String::new(),
            action,
        };
        let place = self.place();
        let mut items: Vec<Item> = COMMANDS
            .iter()
            .filter(|command| {
                // Moving around is not something to search for.
                command.works_on(place)
                    && !matches!(
                        command.action,
                        Action::Move(_) | Action::Page(_) | Action::Palette
                    )
            })
            .map(|command| Item {
                kind: match command.action {
                    Action::Show(_) if command.on.is_empty() => "Tab",
                    _ => "Command",
                },
                text: command.about.into(),
                keys: command.key_names(),
                action: command.action,
            })
            .collect();
        for (index, view) in self.views.iter().enumerate() {
            items.push(item("View", view.name.clone(), Action::View(index)));
        }
        if self.details.is_none()
            && let Some(table) = self.table()
        {
            for (index, column) in table.columns.iter().enumerate() {
                let change = if table.visible.contains(&index) {
                    "hide"
                } else {
                    "show"
                };
                let text = format!("{change} {}", column.name);
                items.push(item("Column", text, Action::Column(index)));
            }
            if table.chosen.is_some() {
                let text = "as many as fit".into();
                items.push(item("Column", text, Action::FitColumns));
            }
        }
        for (index, theme) in self.themes().enumerate() {
            items.push(item("Theme", theme.into(), Action::Theme(index)));
        }
        for (index, view) in self.views.iter().enumerate() {
            let text = format!("Delete the view {}", view.name);
            items.push(item("Command", text, Action::ForgetView(index)));
        }
        for process in &self.snapshot.processes {
            let text = format!("{} {}", process.name, process.pid);
            let action = Action::Reveal(Screen::Processes, process.key());
            items.push(item("Process", text, action));
        }
        for service in &self.snapshot.services {
            let action = Action::Reveal(Screen::Services, hash(&service.name));
            items.push(item("Service", service.name.clone(), action));
        }
        items
    }

    fn set_theme(&mut self, theme: usize) {
        let Some(name) = self.themes().nth(theme).map(str::to_owned) else {
            return;
        };
        self.theme = Theme::new(&name, &self.config.themes, self.depth);
        let file = Ui::user_file().map_or_else(String::new, |path| path.display().to_string());
        self.notify(
            format!("To keep it, put theme = \"{name}\" below [ui] in {file}"),
            false,
        );
    }

    fn save_view(&mut self, name: &str) {
        let screen = self.screen;
        let view = View::new(name, screen, self.table().map(|table| &*table));
        self.change_views(format!("Saved {name}. : finds it"), |views| {
            views.retain(|old| old.name != view.name);
            views.push(view);
        });
    }

    fn change_views(&mut self, done: String, change: impl FnOnce(&mut Vec<View>)) {
        let Some(file) = &self.views_file else {
            self.message(
                "Saved views",
                "There is no home directory to save to".into(),
            );
            return;
        };
        match views::change(file, change) {
            Ok(views) => {
                self.views = views;
                self.notify(done, false);
            }
            Err(problem) => self.message("The view was not saved", problem),
        }
    }

    fn show_view(&mut self, view: &View) {
        let Some(screen) = Screen::TABS.into_iter().find(|tab| tab.title() == view.tab) else {
            return;
        };
        self.show(screen);
        self.change_table(|table| view.apply(table));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use crate::lookup::Ask;
    use pocketop_core::{Network, Port, PortProtocol};
    use ratatui::crossterm::event::KeyModifiers;

    /// Half past eleven in the morning, when the invented machine is busy.
    const NOW: i64 = 1_798_111_800_000;

    fn new() -> App {
        App::new("host".into(), Ui::default(), Depth::Full)
    }

    fn app(pids: &[u32]) -> App {
        let mut app = new();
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
                name: format!("process {pid}"),
                command: format!("process {pid}"),
                cpu: 100.0 - index as f32,
                started: 7,
                ..Process::default()
            })
            .collect();
        let snapshot = Snapshot {
            time: app.snapshot.time + 1000,
            processes,
            ..Snapshot::default()
        };
        app.on_snapshot(app.needs(), snapshot);
    }

    /// Everything the agent says until there are no more questions.
    fn with_agent(app: &mut App) {
        app.on_source(Source::Agent { silent: false });
        app.on_snapshot(app.needs(), demo::snapshot(NOW));
        app.on_alerts(demo::alerts(NOW));
        app.past.plot = Rect::new(10, 2, 60, 9);
        answer(app);
    }

    fn answer(app: &mut App) {
        loop {
            app.ask();
            let asks = take(&mut app.outbox.asks);
            if asks.is_empty() {
                return;
            }
            for ask in asks {
                if let Ask::Call(id, request) = ask {
                    app.on_reply(id, demo::answer(&request, NOW));
                }
            }
        }
    }

    fn press(app: &mut App, code: KeyCode) -> bool {
        app.on_input(Event::Key(KeyEvent::from(code)))
    }

    fn type_in(app: &mut App, text: &str) {
        for char in text.chars() {
            press(app, KeyCode::Char(char));
        }
    }

    fn selected(app: &App) -> Option<u32> {
        app.selected_process().map(|process| process.pid)
    }

    #[test]
    fn asks_only_for_what_the_screen_shows() {
        let mut app = new();
        assert!(app.needs().disks && !app.needs().processes);
        for (key, needed) in [('2', "processes"), ('3', "services"), ('5', "ports")] {
            press(&mut app, KeyCode::Char(key));
            let needs = app.needs();
            assert_eq!(needs.processes, needed == "processes");
            assert_eq!(needs.services, needed == "services");
            assert_eq!(needs.ports, needed == "ports");
            assert!(needs.cpu && !needs.disks, "the header needs it");
        }
        press(&mut app, KeyCode::Char(':'));
        assert!(app.needs().services && app.needs().processes);
        let layout = "[ui.overview]\ntop = []\nleft = [\"processes\"]\nright = []";
        let ui = pocketop_config::Config::parse(layout).unwrap().ui;
        let needs = App::new(String::new(), ui, Depth::Full).needs();
        assert!(needs.processes && !needs.disks, "the layout decides");
    }

    #[test]
    fn selection_follows_the_process() {
        let mut app = app(&[1, 2, 3]);
        press(&mut app, KeyCode::Down);
        assert_eq!(
            selected(&app),
            Some(1),
            "the first press selects the top row"
        );
        press(&mut app, KeyCode::Down);
        assert_eq!((selected(&app), app.processes.cursor), (Some(2), 1));

        update(&mut app, &[3, 1, 4, 2]);
        assert_eq!((selected(&app), app.processes.cursor), (Some(2), 3));

        update(&mut app, &[3, 1, 4]);
        assert_eq!(
            selected(&app),
            Some(4),
            "moves to the last row when it ends"
        );
        update(&mut app, &[]);
        assert_eq!(selected(&app), None);
    }

    #[test]
    fn typing_a_filter_does_not_trigger_shortcuts() {
        let mut app = app(&[1, 22, 3]);
        type_in(&mut app, "/q2");
        assert!(!app.quit);
        assert_eq!(app.processes.filter, "q2");
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.processes.rows.len(), 1);
        assert_eq!(app.screen, Screen::Processes);

        press(&mut app, KeyCode::Esc);
        assert_eq!(app.processes.rows.len(), 3);
        press(&mut app, KeyCode::Char('q'));
        assert!(app.quit);
    }

    #[test]
    fn scrolls_only_as_far_as_needed() {
        let mut app = app(&(1..=50).collect::<Vec<_>>());
        let look = |app: &mut App| {
            app.processes.scroll_into_view(10);
            (app.processes.cursor, app.processes.offset)
        };
        look(&mut app);
        press(&mut app, KeyCode::End);
        assert_eq!(look(&mut app), (49, 40));
        press(&mut app, KeyCode::PageUp);
        assert_eq!(look(&mut app), (39, 39));
        press(&mut app, KeyCode::Home);
        assert_eq!(look(&mut app), (0, 0));
        press(&mut app, KeyCode::Esc);
        app.act(Action::Scroll(1_000));
        assert_eq!(look(&mut app).1, 40);
        assert_eq!(selected(&app), None);
    }

    fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Event {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    const CLICK: MouseEventKind = MouseEventKind::Down(MouseButton::Left);

    #[test]
    fn clicks_run_the_topmost_target_and_moves_are_ignored() {
        let mut app = app(&[1, 2, 3]);
        app.targets = vec![
            (Rect::new(0, 0, 10, 10), Action::ToggleTree),
            (Rect::new(0, 5, 10, 1), Action::Select(2)),
        ];
        assert!(app.on_input(mouse(CLICK, 3, 5)));
        assert_eq!(selected(&app), Some(3));
        assert!(!app.processes.tree);
        assert!(!app.on_input(mouse(MouseEventKind::Moved, 3, 5)));
        assert!(app.on_input(mouse(CLICK, 3, 5)));
        assert_eq!(app.details.unwrap().process.pid, 3, "a second click opens");
    }

    #[test]
    fn totals_count_physical_interfaces_once() {
        let mut app = new();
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
        assert!(app.history.is_empty(), "the first reading has no rate");
        app.on_snapshot(app.needs(), snapshot);
        assert_eq!(app.down_rate, 100.0);
        assert_eq!(app.history[0].down, 100.0);
    }

    #[test]
    fn a_dialog_stays_with_its_process() {
        let mut app = app(&[1, 2, 3]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('x'));
        // The list moves, and something else is where the process was.
        update(&mut app, &[3, 2, 1]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('f'));
        let target = Target {
            pid: 1,
            started: 7,
            name: "process 1".into(),
        };
        assert_eq!(
            app.jobs,
            [Job::End {
                target,
                force: true
            }]
        );
        assert!(app.overlay.is_none());
    }

    #[test]
    fn a_process_that_ended_cannot_be_ended_and_neither_can_its_successor() {
        let mut app = app(&[1, 2]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('x'));
        // The PID is there again, but it started at another time.
        let mut snapshot = app.snapshot.clone();
        snapshot.processes[0].started = 99;
        app.on_snapshot(app.needs(), snapshot);
        press(&mut app, KeyCode::Char('y'));
        assert!(app.jobs.is_empty());
        assert!(matches!(
            &app.overlay,
            Some(Overlay::Confirm(Confirm::End { gone: true, .. }))
        ));
        press(&mut app, KeyCode::Esc);
        assert!(app.overlay.is_none());
    }

    #[test]
    fn nothing_is_ended_without_a_yes() {
        let mut app = app(&[1]);
        press(&mut app, KeyCode::Down);
        for no in [KeyCode::Esc, KeyCode::Char('n')] {
            press(&mut app, KeyCode::Char('x'));
            press(&mut app, KeyCode::Enter);
            assert!(app.overlay.is_some(), "Enter is too easy to hit");
            press(&mut app, no);
            assert!(app.overlay.is_none() && app.jobs.is_empty());
        }
    }

    #[test]
    fn failures_are_shown_until_they_are_read() {
        let mut app = app(&[1]);
        let what = "Could not end: init, PID 1".to_owned();
        app.on_done(Done::Acted(what, Err("not permitted".into())));
        update(&mut app, &[1]);
        assert!(matches!(
            &app.overlay,
            Some(Overlay::Message { text, .. })
                if text.contains("PID 1") && text.contains("not permitted")
        ));
        app.on_done(Done::Acted("Restarted nginx".into(), Ok(())));
        for _ in 0..7 {
            update(&mut app, &[1]);
        }
        assert!(app.notice.is_some());
        update(&mut app, &[1]);
        update(&mut app, &[1]);
        assert!(app.notice.is_none(), "goes away by itself");
    }

    #[test]
    fn details_belong_to_one_process() {
        let mut app = app(&[1, 2]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.jobs, [Job::Look(1)]);
        app.on_done(Done::Look(2, Some(Box::default())));
        assert!(
            app.details.as_ref().unwrap().more.is_none(),
            "of another one"
        );
        app.on_done(Done::Look(1, Some(Box::default())));
        assert!(app.details.as_ref().unwrap().more.is_some());
        update(&mut app, &[1, 2]);
        assert_eq!(app.jobs.len(), 1, "not every second");
        for _ in 0..3 {
            update(&mut app, &[1, 2]);
        }
        assert_eq!(app.jobs.len(), 2);

        update(&mut app, &[2]);
        assert_eq!(app.details.as_ref().unwrap().alive, Some(false));
        press(&mut app, KeyCode::Char('x'));
        assert!(app.overlay.is_none(), "there is nothing to end");
        press(&mut app, KeyCode::Esc);
        assert!(app.details.is_none());
    }

    #[test]
    fn the_past_of_a_process_is_read_step_by_step() {
        let mut app = new();
        app.act(Action::Show(Screen::Processes));
        with_agent(&mut app);
        type_in(&mut app, "/jellyfin --datadir");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        app.ask();
        assert_eq!(app.outbox.asks.len(), 1, "one at a time");
        answer(&mut app);
        let details = app.details.as_ref().unwrap();
        assert_eq!(details.past.len(), PAST_STEPS as usize);
        assert!(details.past.iter().all(Option::is_some));

        // It started ten minutes ago.
        app.details = None;
        app.show_processes_of("ffmpeg".into());
        app.act(Action::Select(0));
        app.act(Action::Open);
        answer(&mut app);
        assert_eq!(app.details.as_ref().unwrap().past.len(), 20);
    }

    #[test]
    fn a_port_leads_to_its_process() {
        let mut app = app(&[1, 2]);
        press(&mut app, KeyCode::Char('5'));
        app.snapshot.ports = vec![Port {
            protocol: PortProtocol::Tcp,
            address: "::".into(),
            port: 80,
            pid: Some(2),
            process: Some("web".into()),
        }];
        app.update_rows();
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert!(app.needs().processes, "to find out when it started");
        assert!(app.jobs.is_empty());
        update(&mut app, &[1, 2]);
        assert_eq!(app.jobs, [Job::Look(2)]);
        assert_eq!(app.details.unwrap().process.started, 7);
    }

    #[test]
    fn services_lead_to_their_logs_and_processes() {
        let mut app = new();
        press(&mut app, KeyCode::Char('3'));
        with_agent(&mut app);
        type_in(&mut app, "/nginx");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('R'));
        press(&mut app, KeyCode::Char('f'));
        assert!(app.jobs.is_empty(), "there is no force here");
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(app.jobs, [Job::Restart("nginx.service".into())]);
        press(&mut app, KeyCode::Char('p'));
        app.on_snapshot(app.needs(), demo::snapshot(NOW));
        assert_eq!(app.processes.rows.len(), 2);

        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.screen, Screen::Logs);
        assert_eq!(app.logs.service.as_deref(), Some("nginx.service"));
        assert!(matches!(&app.jobs[1], Job::Logs(query) if query.after.is_none()));
    }

    #[test]
    fn the_palette_finds_commands_and_processes() {
        let mut app = new();
        press(&mut app, KeyCode::Char(':'));
        app.on_snapshot(app.needs(), demo::snapshot(NOW));
        type_in(&mut app, "jellyfin");
        press(&mut app, KeyCode::Enter);
        assert!(app.overlay.is_none());
        assert_ne!(app.screen, Screen::Overview);

        press(&mut app, KeyCode::Char(':'));
        type_in(&mut app, "process jelly");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.screen, Screen::Processes);
        app.on_snapshot(app.needs(), demo::snapshot(NOW));
        assert_eq!(selected(&app), Some(955));

        press(&mut app, KeyCode::Char(':'));
        type_in(&mut app, "quit");
        press(&mut app, KeyCode::Enter);
        assert!(app.quit);
    }

    #[test]
    fn themes_change_at_once_and_columns_one_by_one() {
        let mut app = app(&[1]);
        let before = app.theme.clone();
        press(&mut app, KeyCode::Char(':'));
        type_in(&mut app, "theme light");
        press(&mut app, KeyCode::Enter);
        assert!(app.theme != before);
        assert!(app.notice.as_ref().unwrap().1.contains("theme = \"light\""));

        app.processes.visible = app.processes.shown::<Process>(&[], 80);
        let user = app.processes.column("USER").unwrap();
        press(&mut app, KeyCode::Char('c'));
        type_in(&mut app, "hide user");
        press(&mut app, KeyCode::Enter);
        assert!(!app.processes.chosen.clone().unwrap().contains(&user));
        assert!(app.overlay.is_some(), "for the next one");
        press(&mut app, KeyCode::Esc);
        app.act(Action::FitColumns);
        assert_eq!(app.processes.chosen, None);
    }

    #[test]
    fn a_saved_view_comes_back_from_the_palette() {
        let name = format!("pocketop-app-{}", std::process::id());
        let directory = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&directory);
        let mut app = app(&[1, 2]);
        app.use_views(Some(directory.join("views.json")));
        type_in(&mut app, "/process 2");
        press(&mut app, KeyCode::Enter);
        app.act(Action::ToggleTree);
        type_in(&mut app, "wmine");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        app.act(Action::ToggleTree);
        press(&mut app, KeyCode::Char('1'));

        let mut other = new();
        other.use_views(Some(directory.join("views.json")));
        for app in [&mut app, &mut other] {
            press(app, KeyCode::Char(':'));
            type_in(app, "view mine");
            press(app, KeyCode::Enter);
            assert_eq!(app.screen, Screen::Processes);
            assert_eq!(app.processes.filter, "process 2");
            assert!(app.processes.tree);
        }
        app.act(Action::ForgetView(0));
        assert!(app.views.is_empty());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn history_explains_a_moment() {
        let mut app = new();
        press(&mut app, KeyCode::Char('h'));
        with_agent(&mut app);
        assert!(!app.past.moment_table.rows.is_empty());
        assert!(
            app.history.len() > 500,
            "the live graphs begin with the past"
        );
        let all = app.outbox.asks.len();
        app.on_snapshot(app.needs(), demo::snapshot(NOW));
        app.ask();
        assert_eq!(app.outbox.asks.len(), all, "nothing new to ask");

        // Down on the timeline, and the wheel zooms where the mouse is.
        app.on_input(mouse(CLICK, 30, 5));
        let moment = app.past.cursor.unwrap();
        answer(&mut app);
        let range = app.past.moment.answer.as_ref().unwrap().range;
        assert!((range.from..range.to).contains(&moment));
        let span = app.past.span;
        app.on_input(mouse(MouseEventKind::ScrollUp, 30, 5));
        assert!(app.past.span < span);

        press(&mut app, KeyCode::Char('v'));
        answer(&mut app);
        assert!(!app.past.usage_table.rows.is_empty());
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            app.past.pane,
            Pane::Moment,
            "the processes behind the total"
        );
        assert!(!app.past.moment_table.filter.is_empty());
    }

    #[test]
    fn alerts_lead_to_the_moment_they_began() {
        let mut app = new();
        press(&mut app, KeyCode::Char('7'));
        with_agent(&mut app);
        assert_eq!(app.alerts.firing_table.rows.len(), 2);
        assert!(!app.alerts.events_table.rows.is_empty());
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.screen, Screen::History);
        assert_eq!(app.past.cursor, Some(demo::alerts(NOW)[0].since));
    }

    #[test]
    fn everything_from_the_agent_goes_with_it() {
        let mut app = new();
        press(&mut app, KeyCode::Char('7'));
        with_agent(&mut app);
        assert_eq!(app.host, "atlas");
        app.on_source(Source::Agent { silent: true });
        assert_eq!(app.alerts.firing.len(), 2, "it may only be slow");
        app.on_source(Source::Here(None));
        assert!(app.alerts.firing.is_empty());
        app.ask();
        assert!(app.outbox.asks.is_empty(), "there is nobody to ask");
        with_agent(&mut app);
        assert!(!app.alerts.rules_table.rows.is_empty(), "asks again");
    }

    #[test]
    fn reading_older_lines_stops_the_log() {
        let mut app = new();
        press(&mut app, KeyCode::Char('8'));
        let Some(Job::Logs(query)) = app.jobs.pop() else {
            panic!("reads at once");
        };
        app.on_done(Done::Logs(query, Ok(demo::logs(NOW))));
        assert!(app.logs.follow);
        app.logs.table.scroll_into_view(5);
        press(&mut app, KeyCode::Up);
        assert!(!app.logs.follow);
        app.snapshot.time += 10_000;
        app.on_time();
        assert!(app.jobs.is_empty(), "the lines stay where they are");
        press(&mut app, KeyCode::Char('f'));
        assert!(app.logs.follow);
        assert_eq!(app.jobs.len(), 1);
        press(&mut app, KeyCode::Char('s'));
        let least = demo::logs(NOW)
            .iter()
            .filter(|line| line.severity >= Severity::Warning)
            .count();
        assert_eq!(app.logs.table.rows.len(), least);
    }
}
