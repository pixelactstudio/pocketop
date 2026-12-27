use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Instant;

#[cfg(not(target_os = "linux"))]
use sysinfo::Components;
use sysinfo::{Networks, System};

use crate::containers::Containers;
use crate::disks::Disks;
use crate::ports::Ports;
use crate::processes::{Processes, elapsed, rate};
use crate::services::Services;
use crate::{Cpu, Fan, Memory, Needs, Network, Snapshot, Temperature, battery, gpu};

/// Keeps the previous reading of every counter, so rates and CPU usage can be worked out.
///
/// CPU usage and rates are zero on the first reading. Leave at least 200 ms between readings.
/// Create and use it on the same thread, because Windows ties the temperature sensors to one.
pub struct Collector {
    system: System,
    disks: Disks,
    /// Bytes received and sent by each interface at the last reading.
    network_totals: HashMap<String, (u64, u64)>,
    /// Missing when the system exposes no sensors.
    #[cfg(not(target_os = "linux"))]
    components: Option<Components>,
    #[cfg(target_os = "linux")]
    sensors: crate::sensors::Sensors,
    gpus: gpu::Gpus,
    #[cfg(any(target_os = "linux", windows))]
    cpu_usage: crate::cpu::Usage,
    #[cfg(target_os = "linux")]
    power: crate::power::Power,
    processes: Processes,
    services: Services,
    containers: Containers,
    ports: Ports,
    networks_read_at: Option<Instant>,
    /// Also read which programs use the memory of graphics cards. Only for a screen that shows them,
    /// because the history does not have it.
    pub gpu_programs: bool,
    /// Also read the clock speed of the processor, on Linux. Only for a screen that shows it,
    /// because the history does not have it.
    pub clock: bool,
}

impl Collector {
    pub fn new() -> Result<Self, sysinfo::Error> {
        Ok(Self {
            system: System::new()?,
            disks: Disks::default(),
            network_totals: HashMap::new(),
            #[cfg(not(target_os = "linux"))]
            components: Components::new().ok(),
            #[cfg(target_os = "linux")]
            sensors: crate::sensors::Sensors::default(),
            gpus: gpu::Gpus::default(),
            #[cfg(any(target_os = "linux", windows))]
            cpu_usage: crate::cpu::Usage::default(),
            #[cfg(target_os = "linux")]
            power: crate::power::Power::default(),
            #[cfg(target_os = "linux")]
            processes: Processes::new(),
            #[cfg(not(target_os = "linux"))]
            processes: Processes::new()?,
            services: Services::default(),
            containers: Containers::default(),
            ports: Ports::default(),
            networks_read_at: None,
            gpu_programs: false,
            clock: false,
        })
    }

    pub fn collect(&mut self, needs: Needs) -> Snapshot {
        let time = crate::now();
        // These take names, memory and groups from the processes.
        let need_processes = needs.containers || needs.ports || (cfg!(windows) && needs.services);
        let mut processes = when(needs.processes || need_processes, || self.processes.read());
        #[cfg(target_os = "linux")]
        let groups = self.processes.containers();
        #[cfg(not(target_os = "linux"))]
        let groups = std::collections::HashMap::new();
        let services = when(needs.services, || self.services.read(&processes));
        let ports = when(needs.ports, || self.ports.read(&processes));
        let containers = when(needs.containers, || {
            self.containers.read(&groups, &processes)
        });
        if needs.processes {
            self.containers.name(&groups, &mut processes);
        } else {
            processes.clear();
        }
        let (temperatures, fans) = self.sensors(needs.temperatures, needs.fans);
        Snapshot {
            time,
            uptime_secs: System::uptime().unwrap_or(0),
            cpu: needs.cpu.then(|| self.cpu()),
            memory: needs.memory.then(|| self.memory()).flatten(),
            disks: when(needs.disks, || self.disks.read()),
            networks: when(needs.networks, || self.networks()),
            temperatures,
            batteries: when(needs.batteries, battery::read),
            gpus: when(needs.gpus, || self.gpus.read(self.gpu_programs)),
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
        self.power.count();
    }

    /// Why the last reading does not have all containers.
    pub fn containers_missing(&self) -> Option<&str> {
        self.containers.missing()
    }

    fn cpu(&mut self) -> Cpu {
        // On Linux and Windows only for the name.
        if cfg!(target_os = "macos") || self.system.cpus().is_empty() {
            self.system.refresh_cpu_usage();
        }
        let cores = self.system.cpus();
        let model = cores.first().map(|core| core.brand().trim().to_owned());
        #[cfg(any(target_os = "linux", windows))]
        let measured = self.cpu_usage.read();
        #[cfg(not(any(target_os = "linux", windows)))]
        let measured = Cpu {
            usage: self.system.global_cpu_usage(),
            cores: cores.iter().map(|core| core.usage()).collect(),
            ..Cpu::default()
        };
        Cpu {
            model: model.unwrap_or_default(),
            load: (!cfg!(windows))
                .then(System::load_average)
                .and_then(Result::ok)
                .map(|load| [load.one, load.five, load.fifteen]),
            #[cfg(target_os = "linux")]
            watts: self.power.read(),
            #[cfg(target_os = "linux")]
            clock_mhz: self.clock.then(|| self.cpu_usage.clock()).flatten(),
            ..measured
        }
    }

    #[cfg(target_os = "linux")]
    fn memory(&mut self) -> Option<Memory> {
        crate::memory::read()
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

    fn networks(&mut self) -> Vec<Network> {
        // A new list every time: sysinfo keeps the addresses of an interface that lost them all.
        let Ok(list) = Networks::new_with_refreshed_list() else {
            return Vec::new();
        };
        let elapsed = elapsed(&mut self.networks_read_at);
        let mut totals = HashMap::new();
        let mut networks: Vec<_> = list
            .iter()
            .map(|(name, data)| {
                let name = name.to_string_lossy().into_owned();
                let now = (data.total_received(), data.total_transmitted());
                // A new interface has no rate yet.
                let before = self.network_totals.get(&name).copied().unwrap_or(now);
                totals.insert(name.clone(), now);
                Network {
                    physical: is_physical(&name),
                    down_rate: rate(now.0.saturating_sub(before.0), elapsed),
                    up_rate: rate(now.1.saturating_sub(before.1), elapsed),
                    down_total: now.0,
                    up_total: now.1,
                    addresses: addresses(data.ip_networks().iter().map(|ip| ip.addr)),
                    name,
                }
            })
            .collect();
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
        let (mut temperatures, fans) = self.sensors.read(temperatures, fans);
        #[cfg(not(target_os = "linux"))]
        let (mut temperatures, fans) = {
            let _ = fans;
            (when(temperatures, || self.temperatures()), Vec::new())
        };
        temperatures.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        (temperatures, fans)
    }

    #[cfg(not(target_os = "linux"))]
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

/// The addresses worth showing, IPv4 first. Most interfaces also have a link-local IPv6 one, which
/// only works on the cable that it is on.
fn addresses(found: impl Iterator<Item = IpAddr>) -> Vec<String> {
    let mut found: Vec<IpAddr> = found
        .filter(|ip| !matches!(ip, IpAddr::V6(ip) if ip.is_unicast_link_local()))
        .collect();
    found.sort_unstable();
    found.dedup();
    found.iter().map(IpAddr::to_string).collect()
}

fn is_physical(name: &str) -> bool {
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
