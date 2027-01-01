//! `pocketop metrics`: the current readings once, in the text format of Prometheus. It asks no
//! agent and opens no port.

use std::collections::HashSet;
use std::io::{Write, stdout};
use std::thread::sleep;
use std::time::Duration;

use pocketop_core::{Collector, Metric, Needs, Reading};

use crate::Result;

/// Processor use and rates are worked out over this time.
const OVER: Duration = Duration::from_secs(1);

pub fn print() -> Result {
    // Everything that has a metric.
    let needs = Needs {
        cpu: true,
        memory: true,
        disks: true,
        networks: true,
        temperatures: true,
        batteries: true,
        gpus: true,
        fans: true,
        ..Needs::default()
    };
    let mut collector = Collector::new()?;
    let config = pocketop_config::Config::load(&pocketop_config::path()).unwrap_or_default();
    collector.libre_hardware_monitor = config.sensors.libre_hardware_monitor;
    collector.collect(needs);
    sleep(OVER);
    let readings = collector.collect(needs).readings();
    stdout().write_all(text(&readings).as_bytes())?;
    Ok(())
}

/// All readings of one metric have to be together, and no two can have the same label, or
/// Prometheus takes none of it.
fn text(readings: &[Reading]) -> String {
    let mut text = String::new();
    for metric in Metric::ALL {
        let name = format!("pocketop_{}", metric.name().replace('.', "_"));
        let mut labels = HashSet::new();
        let found = readings
            .iter()
            .filter(|reading| reading.metric == *metric && labels.insert(&reading.label));
        for (index, reading) in found.enumerate() {
            if index == 0 {
                text += &format!("# TYPE {name} gauge\n");
            }
            let label = reading
                .label
                .replace('\\', r"\\")
                .replace('"', "\\\"")
                .replace('\n', r"\n");
            let label = if label.is_empty() {
                label
            } else {
                format!("{{name=\"{label}\"}}")
            };
            text += &format!("{name}{label} {}\n", reading.value);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_what_prometheus_reads() {
        let reading = |metric, label: &str, value| Reading {
            metric,
            label: label.into(),
            value,
        };
        let readings = [
            reading(Metric::DiskUsed, "/", 44.5),
            reading(Metric::CpuUsed, "", 12.0),
            reading(Metric::DiskUsed, "C:\\ \"a\"\n", 1.0),
            reading(Metric::DiskUsed, "/", 99.0),
        ];
        let expected = r#"# TYPE pocketop_cpu_used_percent gauge
pocketop_cpu_used_percent 12
# TYPE pocketop_disk_used_percent gauge
pocketop_disk_used_percent{name="/"} 44.5
pocketop_disk_used_percent{name="C:\\ \"a\"\n"} 1
"#;
        assert_eq!(text(&readings), expected);
    }
}
