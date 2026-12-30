use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

use crate::load::{DAY, GB, HOUR, Load, MB, MINUTE, SECOND, chance, is_off, loads, noise};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A workstation with 32 cores, 12 drives and four graphics cards, and 13 months of records.
    Busy,
    /// An old laptop as a server at home: 4 cores, one drive, a battery, and 40 days of records.
    Quiet,
    /// 128 cores, and the readings that not every system has, such as clock speed and power.
    Huge,
}

pub struct Machine {
    pub kind: Kind,
    /// Without one there is no past and there are no alerts.
    pub agent: bool,
    /// Adds names that try to give commands to the terminal.
    pub nasty: bool,
    /// Questions that fail, such as `alertRules`.
    pub broken: Vec<String>,
    start: i64,
    pub(crate) gone: HashSet<u32>,
    pub(crate) off: HashSet<String>,
}

/// PID, parent, name, command, user, service, container, and which share of which load it has.
type Row = (
    u32,
    Option<u32>,
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    (&'static str, f64),
);

const NOTHING: (&str, f64) = ("", 0.0);

#[rustfmt::skip]
const PROCESSES: [Row; 46] = [
    (1, None, "systemd", "/usr/lib/systemd/systemd --switched-root --system", "root", None, None, NOTHING),
    (2, None, "kthreadd", "kthreadd", "root", None, None, NOTHING),
    (17, Some(2), "ksoftirqd/0", "ksoftirqd/0", "root", None, None, NOTHING),
    (412, Some(1), "systemd-journald", "/usr/lib/systemd/systemd-journald", "root", Some("systemd-journald.service"), None, NOTHING),
    (640, Some(1), "NetworkManager", "/usr/bin/NetworkManager --no-daemon", "root", Some("NetworkManager.service"), None, NOTHING),
    (688, Some(1), "dockerd", "/usr/bin/dockerd -H fd://", "root", Some("docker.service"), None, ("dockerd", 1.0)),
    (701, Some(1), "sshd", "sshd: /usr/bin/sshd -D [listener]", "root", Some("sshd.service"), None, NOTHING),
    (833, Some(1), "nginx", "nginx: master process /usr/bin/nginx", "root", Some("nginx.service"), None, ("nginx", 0.1)),
    (834, Some(833), "nginx", "nginx: worker process", "http", Some("nginx.service"), None, ("nginx", 0.6)),
    (835, Some(833), "nginx", "nginx: worker process", "http", Some("nginx.service"), None, ("nginx", 0.3)),
    (902, Some(1), "postgres", "/usr/bin/postgres -D /var/lib/postgres/data", "postgres", Some("postgresql.service"), None, ("postgres", 0.4)),
    (911, Some(902), "postgres", "postgres: walwriter", "postgres", Some("postgresql.service"), None, ("postgres", 0.1)),
    (1207, Some(902), "postgres", "postgres: photos photos 172.18.0.4(51822) idle", "postgres", Some("postgresql.service"), None, ("postgres", 0.35)),
    (1208, Some(902), "postgres", "postgres: recipes recipes 172.18.0.7(40112) idle", "postgres", Some("postgresql.service"), None, ("postgres", 0.15)),
    (955, Some(1), "jellyfin", "/usr/bin/jellyfin --datadir /var/lib/jellyfin", "jellyfin", Some("jellyfin.service"), None, ("jellyfin", 0.12)),
    (9120, Some(955), "ffmpeg", "ffmpeg -hwaccel vaapi -i /media/films/holiday.mkv -c:v h264", "jellyfin", Some("jellyfin.service"), None, ("jellyfin", 0.88)),
    (1604, Some(688), "node", "node server.js --port 2283", "ana", None, Some("photos"), ("photos", 0.3)),
    (1631, Some(1604), "python3", "python3 -m photos.recognize --all", "ana", None, Some("photos"), ("photos", 0.7)),
    (1655, Some(688), "redis-server", "redis-server *:6379", "ana", None, Some("photos-cache"), NOTHING),
    (1702, Some(688), "python3", "python3 -m homeassistant --config /config", "root", None, Some("home-assistant"), ("home-assistant", 1.0)),
    (1788, Some(688), "node", "node recipes/index.js", "ana", None, Some("recipes"), NOTHING),
    (4768, Some(1), "tailscaled", "/usr/sbin/tailscaled --state=/var/lib/tailscale/tailscaled.state", "root", Some("tailscaled.service"), None, ("tailscaled", 1.0)),
    (4941, Some(1), "sway", "/usr/bin/sway", "ana", None, None, ("sway", 1.0)),
    (5114, Some(4941), "foot", "foot --server", "ana", None, None, NOTHING),
    (5287, Some(5114), "fish", "/usr/bin/fish", "ana", None, None, NOTHING),
    (5301, Some(5114), "fish", "/usr/bin/fish", "ana", None, None, NOTHING),
    (5460, Some(5301), "nvim", "nvim src/main.rs", "ana", None, None, NOTHING),
    (5633, Some(5460), "rust-analyzer", "rust-analyzer", "ana", None, None, ("rust-analyzer", 1.0)),
    (5806, Some(5287), "cargo", "cargo build --release", "ana", None, None, ("cargo", 1.0)),
    (5979, Some(5806), "rustc", "rustc --crate-name engine --edition=2024 -C opt-level=3", "ana", None, None, ("rustc", 0.36)),
    (6152, Some(5806), "rustc", "rustc --crate-name render --edition=2024 -C opt-level=3", "ana", None, None, ("rustc", 0.27)),
    (6163, Some(5806), "rustc", "rustc --crate-name audio --edition=2024 -C opt-level=3", "ana", None, None, ("rustc", 0.2)),
    (6171, Some(5806), "rustc", "rustc --crate-name physics --edition=2024 -C opt-level=3", "ana", None, None, ("rustc", 0.17)),
    (6325, Some(4941), "firefox", "/usr/lib/firefox/firefox", "ana", None, None, ("firefox", 0.35)),
    (6498, Some(6325), "firefox", "firefox -contentproc -isForBrowser tab", "ana", None, None, ("firefox", 0.3)),
    (6511, Some(6325), "firefox", "firefox -contentproc -isForBrowser tab", "ana", None, None, ("firefox", 0.2)),
    (6530, Some(6325), "firefox", "firefox -contentproc gpu", "ana", None, None, ("firefox", 0.15)),
    (6671, Some(1), "syncthing", "/usr/bin/syncthing serve --no-browser", "ana", Some("syncthing.service"), None, ("syncthing", 1.0)),
    (6844, Some(1), "mpd", "/usr/bin/mpd --systemd", "ana", Some("mpd.service"), None, ("mpd", 1.0)),
    (7017, Some(1), "pocketop", "pocketop agent", "pocketop", Some("pocketop.service"), None, ("pocketop", 1.0)),
    (7102, Some(1), "ollama", "/usr/bin/ollama serve", "ollama", Some("ollama.service"), None, ("ollama", 1.0)),
    (7200, Some(1), "restic", "restic backup /data/3", "root", Some("backup.service"), None, ("restic", 1.0)),
    (7311, Some(1), "cupsd", "/usr/bin/cupsd -l", "root", Some("cups.service"), None, NOTHING),
    (7402, Some(1), "pipewire", "/usr/bin/pipewire", "ana", None, None, NOTHING),
    (7403, Some(1), "wireplumber", "/usr/bin/wireplumber", "ana", None, None, NOTHING),
    (7501, Some(1), "smartd", "/usr/bin/smartd -n", "root", Some("smartd.service"), None, NOTHING),
];

#[rustfmt::skip]
const SERVICES: [(&str, &str, &str); 34] = [
    ("NetworkManager", "Network Manager", "running"), ("backup", "Nightly backup of the photos", "stopped"),
    ("backup-check", "Reads the last backup again", "failed"), ("cups", "Printers", "running"),
    ("docker", "Docker Application Container Engine", "running"), ("jellyfin", "Jellyfin Media Server", "running"),
    ("mpd", "Music Player Daemon", "running"), ("nginx", "A high performance web server and a reverse proxy server", "running"),
    ("ollama", "Ollama Service", "running"), ("pocketop", "Pocketop agent", "running"),
    ("postgresql", "PostgreSQL database server", "running"), ("smartd", "Self Monitoring and Reporting Technology Daemon", "running"),
    ("sshd", "OpenSSH Daemon", "running"), ("syncthing", "Open Source Continuous File Synchronization", "running"),
    ("systemd-journald", "Journal Service", "running"), ("tailscaled", "Tailscale node agent", "running"),
    ("auditd", "Security Auditing Service", "stopped"), ("bluetooth", "Bluetooth service", "stopped"),
    ("emergency", "Emergency Shell", "stopped"), ("fstrim", "Discard unused blocks", "stopped"),
    ("getty@tty1", "Getty on tty1", "running"), ("ip6tables", "IPv6 Packet Filtering Framework", "stopped"),
    ("iptables", "IPv4 Packet Filtering Framework", "stopped"), ("ldconfig", "Rebuild Dynamic Linker Cache", "stopped"),
    ("logrotate", "Rotate log files", "stopped"), ("man-db", "Daily man-db regeneration", "stopped"),
    ("nftables", "Netfilter Tables", "stopped"), ("reflector", "Refresh the list of mirrors", "stopped"),
    ("rescue", "Rescue Shell", "stopped"), ("systemd-boot-update", "Update of the boot loader", "stopped"),
    ("systemd-fsck-root", "File System Check on Root Device", "stopped"), ("systemd-timesyncd", "Network Time Synchronization", "running"),
    ("systemd-udevd", "Rule-based Manager for Device Events", "running"), ("wpa_supplicant", "WPA supplicant", "running"),
];

const CONTAINERS: [(&str, &str, &str, bool, &str); 6] = [
    (
        "4f1c9a02be77",
        "photos",
        "ghcr.io/photos/server:2.4",
        true,
        "Up 7 days (healthy)",
    ),
    ("81d0b7f3a6c5", "photos-cache", "redis:8", true, "Up 7 days"),
    (
        "c22e51d9f048",
        "home-assistant",
        "homeassistant/home-assistant:stable",
        true,
        "Up 2 days",
    ),
    (
        "09ab7e6d3f21",
        "recipes",
        "recipes:latest",
        true,
        "Up 3 hours",
    ),
    (
        "77c4f2e18b90",
        "recipes-test",
        "recipes:latest",
        false,
        "Exited (1) 5 days ago",
    ),
    (
        "e5d30c9a4417",
        "old-wiki",
        "wiki:1.38",
        false,
        "Exited (0) 3 weeks ago",
    ),
];

const PORTS: [(&str, &str, u16, Option<u32>); 14] = [
    ("tcp", "0.0.0.0", 22, Some(701)),
    ("tcp", "0.0.0.0", 80, Some(833)),
    ("tcp", "0.0.0.0", 443, Some(833)),
    ("tcp", "127.0.0.1", 631, Some(7311)),
    ("tcp", "0.0.0.0", 2283, Some(688)),
    ("tcp", "127.0.0.1", 5432, Some(902)),
    ("tcp", "127.0.0.1", 6379, Some(688)),
    ("tcp", "0.0.0.0", 8096, Some(955)),
    ("tcp", "0.0.0.0", 8123, Some(688)),
    ("tcp", "0.0.0.0", 9925, Some(688)),
    ("tcp", "127.0.0.1", 11434, Some(7102)),
    ("tcp", "0.0.0.0", 22000, Some(6671)),
    ("udp", "0.0.0.0", 5353, None),
    ("udp", "0.0.0.0", 41641, Some(4768)),
];

const RULES: [(&str, &str, &str, Option<&str>); 9] = [
    (
        "disk almost full",
        "disk.used_percent > 90",
        "critical",
        None,
    ),
    (
        "memory almost full",
        "memory.used_percent > 95",
        "critical",
        Some("2m"),
    ),
    (
        "CPU busy for long",
        "cpu.used_percent > 90",
        "warning",
        Some("10m"),
    ),
    (
        "too hot",
        "temperature.celsius > 90",
        "critical",
        Some("1m"),
    ),
    (
        "battery almost empty",
        "battery.percent < 10",
        "warning",
        None,
    ),
    ("service failed", "service failed", "warning", None),
    ("container stopped", "container stopped", "warning", None),
    ("new port", "port opened", "info", None),
    (
        "nightly traffic",
        "network.up_rate > 50000000",
        "info",
        Some("15m"),
    ),
];

/// How often in a week, kind, severity, subject and message.
const EVENTS: [(f64, &str, &str, &str, &str); 14] = [
    (0.9, "service", "info", "backup.service", "started"),
    (0.9, "service", "info", "backup.service", "finished"),
    (0.12, "service", "warning", "backup-check.service", "failed"),
    (
        0.12,
        "alertFiring",
        "warning",
        "service failed",
        "backup-check.service has failed",
    ),
    (
        0.2,
        "alertFiring",
        "warning",
        "CPU busy for long",
        "CPU at 93% for 10 minutes",
    ),
    (
        0.2,
        "alertResolved",
        "info",
        "CPU busy for long",
        "CPU at 14%",
    ),
    (0.3, "container", "info", "recipes", "started"),
    (0.15, "container", "warning", "home-assistant", "stopped"),
    (0.25, "port", "info", "TCP 9925", "opened by recipes"),
    (0.1, "service", "warning", "jellyfin.service", "stopped"),
    (0.1, "service", "info", "jellyfin.service", "started"),
    (0.2, "device", "info", "Phone", "connected"),
    (
        0.05,
        "action",
        "info",
        "Phone",
        "restarted jellyfin.service",
    ),
    (0.04, "agent", "info", "agent", "started"),
];

const LOGS: [(&str, &str, &str); 14] = [
    ("info", "nginx", "GET /photos/api/timeline 200 in 14 ms"),
    ("info", "nginx", "GET /films/stream 206 in 3 ms"),
    (
        "info",
        "postgresql",
        "checkpoint complete: wrote 212 buffers (1.3%)",
    ),
    (
        "info",
        "syncthing",
        "Completed initial scan of folder \"notes\"",
    ),
    ("info", "systemd", "Started Session 41 of User ana."),
    (
        "info",
        "sshd",
        "Accepted publickey for ana from 192.168.1.20 port 50122",
    ),
    (
        "warning",
        "sshd",
        "Invalid user admin from 192.0.2.44 port 38112",
    ),
    ("info", "jellyfin", "Playback started: Holiday by ana"),
    ("info", "docker", "health check of photos passed"),
    (
        "warning",
        "kernel",
        "perf: interrupt took too long, lowering the rate",
    ),
    (
        "critical",
        "backup-check",
        "pack 3f9a1c is damaged, 1 of 48213",
    ),
    ("info", "tailscaled", "magicsock: home is now relay 4"),
    (
        "info",
        "NetworkManager",
        "dhcp4: lease renewed for 86400 seconds",
    ),
    (
        "warning",
        "smartd",
        "/dev/sdc: 3 sectors wait for a new place",
    ),
];

impl Machine {
    pub fn new(kind: Kind, now: i64) -> Self {
        Self {
            kind,
            agent: true,
            nasty: false,
            broken: Vec::new(),
            start: now,
            gone: HashSet::new(),
            off: HashSet::from(["nightly traffic".into()]),
        }
    }

    pub fn start(&self) -> i64 {
        self.start
    }

    /// Start of the oldest record.
    pub fn oldest(&self) -> i64 {
        let days = if self.kind == Kind::Quiet { 40 } else { 397 };
        self.start - days * DAY as i64
    }

    fn cores(&self) -> usize {
        match self.kind {
            Kind::Busy => 32,
            Kind::Quiet => 4,
            Kind::Huge => 128,
        }
    }

    fn memory_total(&self) -> f64 {
        match self.kind {
            Kind::Busy => 32.0 * GB,
            Kind::Quiet => 8.0 * GB,
            Kind::Huge => 256.0 * GB,
        }
    }

    fn is_off(&self, time: f64) -> bool {
        is_off((self.start as f64 - time) / DAY)
    }

    fn loads(&self, time: f64) -> BTreeMap<&'static str, Load> {
        let (work, memory) = match self.kind {
            Kind::Busy => (1.0, 1.0),
            Kind::Quiet => (0.06, 0.35),
            Kind::Huge => (4.6, 9.0),
        };
        let is_known = |name: &str| self.kind != Kind::Quiet || !is_of_desktop(name);
        loads(time, self.start as f64)
            .into_iter()
            .filter(|(name, _)| is_known(name))
            .map(|(name, load)| {
                let load = Load {
                    cores: load.cores * work,
                    memory: load.memory * memory,
                    read: load.read * work.sqrt(),
                    written: load.written * work.sqrt(),
                    ..load
                };
                (name, load)
            })
            .collect()
    }

    fn mounts(&self) -> Vec<(String, f64)> {
        let tb = 1024.0 * GB;
        if self.kind == Kind::Quiet {
            return vec![("/".into(), 0.25 * tb)];
        }
        let own = [("/", 1.8), ("/backup", 3.6), ("/media", 7.3)];
        own.iter()
            .map(|(mount, size)| ((*mount).to_owned(), size * tb))
            .chain((1..=9).map(|n| (format!("/data/{n}"), 3.6 * tb)))
            .collect()
    }

    /// All readings at a moment, by metric and label.
    pub fn readings(&self, time: f64, with_cores: bool) -> BTreeMap<(&'static str, String), f64> {
        let loads = self.loads(time);
        let sum = |of: fn(&Load) -> f64| loads.values().map(of).sum::<f64>();
        let ago = ((self.start as f64 - time) / DAY).max(0.0);
        let mut all = BTreeMap::new();
        let mut put =
            |metric, label: &str, value: f64| _ = all.insert((metric, label.to_owned()), value);

        let cpu =
            100.0 * sum(|l| l.cores) / self.cores() as f64 + 1.2 + noise("rest", time, MINUTE);
        let cpu = cpu.min(99.6);
        put("cpu.used_percent", "", cpu);
        put("cpu.load", "", sum(|l| l.cores) * 1.1 + 0.2);
        let own = |core: usize| {
            let step = (9 + core % 7) as f64 * SECOND;
            0.35 + 1.3 * noise(&format!("core {core}"), time, step)
        };
        let cores = if with_cores { self.cores() } else { 0 };
        let all_own: f64 = (0..cores).map(own).sum();
        for core in 0..cores {
            // Those that are full leave a little to the others.
            let used = (own(core) * cpu * self.cores() as f64 / all_own).min(100.0);
            put("cpu.core_used_percent", &core.to_string(), used);
        }
        let used = sum(|l| l.memory) + 0.05 * self.memory_total();
        let used = (100.0 * used / self.memory_total()).min(97.0);
        put("memory.used_percent", "", used);
        put(
            "swap.used_percent",
            "",
            4.0 + 3.0 * noise("swap", time, DAY),
        );

        for (n, (mount, _)) in self.mounts().iter().enumerate() {
            let full = match mount.as_str() {
                "/" => 44.0 - 14.0 * ago / 400.0,
                "/backup" => 94.0 - (ago * 0.19).min(62.0),
                "/media" => 67.0 - 24.0 * ago / 400.0,
                _ => 62.0 - 3.5 * n as f64 - ago * 0.02,
            };
            put("disk.used_percent", mount, full);
            let (mut read, mut written) = (0.0, 0.0);
            for (name, load) in &loads {
                let (from, to) = match *name {
                    _ if self.kind == Kind::Quiet => ("/", "/"),
                    "jellyfin" => ("/media", "/"),
                    "photos" => ("/data/1", "/data/1"),
                    "restic" => ("/data/3", "/backup"),
                    "syncthing" => ("/data/2", "/data/2"),
                    _ => ("/", "/"),
                };
                read += if from == mount { load.read } else { 0.0 };
                written += if to == mount { load.written } else { 0.0 };
            }
            if mount == "/" {
                written += 40e3 * noise("journal", time, MINUTE);
            }
            put("disk.read_rate", mount, read);
            put("disk.write_rate", mount, written);
        }
        // The browser uses the wireless adapter, and everything else the cable.
        let air = loads.get("firefox").copied().unwrap_or_default();
        put(
            "network.down_rate",
            "enp5s0",
            sum(|l| l.down) - air.down + 4e3,
        );
        put("network.up_rate", "enp5s0", sum(|l| l.up) - air.up + 4e3);
        if self.kind != Kind::Quiet {
            put("network.down_rate", "wlp6s0", air.down + 2e3);
            put("network.up_rate", "wlp6s0", air.up + 2e3);
        }
        put("temperature.celsius", "k10temp Tctl", 38.0 + 0.44 * cpu);
        put(
            "temperature.celsius",
            "nvme Composite",
            36.0 + sum(|l| l.read) / 9e6,
        );
        put(
            "temperature.celsius",
            "r8169 temp1",
            41.0 + 3.0 * noise("chip", time, HOUR),
        );
        let work = |name: &str, most: f64| loads.get(name).map_or(0.0, |l| l.cores / most).min(1.0);
        let (model, film) = (work("ollama", 9.0), work("jellyfin", 4.0));
        for (n, card) in self.cards().iter().enumerate() {
            let film = if n == 0 { film } else { 0.0 };
            let idle = 3.0 + 22.0 * noise(&format!("{card} idle"), time, 40.0 * SECOND).powi(2);
            let busy = 100.0 * model * (0.75 + 0.4 * noise(card, time, 9.0 * MINUTE)) + 35.0 * film;
            let busy = (busy + idle).min(99.0);
            put("gpu.used_percent", card, busy);
            let memory =
                8.0 + 78.0 * f64::from(u8::from(model > 0.0)) + 12.0 * film + 3.0 * n as f64;
            put("gpu.memory_used_percent", card, memory);
            put("gpu.celsius", card, 36.0 + 0.4 * busy);
            put("gpu.watts", card, 22.0 + 2.2 * busy);
        }
        if self.kind == Kind::Quiet {
            put(
                "battery.percent",
                "0",
                100.0 - 40.0 * noise("battery", time, 5.0 * HOUR),
            );
            put("battery.health_percent", "0", 63.0);
        }
        all
    }

    fn cards(&self) -> Vec<String> {
        match self.kind {
            Kind::Quiet => Vec::new(),
            _ => (1..=4)
                .map(|n| {
                    if n == 1 {
                        "RTX A6000".into()
                    } else {
                        format!("RTX A6000 {n}")
                    }
                })
                .collect(),
        }
    }

    /// Everything of one moment, like an `update` in which all has changed.
    pub fn snapshot(&self, time: i64) -> Value {
        let at = time as f64;
        let readings = self.readings(at, true);
        let get = |metric: &'static str, label: &str| {
            readings
                .get(&(metric, label.to_owned()))
                .copied()
                .unwrap_or(0.0)
        };
        let cpu = get("cpu.used_percent", "");
        let cores: Vec<f64> = (0..self.cores())
            .map(|core| get("cpu.core_used_percent", &core.to_string()))
            .collect();
        let total = self.memory_total();
        let used = total * get("memory.used_percent", "") / 100.0;
        let mut processor = json!({
            "model": if self.kind == Kind::Quiet { "Intel Core i5-7200U" } else { "AMD Ryzen Threadripper" },
            "usage": cpu, "cores": cores, "load": [get("cpu.load", ""), 9.8, 9.1],
        });
        let mut memory = json!({
            "total": total as u64, "used": used as u64, "swapTotal": (8.0 * GB) as u64,
            "swapUsed": (8.0 * GB * get("swap.used_percent", "") / 100.0) as u64,
        });
        if self.kind == Kind::Huge {
            let mhz: Vec<u32> = cores
                .iter()
                .map(|core| 3000 + (22.0 * core) as u32)
                .collect();
            processor["mhz"] = json!(mhz);
            processor["watts"] = json!(60.0 + 2.4 * cpu);
            let left = total - used;
            memory["available"] = json!(left as u64);
            memory["cache"] = json!((left * 0.6) as u64);
            memory["free"] = json!((left * 0.4) as u64);
        }
        let disks: Vec<Value> = self
            .mounts()
            .iter()
            .map(|(mount, size)| {
                json!({
                    "mount": mount, "total": *size as u64,
                    "used": (size * get("disk.used_percent", mount) / 100.0) as u64,
                    "readRate": get("disk.read_rate", mount), "writeRate": get("disk.write_rate", mount),
                    "health": {"drives": ["nvme0n1"], "failing": false, "wearPercent": 6, "hours": 9_140, "mediaErrors": 0},
                })
            })
            .collect();
        let network = |name: &str, physical: bool, down_total: f64, up_total: f64| {
            json!({
                "name": name, "physical": physical,
                "downRate": get("network.down_rate", name), "upRate": get("network.up_rate", name),
                "downTotal": down_total as u64, "upTotal": up_total as u64,
            })
        };
        let mut networks = vec![network("enp5s0", true, 788e9, 309e9)];
        if self.kind != Kind::Quiet {
            networks.push(network("wlp6s0", true, 91e9, 7e9));
        }
        for name in [
            "docker0",
            "br-4f1c9a02",
            "veth81d0b7f",
            "vethc22e51d",
            "lo",
            "tailscale0",
        ] {
            networks.push(network(name, false, 3.2e9, 12.8e9));
        }
        let temperatures = ["k10temp Tctl", "nvme Composite", "r8169 temp1"].map(|label| {
            let critical = if label.starts_with('r') { None } else { Some(95.0) };
            json!({"label": label, "celsius": get("temperature.celsius", label), "critical": critical})
        });
        let gpus: Vec<Value> = self
            .cards()
            .iter()
            .map(|card| {
                json!({
                    "name": card, "asleep": false, "usage": get("gpu.used_percent", card),
                    "memoryUsed": (48.0 * GB * get("gpu.memory_used_percent", card) / 100.0) as u64,
                    "memoryTotal": (48.0 * GB) as u64, "celsius": get("gpu.celsius", card),
                    "watts": get("gpu.watts", card),
                })
            })
            .collect();
        let batteries: &[Value] = &if self.kind == Kind::Quiet {
            vec![
                json!({"percent": get("battery.percent", "0"), "state": "discharging", "watts": 9.4, "secondsLeft": 11_400, "health": 63.0, "cycles": null}),
            ]
        } else {
            Vec::new()
        };
        let processes = self.processes(at, true);
        let memory_of = |key: &str, name: &str| -> u64 {
            let own = processes.iter().filter(|p| p[key] == name);
            own.filter_map(|p| p["memory"].as_u64()).sum()
        };
        let cpu_of = |key: &str, name: &str| -> f64 {
            let own = processes.iter().filter(|p| p[key] == name);
            own.filter_map(|p| p["cpu"].as_f64()).sum()
        };
        let services: Vec<Value> = SERVICES
            .iter()
            .enumerate()
            .map(|(n, (name, description, state))| {
                let name = format!("{name}.service");
                let is_running = *state == "running";
                json!({
                    "name": name, "description": description, "state": state,
                    "pid": processes.iter().find(|p| p["service"] == *name).map(|p| p["pid"].clone()),
                    "enabled": is_running, "memory": is_running.then(|| memory_of("service", &name).max(3_000_000)),
                    "restarts": u32::from(name == "jellyfin.service"),
                    "since": self.start - (n as i64 * 7919 % 600 + 3) * MINUTE as i64 * 15,
                })
            })
            .collect();
        let containers: Vec<Value> = CONTAINERS
            .iter()
            .map(|(id, name, image, running, status)| {
                json!({
                    "id": id, "name": name, "image": image, "running": running, "status": status,
                    "cpu": running.then(|| cpu_of("container", name)),
                    "memory": running.then(|| memory_of("container", name)),
                })
            })
            .collect();
        let ports: Vec<Value> = PORTS
            .iter()
            .map(|(protocol, address, port, pid)| {
                let name = pid.and_then(|pid| PROCESSES.iter().find(|row| row.0 == pid)).map(|row| row.2);
                json!({"protocol": protocol, "address": address, "port": port, "pid": pid, "process": name})
            })
            .collect();
        json!({
            "time": time, "uptimeSecs": 669_600 + (time - self.start) / 1000, "cpu": processor,
            "memory": memory, "disks": disks, "networks": networks, "temperatures": temperatures,
            "batteries": batteries, "gpus": gpus, "processes": {"changed": processes, "gone": self.gone},
            "services": services, "containers": containers, "ports": ports,
        })
    }

    /// With rates, or with what each used in 30 seconds.
    fn processes(&self, time: f64, is_live: bool) -> Vec<Value> {
        let loads = self.loads(time);
        let started = self.start / 1000;
        let mut all: Vec<Value> = PROCESSES
            .iter()
            .filter(|row| !self.gone.contains(&row.0))
            .filter(|row| self.kind != Kind::Quiet || !is_of_desktop(row.7.0) && row.4 != "ana" || row.6.is_some())
            .filter_map(|(pid, parent, name, command, user, service, container, (load, share))| {
                let load = loads.get(load).copied().unwrap_or(Load {
                    memory: (4.0 + f64::from(pid % 37)) * MB,
                    ..Load::default()
                });
                let share = if *share == 0.0 { 1.0 } else { *share };
                if load.memory <= 0.0 {
                    return None;
                }
                let shake = 0.92 + 0.16 * noise(&pid.to_string(), time, 4.0 * SECOND);
                let age = if *pid > 5800 && *pid < 6200 { 960 } else { 660_000 - i64::from(*pid) };
                let mut one = json!({
                    "pid": pid, "parent": parent, "name": name, "command": command, "user": user,
                    "service": service, "container": container, "started": started - age,
                    "memory": (load.memory * share) as u64,
                });
                let cores = load.cores * share * shake;
                if is_live {
                    one["cpu"] = json!(cores * 100.0);
                    one["readRate"] = json!(load.read * share);
                    one["writeRate"] = json!(load.written * share);
                    one["downRate"] = json!(self.agent.then_some(load.down * share));
                    one["upRate"] = json!(self.agent.then_some(load.up * share));
                } else {
                    one["cpuMs"] = json!((cores * 30_000.0) as u64);
                    one["readBytes"] = json!((load.read * share * 30.0) as u64);
                    one["writtenBytes"] = json!((load.written * share * 30.0) as u64);
                    one["downBytes"] = json!((load.down * share * 30.0) as u64);
                    one["upBytes"] = json!((load.up * share * 30.0) as u64);
                }
                Some(one)
            })
            .collect();
        if self.nasty
            && let Some(last) = all.last_mut()
        {
            last["name"] = json!("evil\u{1b}[2J\u{9b}31m\r\n");
            last["command"] =
                json!("evil \u{1b}]0;title\u{7} \u{202e}live \u{fe0f}日本語日本語日本語");
        }
        all
    }

    pub fn moment(&self, time: i64) -> Value {
        let from = time - time.rem_euclid(30_000);
        let is_recorded = !self.is_off(from as f64) && from >= self.oldest();
        let processes = if is_recorded {
            self.processes(from as f64, false)
        } else {
            Vec::new()
        };
        let is_exact = self.start - from < 30 * DAY as i64;
        json!({"range": {"from": from, "to": from + 30_000}, "exact": is_exact, "processes": processes})
    }

    pub fn history(&self, from: i64, to: i64, points: i64, metrics: &[&str]) -> Value {
        const SAMPLES: i64 = 5;
        let with_cores = metrics.contains(&"cpu.core_used_percent");
        let step = ((to - from) / points.max(1)).max(1000);
        let mut series: BTreeMap<(&str, String), Vec<Value>> = BTreeMap::new();
        for start in (from..to.min(self.start)).step_by(step as usize) {
            let samples: Vec<_> = (0..SAMPLES)
                .map(|n| start + step * n / SAMPLES)
                .filter(|time| *time >= self.oldest() && !self.is_off(*time as f64))
                .map(|time| self.readings(time as f64, with_cores))
                .collect();
            let Some(first) = samples.first() else {
                continue;
            };
            for key in first.keys().filter(|key| metrics.contains(&key.0)) {
                let values = || samples.iter().filter_map(|all| all.get(key));
                let average = values().sum::<f64>() / samples.len() as f64;
                let mut peak = values().fold(0.0, |most: f64, value| most.max(*value));
                if step > 60_000 && !key.0.starts_with("disk.used") {
                    peak *= 1.12;
                    if key.0.ends_with("percent") {
                        peak = peak.min(100.0);
                    }
                }
                series
                    .entry(key.clone())
                    .or_default()
                    .push(json!({"time": start, "average": average, "peak": peak}));
            }
        }
        series
            .into_iter()
            .map(|((metric, label), points)| json!({"metric": metric, "label": label, "points": points}))
            .collect()
    }

    pub fn usage(&self, from: i64, to: i64, by: &str) -> Value {
        let (from, to) = (from.max(self.oldest()) as f64, to.min(self.start) as f64);
        // Loads come and go within minutes. Fewer samples would not add up to the sum of the parts.
        let samples = ((to - from) / (5.0 * MINUTE)).clamp(3.0, 300.0).floor();
        let step = (to - from) / samples;
        let mut all: BTreeMap<String, (Load, f64)> = BTreeMap::new();
        for n in 0..samples as u32 {
            let time = from + step * (f64::from(n) + 0.5);
            if step <= 0.0 || self.is_off(time) {
                continue;
            }
            for (name, load) in self.loads(time) {
                let row = PROCESSES.iter().find(|row| row.7.0 == name);
                let key = match by {
                    "app" => Some(row.map_or(name, |row| row.2)),
                    "user" => row.map(|row| row.4),
                    "service" => row.and_then(|row| row.5),
                    "container" => row.and_then(|row| row.6),
                    _ => Some(if load.down > load.up {
                        "198.51.100.7"
                    } else {
                        "203.0.113.20"
                    }),
                };
                let (sum, peak) = all.entry(key.unwrap_or("other").into()).or_default();
                let seconds = step / SECOND;
                sum.cores += load.cores * seconds;
                sum.memory += load.memory / samples;
                sum.read += load.read * seconds;
                sum.written += load.written * seconds;
                sum.down += load.down * seconds;
                sum.up += load.up * seconds;
                *peak = peak.max(load.memory);
            }
        }
        all.into_iter()
            .map(|(name, (sum, peak))| {
                json!({
                    "name": name, "cpuMs": (sum.cores * 1000.0) as u64, "memoryAverage": sum.memory as u64,
                    "memoryPeak": peak as u64, "readBytes": sum.read as u64,
                    "writtenBytes": sum.written as u64, "downBytes": sum.down as u64, "upBytes": sum.up as u64,
                })
            })
            .collect()
    }

    /// Newest first, and never more than the agent gives.
    pub fn events(&self, from: i64, to: i64, limit: usize) -> Value {
        let day = DAY as i64;
        let mut all = Vec::new();
        for date in (from.max(self.oldest()) / day..=to.min(self.start) / day).rev() {
            for (often, kind, severity, subject, message) in EVENTS {
                let name = format!("{kind} {subject} {message}");
                let time = date * day + (chance(&name, date) * DAY) as i64;
                let is_shown = chance(&format!("{name}?"), date) < often;
                if is_shown
                    && (from..=to.min(self.start)).contains(&time)
                    && !self.is_off(time as f64)
                {
                    all.push((time, kind, severity, subject, message));
                }
            }
        }
        all.sort_unstable_by_key(|event| std::cmp::Reverse(event.0));
        all.truncate(limit.min(1000));
        all.iter()
            .map(|(time, kind, severity, subject, message)| {
                json!({"time": time, "kind": kind, "severity": severity, "subject": subject, "message": message})
            })
            .collect()
    }

    /// Oldest first, one line about every 40 seconds.
    pub fn logs(&self, service: Option<&str>, after: i64, before: i64, limit: usize) -> Value {
        const STEP: i64 = 40_000;
        let mut lines = Vec::new();
        let end = before.min(self.start);
        for slot in (after.max(end - 30 * DAY as i64) / STEP..=end / STEP).rev() {
            let time = slot * STEP + (chance("second", slot) * STEP as f64) as i64;
            let (severity, source, message) =
                LOGS[(chance("line", slot).powf(1.4) * LOGS.len() as f64) as usize];
            let is_asked = service.is_none_or(|name| name.trim_end_matches(".service") == source);
            if time > after && time < end && is_asked && !self.is_off(time as f64) {
                lines.push(json!({"time": time, "severity": severity, "source": source, "message": message}));
                if lines.len() >= limit {
                    break;
                }
            }
        }
        lines.reverse();
        lines.into()
    }

    pub fn alerts(&self) -> Value {
        if !self.agent || self.kind == Kind::Quiet {
            return json!([]);
        }
        json!([
            {"rule": "disk almost full", "subject": "/backup", "severity": "critical",
                "message": "/backup is 94% full, 221G left", "since": self.start - 4 * DAY as i64},
            {"rule": "service failed", "subject": "backup-check.service", "severity": "warning",
                "message": "backup-check.service has failed", "since": self.start - 7 * HOUR as i64},
        ])
    }

    pub fn rules(&self) -> Value {
        RULES
            .iter()
            .map(|(name, when, severity, lasting)| {
                json!({
                    "settings": {"name": name, "when": when, "severity": severity, "lasting": lasting,
                        "cooldown": null, "except": [], "notify": null, "message": null},
                    "source": if *name == "nightly traffic" { "own" } else { "preset" },
                    "on": !self.off.contains(*name), "goesTo": ["phone"],
                })
            })
            .collect()
    }

    pub fn details(&self, pid: u32) -> Option<Value> {
        let row = PROCESSES
            .iter()
            .find(|row| row.0 == pid && !self.gone.contains(&pid))?;
        let mut parents = Vec::new();
        let mut next = row.1;
        while let Some(parent) = next.and_then(|pid| PROCESSES.iter().find(|row| row.0 == pid)) {
            parents.push(json!([parent.0, parent.2]));
            next = parent.1;
        }
        let ports: Vec<Value> = PORTS
            .iter()
            .filter(|port| port.3 == Some(pid))
            .map(|(protocol, address, port, pid)| {
                json!({"protocol": protocol, "address": address, "port": port, "pid": pid, "process": row.2})
            })
            .collect();
        Some(json!({
            "program": format!("/usr/bin/{}", row.2), "directory": "/home/ana/game", "command": row.3,
            "threads": 4 + pid % 29, "parents": parents,
            "files": ["/home/ana/game/src/main.rs", "/home/ana/game/target/release/engine.o"],
            "ports": ports,
            "connections": [{"protocol": "tcp", "local": "192.168.1.10:51822", "remote": "198.51.100.7:443", "state": "ESTABLISHED"}],
        }))
    }
}

/// What runs only where somebody works.
fn is_of_desktop(name: &str) -> bool {
    matches!(
        name,
        "rustc" | "cargo" | "rust-analyzer" | "firefox" | "sway" | "ollama" | "mpd"
    )
}
