//! Finds what a condition is about in the things that were just read.

use std::collections::HashMap;

use pocketop_core::{Metric, Process, Reading, Service, ServiceState};

use crate::Observation;
use crate::condition::{Condition, Part, Quantity, Test, What};
use crate::text;

/// Whether a condition holds for one subject.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    Holds,
    Clear,
    /// There is no reading right now, or it says nothing yet.
    Unknown,
}

/// What is remembered from one observation to the next.
#[derive(Default)]
pub struct Recent {
    /// Metrics that have only one value. Processes are read at other times, and can be compared
    /// with these.
    single: HashMap<Metric, f64>,
    /// The charge per battery, and whether it was going up when it last changed.
    batteries: HashMap<String, (f64, bool)>,
}

impl Recent {
    pub fn update(&mut self, readings: &[Reading]) {
        self.single.clear();
        for reading in readings {
            if reading.label.is_empty() {
                self.single.insert(reading.metric, reading.value);
            }
            if reading.metric == Metric::BatteryCharge {
                let (last, rising) = self
                    .batteries
                    .entry(reading.label.clone())
                    .or_insert((reading.value, false));
                if *last != reading.value {
                    *rising = reading.value > *last;
                    *last = reading.value;
                }
            }
        }
    }
}

pub struct View<'a> {
    observation: Observation<'a>,
    recent: &'a Recent,
    /// The highest CPU and memory use of a single process, by name.
    by_name: HashMap<&'a str, (f64, f64)>,
}

impl<'a> View<'a> {
    pub fn new(mut observation: Observation<'a>, recent: &'a Recent) -> Self {
        // There is always a process and, where services exist, a service. An empty list means
        // that they could not be read, and not that all of them stopped.
        observation.processes = observation.processes.filter(|list| !list.is_empty());
        observation.services = observation.services.filter(|list| !list.is_empty());
        let mut by_name: HashMap<&str, (f64, f64)> = HashMap::new();
        for process in observation.processes.unwrap_or_default() {
            let (cpu, memory) = by_name.entry(&process.name).or_default();
            *cpu = cpu.max(process.cpu.into());
            *memory = memory.max(process.memory as f64);
        }
        Self {
            observation,
            recent,
            by_name,
        }
    }

    pub fn has(&self, part: Part) -> bool {
        match part {
            Part::Readings => self.observation.readings.is_some(),
            Part::Processes => self.observation.processes.is_some(),
            Part::Services => self.observation.services.is_some(),
        }
    }

    /// Looks at everything that the condition is about. A label from the config is the subject
    /// itself, so `nginx` stays one alert whether the system says `nginx.service` or not.
    pub fn look(&'a self, condition: &'a Condition) -> Vec<(&'a str, Look)> {
        let label = condition.label.as_deref();
        let tests = match &condition.what {
            What::Values(tests) => tests,
            What::ProcessStopped | What::ServiceStopped => {
                let subject = label.unwrap_or_default();
                let runs = match condition.what {
                    What::ProcessStopped => self.processes(subject).next().is_some(),
                    _ => self
                        .service(subject)
                        .is_some_and(|service| service.state == ServiceState::Running),
                };
                return vec![(subject, if runs { Look::Clear } else { Look::Holds })];
            }
            What::ServiceFailed => {
                let services = self.observation.services.unwrap_or_default().iter();
                return services
                    .filter(|service| label.is_none_or(|label| same(&service.name, label)))
                    .map(|service| {
                        let look = match service.state {
                            ServiceState::Failed => Look::Holds,
                            ServiceState::Changing => Look::Unknown,
                            ServiceState::Running | ServiceState::Stopped => Look::Clear,
                        };
                        (label.unwrap_or(&service.name), look)
                    })
                    .collect();
            }
        };
        let subjects: Vec<&str> = match (condition.part(), label) {
            (Part::Processes, Some(label)) => {
                self.processes(label).take(1).map(|_| label).collect()
            }
            (Part::Processes, None) => self.by_name.keys().copied().collect(),
            _ => {
                let labelled = tests.iter().find(|test| test.quantity.group().is_some());
                match (labelled.map(|test| test.quantity), label) {
                    (None, _) => vec![""],
                    (_, Some(label)) => vec![label],
                    (Some(quantity), None) => {
                        let readings = self.observation.readings.unwrap_or_default().iter();
                        readings
                            .filter(|reading| Quantity::Metric(reading.metric) == quantity)
                            .map(|reading| reading.label.as_str())
                            .collect()
                    }
                }
            }
        };
        subjects
            .into_iter()
            .map(|subject| (subject, self.judge(condition, tests, subject)))
            .collect()
    }

    fn judge(&self, condition: &Condition, tests: &[Test], subject: &str) -> Look {
        let mut look = Look::Holds;
        for test in tests {
            let Some(value) = self.value(condition, test, subject) else {
                return Look::Unknown;
            };
            // A nearly empty battery is no problem while it is being charged.
            let is_charging = test.quantity == Quantity::Metric(Metric::BatteryCharge)
                && test.is_below()
                && self
                    .recent
                    .batteries
                    .get(subject)
                    .is_some_and(|(_, rising)| *rising);
            if !test.holds(value) || is_charging {
                look = Look::Clear;
            }
        }
        look
    }

    /// The value that comes closest to the limit, if several have the same name.
    fn value(&self, condition: &Condition, test: &Test, subject: &str) -> Option<f64> {
        let closest = |values: &mut dyn Iterator<Item = f64>| {
            values.reduce(if test.is_below() { f64::min } else { f64::max })
        };
        let process = |quantity: fn(f64, f64) -> f64| {
            if condition.label.is_none() {
                return self
                    .by_name
                    .get(subject)
                    .map(|(cpu, memory)| quantity(*cpu, *memory));
            }
            let mut values = self
                .processes(subject)
                .map(|process| quantity(process.cpu.into(), process.memory as f64));
            closest(&mut values)
        };
        match test.quantity {
            Quantity::ProcessCpu => process(|cpu, _| cpu),
            Quantity::ProcessMemory => process(|_, memory| memory),
            Quantity::ProcessMemoryPercent => {
                let used = *self.recent.single.get(&Metric::MemoryBytes)?;
                let percent = *self.recent.single.get(&Metric::MemoryUsed)?;
                let total = Some(used * 100.0 / percent).filter(|total| total.is_normal())?;
                Some(process(|_, memory| memory)? / total * 100.0)
            }
            Quantity::Metric(metric) if test.quantity.group().is_none() => {
                self.recent.single.get(&metric).copied()
            }
            Quantity::Metric(metric) => {
                let readings = self.observation.readings?.iter();
                let mut values = readings
                    .filter(|reading| reading.metric == metric && same(&reading.label, subject))
                    .map(|reading| reading.value);
                closest(&mut values)
            }
        }
    }

    /// Processes by their name, or by the program they run: some rename themselves, and Linux
    /// cuts names after 15 bytes.
    fn processes(&self, wanted: &str) -> impl Iterator<Item = &'a Process> {
        let processes = self.observation.processes.unwrap_or_default().iter();
        processes.filter(move |process| {
            let program = process.command.split(' ').next().unwrap_or_default();
            same(&process.name, wanted) || same(program, wanted)
        })
    }

    fn service(&self, wanted: &str) -> Option<&'a Service> {
        let mut services = self.observation.services.unwrap_or_default().iter();
        services.find(|service| same(&service.name, wanted))
    }

    /// What there is to say about a subject, such as `93% used, 4.2 GB free`.
    pub fn describe(&self, condition: &Condition, subject: &str) -> String {
        let state = |service: Option<&Service>| match service.map(|service| service.state) {
            Some(ServiceState::Running) => "running",
            Some(ServiceState::Stopped) => "stopped",
            Some(ServiceState::Failed) => "failed",
            Some(ServiceState::Changing) => "starting or stopping",
            None => "not found",
        };
        match &condition.what {
            What::ProcessStopped if self.processes(subject).next().is_some() => "running".into(),
            What::ProcessStopped => "not running".into(),
            What::ServiceStopped | What::ServiceFailed => state(self.service(subject)).into(),
            What::Values(tests) => {
                let mut parts: Vec<String> = Vec::new();
                for test in tests {
                    let Some(value) = self.value(condition, test, subject) else {
                        continue;
                    };
                    let mut part = text::amount(test.quantity, value);
                    if test.quantity.group().is_none() && condition.group().is_some() {
                        part = format!("{} {part}", test.quantity.area());
                    }
                    if !parts.contains(&part) {
                        parts.push(part);
                    }
                }
                if parts.is_empty() {
                    "gone".into()
                } else {
                    parts.join(", ")
                }
            }
        }
    }
}

/// Compares names the way people write them: `nginx` is `nginx.service`, `code` is `Code.exe` on
/// Windows, and `C:` is `C:\`.
pub fn same(one: &str, other: &str) -> bool {
    let short = |name: &'_ str| -> usize {
        let name = name.strip_suffix(".service").unwrap_or(name);
        let name = name.strip_suffix(".exe").unwrap_or(name);
        name.trim_end_matches(['/', '\\']).len()
    };
    let (one, other) = (&one[..short(one)], &other[..short(other)]);
    if cfg!(windows) {
        one.eq_ignore_ascii_case(other)
    } else {
        one == other
    }
}
