//! An invented machine, for the demo and for tests. Everything is a function of the time, so its
//! past always tells the same story.

use std::sync::LazyLock;

use pocketop_core::protocol::{
    Alert, AlertRule, ReceiverInfo, Reply, Request, RuleSettings, RuleSource, Status,
};
use pocketop_core::*;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

/// Between 0 and 1, and always the same for the same seed.
fn noise(seed: i64) -> f64 {
    let mut x = seed as u64 ^ 0x9e37_79b9_7f4a_7c15;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) % 10_000) as f64 / 10_000.0
}

/// Noise that changes smoothly, one step per `period`.
fn wave(time: i64, period: i64, seed: i64) -> f64 {
    let step = time.div_euclid(period);
    let part = time.rem_euclid(period) as f64 / period as f64;
    let part = part * part * (3.0 - 2.0 * part);
    noise(step * 31 + seed) * (1.0 - part) + noise((step + 1) * 31 + seed) * part
}

/// How busy the machine is with something, from 0 to 1.
struct Load {
    people: f64,
    build: f64,
    video: f64,
    backup: f64,
}

/// `DEMO_AT`, in seconds since 1970, makes the machine as busy as it was at that moment, so that every
/// recording shows the same load.
static SHIFT: LazyLock<i64> = LazyLock::new(|| {
    let at = std::env::var("DEMO_AT")
        .ok()
        .and_then(|at| at.parse::<i64>().ok());
    at.map_or(0, |at| at * 1000 - now())
});

fn load(time: i64) -> Load {
    let time = time + *SHIFT;
    let hour = time.rem_euclid(DAY) as f64 / HOUR as f64;
    let day = time.div_euclid(DAY);
    let between = |from: f64, to: f64| f64::from(u8::from((from..to).contains(&hour)));
    let evening = (1.0 - ((hour - 19.0) / 6.0).powi(2)).max(0.0);
    Load {
        people: 0.15 + 0.7 * evening * (0.6 + 0.4 * wave(time, 20 * MINUTE, 1)),
        build: f64::from(u8::from(wave(time, 40 * MINUTE, 2) > 0.72)) * between(8.0, 23.0),
        // A long video, some days in the late morning.
        video: between(11.2, 11.2 + 1.4 * noise(day)) * f64::from(u8::from(noise(day + 7) > 0.3)),
        backup: between(2.0, 2.0 + 0.6 + 0.5 * noise(day + 3)),
    }
}

/// The value of a metric at a moment, without the label for those that have none.
fn metric(metric: Metric, time: i64) -> Vec<(&'static str, f64)> {
    let load = load(time);
    let jitter = wave(time, 45_000, 5);
    // No work is even, so the live graphs move.
    let pulse = wave(time, 6_000, 9);
    let one = |value: f64| vec![("", value)];
    match metric {
        Metric::CpuUsed => one((5.0
            + 14.0 * load.people
            + 70.0 * load.build * (0.35 + 0.75 * pulse)
            + 75.0 * load.video * (0.7 + 0.35 * pulse)
            + 22.0 * load.backup
            + 9.0 * jitter)
            .min(99.0)),
        Metric::MemoryUsed => one(38.0
            + 12.0 * load.people
            + 14.0 * load.build
            + 6.0 * load.video
            + 4.0 * load.build * wave(time, 20_000, 10)
            + 3.0 * wave(time, 3 * HOUR, 6)),
        Metric::NetworkDown => vec![(
            "enp5s0",
            (0.2 + (9.0 * load.people + 42.0 * load.video) * jitter * (0.4 + 0.9 * pulse))
                * MB as f64,
        )],
        Metric::NetworkUp => vec![(
            "enp5s0",
            (0.05 + 1.4 * load.people * wave(time, 11_000, 12) + 28.0 * load.backup) * MB as f64,
        )],
        Metric::DiskRead => vec![(
            "/",
            (0.1 + 80.0 * load.build * jitter + 140.0 * load.backup) * MB as f64,
        )],
        Metric::DiskWrite => vec![
            ("/", (0.4 + 60.0 * load.build * jitter) * MB as f64),
            ("/media", 38.0 * load.video * MB as f64),
        ],
        // The backups fill up, past the limit of the rule about three days ago.
        Metric::DiskUsed => vec![(
            "/backup",
            (94.5 - 1.45 * (now() - time) as f64 / DAY as f64).clamp(81.0, 94.5),
        )],
        Metric::GpuUsed => vec![(
            "Radeon RX 7800 XT",
            4.0 + 74.0 * load.video + 30.0 * load.people * pulse,
        )],
        Metric::Temperature => vec![
            (
                "k10temp Tctl",
                41.0 + 22.0 * load.build + 25.0 * load.video + 4.0 * jitter,
            ),
            ("nvme Composite", 38.0 + 12.0 * load.backup),
        ],
        _ => Vec::new(),
    }
}

/// Name, command, user, service, container, megabytes of memory.
type Program = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    u64,
);

const PROGRAMS: [Program; 43] = [
    (
        "systemd",
        "/usr/lib/systemd/systemd --switched-root --system",
        "root",
        None,
        None,
        14,
    ),
    (
        "systemd-journald",
        "/usr/lib/systemd/systemd-journald",
        "root",
        Some("systemd-journald.service"),
        None,
        48,
    ),
    (
        "dockerd",
        "/usr/bin/dockerd -H fd://",
        "root",
        Some("docker.service"),
        None,
        96,
    ),
    (
        "sshd",
        "sshd: /usr/bin/sshd -D [listener]",
        "root",
        Some("sshd.service"),
        None,
        9,
    ),
    (
        "NetworkManager",
        "/usr/bin/NetworkManager --no-daemon",
        "root",
        Some("NetworkManager.service"),
        None,
        21,
    ),
    (
        "nginx",
        "nginx: master process /usr/bin/nginx",
        "root",
        Some("nginx.service"),
        None,
        11,
    ),
    (
        "nginx",
        "nginx: worker process",
        "http",
        Some("nginx.service"),
        None,
        34,
    ),
    (
        "postgres",
        "/usr/bin/postgres -D /var/lib/postgres/data",
        "postgres",
        Some("postgresql.service"),
        None,
        212,
    ),
    (
        "postgres",
        "postgres: walwriter",
        "postgres",
        Some("postgresql.service"),
        None,
        24,
    ),
    (
        "postgres",
        "postgres: photos photos 172.18.0.4(51822) idle",
        "postgres",
        Some("postgresql.service"),
        None,
        188,
    ),
    (
        "jellyfin",
        "/usr/bin/jellyfin --datadir /var/lib/jellyfin",
        "jellyfin",
        Some("jellyfin.service"),
        None,
        742,
    ),
    (
        "ffmpeg",
        "ffmpeg -hwaccel vaapi -i /media/films/night-train.mkv -c:v hevc_vaapi out.mkv",
        "jellyfin",
        Some("jellyfin.service"),
        None,
        618,
    ),
    (
        "node",
        "node server.js --port 2283",
        "ana",
        None,
        Some("photos"),
        486,
    ),
    (
        "redis-server",
        "redis-server *:6379",
        "ana",
        None,
        Some("photos-cache"),
        38,
    ),
    (
        "python3",
        "python3 -m homeassistant --config /config",
        "root",
        None,
        Some("home-assistant"),
        431,
    ),
    (
        "restic",
        "restic backup --exclude-caches /home /etc /var/lib",
        "root",
        Some("backup.service"),
        None,
        356,
    ),
    (
        "tailscaled",
        "/usr/sbin/tailscaled --state=/var/lib/tailscale",
        "root",
        Some("tailscaled.service"),
        None,
        62,
    ),
    ("sway", "/usr/bin/sway", "ana", None, None, 148),
    ("foot", "foot --server", "ana", None, None, 58),
    ("fish", "/usr/bin/fish", "ana", None, None, 17),
    ("nvim", "nvim src/main.rs", "ana", None, None, 92),
    ("rust-analyzer", "rust-analyzer", "ana", None, None, 2_140),
    ("cargo", "cargo build --release", "ana", None, None, 134),
    (
        "rustc",
        "rustc --crate-name engine --edition=2024 -C opt-level=3",
        "ana",
        None,
        None,
        1_480,
    ),
    (
        "rustc",
        "rustc --crate-name render --edition=2024 -C opt-level=3",
        "ana",
        None,
        None,
        1_120,
    ),
    (
        "firefox",
        "/usr/lib/firefox/firefox",
        "ana",
        None,
        None,
        1_310,
    ),
    (
        "firefox",
        "firefox -contentproc -isForBrowser tab",
        "ana",
        None,
        None,
        644,
    ),
    (
        "syncthing",
        "/usr/bin/syncthing serve --no-browser",
        "ana",
        Some("syncthing.service"),
        None,
        118,
    ),
    (
        "mpd",
        "/usr/bin/mpd --systemd",
        "ana",
        Some("mpd.service"),
        None,
        41,
    ),
    (
        "pocketop",
        "pocketop agent",
        "root",
        Some("pocketop.service"),
        None,
        16,
    ),
    (
        "grafana",
        "/usr/share/grafana/bin/grafana server",
        "grafana",
        Some("grafana.service"),
        None,
        212,
    ),
    (
        "prometheus",
        "/usr/bin/prometheus --storage.tsdb.path=/var/lib/prometheus",
        "prometheus",
        Some("prometheus.service"),
        None,
        318,
    ),
    (
        "caddy",
        "caddy run --config /etc/caddy/Caddyfile",
        "root",
        None,
        Some("proxy"),
        44,
    ),
    (
        "mosquitto",
        "/usr/sbin/mosquitto -c /mosquitto/config/mosquitto.conf",
        "root",
        None,
        Some("mqtt"),
        8,
    ),
    (
        "vaultwarden",
        "/vaultwarden",
        "root",
        None,
        Some("passwords"),
        62,
    ),
    (
        "gitea",
        "/usr/bin/gitea web --config /etc/gitea/app.ini",
        "gitea",
        Some("gitea.service"),
        None,
        186,
    ),
    ("pipewire", "/usr/bin/pipewire", "ana", None, None, 24),
    ("wireplumber", "/usr/bin/wireplumber", "ana", None, None, 28),
    ("waybar", "waybar", "ana", None, None, 71),
    (
        "signal-desktop",
        "/usr/lib/signal-desktop/signal-desktop",
        "ana",
        None,
        None,
        388,
    ),
    ("tmux", "tmux new-session -s work", "ana", None, None, 7),
    (
        "polkitd",
        "/usr/lib/polkit-1/polkitd --no-debug",
        "polkitd",
        Some("polkit.service"),
        None,
        11,
    ),
    (
        "bluetoothd",
        "/usr/lib/bluetooth/bluetoothd",
        "root",
        Some("bluetooth.service"),
        None,
        6,
    ),
];

const PARENTS: [usize; 43] = [
    0, 0, 0, 0, 0, 0, 5, 0, 7, 7, 0, 10, 2, 2, 2, 0, 0, 0, 17, 18, 19, 20, 19, 22, 22, 17, 25, 0,
    0, 0, 0, 0, 2, 2, 2, 0, 0, 0, 17, 17, 18, 0, 0,
];

fn pid(index: usize) -> u32 {
    [
        1, 412, 688, 701, 640, 833, 834, 902, 911, 1_207, 955, 48_120, 1_604, 1_655, 1_702, 47_010,
    ]
    .get(index)
    .copied()
    .unwrap_or(2_000 + index as u32 * 173)
}

/// It starts again every four weeks.
fn boot(time: i64) -> i64 {
    time.div_euclid(28 * DAY) * 28 * DAY
}

fn processes(time: i64) -> Vec<Process> {
    let load = load(time);
    // Everything about a process stays the same while it runs.
    let started = |index: usize| match index {
        11 | 15 | 22..=24 => {
            let step = (time + *SHIFT).div_euclid(40 * MINUTE);
            ((step * 40 * MINUTE - *SHIFT) / 1000) as u64
        }
        _ => (boot(time) / 1000) as u64 + index as u64 * 40,
    };
    let mut processes = Vec::new();
    for (index, program) in PROGRAMS.iter().enumerate() {
        let &(name, command, user, service, container, megabytes) = program;
        let jitter = wave(time, 9_000, 100 + index as i64);
        // As in `metric`, so that the programs add up to about the whole.
        let pulse = wave(time, 6_000, 9);
        // Percent of a core, then megabytes per second: read, written, down and up.
        let (cpu, read, written, down, up) = match index {
            11 if load.video == 0.0 => continue,
            15 if load.backup == 0.0 => continue,
            22..=24 if load.build == 0.0 => continue,
            11 => (920.0 + 90.0 * jitter, 11.0, 38.0, 39.0 * jitter, 0.1),
            15 => (240.0 + 60.0 * jitter, 140.0, 0.6, 0.1, 28.0),
            22 => (22.0 * jitter, 2.0, 1.0, 0.0, 0.0),
            23 => (660.0 * (0.35 + 0.75 * pulse), 41.0, 32.0 * jitter, 0.0, 0.0),
            24 => (450.0 * (0.35 + 0.75 * pulse), 30.0, 21.0 * jitter, 0.0, 0.0),
            25 => (
                34.0 * load.people * jitter,
                0.0,
                0.3 * jitter,
                7.0 * load.people * jitter,
                0.4,
            ),
            26 => (61.0 * load.people * jitter, 0.0, 0.0, 0.0, 0.0),
            21 => (18.0 * jitter * jitter, 0.4, 0.1, 0.0, 0.0),
            10 => (4.0 + 12.0 * load.people, 0.2, 0.0, 0.0, 0.6 * load.people),
            27 => (1.4 * jitter, 0.0, 0.1, 0.4 * jitter, 0.7 * jitter),
            9 | 12 | 14 => (6.0 * jitter, 0.1, 0.2 * jitter, 0.0, 0.1 * jitter),
            _ if jitter > 0.6 => (jitter * 1.6, 0.0, 0.0, 0.0, 0.0),
            _ => (0.0, 0.0, 0.0, 0.0, 0.0),
        };
        let rate = |megabytes: f64| megabytes * MB as f64;
        processes.push(Process {
            pid: pid(index),
            parent: (index > 0).then(|| pid(PARENTS[index])),
            name: name.into(),
            command: command.into(),
            user: user.into(),
            service: service.map(Into::into),
            container: container.map(Into::into),
            cpu: cpu as f32,
            memory: (megabytes as f64 * (0.95 + 0.1 * jitter)) as u64 * MB,
            read_rate: rate(read),
            write_rate: rate(written),
            down_rate: Some(rate(down)),
            up_rate: Some(rate(up)),
            started: started(index),
        });
    }
    processes
}

fn value(name: Metric, time: i64) -> f64 {
    metric(name, time).first().map_or(0.0, |(_, value)| *value)
}

pub fn snapshot(time: i64) -> Snapshot {
    let used = value(Metric::CpuUsed, time);
    let memory = value(Metric::MemoryUsed, time);
    let temperature = value(Metric::Temperature, time);
    let down = value(Metric::NetworkDown, time);
    let up = value(Metric::NetworkUp, time);
    let network =
        |name: &str, addresses: &[&str], physical, down_rate, up_rate, down, up| Network {
            name: name.into(),
            addresses: addresses.iter().map(|address| (*address).into()).collect(),
            physical,
            down_rate,
            up_rate,
            down_total: down,
            up_total: up,
        };
    let disk = |mount: &str, total, used, read, write, health| Disk {
        mount: mount.into(),
        total: total * GB,
        used: used * GB,
        read_rate: read,
        write_rate: write,
        busy: Some(((read + write) / 5.0e6).min(100.0) as f32),
        inodes_used_percent: None,
        health: Some(health),
    };
    let nvme = DiskHealth {
        drives: vec!["nvme0n1".into()],
        wear_percent: Some(14),
        hours: Some(9_140),
        media_errors: Some(0),
        ..Default::default()
    };
    let hard_disk = |name: &str, hours| DiskHealth {
        drives: vec![name.into()],
        hours: Some(hours),
        bad_sectors: Some(0),
        ..Default::default()
    };
    let sensor = |label: &str, celsius: f64, critical| Temperature {
        label: label.into(),
        celsius: celsius as f32,
        critical: Some(critical),
    };
    Snapshot {
        time,
        uptime_secs: ((time - boot(time)) / 1000) as u64,
        cpu: Some(Cpu {
            model: "AMD Ryzen 7 5800X 8-Core Processor".into(),
            usage: used as f32,
            cores: (0..16)
                .map(|core| {
                    let own = wave(time, 7_000, 300 + core) * 1.6 + 0.2;
                    (used * own).clamp(0.0, 100.0) as f32
                })
                .collect(),
            watts: None,
            load: Some([used / 6.0, used / 6.6, used / 7.4]),
            clock_mhz: Some(3_600 + (used * 10.0) as u32),
            io_wait: Some(0.2),
            steal: Some(0.0),
        }),
        memory: Some(Memory {
            total: 32 * GB,
            used: (memory / 100.0 * 32.0 * GB as f64) as u64,
            swap_total: 8 * GB,
            swap_used: 610 * MB,
            cache: Some(9 * GB),
            free: Some(3 * GB),
        }),
        disks: vec![
            disk(
                "/",
                931,
                412,
                value(Metric::DiskRead, time),
                value(Metric::DiskWrite, time),
                nvme,
            ),
            disk("/backup", 3_726, 3_521, 0.0, 0.0, hard_disk("sda", 38_400)),
            disk("/media", 7_452, 4_980, 0.0, 0.0, hard_disk("sdb", 21_050)),
        ],
        networks: vec![
            network(
                "enp5s0",
                &["192.0.2.24", "2001:db8::24"],
                true,
                down,
                up,
                734 * GB,
                288 * GB,
            ),
            network(
                "docker0",
                &["198.51.100.1"],
                false,
                0.0,
                0.0,
                3 * GB,
                12 * GB,
            ),
            network("lo", &["127.0.0.1", "::1"], false, 0.0, 0.0, 9 * GB, 9 * GB),
            network(
                "tailscale0",
                &["203.0.113.7"],
                false,
                0.0,
                0.0,
                410 * MB,
                2 * GB,
            ),
        ],
        temperatures: vec![
            sensor("k10temp Tctl", temperature, 95.0),
            sensor("amdgpu junction", 48.0, 110.0),
            sensor("nvme Composite", 41.0, 84.0),
            sensor("amdgpu edge", 39.0, 100.0),
            sensor("r8169 temp1", 36.0, 120.0),
        ],
        batteries: Vec::new(),
        gpus: vec![Gpu {
            name: "Radeon RX 7800 XT".into(),
            usage: Some(value(Metric::GpuUsed, time) as f32),
            memory_used: Some(1_900 * MB),
            memory_total: Some(16 * GB),
            celsius: Some(48.0),
            watts: Some(31.0),
            programs: Some(vec![
                GpuProgram {
                    name: "blender".into(),
                    memory: 1_200 * MB,
                },
                GpuProgram {
                    name: "firefox".into(),
                    memory: 420 * MB,
                },
            ]),
            ..Gpu::default()
        }],
        processes: processes(time),
        services: services(time),
        containers: containers(time),
        ports: ports(),
        fans: vec![
            Fan {
                label: "nct6798 CPU Fan".into(),
                rpm: 940,
            },
            Fan {
                label: "nct6798 Case Fan".into(),
                rpm: 610,
            },
        ],
        busiest: None,
    }
}

fn services(time: i64) -> Vec<Service> {
    use ServiceState::*;
    [
        ("NetworkManager", "Network Manager", Running, Some(640), 21),
        (
            "backup",
            "Nightly backup of /home and /var/lib",
            Stopped,
            None,
            0,
        ),
        ("backup-check", "Verify the newest backup", Failed, None, 0),
        ("bluetooth", "Bluetooth service", Stopped, None, 0),
        ("cronie", "Command scheduler", Running, Some(655), 3),
        (
            "dbus-broker",
            "D-Bus system message bus",
            Running,
            Some(590),
            6,
        ),
        (
            "docker",
            "Docker application container engine",
            Running,
            Some(688),
            96,
        ),
        (
            "fstrim",
            "Discard unused blocks on filesystems",
            Stopped,
            None,
            0,
        ),
        ("jellyfin", "Jellyfin media server", Running, Some(955), 742),
        (
            "nginx",
            "A high performance web server and a reverse proxy",
            Running,
            Some(833),
            45,
        ),
        (
            "pocketop",
            "Pocketop system monitor",
            Running,
            Some(7_017),
            16,
        ),
        (
            "postgresql",
            "PostgreSQL database server",
            Running,
            Some(902),
            424,
        ),
        ("sshd", "OpenSSH daemon", Running, Some(701), 9),
        (
            "syncthing",
            "Open source continuous file synchronization",
            Running,
            Some(6_671),
            118,
        ),
        (
            "systemd-journald",
            "Journal service",
            Running,
            Some(412),
            48,
        ),
        (
            "systemd-resolved",
            "Network name resolution",
            Running,
            Some(433),
            13,
        ),
        (
            "systemd-timesyncd",
            "Network time synchronization",
            Running,
            Some(431),
            7,
        ),
        (
            "tailscaled",
            "Tailscale node agent",
            Running,
            Some(4_768),
            62,
        ),
        ("udisks2", "Disk manager", Running, Some(1_310), 12),
        ("wpa_supplicant", "WPA supplicant", Stopped, None, 0),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(index, (name, description, state, pid, megabytes))| Service {
            name: format!("{name}.service"),
            description: description.into(),
            state,
            pid,
            enabled: Some(state == Running || index % 3 == 0),
            memory: pid.map(|_| megabytes * MB),
            restarts: Some(if name == "jellyfin" { 2 } else { 0 }),
            since: Some(if state == Failed {
                time - 11 * HOUR
            } else {
                time - 8 * DAY - index as i64 * 7_000
            }),
        },
    )
    .collect()
}

fn containers(time: i64) -> Vec<Container> {
    let busy = wave(time, 9_000, 77);
    [
        (
            "3f9a1c77e2b4",
            "photos",
            "ghcr.io/immich-app/immich-server:release",
            "Up 8 days (healthy)",
            Some(6.0 * busy),
            486,
        ),
        (
            "91be04d2a6c3",
            "photos-cache",
            "redis:7-alpine",
            "Up 8 days",
            Some(0.3),
            38,
        ),
        (
            "c80d5e1f7a92",
            "home-assistant",
            "homeassistant/home-assistant:stable",
            "Up 8 days",
            Some(3.0 * busy),
            431,
        ),
        (
            "5a6e0b93d1f8",
            "recipes",
            "ghcr.io/mealie-recipes/mealie:latest",
            "Up 2 hours (health: starting)",
            Some(0.8),
            164,
        ),
        (
            "e47c29a0b5d6",
            "old-wiki",
            "requarks/wiki:2",
            "Exited (0) 3 weeks ago",
            None,
            0,
        ),
    ]
    .into_iter()
    .map(|(id, name, image, status, cpu, megabytes)| Container {
        id: id.into(),
        name: name.into(),
        image: image.into(),
        running: cpu.is_some(),
        status: status.into(),
        cpu: cpu.map(|cpu| cpu as f32),
        memory: cpu.map(|_| megabytes * MB),
    })
    .collect()
}

fn ports() -> Vec<Port> {
    use PortProtocol::*;
    [
        (Tcp, "0.0.0.0", 22, Some((701, "sshd"))),
        (Udp, "127.0.0.53", 53, Some((433, "systemd-resolve"))),
        (Tcp, "0.0.0.0", 80, Some((833, "nginx"))),
        (Tcp, "0.0.0.0", 443, Some((833, "nginx"))),
        (Udp, "0.0.0.0", 1900, Some((955, "jellyfin"))),
        (Tcp, "127.0.0.1", 2283, Some((1_604, "node"))),
        (Tcp, "127.0.0.1", 5432, Some((902, "postgres"))),
        (Tcp, "127.0.0.1", 6379, Some((1_655, "redis-server"))),
        (Tcp, "100.64.0.7", 7677, None),
        (Tcp, "0.0.0.0", 8096, Some((955, "jellyfin"))),
        (Tcp, "127.0.0.1", 8123, Some((1_702, "python3"))),
        (Tcp, "127.0.0.1", 8384, Some((6_671, "syncthing"))),
        (Tcp, "0.0.0.0", 22000, Some((6_671, "syncthing"))),
        (Udp, "0.0.0.0", 41641, Some((4_768, "tailscaled"))),
    ]
    .into_iter()
    .map(|(protocol, address, port, process)| Port {
        protocol,
        address: address.into(),
        port,
        pid: process.map(|(pid, _)| pid),
        process: process.map(|(_, name)| name.into()),
    })
    .collect()
}

pub fn alerts(time: i64) -> Vec<Alert> {
    let alert = |rule: &str, subject: &str, severity, message: &str, since| Alert {
        rule: rule.into(),
        subject: subject.into(),
        severity,
        message: message.into(),
        since,
    };
    vec![
        alert(
            "disk almost full",
            "/backup",
            Severity::Critical,
            "/backup is 94% full, 205G left",
            time - 3 * DAY - 2 * HOUR,
        ),
        alert(
            "service failed",
            "backup-check.service",
            Severity::Warning,
            "backup-check.service has failed",
            time - 11 * HOUR,
        ),
    ]
}

/// The same week again and again, newest first.
fn events(range: TimeRange, kinds: &[EventKind], limit: usize, now: i64) -> Vec<Event> {
    use EventKind::*;
    use Severity::*;
    let story: [(i64, EventKind, Severity, &str, &str); 16] = [
        (21 * HOUR, Service, Info, "jellyfin.service", "started"),
        (
            21 * HOUR - MINUTE,
            Service,
            Warning,
            "jellyfin.service",
            "stopped",
        ),
        (DAY + 2 * HOUR, Service, Info, "backup.service", "started"),
        (DAY + 3 * HOUR, Service, Info, "backup.service", "finished"),
        (
            DAY + 3 * HOUR + 4 * MINUTE,
            Service,
            Warning,
            "backup-check.service",
            "failed",
        ),
        (
            DAY + 3 * HOUR + 5 * MINUTE,
            AlertFiring,
            Warning,
            "service failed",
            "backup-check.service has failed",
        ),
        (
            DAY + 4 * HOUR,
            AlertResolved,
            Info,
            "service failed",
            "backup-check.service runs again",
        ),
        (
            DAY + 11 * HOUR + 22 * MINUTE,
            AlertFiring,
            Warning,
            "CPU busy for long",
            "CPU at 93% for 10 minutes",
        ),
        (
            DAY + 12 * HOUR + 8 * MINUTE,
            AlertResolved,
            Info,
            "CPU busy for long",
            "CPU at 14%",
        ),
        (
            DAY + 12 * HOUR + 40 * MINUTE,
            Container,
            Info,
            "recipes",
            "started",
        ),
        (DAY + 13 * HOUR, Port, Info, "TCP 9925", "opened by recipes"),
        (2 * DAY + 7 * HOUR, Device, Info, "Pixel 9", "connected"),
        (
            4 * DAY + 18 * HOUR,
            Action,
            Info,
            "Pixel 9",
            "restarted jellyfin.service",
        ),
        (5 * DAY + 9 * HOUR, Agent, Info, "agent", "started"),
        (
            5 * DAY + 8 * HOUR + 50 * MINUTE,
            Agent,
            Warning,
            "agent",
            "was not running for 9 minutes",
        ),
        (
            6 * DAY + 4 * HOUR,
            Container,
            Warning,
            "home-assistant",
            "stopped",
        ),
    ];
    let mut events = Vec::new();
    for week in range.from.div_euclid(7 * DAY)..=range.to.div_euclid(7 * DAY) {
        for (after, kind, severity, subject, message) in &story {
            let time = week * 7 * DAY + after;
            let wanted = kinds.is_empty() || kinds.contains(kind);
            if wanted && (range.from..range.to).contains(&time) {
                events.push(Event {
                    time,
                    kind: *kind,
                    severity: *severity,
                    subject: (*subject).into(),
                    message: (*message).into(),
                    // By this, an alert finds its end.
                    about: match *subject {
                        "service failed" => Some("backup-check.service".into()),
                        "CPU busy for long" => Some("cpu".into()),
                        _ => None,
                    },
                });
            }
        }
    }
    // What fires now is not part of the week: it started when `alerts` says, and has not ended.
    for alert in alerts(now) {
        let wanted = kinds.is_empty() || kinds.contains(&AlertFiring);
        if wanted && (range.from..range.to).contains(&alert.since) {
            events.push(Event {
                time: alert.since,
                kind: AlertFiring,
                severity: alert.severity,
                subject: alert.rule,
                message: alert.message,
                about: Some(alert.subject),
            });
        }
    }
    events.sort_by_key(|event| std::cmp::Reverse(event.time));
    events.truncate(limit);
    events
}

fn rules() -> Vec<AlertRule> {
    use RuleSource::*;
    use Severity::*;
    const BOTH: &str = "ntfy-phone, mail";
    const PHONE: &str = "ntfy-phone";
    [
        (
            "disk almost full",
            "disk.used_percent > 90",
            Critical,
            Changed,
            BOTH,
        ),
        (
            "disk full",
            "disk.used_percent > 97 and disk.free_bytes < 2GB",
            Critical,
            Preset,
            BOTH,
        ),
        ("disk failing", "disk.failing > 0", Critical, Preset, BOTH),
        (
            "memory almost full",
            "memory.used_percent > 95",
            Warning,
            Preset,
            PHONE,
        ),
        (
            "swap in heavy use",
            "swap.used_percent > 80",
            Warning,
            Own,
            PHONE,
        ),
        (
            "processor busy for hours",
            "cpu.used_percent > 95",
            Warning,
            Preset,
            PHONE,
        ),
        (
            "overheating",
            "temperature.celsius > 97 and temperature.celsius < 120",
            Warning,
            Preset,
            PHONE,
        ),
        ("service failed", "service failed", Warning, Preset, PHONE),
        (
            "battery almost empty",
            "battery.percent < 10 and battery.discharging > 0",
            Warning,
            Preset,
            PHONE,
        ),
        (
            "nginx down",
            "service[\"nginx\"] stopped",
            Critical,
            File,
            BOTH,
        ),
        ("uplink is slow", "network.up_rate > 40MB", Info, Own, ""),
    ]
    .into_iter()
    .map(|(name, when, severity, source, goes_to)| {
        let names = goes_to.split(", ").filter(|name| !name.is_empty());
        let goes_to: Vec<String> = names.map(Into::into).collect();
        AlertRule {
            settings: RuleSettings {
                name: name.into(),
                when: when.into(),
                severity,
                lasting: Some("10m".into()),
                cooldown: None,
                except: Vec::new(),
                notify: goes_to.is_empty().then(Vec::new),
                message: None,
            },
            source,
            on: name != "swap in heavy use" && name != "battery almost empty",
            goes_to,
        }
    })
    .collect()
}

fn receivers() -> Vec<ReceiverInfo> {
    let receiver = |name: &str, kind: &str, in_file| ReceiverInfo {
        name: name.into(),
        kind: kind.into(),
        in_file,
        problem: None,
    };
    vec![
        receiver("mail", "email", true),
        receiver("ntfy-phone", "ntfy", false),
    ]
}

fn series(query: &HistoryQuery) -> Vec<Series> {
    let range = query.range;
    let span = range.to - range.from;
    // The tiers that the real one keeps.
    let tier = |step: i64| span / step <= i64::from(query.points) * 2;
    let step = [10_000, MINUTE, 15 * MINUTE]
        .into_iter()
        .find(|step| tier(*step));
    let step = step.unwrap_or(span / i64::from(query.points.max(1)));
    let mut all: Vec<Series> = Vec::new();
    let first = range.from.div_euclid(step) * step;
    for name in &query.metrics {
        for time in (first..range.to).step_by(step as usize) {
            // The agent was off for a while.
            if (5 * DAY + 8 * HOUR + 41 * MINUTE..5 * DAY + 8 * HOUR + 50 * MINUTE)
                .contains(&time.rem_euclid(7 * DAY))
            {
                continue;
            }
            let samples: Vec<_> = (0..4)
                .map(|part| metric(*name, time + part * step / 4))
                .collect();
            for (place, (label, _)) in samples[0].iter().enumerate() {
                let values = samples.iter().map(|sample| sample[place].1);
                let point = Point {
                    time,
                    average: values.clone().sum::<f64>() / 4.0,
                    peak: values.fold(0.0, f64::max),
                };
                let known = all
                    .iter_mut()
                    .find(|series| series.metric == *name && series.label == *label);
                match known {
                    Some(series) => series.points.push(point),
                    None => all.push(Series {
                        metric: *name,
                        label: (*label).into(),
                        points: vec![point],
                    }),
                }
            }
        }
    }
    all
}

fn usage(range: TimeRange, by: GroupBy) -> Vec<UsageTotal> {
    const REMOTES: [(&str, f64, f64); 8] = [
        ("151.101.1.91", 0.31, 0.02),
        ("2a04:4e42::347", 0.22, 0.01),
        ("142.250.74.110", 0.14, 0.03),
        ("185.125.190.81", 0.12, 0.01),
        ("5.75.140.22", 0.01, 0.82),
        ("100.64.0.12", 0.03, 0.08),
        ("104.16.132.229", 0.05, 0.02),
        ("1.1.1.1", 0.01, 0.01),
    ];
    const SAMPLES: i64 = 96;
    let part = (range.to - range.from) / SAMPLES;
    let seconds = part as f64 / 1000.0;
    let mut totals: Vec<UsageTotal> = Vec::new();
    for sample in 0..SAMPLES {
        for process in processes(range.from + sample * part) {
            let amount = |rate: Option<f64>| (rate.unwrap_or(0.0) * seconds) as u64;
            let names: Vec<(String, f64, f64)> = match by {
                GroupBy::App => vec![(process.name.to_string(), 1.0, 1.0)],
                GroupBy::User => vec![(process.user.to_string(), 1.0, 1.0)],
                GroupBy::Service => process
                    .service
                    .iter()
                    .map(|name| (name.to_string(), 1.0, 1.0))
                    .collect(),
                GroupBy::Container => process
                    .container
                    .iter()
                    .map(|name| (name.to_string(), 1.0, 1.0))
                    .collect(),
                GroupBy::Remote => REMOTES
                    .map(|(name, down, up)| (name.into(), down, up))
                    .into(),
            };
            for (name, down, up) in names {
                let place = totals.iter().position(|total| total.name == name);
                let place = place.unwrap_or_else(|| {
                    totals.push(UsageTotal {
                        name,
                        ..UsageTotal::default()
                    });
                    totals.len() - 1
                });
                let total = &mut totals[place];
                total.down_bytes += (amount(process.down_rate) as f64 * down) as u64;
                total.up_bytes += (amount(process.up_rate) as f64 * up) as u64;
                if by == GroupBy::Remote {
                    continue;
                }
                total.cpu_ms += (f64::from(process.cpu) * 10.0 * seconds) as u64;
                total.memory_average += process.memory / SAMPLES as u64;
                total.memory_peak = total.memory_average * 6 / 5;
                total.read_bytes += amount(Some(process.read_rate));
                total.written_bytes += amount(Some(process.write_rate));
            }
        }
    }
    totals
}

/// What the agent of this machine says.
pub fn answer(request: &Request, now: i64) -> Reply {
    match request {
        Request::Watch { .. } => Reply::Done,
        Request::Status => Reply::Status(Box::new(Status {
            version: "1.0.0".into(),
            host_name: "atlas".into(),
            system: "Arch Linux".into(),
            kernel: Some("6.18.2-arch1-1".into()),
            started: now - 2 * DAY - 5 * HOUR,
            cpu: 0.3,
            memory: 16 * MB,
            database_bytes: 212 * MB,
            oldest: Some(now - 214 * DAY),
            clients: 1,
            address: Some("100.64.0.7:7677".into()),
            addresses: vec!["192.168.1.20".into(), "100.64.0.7".into()],
            problems: Vec::new(),
            fingerprint: None,
            utc_offset: Some(60),
            update: None,
        })),
        Request::History { query } => Reply::History(series(query)),
        Request::ProcessesAt { time } => {
            let from = time.div_euclid(30_000) * 30_000;
            Reply::ProcessesAt(ProcessesAt {
                range: TimeRange {
                    from,
                    to: from + 30_000,
                },
                exact: now - time < 2 * DAY,
                processes: processes(*time)
                    .iter()
                    .map(|process| ProcessUsage::over(process, 30.0))
                    .collect(),
            })
        }
        Request::Usage { range, by, .. } => Reply::Usage(usage(*range, *by)),
        Request::Events {
            range,
            kinds,
            limit,
        } => {
            let range = TimeRange {
                from: range.from.max(now - 30 * DAY),
                to: range.to.min(now),
            };
            Reply::Events(events(range, kinds, *limit as usize, now))
        }
        Request::Alerts => Reply::Alerts(alerts(now)),
        Request::AlertRules => Reply::AlertRules(rules()),
        Request::Receivers => Reply::Receivers(receivers()),
        // It agrees to everything, but the lists stay as they are.
        Request::SetRule { .. }
        | Request::RemoveRule { .. }
        | Request::SwitchRule { .. }
        | Request::SetReceiver { .. }
        | Request::RemoveReceiver { .. }
        | Request::TestReceiver { .. } => Reply::Done,
        _ => Reply::Denied,
    }
}

/// The last lines of its log, oldest first.
#[allow(dead_code)] // Only the tests read it: the demo shows the real log.
pub fn logs(now: i64) -> Vec<LogLine> {
    use Severity::*;
    const LINES: [(Severity, &str, &str); 14] = [
        (
            Info,
            "nginx.service",
            "192.168.1.20 GET /photos/thumb/8812 200 14ms",
        ),
        (
            Info,
            "tailscaled.service",
            "magicsock: derp-4 connected; connGen=1",
        ),
        (
            Info,
            "postgresql.service",
            "checkpoint complete: wrote 214 buffers (1.3%)",
        ),
        (
            Info,
            "nginx.service",
            "192.168.1.20 GET /photos/thumb/8813 200 11ms",
        ),
        (
            Warning,
            "jellyfin.service",
            "Slow query: 1204 ms for /Items/Latest",
        ),
        (
            Info,
            "NetworkManager.service",
            "dhcp4 (enp5s0): state changed new lease, address=192.168.1.10",
        ),
        (
            Info,
            "syncthing.service",
            "Completed initial scan of sendreceive folder \"Notes\"",
        ),
        (
            Info,
            "docker.service",
            "container 5a6e0b93d1f8 health status changed from starting to healthy",
        ),
        (
            Warning,
            "kernel",
            "r8169 0000:05:00.0 enp5s0: Rx checksum error, dropping packet",
        ),
        (
            Info,
            "sshd.service",
            "Accepted publickey for ana from 192.168.1.20 port 51844 ssh2: ED25519",
        ),
        (
            Critical,
            "backup-check.service",
            "Fatal: repository contains errors in pack 8f21c09e, run `restic repair packs`",
        ),
        (
            Info,
            "nginx.service",
            "192.168.1.31 GET /api/health 200 1ms",
        ),
        (
            Info,
            "systemd",
            "Started Discard unused blocks on filesystems.",
        ),
        (
            Info,
            "pocketop.service",
            "wrote 6 samples and 1 scan in 3 ms",
        ),
    ];
    (0..60)
        .map(|index| {
            let (severity, source, message) = LINES[index % LINES.len()];
            LogLine {
                time: now - (60 - index as i64) * 7_300,
                severity,
                source: source.into(),
                message: message.into(),
            }
        })
        .collect()
}

/// A close look at its database server.
#[allow(dead_code)] // Only the tests read it: the demo looks at real processes.
pub fn details() -> ProcessDetails {
    let connection = |remote: &str| Connection {
        protocol: PortProtocol::Tcp,
        local: "127.0.0.1:5432".into(),
        remote: remote.into(),
        state: "ESTABLISHED".into(),
    };
    ProcessDetails {
        group: Some("/system.slice/postgresql.service".into()),
        program: Some("/usr/bin/postgres".into()),
        directory: Some("/var/lib/postgres/data".into()),
        command: "/usr/bin/postgres -D /var/lib/postgres/data".into(),
        threads: Some(7),
        parents: vec![(1, "systemd".into())],
        files: Some(
            [
                "/dev/null",
                "/var/lib/postgres/data/postmaster.pid",
                "/var/lib/postgres/data/pg_wal/00000001000000030000004F",
                "/var/lib/postgres/data/base/16384/2619",
                "/var/lib/postgres/data/base/16384/16397",
                "/var/lib/postgres/data/global/pg_control",
            ]
            .map(Into::into)
            .into(),
        ),
        file_count: Some(6),
        ports: ports()
            .into_iter()
            .filter(|port| port.pid == Some(902))
            .collect(),
        connections: vec![
            connection("172.18.0.4:51822"),
            connection("172.18.0.4:51830"),
            connection("127.0.0.1:40112"),
        ],
        connection_count: 3,
    }
}
