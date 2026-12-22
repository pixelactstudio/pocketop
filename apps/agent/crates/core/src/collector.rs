use std::collections::HashMap;
use std::time::Instant;

use sysinfo::{
    Components, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System, Uid, UpdateKind,
    Users,
};

use crate::{Cpu, Disk, Memory, Needs, Network, Process, Snapshot, Temperature, battery, gpu};

/// Keeps the previous reading of every counter, so rates and CPU usage can be worked out.
///
/// CPU usage and rates are zero on the first reading. Leave at least 200 ms between readings.
pub struct Collector {
    system: System,
    disks: Disks,
    networks: Networks,
    /// Missing when the system exposes no sensors.
    components: Option<Components>,
    users: Option<Users>,
    gpus: gpu::Gpus,
    /// Total bytes read and written per disk at the last reading.
    disk_totals: HashMap<String, (u64, u64)>,
    /// Milliseconds of CPU time per process at the last reading. A PID can be used again, so the
    /// start time is part of the key.
    cpu_times: HashMap<(u32, u64), u64>,
    disks_read_at: Option<Instant>,
    networks_read_at: Option<Instant>,
    processes_read_at: Option<Instant>,
}

impl Collector {
    pub fn new() -> Result<Self, sysinfo::Error> {
        Ok(Self {
            system: System::new()?,
            disks: Disks::new()?,
            networks: Networks::new()?,
            components: Components::new().ok(),
            users: None,
            gpus: gpu::Gpus::default(),
            disk_totals: HashMap::new(),
            cpu_times: HashMap::new(),
            disks_read_at: None,
            networks_read_at: None,
            processes_read_at: None,
        })
    }

    pub fn collect(&mut self, needs: Needs) -> Snapshot {
        Snapshot {
            time: crate::now(),
            uptime_secs: System::uptime().unwrap_or(0),
            cpu: needs.cpu.then(|| self.cpu()),
            memory: needs.memory.then(|| self.memory()),
            disks: when(needs.disks, || self.disks()),
            networks: when(needs.networks, || self.networks()),
            temperatures: when(needs.temperatures, || self.temperatures()),
            batteries: when(needs.batteries, battery::read),
            gpus: when(needs.gpus, || self.gpus.read()),
            processes: when(needs.processes, || self.processes()),
            ..Snapshot::default()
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
            // Read-only mounts on Linux are images, such as AppImages. They are always 100% full.
            let is_image = cfg!(target_os = "linux") && disk.is_read_only();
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

    fn processes(&mut self) -> Vec<Process> {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .without_tasks()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let elapsed = elapsed(&mut self.processes_read_at);
        // shortcut: read once, so a user created later shows as a number until restart.
        if self.users.is_none() {
            self.users = Users::new_with_refreshed_list().ok();
        }
        let user_name = |id: &Uid| {
            // Windows calls it by the name of the computer.
            if cfg!(windows) && id.to_string() == "S-1-5-18" {
                return Some("SYSTEM".to_owned());
            }
            Some(self.users.as_ref()?.get_user_by_id(id)?.name().to_owned())
        };

        let mut cpu_times = HashMap::new();
        let processes = self
            .system
            .processes()
            .values()
            // On Windows, PID 0 is not a process. It stands for the time the CPU is idle.
            .filter(|process| !cfg!(windows) || process.pid().as_u32() != 0)
            .map(|process| {
                let name = process.name().to_string_lossy().into_owned();
                let mut command = String::new();
                for (index, part) in process.cmd().iter().enumerate() {
                    let part = part.to_string_lossy();
                    if index == 0 {
                        command.push_str(without_directory(&part));
                    } else {
                        command.push(' ');
                        command.push_str(&part);
                    }
                }
                if command.is_empty() {
                    command.clone_from(&name);
                }
                let usage = process.disk_usage();
                // sysinfo's own CPU usage is wrong for the first two readings on Windows, and
                // after a break on Linux.
                let key = (process.pid().as_u32(), process.start_time());
                let cpu_time = process.accumulated_cpu_time();
                let before = self.cpu_times.get(&key).copied().unwrap_or(0);
                cpu_times.insert(key, cpu_time);
                Process {
                    pid: process.pid().as_u32(),
                    parent: process.parent().map(|pid| pid.as_u32()),
                    command,
                    name,
                    user: process
                        .user_id()
                        .map(|id| user_name(id).unwrap_or_else(|| id.to_string()))
                        .unwrap_or_default(),
                    // Milliseconds per second, so a tenth of that is the percentage.
                    cpu: (rate(cpu_time.saturating_sub(before), elapsed) / 10.0) as f32,
                    memory: process.memory(),
                    read_rate: rate(usage.read_bytes, elapsed),
                    write_rate: rate(usage.written_bytes, elapsed),
                    started: process.start_time(),
                    ..Process::default()
                }
            })
            .collect();
        self.cpu_times = cpu_times;
        processes
    }
}

fn when<T>(needed: bool, read: impl FnOnce() -> Vec<T>) -> Vec<T> {
    if needed { read() } else { Vec::new() }
}

/// Seconds since the last call, or nothing on the first one.
fn elapsed(last: &mut Option<Instant>) -> Option<f64> {
    last.replace(Instant::now())
        .map(|last| last.elapsed().as_secs_f64())
}

/// Bytes per second. The first reading has nothing to compare with, so its rate is zero.
fn rate(bytes: u64, elapsed: Option<f64>) -> f64 {
    match elapsed {
        Some(seconds) if seconds > 0.0 => bytes as f64 / seconds,
        _ => 0.0,
    }
}

/// `/opt/app/tool` becomes `tool`. The path would fill the space where the arguments go.
fn without_directory(program: &str) -> &str {
    let is_path = program.starts_with('/') || program.get(1..3) == Some(":\\");
    if !is_path {
        // Such as `sshd: user@pts/0`, a title the program chose itself.
        return program;
    }
    // Chromium and others put all arguments into the first one, and those can hold paths too.
    let path = program.split(" -").next().unwrap_or(program);
    let start = path.rfind(['/', '\\']).map_or(0, |slash| slash + 1);
    if start == program.len() {
        program
    } else {
        &program[start..]
    }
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
    fn rate_needs_two_readings() {
        assert_eq!(rate(5_000, None), 0.0);
        assert_eq!(rate(5_000, Some(0.0)), 0.0);
        assert_eq!(rate(5_000, Some(2.0)), 2_500.0);
    }

    #[test]
    fn directories_are_left_out_of_programs_only() {
        for (program, short) in [
            ("/usr/bin/bash", "bash"),
            (r"C:\Program Files\App\app.exe", "app.exe"),
            ("/opt/My App/app --dir=/tmp/x", "app --dir=/tmp/x"),
            ("sshd: dev@pts/0", "sshd: dev@pts/0"),
            ("./tool", "./tool"),
            ("/", "/"),
            ("é", "é"),
            ("", ""),
        ] {
            assert_eq!(without_directory(program), short);
        }
    }
}
