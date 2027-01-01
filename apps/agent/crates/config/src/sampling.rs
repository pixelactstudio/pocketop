use serde::Deserialize;

use crate::Period;

/// How often things are read.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sampling {
    /// CPU, memory, disks, network and sensors while nobody is watching.
    pub system: Period,
    /// Processes, services and ports while nobody is watching.
    pub processes: Period,
    /// Everything on screen while someone is watching.
    pub live: Period,
    /// How long history stays in memory before it is written to disk in one go.
    pub write: Period,
}

impl Default for Sampling {
    fn default() -> Self {
        Self {
            system: Period::seconds(10),
            processes: Period::seconds(30),
            live: Period::seconds(1),
            write: Period::seconds(60),
        }
    }
}

impl Sampling {
    pub(crate) fn check(&self, problems: &mut Vec<String>) {
        let limits = [
            ("system", self.system, 1_000, 600_000),
            ("processes", self.processes, 1_000, 3_600_000),
            ("live", self.live, 250, 60_000),
            ("write", self.write, 1_000, 3_600_000),
        ];
        for (name, period, smallest, largest) in limits {
            if !(smallest..=largest).contains(&period.millis()) {
                problems.push(format!(
                    "sampling.{name} must be between {}s and {}s",
                    smallest as f64 / 1e3,
                    largest / 1000
                ));
            }
        }
    }
}

/// Where else sensors are read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sensors {
    /// The web server of LibreHardwareMonitor, on this machine. Only on Windows.
    pub libre_hardware_monitor: bool,
}

/// What gets recorded in the background. A live screen always reads what it shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Collectors {
    pub temperatures: bool,
    pub gpus: bool,
    pub processes: bool,
    /// Network use per process and remote address.
    pub traffic: bool,
    pub services: bool,
    pub ports: bool,
    /// Only works with access to the Docker or Podman socket, which amounts to full control of the machine.
    pub containers: bool,
}

impl Default for Collectors {
    fn default() -> Self {
        Self {
            temperatures: true,
            gpus: true,
            processes: true,
            traffic: true,
            services: true,
            ports: true,
            containers: true,
        }
    }
}
