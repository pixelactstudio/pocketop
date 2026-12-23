//! The thread that reads the machine. Alone, it wakes up only to record. While somebody watches,
//! it also reads what is on the screens.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use pocketop_alerts::{Edits, Engine, Notifier, Observation};
use pocketop_config::{Collectors, Commands, Config};
use pocketop_core::protocol::{Alert, AlertRule, ReceiverInfo, Request};
use pocketop_core::{Collector, Event, EventKind, Needs, Process, Severity, Snapshot, log, now};
use pocketop_traffic::Meter;
use tokio::sync::{oneshot, watch};

use crate::changes::event;
use crate::history::History;
use crate::own::Own;
use crate::problems::Problems;
use crate::recorder::Recorder;
use crate::schedule::{Due, Schedule, union};
use crate::settings::{File, Look};

/// How long a changed config file must stay the same.
const SETTLE: Duration = Duration::from_secs(1);
const RETRY: Duration = Duration::from_secs(60);
/// The meter can fail because of something that ends, such as another program that measures.
const RETRY_METER: Duration = Duration::from_secs(300);

pub enum Command {
    /// What all clients together want to see.
    Watch(Needs),
    /// Changes an alert rule or a receiver. The event is recorded when that works.
    Edit(Box<Request>, Event, oneshot::Sender<Result<(), String>>),
    Stop(Sender<()>),
}

/// One reading for all clients.
pub struct Live {
    pub needs: Needs,
    pub snapshot: Arc<Snapshot>,
    /// How much of the command lines other devices may see.
    commands: Commands,
    /// The same for all devices, made when the first one needs it.
    for_devices: OnceLock<ForDevices>,
}

/// A reading, and what devices see of it.
#[derive(Clone)]
pub struct ForDevices {
    commands: Commands,
    whole: Arc<Snapshot>,
    pub shown: Arc<Snapshot>,
}

impl Live {
    pub fn new(needs: Needs, snapshot: Arc<Snapshot>, commands: Commands) -> Self {
        Self {
            needs,
            snapshot,
            commands,
            for_devices: OnceLock::new(),
        }
    }

    /// With the command lines as they are in the history. `before` is an earlier result, whose
    /// texts are used again where nothing changed.
    pub fn for_devices(&self, before: Option<&ForDevices>) -> &ForDevices {
        self.for_devices.get_or_init(|| {
            let mut shown = Snapshot::clone(&self.snapshot);
            let before = before.filter(|before| before.commands == self.commands);
            let known: HashMap<u32, (&Process, &Process)> = before
                .into_iter()
                .flat_map(|before| before.whole.processes.iter().zip(&before.shown.processes))
                .map(|(whole, shown)| (whole.pid, (whole, shown)))
                .collect();
            for process in &mut shown.processes {
                process.command = match known.get(&process.pid) {
                    Some((whole, shown))
                        if (&whole.name, &whole.command) == (&process.name, &process.command) =>
                    {
                        shown.command.clone()
                    }
                    _ => pocketop_store::shown(self.commands, &process.name, &process.command),
                };
            }
            ForDevices {
                commands: self.commands,
                whole: self.snapshot.clone(),
                shown: Arc::new(shown),
            }
        })
    }
}

/// Where the results go.
pub struct Outputs {
    pub history: History,
    pub notifier: Arc<Notifier>,
    pub problems: Problems,
    pub own: Arc<Mutex<Own>>,
    /// Nothing while nobody watches.
    pub live: watch::Sender<Option<Live>>,
    pub alerts: watch::Sender<Vec<Alert>>,
    pub rules: watch::Sender<Vec<AlertRule>>,
    pub receivers: watch::Sender<Vec<ReceiverInfo>>,
    pub remote: watch::Sender<pocketop_config::Remote>,
}

pub struct Worker {
    file: File,
    look_again: Option<Instant>,
    /// The config file, without the edits.
    config: Box<Config>,
    edits: Edits,
    schedule: Schedule,
    /// What to read with the system metrics, and what with the processes.
    needs: (Needs, Needs),
    recorder: Recorder,
    engine: Engine,
    meter: Option<Meter>,
    /// The last attempt.
    meter_tried: Instant,
    outputs: Outputs,
}

impl Worker {
    pub fn new(
        file: File,
        config: Box<Config>,
        edits: Edits,
        engine: Engine,
        outputs: Outputs,
    ) -> Self {
        let worker = Self {
            file,
            look_again: None,
            schedule: Schedule::new(&config.sampling, Instant::now()),
            needs: idle_needs(&config.collectors, engine.needs()),
            recorder: Recorder::default(),
            engine,
            meter: None,
            meter_tried: Instant::now(),
            config,
            edits,
            outputs,
        };
        worker.publish_rules();
        worker.publish_alerts();
        worker
    }

    pub fn run(mut self, commands: &Receiver<Command>) {
        // Created here because Windows ties sensors to the thread that opened them.
        let Some(mut collector) = self.collector(commands) else {
            return;
        };
        self.set_meter();
        loop {
            let due = self.schedule.take(Instant::now());
            if due != Due::default() {
                self.read(due, &mut collector);
            }
            if due.system || self.look_again.is_some_and(|at| at <= Instant::now()) {
                self.look_at_config();
            }
            let next = self.schedule.next();
            let next = self.look_again.map_or(next, |again| again.min(next));
            match commands.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Command::Watch(needs)) => self.watch(needs),
                Ok(Command::Edit(request, record, done)) => self.edit(*request, record, done),
                Ok(Command::Stop(done)) => {
                    self.finish(&mut collector);
                    let _ = done.send(());
                    return;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn collector(&mut self, commands: &Receiver<Command>) -> Option<Collector> {
        loop {
            match Collector::new() {
                Ok(collector) => {
                    self.outputs.problems.clear("collector");
                    return Some(collector);
                }
                Err(error) => {
                    let text = format!("Cannot read this system: {error}");
                    self.outputs.problems.set("collector", text);
                }
            }
            match commands.recv_timeout(RETRY) {
                Ok(Command::Watch(needs)) => self.watch(needs),
                Ok(Command::Edit(request, record, done)) => self.edit(*request, record, done),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Command::Stop(_)) | Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    fn watch(&mut self, needs: Needs) {
        self.schedule.watch(needs, Instant::now());
        if needs == Needs::default() {
            self.outputs.live.send_replace(None);
        }
    }

    fn edit(&mut self, request: Request, record: Event, done: oneshot::Sender<Result<(), String>>) {
        let result = self.edits.change(&self.config, request);
        if result.is_ok() {
            self.apply_alerts();
            log(&record.message);
            self.outputs.history.event(record);
        }
        let _ = done.send(result);
    }

    fn read(&mut self, due: Due, collector: &mut Collector) {
        let mut needs = Needs::default();
        for (due, part) in [
            (due.system, self.needs.0),
            (due.processes, self.needs.1),
            (due.live, self.schedule.watched()),
        ] {
            if due {
                needs = union(needs, part);
            }
        }
        // The collector takes names from the processes. What they used since the last reading is
        // only told once, so it has to be added up here.
        needs.processes |= needs.ports || needs.containers || (cfg!(windows) && needs.services);
        let at = Instant::now();
        let mut snapshot = collector.collect(needs);
        let traffic = match &mut self.meter {
            Some(meter) if needs.processes => Some(meter.read()),
            _ => None,
        };
        self.recorder.add(needs, &mut snapshot, traffic, at);

        let mut snapshot = Arc::new(snapshot);
        if due.live {
            let commands = self.config.history.commands;
            let live = Live::new(needs, snapshot.clone(), commands);
            self.outputs.live.send_replace(Some(live));
        }
        if due.system || due.processes {
            if due.processes && self.recorder.has_partial_rates() {
                // Copies it when clients have it too.
                let snapshot = Arc::make_mut(&mut snapshot);
                self.recorder.complete_rates(&mut snapshot.processes);
            }
            self.record(due, needs, &snapshot, at);
            self.outputs.notifier.alive();
            let every = self.config.sampling.system.0;
            self.outputs.own.lock().unwrap().read(every);
            if self.meter.is_none() && self.meter_tried.elapsed() >= RETRY_METER {
                self.set_meter();
            }
        }
    }

    fn record(&mut self, due: Due, needs: Needs, snapshot: &Snapshot, at: Instant) {
        let recorded = self.recorder.record(
            due,
            needs,
            &self.config.collectors,
            self.config.sampling.system.0,
            snapshot,
            at,
        );
        let read = |needed: bool, count: usize| due.processes && needed && count > 0;
        let changes = self.engine.evaluate(
            snapshot.time,
            Observation {
                readings: recorded.readings.as_deref(),
                processes: read(needs.processes, snapshot.processes.len())
                    .then_some(&snapshot.processes[..]),
                services: read(needs.services, snapshot.services.len())
                    .then_some(&snapshot.services[..]),
            },
        );
        for event in recorded.events.into_iter().chain(changes.events) {
            self.outputs.history.event(event);
        }
        for notification in changes.notifications {
            self.outputs.notifier.send(notification);
        }
        self.publish_alerts();
        if let Some(sample) = recorded.sample {
            self.outputs.history.record(sample);
        }
    }

    fn publish_alerts(&self) {
        let firing = self.engine.firing();
        self.outputs.alerts.send_if_modified(|before| {
            let changed = *before != firing;
            if changed {
                *before = firing;
            }
            changed
        });
    }

    fn publish_rules(&self) {
        let (rules, receivers) = (&self.outputs.rules, &self.outputs.receivers);
        rules.send_replace(self.edits.rules(&self.config));
        receivers.send_replace(self.edits.receivers(&self.config));
    }

    /// After a change of the config file or of the edits.
    fn apply_alerts(&mut self) {
        let config = self.edits.apply(&self.config);
        self.engine.set_config(&config);
        self.outputs.notifier.set_config(&config);
        self.needs = idle_needs(&config.collectors, self.engine.needs());
        self.publish_rules();
        self.publish_alerts();
    }

    fn look_at_config(&mut self) {
        self.look_again = None;
        match self.file.look() {
            Look::Same => {}
            Look::Changing => self.look_again = Some(Instant::now() + SETTLE),
            Look::New(Ok(config)) => {
                self.outputs.problems.clear("config");
                log("The config file has changed and is in use");
                self.apply(config);
            }
            Look::New(Err(problem)) => self.outputs.problems.set("config", problem),
        }
    }

    fn apply(&mut self, config: Box<Config>) {
        let before = std::mem::replace(&mut self.config, config);
        self.apply_alerts();
        let config = &self.config;
        self.outputs.history.set_config(config);
        self.outputs.remote.send_if_modified(|remote| {
            let changed = *remote != config.remote;
            remote.clone_from(&config.remote);
            changed
        });
        if before.sampling != config.sampling {
            self.schedule.set_sampling(&config.sampling, Instant::now());
        }
        if before.collectors != config.collectors {
            self.recorder.changes.forget();
            self.set_meter();
        }
    }

    fn set_meter(&mut self) {
        if !self.config.collectors.traffic {
            self.meter = None;
        } else if self.meter.is_none() {
            self.meter_tried = Instant::now();
            match Meter::start() {
                Ok(meter) => self.meter = Some(meter),
                Err(why) => return self.outputs.problems.set("traffic", why.to_string()),
            }
        }
        self.outputs.problems.clear("traffic");
    }

    /// Records what happened since the last recording.
    fn finish(&mut self, collector: &mut Collector) {
        thread::sleep(self.schedule.rest(Instant::now()));
        let all = Due {
            system: true,
            processes: true,
            live: false,
        };
        self.read(all, collector);
        self.outputs.history.event(event(
            now(),
            EventKind::Agent,
            Severity::Info,
            String::new(),
            "The agent stopped".into(),
        ));
    }
}

/// What to read while nobody watches: with the system metrics, and with the processes.
fn idle_needs(collectors: &Collectors, rules: Needs) -> (Needs, Needs) {
    let all = union(
        rules,
        Needs {
            cpu: true,
            memory: true,
            disks: true,
            networks: true,
            temperatures: collectors.temperatures,
            batteries: true,
            gpus: collectors.gpus,
            processes: collectors.processes,
            services: collectors.services,
            containers: collectors.containers,
            ports: collectors.ports,
        },
    );
    let system = Needs {
        processes: false,
        services: false,
        containers: false,
        ports: false,
        ..all
    };
    let scan = Needs {
        processes: all.processes,
        services: all.services,
        containers: all.containers,
        ports: all.ports,
        ..Needs::default()
    };
    (system, scan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_see_command_lines_like_the_history() {
        let process = |pid, command: &str| Process {
            pid,
            name: "app".into(),
            command: command.into(),
            ..Process::default()
        };
        let live = |commands, processes: Vec<Process>| {
            let snapshot = Snapshot {
                processes,
                ..Snapshot::default()
            };
            Live::new(Needs::default(), Arc::new(snapshot), commands)
        };
        let shown = |seen: &ForDevices| -> Vec<String> {
            let processes = seen.shown.processes.iter();
            processes.map(|process| process.command.clone()).collect()
        };

        let first = live(
            Commands::Name,
            vec![process(1, "app --password=a"), process(2, "app --all")],
        );
        let first = first.for_devices(None).clone();
        assert_eq!(shown(&first), ["app", "app"]);

        // Another order, a new command, and the same PID with another one.
        let processes = || {
            vec![
                process(3, "app 3"),
                process(2, "app 2"),
                process(1, "app --password=a"),
            ]
        };
        let second = live(Commands::Name, processes());
        assert_eq!(shown(second.for_devices(Some(&first))), ["app"; 3]);

        // What was allowed before counts for nothing.
        let more = live(Commands::Full, processes());
        let more = more.for_devices(Some(&first)).clone();
        assert_eq!(shown(&more), ["app 3", "app 2", "app --password=a"]);
        let less = live(Commands::Redacted, processes());
        let less = shown(less.for_devices(Some(&more)));
        assert_eq!(less[..2], ["app 3", "app 2"]);
        assert!(!less[2].contains("=a"), "{less:?}");
        // The local interface still gets everything.
        assert!(more.whole.processes[2].command.contains("=a"));
    }

    #[test]
    fn rules_can_ask_for_more_than_is_recorded() {
        let none = Collectors {
            temperatures: false,
            gpus: false,
            processes: false,
            traffic: false,
            services: false,
            ports: false,
            containers: false,
        };
        let (system, scan) = idle_needs(&none, Needs::default());
        assert!(system.cpu && system.disks && !system.temperatures && !system.processes);
        assert_eq!(scan, Needs::default());

        let rules = Needs {
            temperatures: true,
            services: true,
            ..Needs::default()
        };
        let (system, scan) = idle_needs(&none, rules);
        assert!(system.temperatures && !system.services);
        assert!(scan.services && !scan.temperatures && !scan.processes);
    }
}
