use crate::types::wire;

wire! {
#[derive(Default)]
pub struct Battery {
    /// 0 to 100.
    pub percent: f32,
    pub state: BatteryState,
    /// Power going in or out right now.
    pub watts: Option<f32>,
    /// Until empty when discharging, until full when charging.
    pub seconds_left: Option<u64>,
}

#[derive(Copy, Default, Eq)]
pub enum BatteryState {
    Charging,
    Discharging,
    #[default]
    Full,
    /// Plugged in, but neither charging nor full.
    Idle,
}
}

#[cfg(target_os = "linux")]
pub(crate) fn read() -> Vec<Battery> {
    read_from("/sys/class/power_supply".as_ref())
}

#[cfg(target_os = "linux")]
fn read_from(root: &std::path::Path) -> Vec<Battery> {
    let Ok(supplies) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = supplies.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    paths.iter().filter_map(|path| read_one(path)).collect()
}

#[cfg(target_os = "linux")]
fn read_one(path: &std::path::Path) -> Option<Battery> {
    let text = |name: &str| {
        std::fs::read_to_string(path.join(name))
            .ok()
            .map(|text| text.trim().to_owned())
    };
    // Some drivers report a negative current while discharging.
    let number = |name: &str| text(name)?.parse::<f64>().ok().map(f64::abs);

    // Scope "Device" is a mouse or headset, not this machine.
    if text("type")? != "Battery" || text("scope").as_deref() == Some("Device") {
        return None;
    }
    let state = match text("status")?.as_str() {
        "Charging" => BatteryState::Charging,
        "Discharging" => BatteryState::Discharging,
        "Full" => BatteryState::Full,
        _ => BatteryState::Idle,
    };
    // Drivers report either energy (µWh) and power (µW), or charge (µAh) and current (µA).
    let watts = number("power_now")
        .map(|power| power / 1e6)
        .or_else(|| Some(number("current_now")? * number("voltage_now")? / 1e12));
    let (now, full, flow) = if let Some(energy) = number("energy_now") {
        (Some(energy), number("energy_full"), number("power_now"))
    } else {
        (
            number("charge_now"),
            number("charge_full"),
            number("current_now"),
        )
    };
    let remaining = match state {
        BatteryState::Discharging => now,
        BatteryState::Charging => full.zip(now).map(|(full, now)| (full - now).max(0.0)),
        _ => None,
    };
    Some(Battery {
        percent: number("capacity")? as f32,
        state,
        watts: watts.filter(|watts| *watts > 0.0).map(|watts| watts as f32),
        seconds_left: remaining
            .zip(flow.filter(|flow| *flow > 0.0))
            .map(|(remaining, flow)| (remaining / flow * 3600.0) as u64),
    })
}

#[cfg(windows)]
pub(crate) fn read() -> Vec<Battery> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the pointer is valid for the whole call.
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return Vec::new();
    }
    from_windows(
        status.ACLineStatus,
        status.BatteryFlag,
        status.BatteryLifePercent,
        status.BatteryLifeTime,
    )
    .into_iter()
    .collect()
}

/// Meanings are from the `SYSTEM_POWER_STATUS` documentation. Compiled for tests on every system.
#[cfg(any(windows, test))]
fn from_windows(plugged_in: u8, flag: u8, percent: u8, seconds_left: u32) -> Option<Battery> {
    const CHARGING: u8 = 8;
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;

    if flag == UNKNOWN || flag & NO_BATTERY != 0 || percent == UNKNOWN {
        return None;
    }
    let state = if flag & CHARGING != 0 {
        BatteryState::Charging
    } else if plugged_in != 1 {
        BatteryState::Discharging
    } else if percent >= 100 {
        BatteryState::Full
    } else {
        BatteryState::Idle
    };
    Some(Battery {
        percent: percent.into(),
        state,
        watts: None,
        seconds_left: (state == BatteryState::Discharging && seconds_left != u32::MAX)
            .then_some(seconds_left.into()),
    })
}

// shortcut: no battery on macOS, add IOKit power sources when macOS moves past best effort.
#[cfg(not(any(target_os = "linux", windows)))]
pub(crate) fn read() -> Vec<Battery> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    fn supply(root: &std::path::Path, name: &str, files: &[(&str, &str)]) {
        let path = root.join(name);
        std::fs::create_dir_all(&path).unwrap();
        for (file, text) in files {
            std::fs::write(path.join(file), format!("{text}\n")).unwrap();
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_charge_and_energy_batteries_and_skips_the_rest() {
        let root = std::env::temp_dir().join(format!("pocketop-battery-{}", std::process::id()));
        supply(&root, "ACAD", &[("type", "Mains")]);
        supply(
            &root,
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("capacity", "50"),
                ("charge_now", "2000000"),
                ("charge_full", "4000000"),
                ("current_now", "-1000000"),
                ("voltage_now", "15000000"),
            ],
        );
        supply(
            &root,
            "BAT1",
            &[
                ("type", "Battery"),
                ("status", "Charging"),
                ("capacity", "80"),
                ("energy_now", "40000000"),
                ("energy_full", "50000000"),
                ("power_now", "20000000"),
            ],
        );
        supply(
            &root,
            "mouse",
            &[("type", "Battery"), ("scope", "Device"), ("capacity", "9")],
        );
        let batteries = read_from(&root);
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!(
            batteries,
            [
                Battery {
                    percent: 50.0,
                    state: BatteryState::Discharging,
                    watts: Some(15.0),
                    seconds_left: Some(7200),
                },
                Battery {
                    percent: 80.0,
                    state: BatteryState::Charging,
                    watts: Some(20.0),
                    seconds_left: Some(1800),
                },
            ]
        );
    }

    #[test]
    fn reads_windows_power_status() {
        assert_eq!(from_windows(1, 128, 255, u32::MAX), None, "desktop");
        assert_eq!(from_windows(255, 255, 255, u32::MAX), None, "unknown");
        let state = |ac, flag, percent| from_windows(ac, flag, percent, 60).unwrap().state;
        assert_eq!(state(1, 8, 40), BatteryState::Charging);
        assert_eq!(state(0, 0, 40), BatteryState::Discharging);
        assert_eq!(state(1, 1, 100), BatteryState::Full);
        assert_eq!(state(1, 0, 80), BatteryState::Idle);
        assert_eq!(from_windows(0, 0, 40, 60).unwrap().seconds_left, Some(60));
        assert_eq!(from_windows(0, 0, 40, u32::MAX).unwrap().seconds_left, None);
    }
}
