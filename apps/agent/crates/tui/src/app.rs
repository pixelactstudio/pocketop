//! State and input. Nothing here draws, and nothing here waits: slow work goes into `outbox` for
//! the agent, or into `jobs` for a thread of its own.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::mem::take;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use pocketop_config::Ui;
use pocketop_core::actions::{self, Signal};
use pocketop_core::protocol::{
    Alert, AlertRule, ReceiverInfo, Reply, Request, RuleSource, Status, Telemetry, Update,
};
use pocketop_core::{
    Container, Event as Recorded, EventKind, GroupBy, HistoryQuery, LogLine, LogQuery, Metric,
    Needs, Port, Process, ProcessDetails, Series, Service, Severity, Snapshot, Temperature,
    TimeRange,
};
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

use crate::commands::{self, COMMANDS};
use crate::entries::Rule;
use crate::form::Form;
use crate::format;
use crate::logs::Logs;
use crate::lookup::{Lookup, Outbox};
use crate::palette::{Item, Palette};
use crate::past::{self, GROUPS, Moment, PANES, Pane, Past, SPANS};
use crate::processes::key;
use crate::programs::{KINDS, Kind, Programs};
use crate::steady::Steady;
use crate::table::{Entry, Table, hash};
use crate::theme::{Depth, Theme};
use crate::views::{self, View};

/// Enough readings for a graph on a very wide terminal.
const HISTORY: usize = 600;
/// What the live graphs show, in the order that `fill_history` takes them.
const RECENT: [Metric; 4] = [
    Metric::CpuUsed,
    Metric::MemoryUsed,
    Metric::NetworkDown,
    Metric::NetworkUp,
];
/// Readings of every process, to show where it comes from when someone looks closely.
const TREND: usize = 180;
const HOUR: i64 = 3_600_000;
/// The tabs with a list that changes only every few seconds.
const PACED: [Screen; 2] = [Screen::Overview, Screen::Processes];
/// How long a message stays in the footer.
const NOTICE: i64 = 8_000;
/// Time between two close looks at the same process.
const LOOK: i64 = 3_000;
/// How far the history of one process goes back, and in how many steps.
const PAST: i64 = 24 * HOUR;
const PAST_STEPS: i64 = 48;
/// How often the agent looks at processes when nobody is watching, unless the config says more.
const SCAN: i64 = 30_000;
/// How often to ask whether the agent knows its country by now.
const ASK_AGAIN: i64 = 5_000;
/// How long the question about usage data takes no keys when it comes by itself.
const TIME_TO_SEE: Duration = Duration::from_secs(1);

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
    /// Lists of the alerts tab, which have keys of their own. Not tabs either.
    Rules,
    Receivers,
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
            Self::Rules => "Rules",
            Self::Receivers => "Receivers",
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

    /// Stops what is shown from changing, or lets it go on.
    Pause,
    /// Seconds between two changes of the lists of processes.
    Pace(i64),
    ChangePace(isize),
    End,
    /// Windows has no key for it.
    #[cfg_attr(windows, allow(dead_code))]
    Priority,
    /// Chooses another signal or another priority in a dialog.
    Adjust(isize),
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

    NewRule,
    NewReceiver,
    /// Switches the selected rule on or off.
    Switch,
    /// Asks whether to remove the selected rule or receiver.
    Remove,
    /// Sends a test message to the selected receiver.
    Test,
    /// A field of a form.
    Field(usize),
    /// One of the choices of a field.
    Mark(usize, usize),
    Save,

    Palette,
    /// An item of the palette or a suggestion in a form, by its place in the list.
    Choose(usize),
    Help,
    About,
    /// Shows whether usage data and crash reports are sent.
    UsageData,
    /// Turns them on or off. What is missing stays.
    SetTelemetry {
        usage: Option<bool>,
        crashes: Option<bool>,
    },
    Close,
    Theme(usize),
    SaveView,
    View(usize),
    ForgetView(usize),
}

/// Slow work that runs on a thread of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Look(u32, u64),
    Logs(LogQuery),
    End { target: Target, force: bool },
    Signal { target: Target, signal: Signal },
    Priority { target: Target, nice: i32 },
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

/// The keys of the question about usage data, with their labels. What the config file turns off is
/// no choice, and is not in the request, because the agent would refuse all of it.
pub fn telemetry_choices(state: &Telemetry) -> Vec<(&'static str, &'static str, Action)> {
    let is_open = |name: &str| state.in_file.iter().all(|off| off != name);
    let (usage, crashes) = (is_open("usage"), is_open("crashes"));
    let set = |on: bool| Action::SetTelemetry {
        usage: usage.then_some(on),
        crashes: crashes.then_some(on),
    };
    let only_crashes = Action::SetTelemetry {
        usage: Some(false),
        crashes: Some(true),
    };
    let (yes, no) = match state {
        Telemetry { chosen: true, .. } => (("Turn on", set(true)), "Turn off"),
        Telemetry {
            asks: Some(false), ..
        } => (("OK", Action::Close), "Turn off"),
        _ => (("Allow", set(true)), "No thanks"),
    };
    let mut choices = Vec::new();
    if usage || crashes {
        choices.push(("y", yes.0, yes.1));
        if usage && crashes {
            choices.push(("c", "Only crash reports", only_crashes));
        }
        choices.push(("n", no, set(false)));
    }
    choices
}

#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    End {
        target: Target,
        /// It ended while the dialog was open.
        gone: bool,
        /// Chosen instead of ending it. Only where the system has signals.
        signal: Option<Signal>,
    },
    /// Only where the system has nice values.
    Priority {
        target: Target,
        /// It ended while the dialog was open.
        gone: bool,
        /// What it had when the dialog opened, and what is chosen.
        now: i32,
        nice: i32,
    },
    Restart(String),
    RemoveRule {
        name: String,
        /// It comes with Pocketop, so the original comes back.
        is_changed: bool,
    },
    RemoveReceiver(String),
    /// Whether usage data and crash reports may be sent.
    Telemetry(Telemetry),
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
    Form(Box<Form>),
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
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    pub time: i64,
    /// Percent.
    pub cpu: f64,
    pub memory: f64,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
    /// Whole percent of each core. Empty for what was recorded before.
    pub cores: Box<[u8]>,
    /// The processor, in °C.
    pub celsius: Option<f32>,
    /// In the order of the snapshot. Empty while nothing on screen needed them.
    pub gpus: Box<[Card]>,
}

/// A graphics card in a reading, in percent and °C.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Card {
    pub memory: Option<f32>,
    pub celsius: Option<f32>,
}

/// What a process used recently. Most of them sleep, so this has the changes and not every reading.
#[derive(Default, Clone)]
pub struct Trend {
    /// Oldest first.
    steps: VecDeque<Step>,
    readings: usize,
    seen: i64,
}

/// CPU in percent, memory in bytes, and what goes to and from disks and the network per second.
pub type Use = [f32; 4];

pub fn use_of(process: &Process) -> Use {
    let network = process.down_rate.unwrap_or(0.0) + process.up_rate.unwrap_or(0.0);
    let disk = process.read_rate + process.write_rate;
    // Bytes have more digits than a graph can show.
    [
        process.cpu,
        process.memory as f32,
        disk as f32,
        network as f32,
    ]
}

#[derive(Clone)]
struct Step {
    values: Use,
    /// This many readings in a row were the same.
    times: u32,
}

impl Trend {
    fn add(&mut self, values: Use) {
        if self.readings == TREND {
            if let Some(first) = self.steps.front_mut() {
                first.times -= 1;
            }
            self.steps.pop_front_if(|first| first.times == 0);
        } else {
            self.readings += 1;
        }
        match self.steps.back_mut() {
            Some(last) if last.values == values => last.times += 1,
            _ => self.steps.push_back(Step { values, times: 1 }),
        }
    }

    /// The last ones, oldest first. Nothing where there are not that many.
    pub fn newest(&self, count: usize) -> impl Iterator<Item = Option<Use>> {
        let steps = self.steps.iter();
        let all =
            steps.flat_map(|step| std::iter::repeat_n(Some(step.values), step.times as usize));
        let missing = count.saturating_sub(self.readings);
        std::iter::repeat_n(None, missing).chain(all.skip(self.readings.saturating_sub(count)))
    }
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
    /// What it used over the last day or since it started, oldest first. Nothing where it was not
    /// recorded.
    pub past: Vec<Option<Use>>,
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
        self.past.push(own.map(use_of));
        self.sample.settle(id, Ok(()));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertPane {
    Firing,
    History,
    Rules,
    Receivers,
}

pub const ALERT_PANES: [(&str, AlertPane); 4] = [
    ("Firing", AlertPane::Firing),
    ("History", AlertPane::History),
    ("Rules", AlertPane::Rules),
    ("Receivers", AlertPane::Receivers),
];

/// Something that the agent was asked to do.
struct Change {
    id: u32,
    /// What to say when it is done, and when not.
    done: String,
    failed: String,
}

pub struct Alerts {
    pub firing: Vec<Alert>,
    /// When the list of firing alerts changed, because then the history did as well.
    changed: i64,
    pub pane: AlertPane,
    pub events: Lookup<Vec<Recorded>>,
    pub rules: Lookup<Vec<Rule>>,
    pub receivers: Lookup<Vec<ReceiverInfo>>,
    /// Those without an answer.
    changes: Vec<Change>,
    pub firing_table: Table,
    pub events_table: Table,
    pub rules_table: Table,
    pub receivers_table: Table,
}

impl Alerts {
    fn table(&mut self) -> &mut Table {
        match self.pane {
            AlertPane::Firing => &mut self.firing_table,
            AlertPane::History => &mut self.events_table,
            AlertPane::Rules => &mut self.rules_table,
            AlertPane::Receivers => &mut self.receivers_table,
        }
    }

    /// Nobody gets a message.
    pub fn has_no_receiver(&self) -> bool {
        self.receivers.answer.as_ref().is_some_and(Vec::is_empty)
    }

    fn refresh(&mut self) {
        self.rules.refresh();
        self.receivers.refresh();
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
    /// The most important of graphics card, battery, temperatures and fans.
    Hardware,
    Processes,
}

/// Panels of the overview and their fixed heights.
pub struct Layout {
    pub top: Vec<(Panel, Option<u16>)>,
    pub row: Vec<(Panel, Option<u16>)>,
    pub left: Vec<(Panel, Option<u16>)>,
    pub right: Vec<(Panel, Option<u16>)>,
    pub bottom: Vec<(Panel, Option<u16>)>,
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
                    "hardware" => Panel::Hardware,
                    "processes" => Panel::Processes,
                    _ => return None,
                };
                Some((panel, config.heights.get(name).copied()))
            });
            known.collect()
        };
        Self {
            top: panels(&config.top),
            row: panels(&config.row),
            left: panels(&config.left),
            right: panels(&config.right),
            bottom: panels(&config.bottom),
            split: config.split,
        }
    }

    pub fn has(&self, wanted: Panel) -> bool {
        let parts = [&self.top, &self.row, &self.left, &self.right, &self.bottom];
        let mut all = parts.into_iter().flatten();
        all.any(|(panel, _)| *panel == wanted)
    }
}

/// The readings and what the live graphs draw from them.
struct Live {
    snapshot: Snapshot,
    history: VecDeque<Reading>,
    trends: HashMap<u64, Trend>,
}

/// Bytes per second over physical interfaces, down and up.
fn rates(snapshot: &Snapshot) -> (f64, f64) {
    let physical = || snapshot.networks.iter().filter(|network| network.physical);
    let down = physical().map(|network| network.down_rate).sum();
    (down, physical().map(|network| network.up_rate).sum())
}

/// The hottest sensor of the processor.
pub fn processor_heat(snapshot: &Snapshot) -> Option<&Temperature> {
    let sensors = snapshot.temperatures.iter();
    sensors
        .filter(|sensor| format::part(&sensor.label) == Some("CPU"))
        .max_by(|a, b| a.celsius.total_cmp(&b.celsius))
}

/// Of what is not `fresh`, the snapshot still has old values.
fn add_reading(history: &mut VecDeque<Reading>, snapshot: &Snapshot, fresh: Needs) {
    if history.len() == HISTORY {
        history.pop_front();
    }
    let (down, up) = rates(snapshot);
    history.push_back(Reading {
        time: snapshot.time,
        cpu: snapshot.cpu.as_ref().map_or(0.0, |cpu| cpu.usage.into()),
        memory: snapshot.memory.as_ref().map_or(0.0, |memory| {
            memory.used as f64 / memory.total.max(1) as f64 * 100.0
        }),
        down,
        up,
        cores: snapshot.cpu.as_ref().map_or_else(Box::default, |cpu| {
            cpu.cores.iter().map(|core| core.round() as u8).collect()
        }),
        celsius: processor_heat(snapshot)
            .filter(|_| fresh.temperatures)
            .map(|sensor| sensor.celsius),
        gpus: snapshot
            .gpus
            .iter()
            .filter(|_| fresh.gpus)
            .map(|gpu| Card {
                memory: gpu
                    .memory_used
                    .zip(gpu.memory_total)
                    .map(|(used, total)| (used as f64 / total.max(1) as f64 * 100.0) as f32),
                celsius: gpu.celsius,
            })
            .collect(),
    });
}

fn add_trends(trends: &mut HashMap<u64, Trend>, snapshot: &Snapshot) {
    for process in &snapshot.processes {
        let trend = trends.entry(process.key()).or_default();
        trend.seen = snapshot.time;
        trend.add(use_of(process));
    }
    trends.retain(|_, trend| trend.seen == snapshot.time);
}

pub struct App {
    pub host: String,
    pub quit: bool,
    pub screen: Screen,
    /// The first reading has arrived.
    pub ready: bool,
    pub snapshot: Snapshot,
    /// While the display is paused: what goes on arriving, to show when it continues.
    latest: Option<Box<Live>>,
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
    telemetry: Lookup<Telemetry>,
    /// When it was last asked for, and whether the question was on the screen.
    telemetry_at: i64,
    has_asked: bool,
    /// When the question came by itself.
    asked_at: Option<Instant>,
    /// What was used and not told yet, and the page of the last time.
    used: Vec<String>,
    last_place: Option<Screen>,

    /// What the lists of processes show.
    pub steady: Steady,
    pub programs: Programs,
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
    /// Comes after the form that is open.
    later: Option<Overlay>,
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
            latest: None,
            down_rate: 0.0,
            up_rate: 0.0,
            history: VecDeque::new(),
            recent: Lookup::default(),
            trends: HashMap::new(),
            source: Source::Starting,
            outbox: Outbox::default(),
            jobs: Vec::new(),
            status: Lookup::default(),
            telemetry: Lookup::default(),
            telemetry_at: 0,
            asked_at: None,
            has_asked: false,
            used: vec!["face default".into()],
            last_place: None,
            steady: Steady::new(config.every.millis() / 1000),
            programs: Programs::new(),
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
                receivers: Lookup::default(),
                changes: Vec::new(),
                firing_table: Table::new::<Alert>("LEVEL"),
                events_table: Table::new::<Recorded>("TIME"),
                rules_table: Table::new::<Rule>("LEVEL"),
                receivers_table: Table::new::<ReceiverInfo>("NAME"),
            },
            logs: Logs::new(),
            details: None,
            filtering: false,
            overlay: None,
            later: None,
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
        let title = title.into();
        let message = Some(Overlay::Message { title, text });
        // What someone is typing must not disappear.
        match &self.overlay {
            Some(Overlay::Form(_)) => self.later = message,
            _ => self.overlay = message,
        }
    }

    fn notify(&mut self, text: impl Into<String>, problem: bool) {
        self.notice = Some((self.newest_time(), text.into(), problem));
    }

    /// The time of the newest reading, which goes on while the display is paused.
    fn newest_time(&self) -> i64 {
        let latest = self.latest.as_ref();
        latest.map_or(self.snapshot.time, |live| live.snapshot.time)
    }

    /// What gets the keys: a tab, a list in it, or the close look at a process on top of it.
    pub fn place(&self) -> Screen {
        match (self.screen, self.alerts.pane) {
            _ if self.details.is_some() => Screen::Details,
            (Screen::Alerts, AlertPane::Rules) => Screen::Rules,
            (Screen::Alerts, AlertPane::Receivers) => Screen::Receivers,
            (screen, _) => screen,
        }
    }

    pub fn has_agent(&self) -> bool {
        matches!(self.source, Source::Agent { .. })
    }

    pub fn needs(&self) -> Needs {
        let screen = self.place();
        let shows = |panel| screen == Screen::Overview && self.layout.has(panel);
        // The box of the processor has its temperature and the graphics cards.
        let hardware = shows(Panel::Hardware);
        let cpu = shows(Panel::Cpu);
        let searching = matches!(self.overlay, Some(Overlay::Palette(_)));
        // The form suggests names of everything that a rule can be about.
        let writing = matches!(&self.overlay, Some(Overlay::Form(form)) if form.is_rule());
        Needs {
            // The header shows these on every screen.
            cpu: true,
            memory: true,
            networks: true,
            disks: shows(Panel::Disks) || writing,
            temperatures: shows(Panel::Temperatures) || hardware || cpu || writing,
            batteries: shows(Panel::Battery) || hardware || writing,
            gpus: shows(Panel::Gpus) || hardware || cpu || writing,
            processes: [Screen::Processes, Screen::Details].contains(&screen)
                || shows(Panel::Processes)
                || searching
                || writing,
            services: screen == Screen::Services || searching || writing,
            containers: screen == Screen::Containers || writing,
            ports: screen == Screen::Ports,
            fans: shows(Panel::Temperatures) || hardware || writing,
            busiest: false,
        }
    }

    // ---- What arrives ----

    /// Everything that was collected, instead of what was there before.
    pub fn on_snapshot(&mut self, collected: Needs, mut snapshot: Snapshot) {
        // Keep what the other screens showed, so switching back does not start empty.
        let old = match &mut self.latest {
            Some(live) => &mut live.snapshot,
            None => &mut self.snapshot,
        };
        macro_rules! keep {
            ($($part:ident)*) => {$(
                if !collected.$part {
                    snapshot.$part = take(&mut old.$part);
                }
            )*};
        }
        keep!(disks temperatures batteries gpus processes services containers ports fans);
        *old = snapshot;
        self.on_data(collected);
    }

    /// Only what changed.
    pub fn on_update(&mut self, watched: Needs, update: Update) {
        // An update only has what changed, so none can be left out, also while paused.
        update.apply(match &mut self.latest {
            Some(live) => &mut live.snapshot,
            None => &mut self.snapshot,
        });
        self.on_data(watched);
    }

    pub fn paused(&self) -> bool {
        self.latest.is_some()
    }

    fn resume(&mut self) {
        if let Some(live) = self.latest.take() {
            (self.snapshot, self.history, self.trends) = (live.snapshot, live.history, live.trends);
            self.steady.hurry();
            self.show_data(self.needs());
        }
    }

    fn on_data(&mut self, fresh: Needs) {
        // While paused the graphs go on unseen, so that no time is missing from them afterwards.
        let (snapshot, history, trends) = match &mut self.latest {
            Some(live) => (&live.snapshot, &mut live.history, &mut live.trends),
            None => (&self.snapshot, &mut self.history, &mut self.trends),
        };
        // The first reading has no rates yet and would draw a false zero.
        if self.ready {
            add_reading(history, snapshot, fresh);
        }
        self.ready = true;
        if fresh.processes {
            add_trends(trends, snapshot);
        }
        if self.paused() {
            self.complete_palette(fresh);
            self.on_time();
        } else {
            self.show_data(fresh);
        }
    }

    /// Brings what is on screen up to the reading.
    fn show_data(&mut self, fresh: Needs) {
        (self.down_rate, self.up_rate) = rates(&self.snapshot);
        self.past.now = self.snapshot.time;

        // The largest list by far, so it is not worked out again while it stays the same.
        let mut is_same = false;
        if fresh.processes {
            let time = self.snapshot.time;
            is_same =
                !self.steady.add(time, &self.snapshot.processes) && PACED.contains(&self.screen);
            self.check_details();
            if let Some(Overlay::Confirm(
                Confirm::End { target, gone, .. } | Confirm::Priority { target, gone, .. },
            )) = &mut self.overlay
            {
                let wanted = key(target.pid, target.started);
                let processes = &self.snapshot.processes;
                *gone = !processes.iter().any(|process| process.key() == wanted);
            }
        }
        self.complete_palette(fresh);
        if let Some(Overlay::Form(form)) = &mut self.overlay {
            form.refresh(&self.snapshot);
        }
        self.on_time();
        if !is_same {
            self.update_rows();
        }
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
            let process = &details.process;
            self.jobs.push(Job::Look(process.pid, process.started));
        }
        if self.screen == Screen::Logs
            && let Some(query) = self.logs.ask(now)
        {
            self.jobs.push(Job::Logs(query));
        }
        let newest = self.newest_time();
        let over = |notice: &(i64, String, bool)| newest - notice.0 > NOTICE;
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
        self.telemetry.forget();
        self.alerts.events.forget();
        self.alerts.rules.forget();
        self.alerts.receivers.forget();
        if !take(&mut self.alerts.changes).is_empty() {
            let text = "The agent went away. Look in the list whether it was done";
            match &mut self.overlay {
                Some(Overlay::Form(form)) if form.saving.is_some() => {
                    form.saving = None;
                    form.problem = Some(format!("{text}, or save again."));
                }
                _ => self.notify(text, true),
            }
        }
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
            Reply::Receivers(receivers) => {
                if let Some(Overlay::Form(form)) = &mut self.overlay {
                    form.know(&receivers);
                }
                self.alerts.receivers.settle(id, Ok(receivers));
            }
            Reply::Status(status) => {
                self.host.clone_from(&status.host_name);
                self.status.settle(id, Ok(*status));
            }
            Reply::Telemetry(telemetry) => {
                if let Some(Overlay::Confirm(Confirm::Telemetry(state))) = &mut self.overlay {
                    state.clone_from(&telemetry);
                }
                self.telemetry.settle(id, Ok(telemetry));
            }
            Reply::Failed(problem) => self.on_problem(id, &problem),
            Reply::Denied => self.on_problem(id, "The agent does not permit this"),
            Reply::Alerts(alerts) => self.on_alerts(alerts),
            Reply::Done => _ = self.on_change(id, Ok(())),
            // Nothing here asks for these.
            Reply::PairingOptions(_)
            | Reply::Pairing(_)
            | Reply::Devices(_)
            | Reply::ProcessDetails(_)
            | Reply::Logs(_)
            | Reply::UsageOver(_)
            | Reply::Runs(_)
            | Reply::LogActivity(_)
            | Reply::Names(_)
            | Reply::Recording(_)
            | Reply::Why(_)
            | Reply::WhyAt(_)
            | Reply::TelemetryReport(_) => {}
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
        if self.on_change(id, Err(problem)) {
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
            || self.alerts.receivers.settle(id, Err(problem()))
            || self.status.settle(id, Err(problem()))
            || self.telemetry.settle(id, Err(problem()));
    }

    /// Returns whether the answer was for a change.
    fn on_change(&mut self, id: u32, result: Result<(), &str>) -> bool {
        let changes = &mut self.alerts.changes;
        let Some(place) = changes.iter().position(|change| change.id == id) else {
            return false;
        };
        let change = changes.remove(place);
        self.alerts.refresh();
        let form = match &mut self.overlay {
            Some(Overlay::Form(form)) if form.saving == Some(id) => Some(form),
            _ => None,
        };
        match (result, form) {
            (Ok(()), form) => {
                if let Some(form) = form {
                    let name = hash(form.name());
                    let table = if form.is_rule() {
                        &mut self.alerts.rules_table
                    } else {
                        &mut self.alerts.receivers_table
                    };
                    table.reveal(name);
                    self.overlay = self.later.take();
                }
                self.notify(change.done, false);
            }
            (Err(problem), Some(form)) => {
                form.saving = None;
                form.problem = Some(problem.to_owned());
            }
            (Err(problem), None) => {
                self.notice = None;
                self.message(
                    "That did not work",
                    format!("{}\n\n{problem}", change.failed),
                );
            }
        }
        true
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
            Done::Acted(what, Ok(())) => {
                self.steady.hurry();
                self.notify(what, false);
            }
            Done::Acted(what, Err(problem)) => {
                self.message("That did not work", format!("{what}\n\n{problem}"));
            }
        }
    }

    /// Puts what was recorded before the first live reading in front of it, one per second.
    fn fill_history(&mut self, series: &[Series]) {
        // While paused it belongs to the graph that goes on unseen, or it would be lost.
        let history = match &mut self.latest {
            Some(live) => &mut live.history,
            None => &mut self.history,
        };
        let first = history
            .front()
            .map_or(self.snapshot.time, |first| first.time);
        let range = TimeRange {
            from: first - HISTORY as i64 * 1000,
            to: first,
        };
        let [cpu, memory, down, up] =
            RECENT.map(|metric| past::bars(series, metric, range, HISTORY));
        // Nothing can have been recorded yet at the end, so it takes the value before.
        let mut last = None;
        let mut before = Vec::new();
        let network = down.into_iter().zip(up);
        for (second, ((cpu, memory), (down, up))) in
            cpu.into_iter().zip(memory).zip(network).enumerate()
        {
            if let Some(cpu) = cpu {
                last = Some(Reading {
                    time: 0,
                    cpu: cpu.average,
                    memory: memory.map_or(0.0, |memory| memory.average),
                    down: down.map_or(0.0, |down| down.average),
                    up: up.map_or(0.0, |up| up.average),
                    ..Reading::default()
                });
            }
            let time = range.from + second as i64 * 1000;
            before.extend(last.clone().map(|last| Reading { time, ..last }));
        }
        for reading in before.into_iter().rev() {
            if history.len() < HISTORY {
                history.push_front(reading);
            }
        }
    }

    /// Asks the agent for what the screen needs. Call it after everything that changes the state.
    pub fn ask(&mut self) {
        if !self.has_agent() {
            self.used.clear();
            return;
        }
        self.status.ask(Request::Status, &mut self.outbox);
        self.past.oldest = self.status.answer.as_ref().and_then(|status| status.oldest);
        self.ask_about_telemetry();
        let wanted = self.recent.answer.is_none() && self.recent.problem.is_none();
        if wanted && !self.recent.is_waiting() && self.ready {
            let to = self.snapshot.time;
            let query = HistoryQuery {
                range: TimeRange {
                    from: to - HISTORY as i64 * 1000,
                    to,
                },
                points: HISTORY as u32,
                metrics: RECENT.to_vec(),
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
            Screen::Alerts | Screen::Rules | Screen::Receivers if self.ready => {
                let receivers = &mut self.alerts.receivers;
                receivers.ask(Request::Receivers, &mut self.outbox);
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

    /// An agent of another version may not know these requests, and hangs up then.
    fn ask_about_telemetry(&mut self) {
        let status = self.status.answer.as_ref();
        if status.is_none_or(|status| status.version != env!("CARGO_PKG_VERSION")) {
            return;
        }
        let place = self.place();
        if self.last_place.replace(place) != Some(place) {
            self.used
                .push(format!("page {}", place.title().to_lowercase()));
        }
        if !self.used.is_empty() {
            let what = take(&mut self.used);
            self.outbox.call(Request::Used { what });
        }

        match &self.telemetry.answer {
            // Right after its first start, the agent does not know the country yet.
            Some(state) if !state.chosen && state.asks.is_none() => {
                if self.snapshot.time - self.telemetry_at > ASK_AGAIN {
                    self.telemetry.refresh();
                }
            }
            Some(state)
                if !(state.chosen || self.has_asked || self.filtering)
                    && self.overlay.is_none() =>
            {
                self.has_asked = true;
                let seen = self.telemetry_seen(state);
                if !seen.is_some_and(|file| file.exists()) {
                    let confirm = Confirm::Telemetry(state.clone());
                    self.overlay = Some(Overlay::Confirm(confirm));
                    self.asked_at = Some(Instant::now());
                }
            }
            _ => {}
        }
        self.telemetry.ask(Request::Telemetry, &mut self.outbox);
        if self.telemetry.is_waiting() {
            self.telemetry_at = self.snapshot.time;
        }
    }

    /// There once somebody has closed the notice that usage data is sent, or the question whether
    /// it may be. Two files, because after the question nothing is sent, and the notice still has
    /// to come when that changes.
    fn telemetry_seen(&self, state: &Telemetry) -> Option<PathBuf> {
        let views = self.views_file.as_ref()?;
        Some(views.with_file_name(if state.asks == Some(false) {
            "usage-data-seen"
        } else {
            "usage-data-asked"
        }))
    }

    /// However it is closed, also with the whole program: it comes only once. That is no decision, so
    /// `pocketop telemetry` still says that there is none.
    fn remember_telemetry(&self) {
        // Nobody can have read it yet.
        if self.asked_at.is_some_and(|at| at.elapsed() < TIME_TO_SEE) {
            return;
        }
        let Some(Overlay::Confirm(Confirm::Telemetry(state))) = &self.overlay else {
            return;
        };
        if let Some(file) = self.telemetry_seen(state).filter(|_| !state.chosen) {
            // Without it, it only comes again.
            let _ = fs::create_dir_all(file.parent().unwrap_or(&file));
            let _ = fs::write(file, "");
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
            Event::Paste(text) => self.on_paste(&text),
            _ => false,
        }
    }

    /// Outside of a text it does nothing, instead of being taken for keys.
    fn on_paste(&mut self, text: &str) -> bool {
        if let Some(Overlay::Form(form)) = &mut self.overlay {
            form.paste(text, &self.snapshot);
            return true;
        }
        let is_text = match &self.overlay {
            None => self.filtering,
            Some(overlay) => matches!(overlay, Overlay::Palette(_) | Overlay::Name(_)),
        };
        // Nobody searches for more than this, and every letter is a search.
        let typed = text.chars().filter(|char| !char.is_control()).take(200);
        for char in typed.filter(|_| is_text) {
            self.on_key(KeyEvent::from(KeyCode::Char(char)));
        }
        is_text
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
            // In at the place of the mouse, and out again.
            MouseEventKind::Down(button) if on_plot => {
                let moment = self.past.time_at(mouse.column);
                let by = if button == MouseButton::Right { 1 } else { -1 };
                self.past.zoom(by, Some(moment));
                true
            }
            MouseEventKind::ScrollLeft if on_plot => self.act(Action::Pan(-1)),
            MouseEventKind::ScrollRight if on_plot => self.act(Action::Pan(1)),
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let down = mouse.kind == MouseEventKind::ScrollDown;
                let mut targets = self.targets.iter();
                let on_spans = targets.any(|(area, action)| {
                    matches!(action, Action::Span(_)) && area.contains(position)
                });
                // Many terminals keep one of these for themselves, so both do it.
                let zooms = KeyModifiers::CONTROL | KeyModifiers::ALT;
                if on_plot && mouse.modifiers.intersects(zooms) {
                    let moment = self.past.time_at(mouse.column);
                    self.past.zoom(if down { -1 } else { 1 }, Some(moment));
                    return true;
                }
                if on_spans && self.overlay.is_none() {
                    return self.act(Action::Zoom(if down { -1 } else { 1 }));
                }
                if on_plot {
                    // Up goes back, like in a log. A wide window has more columns to go through.
                    let step = (self.past.plot.width / 60).max(1) as isize;
                    return self.act(Action::Step(if down { step } else { -step }));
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
        if let Some(Overlay::Form(form)) = &mut self.overlay {
            if let Some(action) = form.on_key(event, &self.snapshot) {
                self.act(action);
            }
            return true;
        }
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
            Some(Overlay::Confirm(Confirm::Telemetry(state))) => {
                // Whoever was typing has not read it yet.
                if self.asked_at.is_some_and(|at| at.elapsed() < TIME_TO_SEE) {
                    return false;
                }
                let mut choices = telemetry_choices(state).into_iter();
                let choice = choices.find(|(key, ..)| {
                    matches!(event.code, KeyCode::Char(typed) if key.starts_with(typed))
                });
                let Some((.., action)) = choice else {
                    return false;
                };
                return self.act(action);
            }
            Some(Overlay::Confirm(confirm)) => {
                // Something that the arrows choose, which `Enter` confirms.
                let chosen = matches!(
                    confirm,
                    Confirm::End {
                        signal: Some(_),
                        ..
                    } | Confirm::Priority { .. }
                );
                match event.code {
                    KeyCode::Char('y') => return self.act(Action::Confirm(false)),
                    // Only what the dialog then offers: a chosen signal is not a forced end.
                    KeyCode::Char('f') if !chosen => return self.act(Action::Confirm(true)),
                    KeyCode::Enter if chosen => return self.act(Action::Confirm(false)),
                    KeyCode::Left => return self.act(Action::Adjust(-1)),
                    KeyCode::Right => return self.act(Action::Adjust(1)),
                    KeyCode::Char('n' | 'q') => return self.act(Action::Close),
                    _ => return false,
                }
            }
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
            Screen::Overview if self.layout.has(Panel::Processes) => Some(&mut self.programs.table),
            Screen::Overview | Screen::Details | Screen::Rules | Screen::Receivers => None,
        }
    }

    pub fn act(&mut self, action: Action) -> bool {
        let used = match action {
            Action::Palette => Some("action palette"),
            Action::Filter => Some("action filter"),
            Action::Theme(_) => Some("action theme"),
            Action::SaveView => Some("action view"),
            _ => None,
        };
        self.used.extend(used.map(String::from));
        match action {
            Action::Quit => {
                self.remember_telemetry();
                self.quit = true;
            }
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
                // What was chosen can have arrived since the pause.
                self.resume();
                self.show(screen);
                if let Some(table) = self.table() {
                    table.reveal(key);
                }
            }

            Action::Scroll(by) => match (&mut self.overlay, &mut self.details) {
                (Some(Overlay::Palette(palette)), _) => palette.move_by(by.signum()),
                (Some(Overlay::Help(offset)), _) => *offset = offset.saturating_add_signed(by),
                (Some(Overlay::Form(form)), _) if by != 0 => form.scroll(by.signum()),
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
            Action::ToggleTree if self.screen == Screen::Overview => {
                let kind = match self.programs.kind {
                    Kind::Tree => Kind::Programs,
                    _ => Kind::Tree,
                };
                self.programs.show(kind);
                self.update_rows();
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

            Action::Pause if self.paused() => self.resume(),
            Action::Pause if self.ready => {
                self.latest = Some(Box::new(Live {
                    snapshot: self.snapshot.clone(),
                    history: self.history.clone(),
                    trends: self.trends.clone(),
                }));
            }
            Action::Pause => return false,
            Action::Pace(seconds) => {
                self.steady.set_pace(seconds);
                self.say_pace();
            }
            Action::ChangePace(by) => {
                self.steady.change_pace(by);
                self.say_pace();
            }
            Action::End => self.ask_to_end(),
            Action::Priority => self.ask_priority(),
            Action::Adjust(by) => return self.adjust(by),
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
                    Some(Some(service)) => self.open_logs(Some(service.into())),
                    Some(None) => self.notify("This process belongs to no service", false),
                    None => return false,
                }
            }
            Action::ItsHistory => {
                let Some(details) = &self.details else {
                    return false;
                };
                self.past.moment_table.filter = details.process.name.to_string();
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
                let (pane, count) = match self.screen {
                    Screen::Alerts => {
                        let mut panes = ALERT_PANES.iter();
                        let pane = panes.position(|(_, pane)| *pane == self.alerts.pane);
                        (pane, ALERT_PANES.len())
                    }
                    Screen::Overview => {
                        let mut kinds = KINDS.iter();
                        let kind = kinds.position(|(_, kind)| *kind == self.programs.kind);
                        (kind, KINDS.len())
                    }
                    _ => {
                        let mut panes = PANES.iter();
                        let pane = panes.position(|(_, pane)| *pane == self.past.pane);
                        (pane, PANES.len())
                    }
                };
                self.set_pane(pane.map_or(0, |pane| (pane + 1) % count));
            }

            Action::NewRule => {
                self.show_alerts(AlertPane::Rules);
                self.open_rule(None);
            }
            Action::NewReceiver => {
                self.show_alerts(AlertPane::Receivers);
                self.open_receiver(None);
            }
            Action::Switch => self.switch_rule(),
            Action::Remove => self.ask_to_remove(),
            Action::Test => self.test_receiver(),
            Action::Field(place) => {
                if let Some(Overlay::Form(form)) = &mut self.overlay
                    && place != form.focus
                {
                    form.go(place, &self.snapshot);
                }
            }
            Action::Mark(place, choice) => {
                if let Some(Overlay::Form(form)) = &mut self.overlay {
                    form.mark(place, choice, &self.snapshot);
                }
            }
            Action::Save => self.save(),

            Action::Palette => self.open_palette(""),
            Action::Choose(place) => {
                if let Some(Overlay::Form(form)) = &mut self.overlay {
                    form.choose(place, &self.snapshot);
                    return true;
                }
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
            Action::UsageData => match &self.telemetry.answer {
                Some(state) => {
                    let confirm = Confirm::Telemetry(state.clone());
                    self.overlay = Some(Overlay::Confirm(confirm));
                    // A phone can have changed it.
                    self.telemetry.refresh();
                }
                None => {
                    let text = "Only the agent sends something, and there is none of this version.";
                    self.message("Usage data", text.into());
                }
            },
            Action::SetTelemetry { usage, crashes } => {
                self.overlay = None;
                let done = match (usage, crashes) {
                    (Some(true), Some(true)) => "Thank you. Usage data and crash reports are on",
                    (Some(true), _) => "Thank you. Usage data is on",
                    (_, Some(true)) => "Crash reports are on",
                    _ => "Nothing is sent",
                };
                let request = Request::SetTelemetry { usage, crashes };
                let failed = "Could not change it".into();
                self.change(request, done.into(), failed);
                self.telemetry.refresh();
            }
            Action::Close => match &mut self.overlay {
                // Asks first, or goes back to the form after that.
                Some(Overlay::Form(form)) if form.leaving || form.is_changed() => {
                    form.leaving = !form.leaving;
                }
                _ => {
                    self.remember_telemetry();
                    self.overlay = self.later.take();
                }
            },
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
        // Another screen can need what a paused display does not have.
        if screen != self.screen {
            self.resume();
        }
        self.screen = screen;
        self.details = None;
        self.filtering = false;
        // A phone can have changed them since.
        self.alerts.refresh();
        self.on_time();
        self.update_rows();
    }

    fn say_pace(&mut self) {
        let text = match self.steady.pace {
            1 => "The list changes every second".into(),
            pace => format!("The list changes every {pace} seconds, and shows the average"),
        };
        self.notify(text, false);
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
            Screen::Processes => self.processes.update(&self.steady.processes, now),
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
                let receivers = alerts.receivers.answer.as_deref().unwrap_or_default();
                alerts.receivers_table.update(receivers, now);
            }
            Screen::Logs => self.logs.update_rows(),
            Screen::Overview => {
                let cores = snapshot.cpu.as_ref().map_or(1, |cpu| cpu.cores.len());
                self.programs.update(&self.steady.processes, cores, now);
            }
            Screen::Details | Screen::Rules | Screen::Receivers => {}
        }
    }

    fn selected_process(&self) -> Option<&Process> {
        match self.screen {
            Screen::Overview => {
                let key = self.programs.selected()?.process_key()?;
                let mut processes = self.steady.processes.iter();
                processes.find(|process| process.key() == key)
            }
            Screen::Processes => self.steady.processes.get(self.processes.selected_item()?),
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
            Screen::Overview if self.programs.toggle() => self.update_rows(),
            Screen::Overview | Screen::Processes => {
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
                    name: port.process.clone().unwrap_or_default().into(),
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
                    AlertPane::Rules => {
                        let rule = self.selected_rule().cloned();
                        let found = rule.is_some();
                        if found {
                            self.open_rule(rule);
                        }
                        return found;
                    }
                    AlertPane::Receivers => {
                        let receiver = self.selected_receiver().cloned();
                        let found = receiver.is_some();
                        if found {
                            self.open_receiver(receiver);
                        }
                        return found;
                    }
                };
                let Some(time) = time else { return false };
                self.act(Action::GoBack(time, None));
            }
            _ => return false,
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
        // First, or a paused list would judge whether the process still runs.
        self.resume();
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
        if [Screen::Overview, Screen::Processes].contains(&self.screen) {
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
            Screen::Overview => self.programs.show(KINDS[pane].1),
            _ => self.past.pane = PANES[pane].1,
        }
        self.filtering = false;
        self.update_rows();
    }

    // ---- Rules and receivers ----

    fn show_alerts(&mut self, pane: AlertPane) {
        self.alerts.pane = pane;
        self.show(Screen::Alerts);
    }

    fn selected_rule(&self) -> Option<&AlertRule> {
        let index = self.alerts.rules_table.selected_item()?;
        Some(&self.alerts.rules.answer.as_ref()?.get(index)?.rule)
    }

    fn selected_receiver(&self) -> Option<&ReceiverInfo> {
        let index = self.alerts.receivers_table.selected_item()?;
        self.alerts.receivers.answer.as_ref()?.get(index)
    }

    /// Says so when there is none.
    fn agent_is_there(&mut self) -> bool {
        if !self.has_agent() {
            self.notify("Alerts need the agent", true);
        }
        self.has_agent()
    }

    fn open_rule(&mut self, rule: Option<AlertRule>) {
        if self.agent_is_there() {
            let receivers = self.alerts.receivers.answer.as_deref().unwrap_or_default();
            let form = Form::rule(rule, receivers, &self.snapshot);
            self.overlay = Some(Overlay::Form(Box::new(form)));
        }
    }

    fn open_receiver(&mut self, replaced: Option<ReceiverInfo>) {
        if replaced.as_ref().is_some_and(|receiver| receiver.in_file) {
            self.explain_file("This receiver");
        } else if self.agent_is_there() {
            let form = Form::receiver(replaced.as_ref(), &self.snapshot);
            self.overlay = Some(Overlay::Form(Box::new(form)));
        }
    }

    fn explain_file(&mut self, what: &str) {
        let path = pocketop_config::path();
        let text = format!(
            "{what} is in {}, and can only be changed there.",
            path.display()
        );
        self.message("From the config file", text);
    }

    fn switch_rule(&mut self) {
        let Some(rule) = self.selected_rule() else {
            self.notify("Select a rule first", true);
            return;
        };
        if rule.source == RuleSource::File {
            return self.explain_file("This rule");
        }
        let (name, on) = (rule.settings.name.clone(), !rule.on);
        let state = if on { "on" } else { "off" };
        let done = format!("Switched {state}: {name}");
        let failed = format!("Could not switch {state}: {name}");
        self.change(Request::SwitchRule { name, on }, done, failed);
    }

    fn ask_to_remove(&mut self) {
        let receiver = self.selected_receiver().cloned();
        let confirm = match (self.alerts.pane, self.selected_rule(), receiver) {
            (AlertPane::Rules, Some(rule), _) => match rule.source {
                RuleSource::File => return self.explain_file("This rule"),
                RuleSource::Preset => {
                    let text = "This rule comes with Pocketop, so it can only be switched off. \
                                Space does that.";
                    self.message("It cannot be removed", text.into());
                    return;
                }
                source => Confirm::RemoveRule {
                    name: rule.settings.name.clone(),
                    is_changed: source == RuleSource::Changed,
                },
            },
            (AlertPane::Receivers, _, Some(receiver)) if receiver.in_file => {
                return self.explain_file("This receiver");
            }
            (AlertPane::Receivers, _, Some(receiver)) => Confirm::RemoveReceiver(receiver.name),
            _ => {
                self.notify("Select one in the list first", true);
                return;
            }
        };
        self.overlay = Some(Overlay::Confirm(confirm));
    }

    fn test_receiver(&mut self) {
        let Some(receiver) = self.selected_receiver() else {
            self.notify("Select a receiver first", true);
            return;
        };
        let name = receiver.name.clone();
        let done = format!("Sent a test message to {name}");
        let failed = format!("Could not send a test message to {name}");
        self.notify(format!("Sending a test message to {name}…"), false);
        self.change(Request::TestReceiver { name }, done, failed);
    }

    fn save(&mut self) {
        let has_agent = self.has_agent();
        let Some(Overlay::Form(form)) = &mut self.overlay else {
            return;
        };
        if form.saving.is_some() || form.is_read_only() {
            return;
        }
        if form.is_untouched_rule() {
            self.overlay = self.later.take();
            return;
        }
        let Some(request) = form.request(&self.snapshot) else {
            return;
        };
        if !has_agent {
            form.problem = Some("The agent is not there. Save again when it is back.".into());
            return;
        }
        let name = form.name().to_owned();
        let (done, failed) = (format!("Saved {name}"), format!("Could not save {name}"));
        let id = self.change(request, done, failed);
        if let Some(Overlay::Form(form)) = &mut self.overlay {
            form.saving = id;
        }
    }

    /// Asks the agent for a change and returns its number.
    fn change(&mut self, request: Request, done: String, failed: String) -> Option<u32> {
        if !self.agent_is_there() {
            return None;
        }
        let id = self.outbox.call(request);
        self.alerts.changes.push(Change { id, done, failed });
        Some(id)
    }

    /// The process that a dialog can be about: the one in the details, or the selected one.
    fn target(&mut self) -> Option<Target> {
        let process = match &self.details {
            // Of a process from the past, first make sure that it still runs.
            Some(details) if details.alive == Some(true) => Some(&details.process),
            Some(_) => None,
            None => self.selected_process(),
        };
        let Some(process) = process else {
            let several = self.screen == Screen::Overview && self.programs.selected().is_some();
            let text = if self.details.is_some() {
                "This process has ended"
            } else if several {
                "This program has several processes. Enter shows them, then select one"
            } else {
                "Select a process first"
            };
            self.notify(text, true);
            return None;
        };
        Some(Target {
            pid: process.pid,
            started: process.started,
            name: process.name.to_string(),
        })
    }

    fn ask_to_end(&mut self) {
        let Some(target) = self.target() else {
            return;
        };
        let (gone, signal) = (false, None);
        self.overlay = Some(Overlay::Confirm(Confirm::End {
            target,
            gone,
            signal,
        }));
    }

    fn ask_priority(&mut self) {
        let Some(target) = self.target() else {
            return;
        };
        // A process that is gone by now says so when the change is tried.
        let now = actions::priority(target.pid).unwrap_or(0);
        let (gone, nice) = (false, now);
        self.overlay = Some(Overlay::Confirm(Confirm::Priority {
            target,
            gone,
            now,
            nice,
        }));
    }

    /// Goes through the signals, with the usual two choices before the first and after the last,
    /// or through the nice values, which stop at both ends.
    fn adjust(&mut self, by: isize) -> bool {
        if let Some(Overlay::Confirm(Confirm::Priority {
            nice, gone: false, ..
        })) = &mut self.overlay
        {
            *nice = (*nice + by as i32).clamp(-20, 19);
            return true;
        }
        let Some(Overlay::Confirm(Confirm::End {
            signal,
            gone: false,
            ..
        })) = &mut self.overlay
        else {
            return false;
        };
        if !cfg!(unix) {
            return false;
        }
        let choices = Signal::ALL.len() as isize + 1;
        let now = signal.and_then(|signal| Signal::ALL.iter().position(|one| *one == signal));
        let now = now.map_or(0, |place| place as isize + 1);
        let next = (now + by).rem_euclid(choices) as usize;
        *signal = next.checked_sub(1).map(|place| Signal::ALL[place]);
        true
    }

    fn confirm(&mut self, force: bool) {
        match self.overlay.take() {
            Some(Overlay::Confirm(Confirm::End {
                target,
                gone: false,
                signal,
            })) => match signal {
                Some(signal) => self.jobs.push(Job::Signal { target, signal }),
                None => {
                    self.used.push("action end".into());
                    self.jobs.push(Job::End { target, force });
                }
            },
            Some(Overlay::Confirm(Confirm::Priority {
                target,
                gone: false,
                nice,
                ..
            })) if !force => self.jobs.push(Job::Priority { target, nice }),
            Some(Overlay::Confirm(Confirm::Restart(name))) if !force => {
                self.used.push("action restart".into());
                self.notify(format!("Restarting {name}…"), false);
                self.jobs.push(Job::Restart(name));
            }
            Some(Overlay::Confirm(Confirm::RemoveRule { name, is_changed })) if !force => {
                let done = if is_changed {
                    format!("{name} is as it was at first")
                } else {
                    format!("Removed {name}")
                };
                let failed = format!("Could not remove {name}");
                self.change(Request::RemoveRule { name }, done, failed);
            }
            Some(Overlay::Confirm(Confirm::RemoveReceiver(name))) if !force => {
                let done = format!("Removed {name}");
                let failed = format!("Could not remove {name}");
                self.change(Request::RemoveReceiver { name }, done, failed);
            }
            Some(Overlay::Form(form)) if form.leaving => self.overlay = self.later.take(),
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
        // The newest lists also while paused: this is a search, not what is on screen.
        let latest = self.latest.as_ref();
        let newest = latest.map_or(&self.snapshot, |live| &live.snapshot);
        for process in &newest.processes {
            let text = format!("{} {}", process.name, process.pid);
            let action = Action::Reveal(Screen::Processes, process.key());
            items.push(item("Process", text, action));
        }
        for service in &newest.services {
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
        // The overview has other views of its own, and is saved as a tab only.
        let table = self.table().filter(|_| screen != Screen::Overview);
        let view = View::new(name, screen, table.map(|table| &*table));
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
        if screen != Screen::Overview {
            self.change_table(|table| view.apply(table));
        }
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
        let mut app = App::new("host".into(), Ui::default(), Depth::Full);
        // Most tests are about what a reading changes at once.
        app.steady.set_pace(1);
        app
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
                name: format!("process {pid}").into(),
                command: format!("process {pid}").into(),
                cpu: 100.0 - index as f32,
                started: 7,
                ..Process::default()
            })
            .collect();
        let snapshot = Snapshot {
            time: app.newest_time() + 1000,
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
        assert!(app.needs().disks && app.needs().processes);
        assert!(app.needs().fans, "shown below the temperatures");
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
        let layout =
            "[ui.overview]\ntop = []\nrow = []\nbottom = []\nleft = [\"processes\"]\nright = []";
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
    fn the_list_changes_less_often_than_the_graphs() {
        let mut app = app(&[1]);
        update(&mut app, &[1]);
        press(&mut app, KeyCode::Char('+'));
        press(&mut app, KeyCode::Char('+'));
        assert_eq!(app.steady.pace, 3);
        let mut seen = Vec::new();
        for pids in [&[1, 2][..], &[1, 2, 3], &[1], &[1, 2, 3, 4]] {
            update(&mut app, pids);
            seen.push(app.processes.rows.len());
        }
        assert_eq!(seen, [2, 2, 2, 4], "the first one at once");
        assert_eq!(app.history.len(), 5, "one for every reading");
        press(&mut app, KeyCode::Char('-'));
        assert_eq!(app.steady.pace, 2);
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
    fn the_graphs_of_a_card_have_a_gap_while_nobody_reads_it() {
        let mut app = new();
        for tab in ['1', '1', '4'] {
            press(&mut app, KeyCode::Char(tab));
            app.on_snapshot(app.needs(), demo::snapshot(NOW));
        }
        assert!(!app.snapshot.gpus.is_empty(), "the old values stay");
        let last = &app.history[app.history.len() - 1];
        assert!(last.gpus.is_empty() && last.celsius.is_none());
        let before = &app.history[app.history.len() - 2];
        assert!(before.gpus[0].memory.is_some() && before.celsius.is_some());
        assert_eq!(before.cores.len(), 16);
    }

    #[test]
    fn a_paused_screen_keeps_what_it_has_until_it_goes_on() {
        let mut app = app(&[1, 2]);
        press(&mut app, KeyCode::Char('z'));
        update(&mut app, &[3]);
        update(&mut app, &[3, 4]);
        assert_eq!(app.snapshot.processes.len(), 2);
        assert_eq!(app.snapshot.processes[0].pid, 1);
        press(&mut app, KeyCode::Char('z'));
        assert_eq!(app.snapshot.processes[0].pid, 3, "the newest, not the next");
        assert!(!app.paused());

        // Another screen can need more than was paused.
        press(&mut app, KeyCode::Char('z'));
        press(&mut app, KeyCode::Char('2'));
        assert!(app.paused(), "the same screen again");
        press(&mut app, KeyCode::Char('1'));
        assert!(!app.paused());
    }

    #[cfg(unix)]
    #[test]
    fn a_chosen_signal_is_sent_and_nothing_else() {
        let mut app = app(&[1]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('x'));
        // Before the first signal and after the last one is the usual dialog.
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Enter);
        assert!(app.jobs.is_empty(), "no signal is chosen");
        for _ in 0..3 {
            press(&mut app, KeyCode::Right);
        }
        press(&mut app, KeyCode::Char('f'));
        assert!(app.jobs.is_empty(), "a forced end is not offered here");
        press(&mut app, KeyCode::Char('y'));
        let target = Target {
            pid: 1,
            started: 7,
            name: "process 1".into(),
        };
        let signal = Signal::Stop;
        assert_eq!(app.jobs, [Job::Signal { target, signal }]);
    }

    #[cfg(unix)]
    #[test]
    fn a_chosen_priority_is_set_and_nothing_else() {
        // No system gives out this PID, so there is no priority to read.
        let pid = u32::MAX / 2;
        let mut app = app(&[pid]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('n'));
        for _ in 0..3 {
            press(&mut app, KeyCode::Right);
        }
        press(&mut app, KeyCode::Char('f'));
        assert!(app.jobs.is_empty(), "there is nothing to force");
        press(&mut app, KeyCode::Enter);
        let target = Target {
            pid,
            started: 7,
            name: format!("process {pid}"),
        };
        assert_eq!(app.jobs, [Job::Priority { target, nice: 3 }]);

        press(&mut app, KeyCode::Char('n'));
        for _ in 0..50 {
            press(&mut app, KeyCode::Left);
        }
        update(&mut app, &[]);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.jobs.len(), 1, "it has ended");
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
    fn details_opened_from_a_paused_list_are_of_now() {
        let mut app = app(&[1, 2]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('z'));
        update(&mut app, &[2]);
        press(&mut app, KeyCode::Enter);
        assert!(!app.paused());
        assert_eq!(app.details.as_ref().unwrap().alive, Some(false));
        assert_eq!(app.jobs, []);
    }

    #[test]
    fn a_trend_has_the_last_readings_and_little_else() {
        let mut trend = Trend::default();
        let values = |trend: &Trend, count| -> Vec<Option<Use>> {
            let newest = trend.newest(count).collect::<Vec<_>>();
            assert_eq!(newest.len(), count);
            newest
        };
        trend.add([1.0, 5.0, 0.0, 0.0]);
        trend.add([1.0, 5.0, 0.0, 0.0]);
        trend.add([2.0, 5.0, 0.0, 0.0]);
        let [zero, one, two] = [0.0, 1.0, 2.0].map(|cpu| Some([cpu, 5.0, 0.0, 0.0]));
        assert_eq!(values(&trend, 5), [None, None, one, one, two]);
        assert_eq!(values(&trend, 2), [one, two]);
        for _ in 0..TREND - 2 {
            trend.add([0.0, 5.0, 0.0, 0.0]);
        }
        assert_eq!(values(&trend, TREND + 1)[..4], [None, one, two, zero]);
        assert_eq!(trend.steps.len(), 3);
        trend.add([0.0, 5.0, 0.0, 0.0]);
        assert_eq!(values(&trend, TREND)[..2], [two, zero]);
        assert_eq!(trend.steps.len(), 2);
    }

    #[test]
    fn the_live_graphs_miss_nothing_of_a_pause() {
        let mut app = app(&[1]);
        update(&mut app, &[1]);
        let shown = app.history.len();
        press(&mut app, KeyCode::Char('z'));
        update(&mut app, &[1]);
        update(&mut app, &[1]);
        assert_eq!(app.history.len(), shown, "stands still");
        press(&mut app, KeyCode::Char('z'));
        let times: Vec<_> = app.history.iter().map(|reading| reading.time).collect();
        assert_eq!(times.len(), shown + 2);
        assert!(times.windows(2).all(|pair| pair[1] - pair[0] == 1000));
        assert_eq!(app.trends.values().next().unwrap().readings, 4);
    }

    #[test]
    fn details_belong_to_one_process() {
        let mut app = app(&[1, 2]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.jobs, [Job::Look(1, 7)]);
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
        assert_eq!(app.jobs, [Job::Look(2, 7)]);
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

        // Down on the timeline, and the wheel goes through the time.
        app.on_input(mouse(CLICK, 30, 5));
        let moment = app.past.cursor.unwrap();
        answer(&mut app);
        let range = app.past.moment.answer.as_ref().unwrap().range;
        assert!((range.from..range.to).contains(&moment));
        let span = app.past.span;
        app.on_input(mouse(MouseEventKind::ScrollUp, 30, 5));
        let before = app.past.cursor.unwrap();
        assert!(before < moment && app.past.span == span);
        app.on_input(mouse(MouseEventKind::ScrollDown, 30, 5));
        assert!(app.past.cursor.unwrap() > before);
        // The other buttons zoom, and so does the wheel on the choice of the range.
        app.on_input(mouse(MouseEventKind::Down(MouseButton::Right), 30, 5));
        assert!(app.past.span < span);
        app.on_input(mouse(MouseEventKind::Down(MouseButton::Middle), 30, 5));
        assert_eq!(app.past.span, span);
        app.targets = vec![(Rect::new(60, 0, 5, 1), Action::Span(0))];
        app.on_input(mouse(MouseEventKind::ScrollUp, 61, 0));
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

    /// A list of the alerts tab, with what the agent says about it.
    fn alerts(pane: AlertPane) -> App {
        let mut app = new();
        press(&mut app, KeyCode::Char('7'));
        with_agent(&mut app);
        app.show_alerts(pane);
        answer(&mut app);
        app
    }

    fn save(app: &mut App) {
        let key = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
        app.on_input(Event::Key(key));
    }

    /// The only question to the agent.
    #[track_caller]
    fn asked(app: &mut App) -> (u32, Request) {
        let mut asks = take(&mut app.outbox.asks);
        let Some(Ask::Call(id, request)) = asks.pop() else {
            panic!("nothing was asked");
        };
        assert_eq!(asks, []);
        (id, request)
    }

    fn form(app: &App) -> Option<&Form> {
        match &app.overlay {
            Some(Overlay::Form(form)) => Some(form),
            _ => None,
        }
    }

    fn select(app: &mut App, name: &str) {
        app.alerts.table().reveal(hash(name));
        app.update_rows();
    }

    #[test]
    fn a_rule_is_made_with_the_keys_and_stays_until_the_agent_has_it() {
        let mut app = alerts(AlertPane::Rules);
        press(&mut app, KeyCode::Char('a'));
        type_in(&mut app, "backup is full");
        press(&mut app, KeyCode::Tab);
        type_in(&mut app, "disk full");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Tab);
        type_in(&mut app, "5m");
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Tab);
        for _ in 0..2 {
            press(&mut app, KeyCode::Right);
        }
        press(&mut app, KeyCode::Char(' '));
        save(&mut app);
        let (id, request) = asked(&mut app);
        let Request::SetRule { before: None, rule } = request.clone() else {
            panic!("{request:?}");
        };
        assert_eq!(rule.name, "backup is full");
        assert_eq!(rule.when, "disk.used_percent > 90");
        assert_eq!(rule.lasting.as_deref(), Some("5m"));
        assert_eq!(rule.severity, Severity::Critical);
        assert_eq!(rule.notify, Some(vec!["ntfy-phone".into()]));

        type_in(&mut app, "x");
        save(&mut app);
        assert!(app.outbox.asks.is_empty(), "one at a time");
        app.on_reply(id, Reply::Failed("there are too many rules".into()));
        let open = form(&app).unwrap();
        assert_eq!(open.problem.as_deref(), Some("there are too many rules"));
        save(&mut app);
        let (id, again) = asked(&mut app);
        assert_eq!(again, request, "nothing was lost");
        app.on_reply(id, Reply::Done);
        assert!(app.overlay.is_none());
        assert_eq!(app.notice.as_ref().unwrap().1, "Saved backup is full");
        app.ask();
        let asks = take(&mut app.outbox.asks);
        for wanted in [Request::AlertRules, Request::Receivers] {
            let is_wanted = |ask: &Ask| matches!(ask, Ask::Call(_, asked) if *asked == wanted);
            assert!(asks.iter().any(is_wanted), "{wanted:?} again");
        }
    }

    #[test]
    fn a_preset_keeps_its_name_and_its_condition() {
        let mut app = alerts(AlertPane::Rules);
        select(&mut app, "disk full");
        press(&mut app, KeyCode::Enter);
        save(&mut app);
        assert!(app.overlay.is_none() && app.outbox.asks.is_empty(), "same");

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::BackTab);
        type_in(&mut app, "other");
        app.act(Action::Mark(3, 0));
        save(&mut app);
        let (_, request) = asked(&mut app);
        let Request::SetRule { before, rule } = request else {
            panic!("{request:?}");
        };
        assert_eq!(
            (before.as_deref(), &*rule.name),
            (Some("disk full"), "disk full")
        );
        assert_eq!(
            rule.when,
            "disk.used_percent > 97 and disk.free_bytes < 2GB"
        );
        assert_eq!(rule.severity, Severity::Info);
    }

    #[test]
    fn changes_are_not_thrown_away_without_asking() {
        let mut app = alerts(AlertPane::Rules);
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Esc);
        assert!(app.overlay.is_none(), "there was nothing in it");
        press(&mut app, KeyCode::Char('a'));
        app.on_input(Event::Paste("my rule\n".into()));
        // The answer of slow work must not take its place.
        app.on_done(Done::Acted("Restart".into(), Err("not permitted".into())));
        press(&mut app, KeyCode::Esc);
        assert!(form(&app).unwrap().leaving);
        type_in(&mut app, "x");
        press(&mut app, KeyCode::Esc);
        assert!(!form(&app).unwrap().leaving);
        assert_eq!(form(&app).unwrap().name(), "my rule");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('y'));
        assert!(matches!(app.overlay, Some(Overlay::Message { .. })));
        press(&mut app, KeyCode::Esc);
        assert!(app.overlay.is_none());

        app.on_input(Event::Paste("q".into()));
        assert!(!app.quit, "what is pasted is no key");
        press(&mut app, KeyCode::Char('/'));
        app.on_input(Event::Paste("disk\n".into()));
        assert_eq!(app.alerts.rules_table.filter, "disk");
        assert!(app.filtering);
    }

    #[test]
    fn a_form_outlives_the_agent() {
        let mut app = alerts(AlertPane::Receivers);
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Tab);
        type_in(&mut app, "team");
        press(&mut app, KeyCode::Tab);
        type_in(&mut app, "https://ntfy.sh/team");
        save(&mut app);
        asked(&mut app);
        app.on_source(Source::Here(None));
        assert!(
            form(&app)
                .unwrap()
                .problem
                .as_ref()
                .unwrap()
                .contains("went away")
        );
        save(&mut app);
        assert!(app.outbox.asks.is_empty());
        app.on_source(Source::Agent { silent: false });
        save(&mut app);
        let (_, request) = asked(&mut app);
        assert!(matches!(request, Request::SetReceiver { name, .. } if name == "team"));

        let mut app = new();
        press(&mut app, KeyCode::Char('7'));
        press(&mut app, KeyCode::Char('a'));
        assert!(app.overlay.is_none(), "there is nobody to ask");
        for key in [' ', 'x', 't'] {
            press(&mut app, KeyCode::Char(key));
        }
        assert!(app.overlay.is_none() && app.outbox.asks.is_empty());
    }

    #[test]
    fn rules_are_switched_and_removed() {
        let mut app = alerts(AlertPane::Rules);
        for (name, on) in [("service failed", false), ("swap in heavy use", true)] {
            select(&mut app, name);
            press(&mut app, KeyCode::Char(' '));
            let name = name.into();
            assert_eq!(asked(&mut app).1, Request::SwitchRule { name, on });
        }
        for (name, is_changed) in [("disk almost full", true), ("uplink is slow", false)] {
            select(&mut app, name);
            press(&mut app, KeyCode::Char('x'));
            assert!(app.outbox.asks.is_empty(), "it asks first");
            let name = name.to_owned();
            let confirm = Confirm::RemoveRule {
                name: name.clone(),
                is_changed,
            };
            assert!(matches!(&app.overlay, Some(Overlay::Confirm(shown)) if *shown == confirm));
            press(&mut app, KeyCode::Char('f'));
            press(&mut app, KeyCode::Char('y'));
            assert_eq!(asked(&mut app).1, Request::RemoveRule { name });
        }
        // Neither a preset nor a rule of the config file.
        for (name, keys) in [("service failed", "x"), ("nginx down", "x ")] {
            select(&mut app, name);
            for key in keys.chars() {
                press(&mut app, KeyCode::Char(key));
                assert!(matches!(app.overlay, Some(Overlay::Message { .. })));
                press(&mut app, KeyCode::Esc);
            }
        }
        assert!(app.outbox.asks.is_empty());
    }

    #[test]
    fn a_rule_of_the_config_file_can_only_be_read() {
        let mut app = alerts(AlertPane::Rules);
        select(&mut app, "nginx down");
        press(&mut app, KeyCode::Enter);
        for _ in 0..8 {
            type_in(&mut app, "x ");
            app.on_input(Event::Paste("x".into()));
            press(&mut app, KeyCode::Backspace);
            press(&mut app, KeyCode::Tab);
        }
        app.act(Action::Mark(3, 0));
        app.act(Action::Mark(5, 1));
        save(&mut app);
        app.act(Action::Save);
        assert!(form(&app).unwrap().is_read_only() && !form(&app).unwrap().is_changed());
        assert!(app.outbox.asks.is_empty());
        press(&mut app, KeyCode::Esc);
        assert!(app.overlay.is_none());
    }

    #[test]
    fn a_test_message_says_how_it_went() {
        let mut app = alerts(AlertPane::Receivers);
        select(&mut app, "ntfy-phone");
        press(&mut app, KeyCode::Char('t'));
        let (id, request) = asked(&mut app);
        let name = "ntfy-phone".into();
        assert_eq!(request, Request::TestReceiver { name });
        app.on_reply(id, Reply::Done);
        assert!(
            app.notice
                .as_ref()
                .unwrap()
                .1
                .contains("Sent a test message")
        );
        press(&mut app, KeyCode::Char('t'));
        let (id, _) = asked(&mut app);
        app.on_reply(id, Reply::Failed("wrong token".into()));
        assert!(matches!(
            &app.overlay,
            Some(Overlay::Message { text, .. }) if text.contains("wrong token")
        ));
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('x'));
        assert!(app.outbox.asks.is_empty());
        press(&mut app, KeyCode::Char('y'));
        let name = "ntfy-phone".into();
        assert_eq!(asked(&mut app).1, Request::RemoveReceiver { name });
        select(&mut app, "mail");
        press(&mut app, KeyCode::Enter);
        assert!(
            matches!(app.overlay, Some(Overlay::Message { .. })),
            "from the file"
        );
    }

    #[test]
    fn asks_once_before_anything_is_sent() {
        let status = |version: &str| {
            Reply::Status(Box::new(Status {
                version: version.into(),
                host_name: "forge".into(),
                system: "Arch Linux".into(),
                kernel: None,
                started: 0,
                cpu: 0.0,
                memory: 0,
                database_bytes: 0,
                oldest: None,
                clients: 1,
                address: None,
                addresses: Vec::new(),
                problems: Vec::new(),
                fingerprint: None,
                utc_offset: None,
                update: None,
            }))
        };
        let requests = |app: &mut App| -> Vec<(u32, Request)> {
            app.ask();
            let asks = app.outbox.asks.drain(..);
            asks.filter_map(|ask| match ask {
                Ask::Call(id, request) => Some((id, request)),
                Ask::Watch(_) => None,
            })
            .collect()
        };
        let number = |requests: &[(u32, Request)], wanted: &Request| {
            let found = requests.iter().find(|(_, request)| request == wanted);
            found.map(|(id, _)| *id)
        };
        for (version, is_same) in [("0.0.1", false), (env!("CARGO_PKG_VERSION"), true)] {
            let mut app = app(&[1]);
            app.on_source(Source::Agent { silent: false });
            let id = number(&requests(&mut app), &Request::Status).unwrap();
            app.on_reply(id, status(version));
            let asked = number(&requests(&mut app), &Request::Telemetry);
            assert_eq!(asked.is_some(), is_same, "an older agent would hang up");
            let Some(id) = asked else { continue };
            app.on_reply(
                id,
                Reply::Telemetry(Telemetry {
                    usage: false,
                    crashes: false,
                    chosen: false,
                    asks: Some(true),
                    in_file: Vec::new(),
                    last_sent: None,
                }),
            );
            requests(&mut app);
            let is_open =
                |app: &App| matches!(app.overlay, Some(Overlay::Confirm(Confirm::Telemetry(_))));
            assert!(is_open(&app));
            press(&mut app, KeyCode::Char('n'));
            assert!(is_open(&app), "nobody can have read it yet");
            app.asked_at = None;
            press(&mut app, KeyCode::Char('n'));
            let no = Request::SetTelemetry {
                usage: Some(false),
                crashes: Some(false),
            };
            assert!(number(&requests(&mut app), &no).is_some());
            requests(&mut app);
            assert!(!is_open(&app), "only once");
        }
    }

    #[test]
    fn closing_the_question_about_usage_data_is_enough() {
        let directory = std::env::temp_dir().join(format!("pocketop-asked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        let state = |asks: bool| Telemetry {
            usage: !asks,
            crashes: !asks,
            chosen: false,
            asks: Some(asks),
            in_file: Vec::new(),
            last_sent: None,
        };
        let open = |asks| {
            let mut app = app(&[1]);
            app.views_file = Some(directory.join("views.json"));
            app.on_source(Source::Agent { silent: false });
            let Reply::Status(mut status) = demo::answer(&Request::Status, 0) else {
                unreachable!();
            };
            status.version = env!("CARGO_PKG_VERSION").into();
            app.status.answer = Some(*status);
            app.telemetry.answer = Some(state(asks));
            app.ask();
            app
        };
        let is_open = |app: &App| app.overlay.is_some();
        let control_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        for (asks, key) in [(true, KeyEvent::from(KeyCode::Esc)), (false, control_c)] {
            let mut app = open(asks);
            assert!(is_open(&app), "the other one says nothing about this one");
            app.on_input(Event::Key(key));
            let mut app = open(asks);
            assert!(is_open(&app), "nobody can have read it yet");
            app.asked_at = None;
            app.on_input(Event::Key(key));
            assert!(
                app.outbox
                    .asks
                    .iter()
                    .all(|ask| { !matches!(ask, Ask::Call(_, Request::SetTelemetry { .. })) })
            );
            assert!(!is_open(&open(asks)), "only once");
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_notice_is_no_choice_and_the_config_file_leaves_fewer() {
        let mut state = Telemetry {
            usage: true,
            crashes: true,
            chosen: false,
            asks: Some(false),
            in_file: Vec::new(),
            last_sent: None,
        };
        let choices = telemetry_choices(&state);
        assert_eq!(choices.len(), 3);
        assert_eq!(choices[0].2, Action::Close);

        state.asks = Some(true);
        state.in_file = vec!["crashes".into()];
        let set = |on| Action::SetTelemetry {
            usage: Some(on),
            crashes: None,
        };
        let actions: Vec<_> = telemetry_choices(&state).iter().map(|one| one.2).collect();
        assert_eq!(actions, [set(true), set(false)]);
        state.in_file.push("usage".into());
        assert_eq!(telemetry_choices(&state), []);
    }

    #[test]
    fn the_agent_knows_the_names_of_all_pages() {
        let places = Screen::TABS.into_iter();
        for place in places.chain([Screen::Details, Screen::Rules, Screen::Receivers]) {
            let page = format!("page {}", place.title().to_lowercase());
            assert!(pocketop_telemetry::is_known(&page), "{page}");
        }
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
