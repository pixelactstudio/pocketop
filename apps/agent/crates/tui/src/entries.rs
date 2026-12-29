//! What the tables of the other screens list.

use std::cmp::Ordering;

use pocketop_core::protocol::{Alert, AlertRule, ReceiverInfo, RuleSource};
use pocketop_core::{
    Container, Event, EventKind, LogLine, Port, PortProtocol, Service, Severity, UsageTotal,
};
use ratatui::layout::Constraint::{Fill, Length, Max};

use crate::table::{Column, Entry, Value, hash};

impl Entry for Service {
    const COLUMNS: &'static [Column] = &[
        Column::text("STATE", Length(10)),
        Column::text("NAME", Fill(1)),
        Column::number("PID", 7).ascending().from(70),
        Column::number("MEM", 6).from(60),
        Column::number("RESTARTS", 9).from(110),
        Column::text("AT START", Length(9)).from(90),
        Column::text("SINCE", Length(15)).descending().from(100),
        Column::text("DESCRIPTION", Fill(1)).from(60),
    ];

    fn key(&self) -> u64 {
        hash(&self.name)
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        match column {
            "STATE" => Some(Value::State(self.state)),
            "NAME" => Some(Value::Text(&self.name)),
            "PID" => self.pid.map(|pid| Value::Id(pid.into())),
            "MEM" => self.memory.map(Value::Bytes),
            "RESTARTS" => self.restarts.map(|count| Value::Count(count.into())),
            "AT START" => self.enabled.map(Value::Flag),
            "SINCE" => self.since.map(Value::Moment),
            _ => Some(Value::Aside(&self.description)),
        }
        .unwrap_or(Value::Missing)
    }

    fn short(&self) -> &str {
        &self.name
    }

    fn text(&self) -> String {
        format!("{} {} {:?}", self.name, self.description, self.state)
    }

    fn tie(&self, other: &Self) -> Ordering {
        self.name.cmp(&other.name)
    }

    fn is_unused(column: &str, items: &[Self]) -> bool {
        match column {
            "MEM" => items.iter().all(|service| service.memory.is_none()),
            "RESTARTS" => items.iter().all(|service| service.restarts.is_none()),
            "SINCE" => items.iter().all(|service| service.since.is_none()),
            _ => false,
        }
    }
}

impl Entry for Container {
    const COLUMNS: &'static [Column] = &[
        Column::text("STATE", Length(10)),
        Column::text("NAME", Fill(2)),
        Column::number("CPU%", 6),
        Column::number("MEM", 6),
        Column::text("STATUS", Fill(2)).from(60),
        Column::text("IMAGE", Fill(3)).from(80),
        Column::text("ID", Length(12)).from(120),
    ];

    fn key(&self) -> u64 {
        hash(&self.id)
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        match column {
            "STATE" => Some(Value::Running(self.running)),
            "NAME" => Some(Value::Text(&self.name)),
            "CPU%" => self.cpu.map(|cpu| Value::Cpu(cpu.into())),
            "MEM" => self.memory.map(Value::Bytes),
            "STATUS" => Some(Value::Aside(&self.status)),
            "IMAGE" => Some(Value::Aside(&self.image)),
            _ => Some(Value::Aside(&self.id)),
        }
        .unwrap_or(Value::Missing)
    }

    fn short(&self) -> &str {
        &self.name
    }

    fn text(&self) -> String {
        format!("{} {} {} {}", self.name, self.image, self.status, self.id)
    }

    fn tie(&self, other: &Self) -> Ordering {
        self.name.cmp(&other.name)
    }
}

pub fn protocol(protocol: PortProtocol) -> &'static str {
    match protocol {
        PortProtocol::Tcp => "TCP",
        PortProtocol::Udp => "UDP",
    }
}

impl Entry for Port {
    const COLUMNS: &'static [Column] = &[
        Column::number("PORT", 6).ascending(),
        Column::text("PROTOCOL", Length(9)),
        Column::text("ADDRESS", Max(39)),
        Column::number("PID", 7).ascending(),
        Column::text("PROCESS", Fill(1)),
    ];

    fn key(&self) -> u64 {
        hash((protocol(self.protocol), &self.address, self.port, self.pid))
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        match column {
            "PORT" => Value::Count(self.port.into()),
            "PROTOCOL" => Value::Aside(protocol(self.protocol)),
            "ADDRESS" => Value::Aside(&self.address),
            "PID" => self.pid.map_or(Value::Missing, |pid| Value::Id(pid.into())),
            _ => self.process.as_deref().map_or(Value::Missing, Value::Text),
        }
    }

    fn short(&self) -> &str {
        self.process.as_deref().unwrap_or_default()
    }

    fn text(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.port,
            protocol(self.protocol),
            self.address,
            self.pid.unwrap_or(0),
            self.process.as_deref().unwrap_or_default()
        )
    }
}

impl Entry for UsageTotal {
    const COLUMNS: &'static [Column] = &[
        Column::text("NAME", Fill(1)),
        Column::number("CPU TIME", 9),
        Column::number("MEM AVG", 8).from(80),
        Column::number("MEM MAX", 8),
        Column::number("READ", 6).from(60),
        Column::number("WRITTEN", 8).from(60),
        Column::number("DOWN", 6),
        Column::number("UP", 6),
    ];

    fn key(&self) -> u64 {
        hash(&self.name)
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        match column {
            "NAME" => Value::Text(&self.name),
            "CPU TIME" => Value::Seconds(self.cpu_ms / 1000),
            "MEM AVG" => Value::Bytes(self.memory_average),
            "MEM MAX" => Value::Bytes(self.memory_peak),
            "READ" => Value::Bytes(self.read_bytes),
            "WRITTEN" => Value::Bytes(self.written_bytes),
            "DOWN" => Value::Bytes(self.down_bytes),
            _ => Value::Bytes(self.up_bytes),
        }
    }

    fn short(&self) -> &str {
        &self.name
    }

    fn text(&self) -> String {
        self.name.clone()
    }

    /// Addresses have network amounts only, and the others have none if nobody measures them.
    fn is_unused(column: &str, items: &[Self]) -> bool {
        match column {
            "CPU TIME" => items.iter().all(|total| total.cpu_ms == 0),
            "MEM AVG" => items.iter().all(|total| total.memory_average == 0),
            "MEM MAX" => items.iter().all(|total| total.memory_peak == 0),
            "READ" => items.iter().all(|total| total.read_bytes == 0),
            "WRITTEN" => items.iter().all(|total| total.written_bytes == 0),
            "DOWN" | "UP" => items
                .iter()
                .all(|total| total.down_bytes + total.up_bytes == 0),
            _ => false,
        }
    }
}

fn kind(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Agent => "agent",
        EventKind::Service => "service",
        EventKind::Container => "container",
        EventKind::Port => "port",
        EventKind::AlertFiring => "firing",
        EventKind::AlertResolved => "resolved",
        EventKind::Device => "device",
        EventKind::Action => "action",
        EventKind::Crash => "crash",
        EventKind::OutOfMemory => "memory",
    }
}

impl Entry for Event {
    const COLUMNS: &'static [Column] = &[
        Column::text("TIME", Length(15)).descending(),
        Column::text("LEVEL", Length(10)).descending(),
        Column::text("KIND", Length(9)).from(70),
        Column::text("SUBJECT", Fill(1)),
        Column::text("MESSAGE", Fill(2)),
    ];

    fn key(&self) -> u64 {
        hash((self.time, &self.subject, &self.message))
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        match column {
            "TIME" => Value::Moment(self.time),
            "LEVEL" => Value::Severity(self.severity),
            "KIND" => Value::Aside(kind(self.kind)),
            "SUBJECT" => Value::Text(&self.subject),
            _ => Value::Aside(&self.message),
        }
    }

    fn short(&self) -> &str {
        &self.subject
    }

    fn text(&self) -> String {
        format!(
            "{} {:?} {} {}",
            kind(self.kind),
            self.severity,
            self.subject,
            self.message
        )
    }
}

impl Entry for Alert {
    const COLUMNS: &'static [Column] = &[
        Column::text("LEVEL", Length(10)).descending(),
        Column::text("ALERT", Fill(2)),
        Column::text("ABOUT", Fill(1)).from(60),
        Column::number("FOR", 8),
        Column::text("MESSAGE", Fill(3)).from(80),
    ];

    fn key(&self) -> u64 {
        hash((&self.rule, &self.subject))
    }

    fn value(&self, column: &str, now: i64) -> Value<'_> {
        match column {
            "LEVEL" => Value::Severity(self.severity),
            "ALERT" => Value::Text(&self.rule),
            "ABOUT" => Value::Aside(&self.subject),
            "FOR" => Value::Seconds(((now - self.since) / 1000).max(0) as u64),
            _ => Value::Aside(&self.message),
        }
    }

    fn short(&self) -> &str {
        &self.rule
    }

    fn text(&self) -> String {
        format!(
            "{} {} {} {:?}",
            self.rule, self.subject, self.message, self.severity
        )
    }
}

/// A rule with its receivers as one text.
pub struct Rule {
    pub rule: AlertRule,
    goes_to: String,
}

impl From<AlertRule> for Rule {
    fn from(rule: AlertRule) -> Self {
        Self {
            goes_to: match rule.goes_to.join(", ") {
                names if names.is_empty() => "nobody".into(),
                names => names,
            },
            rule,
        }
    }
}

impl Entry for Rule {
    const COLUMNS: &'static [Column] = &[
        Column::text("STATE", Length(6)),
        Column::text("LEVEL", Length(10)).descending(),
        Column::text("RULE", Fill(1)),
        Column::text("WHEN", Fill(1)),
        Column::text("FROM", Length(7)).from(60),
        Column::text("SENT TO", Fill(1)).from(80),
    ];

    fn key(&self) -> u64 {
        hash(self.rule.settings.name.as_str())
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        let AlertRule { settings, on, .. } = &self.rule;
        match column {
            "STATE" => Value::On(*on),
            "LEVEL" => Value::Severity(settings.severity),
            "RULE" if *on => Value::Text(&settings.name),
            "RULE" => Value::Aside(&settings.name),
            "WHEN" => Value::Aside(&settings.when),
            "FROM" => Value::Aside(match self.rule.source {
                RuleSource::Preset => "preset",
                RuleSource::Changed => "changed",
                RuleSource::Own => "own",
                RuleSource::File => "file",
            }),
            _ => Value::Aside(&self.goes_to),
        }
    }

    fn short(&self) -> &str {
        &self.rule.settings.name
    }

    fn text(&self) -> String {
        let settings = &self.rule.settings;
        format!("{} {} {}", settings.name, settings.when, self.goes_to)
    }
}

impl Entry for ReceiverInfo {
    const COLUMNS: &'static [Column] = &[
        Column::text("NAME", Fill(1)),
        Column::text("TYPE", Length(10)),
        Column::text("FROM", Length(12)),
    ];

    fn key(&self) -> u64 {
        hash(self.name.as_str())
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        match column {
            "NAME" => Value::Text(&self.name),
            "TYPE" => Value::Aside(&self.kind),
            _ => Value::Aside(if self.in_file { "config file" } else { "own" }),
        }
    }

    fn short(&self) -> &str {
        &self.name
    }

    fn text(&self) -> String {
        format!("{} {}", self.name, self.kind)
    }
}

impl Entry for LogLine {
    const COLUMNS: &'static [Column] = &[
        Column::text("TIME", Length(15)),
        Column::text("LEVEL", Length(10)).descending().from(70),
        Column::text("SOURCE", Length(18)).from(50),
        Column::text("MESSAGE", Fill(1)),
    ];

    fn key(&self) -> u64 {
        hash((self.time, &self.source, &self.message))
    }

    fn value(&self, column: &str, _now: i64) -> Value<'_> {
        match column {
            "TIME" => Value::Moment(self.time),
            "LEVEL" => Value::Severity(self.severity),
            "SOURCE" => Value::Aside(&self.source),
            _ => Value::Text(&self.message),
        }
    }

    fn short(&self) -> &str {
        &self.source
    }

    fn text(&self) -> String {
        format!("{} {}", self.source, self.message)
    }

    fn severity(&self) -> Severity {
        self.severity
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketop_core::Process;

    #[test]
    fn titles_fit_with_the_arrow_for_sorting() {
        for columns in [
            Process::COLUMNS,
            Service::COLUMNS,
            Container::COLUMNS,
            Port::COLUMNS,
            UsageTotal::COLUMNS,
            Event::COLUMNS,
            Alert::COLUMNS,
            Rule::COLUMNS,
            ReceiverInfo::COLUMNS,
            LogLine::COLUMNS,
        ] {
            for column in columns {
                if let Length(width) = column.width {
                    assert!(column.name.len() < width.into(), "{}", column.name);
                }
            }
        }
    }
}
