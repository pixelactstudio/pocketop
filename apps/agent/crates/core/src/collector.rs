use std::collections::HashMap;
use std::time::Instant;

use sysinfo::{Components, Disks, Networks, System};

use crate::containers::Containers;
use crate::ports::Ports;
use crate::processes::{Processes, elapsed, rate};
use crate::services::Services;
use crate::{Cpu, Disk, Memory, Needs, Network, Snapshot, Temperature, battery, gpu};

/// Keeps the previous reading of every counter, so rates and CPU usage can be worked out.
///
/// CPU usage and rates are zero on the first reading. Leave at least 200 ms between readings.
/// Create and use it on the same thread, because Windows ties the temperature sensors to one.
pub struct Collector {
    system: System,
    disks: Disks,
    networks: Networks,
    /// Missing when the system exposes no sensors.
    components: Option<Components>,
    gpus: gpu::Gpus,
    processes: Processes,
    services: Services,
    containers: Containers,
    ports: Ports,
    /// Total bytes read and written per disk at the last reading.
    disk_totals: HashMap<String, (u64, u64)>,
    disks_read_at: Option<Instant>,
    networks_read_at: Option<Instant>,
}

impl Collector {
    pub fn new() -> Result<Self, sysinfo::Error> {
        Ok(Self {
            system: System::new()?,
            disks: Disks::new()?,
            networks: Networks::new()?,
            components: Components::new().ok(),
            gpus: gpu::Gpus::default(),
            #[cfg(target_os = "linux")]
            processes: Processes::new(),
            #[cfg(not(target_os = "linux"))]
            processes: Processes::new()?,
            services: Services::default(),
            containers: Containers::default(),
            ports: Ports::default(),
            disk_totals: HashMap::new(),
            disks_read_at: None,
            networks_read_at: None,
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
        let groups = HashMap::new();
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
        Snapshot {
            time,
            uptime_secs: System::uptime().unwrap_or(0),
            cpu: needs.cpu.then(|| self.cpu()),
            memory: needs.memory.then(|| self.memory()),
            disks: when(needs.disks, || self.disks()),
            networks: when(needs.networks, || self.networks()),
            temperatures: when(needs.temperatures, || self.temperatures()),
            batteries: when(needs.batteries, battery::read),
            gpus: when(needs.gpus, || self.gpus.read()),
            processes,
            services,
            containers,
            ports,
        }
    }

    fn cpu(&mut self) -> Cpu {
        self.system.refresh_cpu_usage();
        let cores = self.system.cpus();
        Cpu {
            model: cores
                .first()
                .map(|core| core.brand().trim().to_owned())
                .unwrap_or_default(),
            usage: self.system.global_cpu_usage(),
            cores: cores.iter().map(|core| core.usage()).collect(),
            load: (!cfg!(windows))
                .then(System::load_average)
                .and_then(Result::ok)
                .map(|load| [load.one, load.five, load.fifteen]),
        }
    }

    fn memory(&mut self) -> Memory {
        self.system.refresh_memory();
        Memory {
            total: self.system.total_memory(),
            used: self.system.used_memory(),
            swap_total: self.system.total_swap(),
            swap_used: self.system.used_swap(),
        }
    }

    fn disks(&mut self) -> Vec<Disk> {
        self.disks.refresh(true);
        let elapsed = elapsed(&mut self.disks_read_at);
        let mut sorted: Vec<_> = self.disks.iter().collect();
        sorted.sort_by_key(|disk| disk.mount_point());

        let mut totals = HashMap::new();
        let mut disks = Vec::new();
        for disk in sorted {
            let mount = disk.mount_point().to_string_lossy().into_owned();
            // One device can be mounted many times, such as btrfs subvolumes. Windows names are
            // volume labels, which are often empty, so there the drive letter is the key.
            let key = if cfg!(windows) {
                mount.clone()
            } else {
                disk.name().to_string_lossy().into_owned()
            };
            // Images, such as AppImages, are always 100% full. A read-only mount alone says
            // nothing: the service of the agent sees every disk that way.
            let kind = disk.file_system().to_string_lossy();
            let is_image = cfg!(target_os = "linux")
                && disk.is_read_only()
                && (kind.starts_with("fuse.")
                    || ["erofs", "iso9660", "squashfs"].contains(&&*kind));
            if disk.total_space() == 0 || is_image || totals.contains_key(&key) {
                continue;
            }
            let usage = disk.usage();
            let now = (usage.total_read_bytes, usage.total_written_bytes);
            // A disk that was just attached reports everything since boot, so it starts at zero.
            let before = self.disk_totals.get(&key).copied().unwrap_or(now);
            disks.push(Disk {
                mount,
                total: disk.total_space(),
                used: disk.total_space().saturating_sub(disk.available_space()),
                read_rate: rate(now.0.saturating_sub(before.0), elapsed),
                write_rate: rate(now.1.saturating_sub(before.1), elapsed),
            });
            totals.insert(key, now);
        }
        self.disk_totals = totals;
        disks
    }

    fn networks(&mut self) -> Vec<Network> {
        self.networks.refresh(true);
        let elapsed = elapsed(&mut self.networks_read_at);
        let mut networks: Vec<_> = self
            .networks
            .iter()
            .map(|(name, data)| {
                let name = name.to_string_lossy().into_owned();
                Network {
                    physical: is_physical(&name),
                    down_rate: rate(data.received(), elapsed),
                    up_rate: rate(data.transmitted(), elapsed),
                    down_total: data.total_received(),
                    up_total: data.total_transmitted(),
                    name,
                }
            })
            .collect();
        // Inside a container every interface is virtual, so count all but loopback.
        if !networks.iter().any(|network| network.physical) {
            for network in &mut networks {
                network.physical = !network.name.starts_with("lo");
            }
        }
        networks.sort_by(|a, b| (!a.physical, &a.name).cmp(&(!b.physical, &b.name)));
        networks
    }

    fn temperatures(&mut self) -> Vec<Temperature> {
        let Some(components) = &mut self.components else {
            return Vec::new();
        };
        components.refresh(true);
        let mut temperatures: Vec<_> = components
            .iter()
            .filter_map(|component| {
                Some(Temperature {
                    label: component.label().trim().to_owned(),
                    celsius: component
                        .temperature()
                        .filter(|celsius| !celsius.is_nan())?,
                    critical: component.critical(),
                })
            })
            .collect();
        temperatures.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        temperatures
    }
}

fn when<T>(needed: bool, read: impl FnOnce() -> Vec<T>) -> Vec<T> {
    if needed { read() } else { Vec::new() }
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
