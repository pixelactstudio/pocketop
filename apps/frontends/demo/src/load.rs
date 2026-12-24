//! What each program does at any moment.

pub const SECOND: f64 = 1000.0;
pub const MINUTE: f64 = 60.0 * SECOND;
pub const HOUR: f64 = 60.0 * MINUTE;
pub const DAY: f64 = 24.0 * HOUR;
pub const MB: f64 = 1024.0 * 1024.0;
pub const GB: f64 = 1024.0 * MB;

/// Per second, except memory.
#[derive(Debug, Clone, Copy, Default)]
pub struct Load {
    pub cores: f64,
    pub memory: f64,
    pub read: f64,
    pub written: f64,
    pub down: f64,
    pub up: f64,
}

/// The same number from 0 to 1 for the same name and place.
pub fn chance(name: &str, place: i64) -> f64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ place as u64;
    for byte in name.bytes().chain(place.to_le_bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash ^= hash >> 32;
    hash = hash.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    (hash >> 11) as f64 / (1_u64 << 53) as f64
}

/// Moves smoothly between 0 and 1, about once per `step`.
pub fn noise(name: &str, time: f64, step: f64) -> f64 {
    let place = time / step;
    let start = place.floor();
    let part = place - start;
    let part = part * part * (3.0 - 2.0 * part);
    chance(name, start as i64) * (1.0 - part) + chance(name, start as i64 + 1) * part
}

/// A hill between two hours.
fn hill(hour: f64, from: f64, to: f64) -> f64 {
    if hour <= from || hour >= to {
        return 0.0;
    }
    (std::f64::consts::PI * (hour - from) / (to - from))
        .sin()
        .powf(0.6)
}

/// Switched off: a holiday, and a few short breaks. `ago` is in days.
pub fn is_off(ago: f64) -> bool {
    let breaks = [(131.0, 142.0), (236.2, 236.9), (61.1, 61.5), (9.40, 9.44)];
    breaks.iter().any(|(from, to)| (*from..*to).contains(&ago))
}

/// All programs that do something. The rest only takes memory.
pub fn loads(time: f64, start: f64) -> Vec<(&'static str, Load)> {
    let ago = (start - time) / DAY;
    let hour = (time / HOUR).rem_euclid(24.0);
    let day = (time / DAY).floor() as i64;
    let is_weekend = (day + 3).rem_euclid(7) >= 5;
    let n = |name: &str, step: f64| 0.6 + 0.8 * noise(name, time, step);
    // The last minutes are lively, because they are what one sees first: a build, a film, and a scan
    // of the photos.
    let is_now = ago < 0.03;
    let season = 0.55 + 0.45 * (ago / 58.0).sin() + 0.25 * (ago / 17.0).sin();
    let (code, build, film, scan);
    if is_now {
        code = 0.9;
        build = (1.15 * noise("build now", time, 38.0 * SECOND) - 0.12).max(0.12);
        film = 0.35 + 0.9 * noise("film now", time, 25.0 * SECOND);
        scan = (1.2 * noise("scan now", time, 45.0 * SECOND) - 0.35).max(0.0);
    } else {
        code = if is_weekend && chance("weekend", day) < 0.7 {
            0.0
        } else {
            hill(hour, 8.2, 12.2) + hill(hour, 13.0, 18.3) + 0.8 * hill(hour, 20.0, 23.0)
        };
        let burst = (noise("build", time, 11.0 * MINUTE) - 0.35).max(0.0) * 2.2;
        build = code * (burst * season.max(0.15) + 0.35 * noise("builds", time, 90.0 * MINUTE));
        let is_evening = if chance("film", day) < 0.65 { 1.0 } else { 0.1 };
        film = hill(hour, 17.5 + chance("film start", day), 22.4) * is_evening;
        scan = if day % 7 == 2 {
            hill(hour, 1.5, 3.4)
        } else {
            0.0
        };
    }
    let backup = hill(hour, 3.0, 4.3);
    let model = if ago > 3.0 {
        hill(ago % 9.0, 2.0, 2.7)
    } else {
        0.0
    };
    let grown = 1.0 - 0.35 * (ago / 400.0).clamp(0.0, 1.0);
    let on = |amount: f64| if amount > 0.0 { 1.0 } else { 0.0 };
    let load = |cores, memory, read, written, down, up| Load {
        cores,
        memory,
        read,
        written,
        down,
        up,
    };
    vec![
        (
            "rustc",
            load(
                18.0 * build,
                (0.3 + 2.4 * build) * GB * on(build),
                38e6 * build,
                60e6 * build,
                0.0,
                0.0,
            ),
        ),
        (
            "cargo",
            load(
                0.5 * build,
                130.0 * MB * on(build),
                3e6 * build,
                2e6 * build,
                0.0,
                0.0,
            ),
        ),
        (
            "rust-analyzer",
            load(
                4.0 * code
                    * (noise(
                        "analyzer",
                        time,
                        if is_now { 15.0 * SECOND } else { 7.0 * MINUTE },
                    ) - 0.3)
                        .max(0.0),
                (0.3 + 1.9 * code.min(1.0)) * GB,
                0.4e6 * code,
                0.1e6 * code,
                0.0,
                0.0,
            ),
        ),
        (
            "firefox",
            load(
                1.7 * code.max(0.05)
                    * n("firefox", if is_now { 12.0 * SECOND } else { 3.0 * MINUTE }).powf(1.6),
                (0.6 + 1.4 * (code + film).min(1.0)) * GB,
                0.0,
                0.2e6,
                2.6e6
                    * code.max(0.04)
                    * n("pages", if is_now { 14.0 * SECOND } else { MINUTE }).powi(3),
                0.12e6 * code,
            ),
        ),
        (
            "jellyfin",
            load(
                3.6 * film * n("scenes", 5.0 * MINUTE).powf(0.7) + 0.08,
                (0.72 + 0.3 * film) * GB,
                9e6 * film,
                12e6 * film,
                0.1e6 * film,
                5.5e6 * film * n("stream", 4.0 * MINUTE),
            ),
        ),
        (
            "photos",
            load(
                4.5 * scan * n("photos", 5.0 * MINUTE) + 0.04,
                (0.45 + 1.0 * scan) * GB,
                24e6 * scan + 0.1e6,
                3e6 * scan + 0.1e6,
                0.1e6,
                0.1e6,
            ),
        ),
        (
            "restic",
            load(
                2.6 * backup * n("backup", 5.0 * MINUTE),
                160.0 * MB * on(backup),
                90e6 * backup,
                0.4e6 * backup,
                0.1e6 * backup,
                17e6 * backup,
            ),
        ),
        (
            "ollama",
            load(
                9.0 * model * n("model", 5.0 * MINUTE),
                5.5 * GB * on(model),
                60e6 * model * on(noise("loading", time, HOUR) - 0.6),
                0.0,
                0.0,
                0.0,
            ),
        ),
        (
            "postgres",
            load(
                0.35 * n("queries", 5.0 * MINUTE) * (0.4 + code + scan),
                0.42 * GB * grown,
                0.2e6 + 2e6 * scan,
                0.3e6 + 2e6 * scan,
                0.0,
                0.0,
            ),
        ),
        (
            "home-assistant",
            load(
                0.05 * n("home", 5.0 * MINUTE),
                0.42 * GB * grown,
                0.1e6,
                0.1e6,
                20e3,
                8e3,
            ),
        ),
        (
            "syncthing",
            load(
                0.25 * n("sync", 5.0 * MINUTE).powi(3),
                0.12 * GB,
                0.3e6 * n("sync read", 3.0 * MINUTE).powi(4),
                0.1e6,
                0.35e6 * n("sync down", 3.0 * MINUTE).powi(3),
                0.3e6 * n("sync up", 3.0 * MINUTE).powi(3),
            ),
        ),
        (
            "nginx",
            load(0.02, 44.0 * MB, 0.0, 0.0, 0.2e6 * film, 0.3e6 * film),
        ),
        ("dockerd", load(0.02, 100.0 * MB, 0.0, 0.0, 0.0, 0.0)),
        ("tailscaled", load(0.01, 60.0 * MB, 0.0, 0.0, 30e3, 40e3)),
        ("mpd", load(0.012, 42.0 * MB, 0.0, 0.0, 0.0, 0.0)),
        (
            "sway",
            load(0.05 * code.max(0.1), 150.0 * MB, 0.0, 0.0, 0.0, 0.0),
        ),
        ("pocketop", load(0.01, 15.0 * MB, 0.0, 20e3, 0.0, 0.0)),
    ]
}
