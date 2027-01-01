use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Instant;

#[cfg(not(any(target_os = "linux", windows)))]
use sysinfo::Components;
#[cfg(not(target_os = "linux"))]
use sysinfo::Networks;
use sysinfo::System;

use crate::containers::Containers;
use crate::disks::Disks;
#[cfg(target_os = "linux")]
use crate::interfaces::Interfaces;
#[cfg(target_os = "linux")]
use crate::kept::Kept;
use crate::ports::Ports;
use crate::processes::{Processes, elapsed, rate};
use crate::services::Services;
use crate::{
    Battery, Cpu, Ended, Fan, Memory, Needs, Network, Snapshot, Temperature, battery, gpu,
};

/// Keeps the previous reading of every counter, so rates and CPU usage can be worked out.
///
/// CPU usage and rates are zero on the first reading. Leave at least 200 ms between readings.
pub struct Collector {
    system: System,
    disks: Disks,
    #[cfg(target_os = "linux")]
    interfaces: Interfaces,
    #[cfg(target_os = "linux")]
    memory: crate::memory::Source,
    #[cfg(any(target_os = "linux", windows))]
    batteries: battery::Batteries,
    #[cfg(target_os = "linux")]
    uptime: Kept,
    #[cfg(target_os = "linux")]
    load: Kept,
    /// For the content of files, so that not every reading needs memory of its own.
    buffer: Vec<u8>,
    /// Bytes received and sent by each interface at the last reading.
    network_totals: HashMap<String, (u64, u64)>,
    /// Missing when the system exposes no sensors.
    #[cfg(not(any(target_os = "linux", windows)))]
    components: Option<Components>,
    #[cfg(any(target_os = "linux", windows))]
    sensors: crate::sensors::Sensors,
    #[cfg(windows)]
    libre_hardware: crate::libre_hardware::LibreHardware,
    #[cfg(windows)]
    crashes: crate::crashes::Crashes,
    #[cfg(target_os = "macos")]
    crashes: crate::crashes_macos::Crashes,
    gpus: gpu::Gpus,
    #[cfg(any(target_os = "linux", windows))]
    cpu_usage: crate::cpu::Usage,
    #[cfg(target_os = "linux")]
    power: crate::power::Power,
    processes: Processes,
    ended: Ended,
    services: Services,
    containers: Containers,
    ports: Ports,
    networks_read_at: Option<Instant>,
    /// What a screen shows right now. It gets a little more than the history has: which programs use the
    /// memory of graphics cards, the clock speed of the processor, and on Linux the memory of each
    /// service, what each worker of the kernel does, and who has a port that is only open to send
    /// something.
    pub screen: Needs,
    /// Also read what LibreHardwareMonitor says. Only on Windows.
    pub libre_hardware_monitor: bool,
}

impl Collector {
    pub fn new() -> Result<Self, sysinfo::Error> {
        Ok(Self {
            system: System::new()?,
            disks: Disks::default(),
            #[cfg(target_os = "linux")]
            interfaces: Interfaces::default(),
            #[cfg(target_os = "linux")]
            memory: crate::memory::Source::default(),
            #[cfg(any(target_os = "linux", windows))]
            batteries: battery::Batteries::default(),
            #[cfg(target_os = "linux")]
            uptime: Kept::new("/proc/uptime"),
            #[cfg(target_os = "linux")]
            load: Kept::new("/proc/loadavg"),
            buffer: Vec::new(),
            network_totals: HashMap::new(),
            #[cfg(not(any(target_os = "linux", windows)))]
            components: Components::new().ok(),
            #[cfg(any(target_os = "linux", windows))]
            sensors: crate::sensors::Sensors::default(),
            #[cfg(windows)]
            libre_hardware: Default::default(),
            #[cfg(not(target_os = "linux"))]
            crashes: Default::default(),
            gpus: gpu::Gpus::default(),
            #[cfg(any(target_os = "linux", windows))]
            cpu_usage: crate::cpu::Usage::default(),
            #[cfg(target_os = "linux")]
            power: crate::power::Power::default(),
            #[cfg(target_os = "linux")]
            processes: Processes::new(),
            #[cfg(not(target_os = "linux"))]
            processes: Processes::new()?,
            ended: Ended::default(),
            services: Services::default(),
            containers: Containers::default(),
            ports: Ports::default(),
            networks_read_at: None,
            screen: Needs::default(),
            libre_hardware_monitor: false,
        })
    }

    pub fn collect(&mut self, needs: Needs) -> Snapshot {
        let time = crate::now();
        // These take names, memory and groups from the processes.
        let need_processes =
            needs.containers || needs.ports || (cfg!(not(target_os = "linux")) && needs.services);
        let mut processes = when(needs.processes || need_processes, || {
            #[cfg(target_os = "linux")]
            return self.processes.read(self.screen.processes);
            #[cfg(not(target_os = "linux"))]
            self.processes.read()
        });
        #[cfg(target_os = "linux")]
        {
            self.ended = self.processes.take_ended();
            self.containers.name_crashes(&mut self.ended.crashes);
        }
        #[cfg(not(target_os = "linux"))]
        if needs.processes {
            self.ended.crashes = self.crashes.take();
        }
        #[cfg(target_os = "linux")]
        let groups = self.processes.containers();
        #[cfg(not(target_os = "linux"))]
        let groups = std::collections::HashMap::new();
        let services = when(needs.services, || {
            self.services.read(&processes, self.screen.services)
        });
        let ports = when(needs.ports, || {
            let every_owner = self.screen.ports;
            self.ports.read(&processes, every_owner, &mut self.buffer)
        });
        let containers = when(needs.containers, || {
            self.containers.read(&groups, &processes)
        });
        if needs.processes {
            self.containers.name(&groups, &mut processes);
        } else {
            processes.clear();
        }
        let (temperatures, fans) = self.sensors(needs.temperatures, needs.fans);
        let cpu = needs.cpu.then(|| self.cpu());
        #[cfg(windows)]
        let (cpu, temperatures, fans) = self.libre_hardware(needs, cpu, temperatures, fans);
        Snapshot {
            time,
            uptime_secs: self.uptime(),
            cpu,
            memory: needs.memory.then(|| self.memory()).flatten(),
            disks: when(needs.disks, || {
                self.disks.read(self.screen.disks, &mut self.buffer)
            }),
            networks: when(needs.networks, || self.networks()),
            temperatures,
            batteries: when(needs.batteries, || self.batteries()),
            gpus: when(needs.gpus, || self.gpus.read(self.screen.gpus)),
            processes,
            services,
            containers,
            ports,
            fans,
            // Whoever sees all readings of the processes fills it in.
            busiest: None,
        }
    }

    /// When to call [`Collector::count`] if there is no reading before.
    pub fn next_count(&self) -> Option<Instant> {
        #[cfg(target_os = "linux")]
        return self.power.next_count();
        #[cfg(not(target_os = "linux"))]
        None
    }

    /// Looks at counters that start over sooner than the longest time between two readings.
    pub fn count(&mut self) {
        #[cfg(target_os = "linux")]
        self.power.count(&mut self.buffer);
    }

    /// Why the last reading does not have all containers.
    pub fn containers_missing(&self) -> Option<&str> {
        self.containers.missing()
    }

    /// Adds what LibreHardwareMonitor knows better.
    #[cfg(windows)]
    fn libre_hardware(
        &mut self,
        needs: Needs,
        mut cpu: Option<Cpu>,
        mut temperatures: Vec<Temperature>,
        fans: Vec<Fan>,
    ) -> (Option<Cpu>, Vec<Temperature>, Vec<Fan>) {
        if !self.libre_hardware_monitor || !(needs.cpu || needs.temperatures || needs.fans) {
            return (cpu, temperatures, fans);
        }
        let found = self.libre_hardware.read();
        if let Some(cpu) = &mut cpu {
            cpu.watts = found.watts;
        }
        if needs.temperatures {
            temperatures.extend(found.temperatures);
            temperatures.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        }
        (cpu, temperatures, when(needs.fans, || found.fans))
    }

    /// Why the last reading has nothing from LibreHardwareMonitor, which the config asks for.
    pub fn libre_hardware_missing(&self) -> Option<&str> {
        #[cfg(windows)]
        if self.libre_hardware_monitor {
            return self.libre_hardware.problem();
        }
        None
    }

    /// How processes ended between the last two readings of them. On Linux only with the rights for it, on
    /// Windows and macOS only the crashes.
    pub fn take_ended(&mut self) -> Ended {
        std::mem::take(&mut self.ended)
    }

    fn cpu(&mut self) -> Cpu {
        // On Linux and Windows only for the name.
        if cfg!(target_os = "macos") || self.system.cpus().is_empty() {
            self.system.refresh_cpu_usage();
        }
        let cores = self.system.cpus();
        let model = cores.first().map(|core| core.brand().trim().to_owned());
        #[cfg(any(target_os = "linux", windows))]
        let measured = self.cpu_usage.read(
            #[cfg(target_os = "linux")]
            &mut self.buffer,
        );
        #[cfg(not(any(target_os = "linux", windows)))]
        let measured = Cpu {
            usage: self.system.global_cpu_usage(),
            cores: cores.iter().map(|core| core.usage()).collect(),
            ..Cpu::default()
        };
        Cpu {
            model: model.unwrap_or_default(),
            load: self.load(),
            #[cfg(target_os = "linux")]
            watts: self.power.read(&mut self.buffer),
            #[cfg(any(target_os = "linux", windows))]
            clock_mhz: match self.screen.cpu {
                true => self.cpu_usage.clock(
                    #[cfg(target_os = "linux")]
                    &mut self.buffer,
                ),
                false => None,
            },
            ..measured
        }
    }

    #[cfg(target_os = "linux")]
    fn memory(&mut self) -> Option<Memory> {
        self.memory.read(&mut self.buffer)
    }

    #[cfg(target_os = "linux")]
    fn batteries(&mut self) -> Vec<Battery> {
        self.batteries.read(&mut self.buffer)
    }

    #[cfg(windows)]
    fn batteries(&mut self) -> Vec<Battery> {
        self.batteries.read()
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    fn batteries(&mut self) -> Vec<Battery> {
        battery::read()
    }

    #[cfg(target_os = "linux")]
    fn uptime(&mut self) -> u64 {
        let text = self.uptime.read(&mut self.buffer);
        let seconds = text.and_then(|text| text.split('.').next()?.parse().ok());
        seconds.unwrap_or(0)
    }

    #[cfg(not(target_os = "linux"))]
    fn uptime(&mut self) -> u64 {
        System::uptime().unwrap_or(0)
    }

    #[cfg(target_os = "linux")]
    fn load(&mut self) -> Option<[f64; 3]> {
        let text = self.load.read(&mut self.buffer)?;
        let mut numbers = text.split(' ').map_while(|number| number.parse().ok());
        Some([numbers.next()?, numbers.next()?, numbers.next()?])
    }

    #[cfg(not(target_os = "linux"))]
    fn load(&mut self) -> Option<[f64; 3]> {
        let load = (!cfg!(windows)).then(System::load_average)?.ok()?;
        Some([load.one, load.five, load.fifteen])
    }

    #[cfg(not(target_os = "linux"))]
    fn memory(&mut self) -> Option<Memory> {
        self.system.refresh_memory();
        #[cfg(windows)]
        let (swap_total, swap_used) = crate::swap::read().unwrap_or_default();
        #[cfg(not(windows))]
        let (swap_total, swap_used) = (self.system.total_swap(), self.system.used_swap());
        Some(Memory {
            total: self.system.total_memory(),
            used: self.system.used_memory(),
            swap_total,
            swap_used,
            cache: None,
            // Windows only says what is available, which includes its cache.
            free: cfg!(target_os = "macos").then(|| self.system.free_memory()),
        })
    }

    /// All interfaces, without rates. Nothing when the system does not say.
    #[cfg(target_os = "linux")]
    fn interfaces(&mut self) -> Option<Vec<Network>> {
        self.interfaces.read(&mut self.buffer)
    }

    #[cfg(not(target_os = "linux"))]
    fn interfaces(&mut self) -> Option<Vec<Network>> {
        // A new list every time: sysinfo keeps the addresses of an interface that lost them all.
        let list = Networks::new_with_refreshed_list().ok()?;
        let interfaces = list.iter().map(|(name, data)| {
            let name = name.to_string_lossy().into_owned();
            Network {
                physical: is_physical(&name),
                down_rate: 0.0,
                up_rate: 0.0,
                down_total: data.total_received(),
                up_total: data.total_transmitted(),
                addresses: addresses(data.ip_networks().iter().map(|ip| ip.addr)),
                name,
            }
        });
        Some(interfaces.collect())
    }

    fn networks(&mut self) -> Vec<Network> {
        let Some(mut networks) = self.interfaces() else {
            return Vec::new();
        };
        let elapsed = elapsed(&mut self.networks_read_at);
        let mut totals = HashMap::new();
        for network in &mut networks {
            let now = (network.down_total, network.up_total);
            // A new interface has no rate yet.
            let before = self.network_totals.get(&network.name);
            let before = before.copied().unwrap_or(now);
            network.down_rate = rate(now.0.saturating_sub(before.0), elapsed);
            network.up_rate = rate(now.1.saturating_sub(before.1), elapsed);
            totals.insert(network.name.clone(), now);
        }
        self.network_totals = totals;
        // Inside a container every interface is virtual, so count all but loopback.
        if !networks.iter().any(|network| network.physical) {
            for network in &mut networks {
                network.physical = !network.name.starts_with("lo");
            }
        }
        networks.sort_by(|a, b| (!a.physical, &a.name).cmp(&(!b.physical, &b.name)));
        networks
    }

    fn sensors(&mut self, temperatures: bool, fans: bool) -> (Vec<Temperature>, Vec<Fan>) {
        #[cfg(target_os = "linux")]
        let (mut temperatures, fans) = self.sensors.read(temperatures, fans, &mut self.buffer);
        #[cfg(not(target_os = "linux"))]
        let (mut temperatures, fans) = {
            let _ = fans;
            (when(temperatures, || self.temperatures()), Vec::new())
        };
        temperatures.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        (temperatures, fans)
    }

    #[cfg(windows)]
    fn temperatures(&mut self) -> Vec<Temperature> {
        self.sensors.read()
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    fn temperatures(&mut self) -> Vec<Temperature> {
        let Some(components) = &mut self.components else {
            return Vec::new();
        };
        components.refresh(true);
        let found = components.iter().filter_map(|component| {
            Some(Temperature {
                label: component.label().trim().to_owned(),
                celsius: component
                    .temperature()
                    .filter(|celsius| !celsius.is_nan())?,
                critical: component.critical(),
            })
        });
        found.collect()
    }
}

pub(crate) fn when<T>(needed: bool, read: impl FnOnce() -> Vec<T>) -> Vec<T> {
    if needed { read() } else { Vec::new() }
}

/// Tells sensors with the same name apart, because each one has a history of its own. Leaves out
/// those without a value, but only after they were counted: the others must keep their names.
#[cfg(any(target_os = "linux", windows, test))]
pub(crate) fn distinct<T>(found: Vec<(String, Option<T>)>, mark: &str) -> Vec<(String, T)> {
    let mut seen = HashMap::new();
    let found = found.into_iter().filter_map(|(label, value)| {
        let count = seen.entry(label.clone()).or_insert(0);
        *count += 1;
        let label = match *count {
            1 => label,
            count => format!("{label}{mark}{count}"),
        };
        Some((label, value?))
    });
    found.collect()
}

/// The addresses worth showing, IPv4 first. Most interfaces also have a link-local IPv6 one, which
/// only works on the cable that it is on.
pub(crate) fn addresses(found: impl Iterator<Item = IpAddr>) -> Vec<String> {
    let mut found: Vec<IpAddr> = found
        .filter(|ip| !matches!(ip, IpAddr::V6(ip) if ip.is_unicast_link_local()))
        .collect();
    found.sort_unstable();
    found.dedup();
    found.iter().map(IpAddr::to_string).collect()
}

pub(crate) fn is_physical(name: &str) -> bool {
    if cfg!(target_os = "linux") {
        std::path::Path::new("/sys/class/net")
            .join(name)
            .join("device")
            .exists()
    } else if cfg!(target_os = "macos") {
        name.starts_with("en")
    } else {
        // sysinfo already leaves out software interfaces on Windows.
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_local_addresses_of_ipv6_are_left_out() {
        let found = [
            "2001:db8::7",
            "fe80::1",
            "192.0.2.7",
            "2001:db8::7",
            "169.254.1.1",
        ];
        let found = found.iter().map(|ip| ip.parse().unwrap());
        assert_eq!(
            addresses(found),
            ["169.254.1.1", "192.0.2.7", "2001:db8::7"]
        );
    }
}
