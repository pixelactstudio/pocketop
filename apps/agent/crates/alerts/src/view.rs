//! Finds what a condition is about in the things that were just read.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use pocketop_core::{Container, Metric, Process, Reading, Service, ServiceState};

use crate::Observation;
use crate::condition::{Condition, Part, Quantity, Test, What};
use crate::text;

/// Whether a condition holds. In this order: when several things share a subject, the last counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Look {
    /// There is no reading right now, or it says nothing yet.
    Unknown,
    Clear,
    Holds,
}

/// The last values of metrics that have only one. Processes are read at other times, and can be
/// compared with these.
pub type Single = HashMap<Metric, f64>;

pub fn single(readings: &[Reading]) -> Single {
    let single = readings.iter().filter(|reading| reading.label.is_empty());
    single
        .map(|reading| (reading.metric, reading.value))
        .collect()
}

pub struct View<'a> {
    observation: Observation<'a>,
    single: &'a Single,
    /// The label of each reading, with a number when it is not the first one with that label. Two
    /// sensors can have the same name, and one must not hide the other.
    names: Vec<Cow<'a, str>>,
}

/// One thing with values of its own.
#[derive(Clone, Copy)]
enum Instance<'a> {
    /// The machine itself.
    Machine,
    /// Something with this name in [`View::names`].
    Labelled(&'a str),
    Process(&'a Process),
}

impl<'a> View<'a> {
    pub fn new(mut observation: Observation<'a>, single: &'a Single) -> Self {
        // There is always a process and, where services exist, a service. An empty list means
        // that they could not be read, and not that all of them stopped.
        observation.processes = observation.processes.filter(|list| !list.is_empty());
        observation.services = observation.services.filter(|list| !list.is_empty());
        let mut counts: HashMap<(Metric, &str), usize> = HashMap::new();
        let names = observation.readings.unwrap_or_default().iter();
        let names = names.map(|reading| {
            let count = counts
                .entry((reading.metric, reading.label.as_str()))
                .or_default();
            *count += 1;
            match *count {
                1 => Cow::Borrowed(reading.label.as_str()),
                count => format!("{} #{count}", reading.label).into(),
            }
        });
        Self {
            names: names.collect(),
            observation,
            single,
        }
    }

    pub fn has(&self, part: Part) -> bool {
        match part {
            Part::Readings => self.observation.readings.is_some(),
            Part::Processes => self.observation.processes.is_some(),
            Part::Services => self.observation.services.is_some(),
            Part::Containers => self.observation.containers.is_some(),
        }
    }

    /// Looks at everything that the condition is about. A label from the config is the subject
    /// itself, so `nginx` stays one alert whether the system says `nginx.service` or not.
    pub fn look<'s>(&'s self, condition: &'s Condition) -> BTreeMap<&'s str, Look> {
        let label = condition.label.as_deref();
        let mut looks = BTreeMap::new();
        let mut add = |subject: &'s str, look: Look| {
            let worst = looks.entry(label.unwrap_or(subject)).or_insert(look);
            *worst = look.max(*worst);
        };
        match &condition.what {
            What::Values(tests) => {
                for (subject, instance) in self.instances(condition, tests, label) {
                    add(subject, self.judge(tests, instance));
                }
            }
            What::ProcessStopped => {
                let runs = self.processes(label).next().is_some();
                add("", if runs { Look::Clear } else { Look::Holds });
            }
            What::ServiceStopped => {
                let runs = |service: &Service| service.state == ServiceState::Running;
                let runs = self.services(label).any(runs);
                add("", if runs { Look::Clear } else { Look::Holds });
            }
            What::ContainerStopped => {
                let look = match (self.container(label), self.observation.containers) {
                    (Some(container), _) if container.running => Look::Clear,
                    (None, Some(containers)) if !containers.are_all => Look::Unknown,
                    _ => Look::Holds,
                };
                add("", look);
            }
            What::ServiceFailed => {
                for service in self.services(label) {
                    let look = match service.state {
                        ServiceState::Failed => Look::Holds,
                        ServiceState::Changing => Look::Unknown,
                        ServiceState::Running | ServiceState::Stopped => Look::Clear,
                    };
                    add(&service.name, look);
                }
            }
        }
        looks
    }

    /// Everything that a condition about values compares, one by one, with its name. Only what is
    /// called `wanted`, if that is given.
    fn instances<'s>(
        &'s self,
        condition: &Condition,
        tests: &[Test],
        wanted: Option<&str>,
    ) -> Vec<(&'s str, Instance<'s>)> {
        if condition.part() == Part::Processes {
            return self
                .processes(wanted)
                .map(|process| (process.name.as_str(), Instance::Process(process)))
                .collect();
        }
        let labelled = tests.iter().find(|test| test.quantity.group().is_some());
        let Some(quantity) = labelled.map(|test| test.quantity) else {
            return vec![("", Instance::Machine)];
        };
        let readings = self.observation.readings.unwrap_or_default().iter();
        readings
            .zip(&self.names)
            .filter(|(reading, name)| {
                let is_wanted = |wanted| same(&reading.label, wanted) || name.as_ref() == wanted;
                Quantity::Metric(reading.metric) == quantity && wanted.is_none_or(is_wanted)
            })
            .map(|(_, name)| (name.as_ref(), Instance::Labelled(name)))
            .collect()
    }

    fn judge(&self, tests: &[Test], instance: Instance) -> Look {
        let mut look = Look::Holds;
        for test in tests {
            match self.value(test.quantity, instance) {
                Some(value) if test.holds(value) => {}
                Some(_) => look = Look::Clear,
                None => return Look::Unknown,
            }
        }
        look
    }

    fn value(&self, quantity: Quantity, instance: Instance) -> Option<f64> {
        match (quantity, instance) {
            (Quantity::Metric(metric), _) if quantity.group().is_none() => {
                self.single.get(&metric).copied()
            }
            (Quantity::Metric(metric), Instance::Labelled(wanted)) => {
                let mut readings = self.observation.readings?.iter().zip(&self.names);
                let is_wanted = |(reading, name): &(&Reading, &Cow<str>)| {
                    reading.metric == metric && name.as_ref() == wanted
                };
                readings.find(is_wanted).map(|(reading, _)| reading.value)
            }
            (Quantity::ProcessCpu, Instance::Process(process)) => Some(process.cpu.into()),
            (Quantity::ProcessMemory, Instance::Process(process)) => Some(process.memory as f64),
            (Quantity::ProcessMemoryPercent, Instance::Process(process)) => {
                let used = *self.single.get(&Metric::MemoryBytes)?;
                let percent = *self.single.get(&Metric::MemoryUsed)?;
                let total = Some(used * 100.0 / percent).filter(|total| total.is_normal())?;
                Some(process.memory as f64 / total * 100.0)
            }
            _ => None,
        }
    }

    /// Processes by their name, or by the program they run: some rename themselves, and Linux
    /// cuts names after 15 bytes.
    fn processes(&self, wanted: Option<&str>) -> impl Iterator<Item = &'a Process> {
        let processes = self.observation.processes.unwrap_or_default().iter();
        processes.filter(move |process| {
            let program = process.command.split(' ').next().unwrap_or_default();
            wanted.is_none_or(|wanted| same(&process.name, wanted) || same(program, wanted))
        })
    }

    fn services(&self, wanted: Option<&str>) -> impl Iterator<Item = &'a Service> {
        let services = self.observation.services.unwrap_or_default().iter();
        services.filter(move |service| wanted.is_none_or(|wanted| same(&service.name, wanted)))
    }

    fn container(&self, wanted: Option<&str>) -> Option<&'a Container> {
        let mut containers = self.observation.containers?.found.iter();
        containers.find(|container| Some(container.name.as_str()) == wanted)
    }

    /// What there is to say about a subject, such as `93% used, 4.2 GB free`.
    pub fn describe(&self, condition: &Condition, subject: &str) -> String {
        let state = || match self.services(Some(subject)).next().map(|one| one.state) {
            Some(ServiceState::Running) => "running",
            Some(ServiceState::Stopped) => "stopped",
            Some(ServiceState::Failed) => "failed",
            Some(ServiceState::Changing) => "starting or stopping",
            None => "not found",
        };
        let tests = match &condition.what {
            What::ProcessStopped if self.processes(Some(subject)).next().is_some() => {
                return "running".into();
            }
            What::ProcessStopped => return "not running".into(),
            What::ServiceStopped | What::ServiceFailed => return state().into(),
            What::ContainerStopped => {
                return match self.container(Some(subject)) {
                    Some(container) if container.running => "running",
                    Some(_) => "stopped",
                    None => "not found",
                }
                .into();
            }
            What::Values(tests) => tests,
        };
        // Of several with the same name, the one that the alert is about.
        let mut worst: Option<((Look, f64), Instance)> = None;
        for (name, instance) in self.instances(condition, tests, Some(subject)) {
            if condition.label.is_none() && name != subject {
                continue;
            }
            let value = tests.first().and_then(|test| {
                let value = self.value(test.quantity, instance)?;
                Some(if test.is_below() { -value } else { value })
            });
            let rank = (self.judge(tests, instance), value.unwrap_or(f64::MIN));
            if worst.as_ref().is_none_or(|(before, _)| rank > *before) {
                worst = Some((rank, instance));
            }
        }
        let Some((_, instance)) = worst else {
            return "gone".into();
        };
        let mut parts: Vec<String> = Vec::new();
        for test in tests {
            let Some(value) = self.value(test.quantity, instance) else {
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

/// Compares names the way people write them: `nginx` is `nginx.service`, `code` is `Code.exe` on
/// Windows, and `C:` is `C:\`.
pub fn same(one: &str, other: &str) -> bool {
    let short = |name: &str| {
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
