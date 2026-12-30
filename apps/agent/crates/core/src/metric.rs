//! Names for everything that can be drawn over time or watched by an alert.

use std::fmt;
use std::str::FromStr;

use crate::Snapshot;
use crate::types::wire;

macro_rules! metrics {
    ($($(#[$doc:meta])* $variant:ident = $name:literal,)*) => {
        /// A number the machine reports. One metric can have several readings, one per label.
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
            serde::Serialize, serde::Deserialize,
        )]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
        pub enum Metric {
            $($(#[$doc])* #[serde(rename = $name)] $variant,)*
        }

        impl Metric {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The name used in the config file, in the database and on the wire.
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)* }
            }
        }
    };
}

metrics! {
    CpuUsed = "cpu.used_percent",
    /// Label: core number.
    CpuCoreUsed = "cpu.core_used_percent",
    CpuLoad = "cpu.load",
    CpuPower = "cpu.watts",
    MemoryUsed = "memory.used_percent",
    MemoryBytes = "memory.used_bytes",
    SwapUsed = "swap.used_percent",
    /// Label: mount point.
    DiskUsed = "disk.used_percent",
    DiskFree = "disk.free_bytes",
    DiskRead = "disk.read_rate",
    DiskWrite = "disk.write_rate",
    /// Label: mount point. Percent of the time in which the disk had something to do.
    DiskBusy = "disk.busy_percent",
    /// Label: mount point. Percent used of the files that the file system can hold.
    DiskInodesUsed = "disk.inodes_used_percent",
    /// Label: mount point. 1 while a drive below says that it fails, otherwise 0.
    DiskFailing = "disk.failing",
    /// Label: mount point. Percent of the life of an SSD that is used.
    DiskWear = "disk.wear_percent",
    /// Label: interface. Only physical ones.
    NetworkDown = "network.down_rate",
    NetworkUp = "network.up_rate",
    /// Label: sensor.
    Temperature = "temperature.celsius",
    /// Label: GPU name.
    GpuUsed = "gpu.used_percent",
    GpuMemoryUsed = "gpu.memory_used_percent",
    GpuTemperature = "gpu.celsius",
    GpuPower = "gpu.watts",
    /// Label: fan. Turns per minute.
    FanSpeed = "fan.rpm",
    /// Label: battery number.
    BatteryCharge = "battery.percent",
    BatteryPower = "battery.watts",
    /// 1 while it runs down, otherwise 0.
    BatteryDischarging = "battery.discharging",
    /// Percent of its original capacity that a full battery still holds.
    BatteryHealth = "battery.health_percent",
    BatteryCycles = "battery.cycles",
}

impl fmt::Display for Metric {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

impl FromStr for Metric {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        Self::ALL
            .iter()
            .copied()
            .find(|metric| metric.name() == name)
            .ok_or_else(|| format!("unknown metric `{name}`"))
    }
}

wire! {
    pub struct Reading {
        pub metric: Metric,
        /// Which disk, interface, sensor or core. Empty when there is only one.
        pub label: String,
        pub value: f64,
    }
}

impl Snapshot {
    /// Every number in this snapshot, for history and alerts.
    pub fn readings(&self) -> Vec<Reading> {
        let mut readings = Vec::new();
        let mut add = |metric, label: &str, value: f64| {
            readings.push(Reading {
                metric,
                label: label.to_owned(),
                value,
            });
        };
        let percent = |part: u64, whole: u64| part as f64 / whole as f64 * 100.0;

        if let Some(cpu) = &self.cpu {
            add(Metric::CpuUsed, "", cpu.usage.into());
            for (index, core) in cpu.cores.iter().enumerate() {
                add(Metric::CpuCoreUsed, &index.to_string(), (*core).into());
            }
            if let Some([one, _, _]) = cpu.load {
                add(Metric::CpuLoad, "", one);
            }
            if let Some(watts) = cpu.watts {
                add(Metric::CpuPower, "", watts.into());
            }
        }
        if let Some(memory) = &self.memory {
            add(Metric::MemoryBytes, "", memory.used as f64);
            if memory.total > 0 {
                add(Metric::MemoryUsed, "", percent(memory.used, memory.total));
            }
            if memory.swap_total > 0 {
                let used = percent(memory.swap_used, memory.swap_total);
                add(Metric::SwapUsed, "", used);
            }
        }
        for disk in &self.disks {
            if disk.total > 0 {
                add(
                    Metric::DiskUsed,
                    &disk.mount,
                    percent(disk.used, disk.total),
                );
            }
            let free = disk.total.saturating_sub(disk.used);
            add(Metric::DiskFree, &disk.mount, free as f64);
            add(Metric::DiskRead, &disk.mount, disk.read_rate);
            add(Metric::DiskWrite, &disk.mount, disk.write_rate);
            if let Some(busy) = disk.busy {
                add(Metric::DiskBusy, &disk.mount, busy.into());
            }
            if let Some(inodes) = disk.inodes_used_percent {
                add(Metric::DiskInodesUsed, &disk.mount, inodes.into());
            }
            if let Some(health) = &disk.health {
                add(Metric::DiskFailing, &disk.mount, health.failing.into());
                if let Some(wear) = health.wear_percent {
                    add(Metric::DiskWear, &disk.mount, wear.into());
                }
            }
        }
        for network in self.networks.iter().filter(|network| network.physical) {
            add(Metric::NetworkDown, &network.name, network.down_rate);
            add(Metric::NetworkUp, &network.name, network.up_rate);
        }
        for sensor in &self.temperatures {
            add(Metric::Temperature, &sensor.label, sensor.celsius.into());
        }
        for fan in &self.fans {
            add(Metric::FanSpeed, &fan.label, fan.rpm.into());
        }
        for gpu in self.gpus.iter().filter(|gpu| !gpu.asleep) {
            if let Some(usage) = gpu.usage {
                add(Metric::GpuUsed, &gpu.name, usage.into());
            }
            if let (Some(used), Some(total @ 1..)) = (gpu.memory_used, gpu.memory_total) {
                add(Metric::GpuMemoryUsed, &gpu.name, percent(used, total));
            }
            if let Some(celsius) = gpu.celsius {
                add(Metric::GpuTemperature, &gpu.name, celsius.into());
            }
            if let Some(watts) = gpu.watts {
                add(Metric::GpuPower, &gpu.name, watts.into());
            }
        }
        for (index, battery) in self.batteries.iter().enumerate() {
            let label = index.to_string();
            add(Metric::BatteryCharge, &label, battery.percent.into());
            let discharging = battery.state == crate::BatteryState::Discharging;
            add(Metric::BatteryDischarging, &label, discharging.into());
            if let Some(watts) = battery.watts {
                add(Metric::BatteryPower, &label, watts.into());
            }
            if let Some(health) = battery.health {
                add(Metric::BatteryHealth, &label, health.into());
            }
            if let Some(cycles) = battery.cycles {
                add(Metric::BatteryCycles, &label, cycles.into());
            }
        }
        readings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Disk, DiskHealth, Memory, Network};

    #[test]
    fn names_parse_back() {
        for metric in Metric::ALL {
            assert_eq!(metric.name().parse(), Ok(*metric));
            assert_eq!(
                serde_json::to_string(metric).unwrap(),
                format!("\"{metric}\"")
            );
        }
        assert!("disk".parse::<Metric>().is_err());
    }

    #[test]
    fn readings_leave_out_what_has_no_meaning() {
        let snapshot = Snapshot {
            memory: Some(Memory {
                total: 200,
                used: 50,
                ..Memory::default()
            }),
            disks: vec![Disk {
                mount: "/".into(),
                total: 100,
                used: 90,
                busy: Some(12.0),
                health: Some(DiskHealth {
                    failing: true,
                    ..DiskHealth::default()
                }),
                ..Disk::default()
            }],
            networks: vec![Network {
                name: "docker0".into(),
                ..Network::default()
            }],
            ..Snapshot::default()
        };
        let readings = snapshot.readings();
        let find = |metric| readings.iter().find(|reading| reading.metric == metric);
        assert_eq!(find(Metric::MemoryUsed).unwrap().value, 25.0);
        assert_eq!(find(Metric::DiskUsed).unwrap().value, 90.0);
        assert_eq!(find(Metric::DiskFree).unwrap().value, 10.0);
        assert_eq!(find(Metric::DiskBusy).unwrap().value, 12.0);
        assert_eq!(find(Metric::DiskInodesUsed), None, "no fixed number");
        assert_eq!(find(Metric::DiskFailing).unwrap().value, 1.0);
        assert_eq!(find(Metric::DiskWear), None, "not an SSD");
        assert_eq!(find(Metric::SwapUsed), None, "there is no swap");
        assert_eq!(find(Metric::NetworkDown), None, "not physical");
        assert_eq!(find(Metric::CpuUsed), None, "not collected");
    }
}
