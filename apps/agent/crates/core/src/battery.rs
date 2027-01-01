#[cfg(target_os = "linux")]
use crate::kept::{Folder, Kept};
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
    /// How much of its original capacity a full battery still holds, as a whole number from 0 to
    /// 100. Nothing when the system does not tell.
    pub health: Option<f32>,
    /// How many charge cycles it has been through. Nothing when the battery does not count them.
    pub cycles: Option<u32>,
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

/// What changes over months, so it is looked at only now and then.
#[cfg(any(target_os = "linux", windows, test))]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Wear {
    health: Option<f32>,
    cycles: Option<u32>,
}

/// From the capacity of a full battery and the one it was built with, in any unit.
fn health(full: f64, design: f64) -> Option<f32> {
    // A new battery often holds a little more than it was built for. Whole numbers, because some
    // programs round and others cut, and they should all say the same.
    (full > 0.0 && design > 0.0).then(|| (full / design * 100.0).round().min(100.0) as f32)
}

/// The batteries of this machine, with files that stay open.
#[cfg(target_os = "linux")]
pub(crate) struct Batteries {
    path: std::path::PathBuf,
    folder: Folder,
    /// Their wear is read when they are found, which [`Folder`] asks for every ten minutes.
    found: Vec<(Files, Wear)>,
}

/// The files of one battery by their names. Which ones there are depends on the driver.
#[cfg(target_os = "linux")]
type Files = std::collections::HashMap<&'static str, Kept>;

#[cfg(target_os = "linux")]
impl Default for Batteries {
    fn default() -> Self {
        Self::new("/sys/class/power_supply".into())
    }
}

#[cfg(target_os = "linux")]
impl Batteries {
    fn new(path: std::path::PathBuf) -> Self {
        Self {
            folder: Folder::new(&path),
            path,
            found: Vec::new(),
        }
    }

    pub(crate) fn read(&mut self, buffer: &mut Vec<u8>) -> Vec<Battery> {
        if self.folder.has_changed(buffer) {
            let supplies = std::fs::read_dir(&self.path).into_iter().flatten();
            let mut paths: Vec<_> = supplies.flatten().map(|entry| entry.path()).collect();
            paths.sort();
            let found = paths
                .iter()
                .filter_map(|path| Some((files_of(path)?, wear_of(path))));
            self.found = found.collect();
        }
        let found = self.found.iter_mut();
        let read = |(files, wear): &mut (Files, Wear)| {
            let Wear { health, cycles } = *wear;
            Some(Battery {
                health,
                cycles,
                ..read_one(files, buffer)?
            })
        };
        found.filter_map(read).collect()
    }
}

/// Nothing for what is no battery of this machine.
#[cfg(target_os = "linux")]
fn files_of(path: &std::path::Path) -> Option<Files> {
    let text = |name| std::fs::read_to_string(path.join(name)).ok();
    // Scope "Device" is a mouse or headset, not this machine.
    let is_other = text("scope").is_some_and(|scope| scope.trim() == "Device");
    if text("type")?.trim() != "Battery" || is_other {
        return None;
    }
    let names = [
        "status",
        "capacity",
        "power_now",
        "current_now",
        "voltage_now",
        "energy_now",
        "energy_full",
        "charge_now",
        "charge_full",
    ];
    let files = names.into_iter().map(|name| (name, path.join(name)));
    let files = files.filter(|(_, path)| path.exists());
    Some(files.map(|(name, path)| (name, Kept::new(path))).collect())
}

#[cfg(target_os = "linux")]
fn wear_of(path: &std::path::Path) -> Wear {
    let text = |name| std::fs::read_to_string(path.join(name)).ok();
    let number = |name| text(name)?.trim().parse::<u32>().ok();
    let of = |full, design| health(number(full)?.into(), number(design)?.into());
    Wear {
        health: of("energy_full", "energy_full_design")
            .or_else(|| of("charge_full", "charge_full_design")),
        // Drivers that do not count them say 0.
        cycles: number("cycle_count").filter(|cycles| *cycles > 0),
    }
}

#[cfg(target_os = "linux")]
fn read_one(files: &mut Files, buffer: &mut Vec<u8>) -> Option<Battery> {
    let status = files.get_mut("status")?.read(buffer)?.trim().to_owned();
    // Some drivers report a negative current while discharging.
    let mut number = |name: &str| files.get_mut(name)?.number(buffer).map(f64::abs);
    let state = match status.as_str() {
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
        health: None,
        cycles: None,
    })
}

#[cfg(windows)]
#[derive(Default)]
pub(crate) struct Batteries {
    /// The path of each battery that says its power in milliwatts.
    paths: Vec<Vec<u16>>,
    wear: Wear,
    wear_read_at: Option<std::time::Instant>,
}

#[cfg(windows)]
impl Batteries {
    /// Windows gives all batteries as one.
    pub(crate) fn read(&mut self) -> Vec<Battery> {
        const AGAIN: std::time::Duration = std::time::Duration::from_secs(600);
        let Some(battery) = power_status() else {
            return Vec::new();
        };
        if self.wear_read_at.is_none_or(|at| at.elapsed() >= AGAIN) {
            let (paths, information): (Vec<_>, Vec<_>) = information().into_iter().unzip();
            self.wear = wear_of_windows(&information);
            let own = information.iter().zip(paths);
            self.paths = own
                .filter(|(battery, _)| battery.is_own() && !battery.is_relative())
                .map(|(_, path)| path)
                .collect();
            self.wear_read_at = Some(std::time::Instant::now());
        }
        let Wear { health, cycles } = self.wear;
        let rates: Vec<_> = self.paths.iter().map(|path| rate(path)).collect();
        vec![Battery {
            watts: watts_of_windows(&rates),
            health,
            cycles,
            ..battery
        }]
    }
}

#[cfg(windows)]
fn power_status() -> Option<Battery> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the pointer is valid for the whole call.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    from_windows(
        status.ACLineStatus,
        status.BatteryFlag,
        status.BatteryLifePercent,
        status.BatteryLifeTime,
    )
}

/// What `BATTERY_INFORMATION` says about each battery. It comes from the battery driver, and
/// `GetSystemPowerStatus` does not pass it on.
#[cfg(windows)]
fn information() -> Vec<(Vec<u16>, Information)> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT as PRESENT, CM_Get_Device_Interface_List_SizeW,
        CM_Get_Device_Interface_ListW, CR_SUCCESS,
    };
    use windows::Win32::System::Power::GUID_DEVICE_BATTERY as CLASS;
    use windows::core::PCWSTR;

    let mut length = 0;
    // SAFETY: the pointers are valid for the whole call.
    let sized =
        unsafe { CM_Get_Device_Interface_List_SizeW(&mut length, &CLASS, PCWSTR::null(), PRESENT) };
    // The paths one after the other, each ended by a zero.
    let mut paths = vec![0; length as usize];
    // SAFETY: the buffer is as long as it says.
    let listed =
        unsafe { CM_Get_Device_Interface_ListW(&CLASS, PCWSTR::null(), &mut paths, PRESENT) };
    if sized != CR_SUCCESS || listed != CR_SUCCESS {
        return Vec::new();
    }
    let paths = paths.split_inclusive(|sign| *sign == 0);
    paths
        .filter(|path| path.len() > 1)
        .filter_map(|path| Some((path.to_vec(), information_of(path)?)))
        .collect()
}

/// The battery that is in there now, with its tag. `path` ends with a zero.
#[cfg(windows)]
fn open(
    path: &[u16],
) -> Option<(
    windows::core::Owned<windows::Win32::Foundation::HANDLE>,
    u32,
)> {
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Power::IOCTL_BATTERY_QUERY_TAG;
    use windows::core::{Owned, PCWSTR};

    // All requests ask for no more than reading, so nothing more is asked for here.
    // SAFETY: the path ends with a zero, and the handle is closed when it goes out of scope.
    let battery = unsafe {
        Owned::new(
            CreateFileW(
                PCWSTR(path.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .ok()?,
        )
    };
    // Zero milliseconds: do not wait for one.
    let tag = ask(*battery, IOCTL_BATTERY_QUERY_TAG, &0_u32)?;
    Some((battery, tag))
}

/// Milliwatts, less than zero while it runs down.
#[cfg(windows)]
fn rate(path: &[u16]) -> Option<i32> {
    use windows::Win32::System::Power::{
        BATTERY_STATUS, BATTERY_WAIT_STATUS, IOCTL_BATTERY_QUERY_STATUS,
    };

    let (battery, tag) = open(path)?;
    // No time to wait, so the answer is what the driver knows now.
    let question = BATTERY_WAIT_STATUS {
        BatteryTag: tag,
        ..Default::default()
    };
    let answer: BATTERY_STATUS = ask(*battery, IOCTL_BATTERY_QUERY_STATUS, &question)?;
    Some(answer.Rate)
}

#[cfg(windows)]
fn information_of(path: &[u16]) -> Option<Information> {
    use windows::Win32::System::Power::{
        BATTERY_INFORMATION, BATTERY_QUERY_INFORMATION, BatteryInformation,
        IOCTL_BATTERY_QUERY_INFORMATION,
    };

    let (battery, tag) = open(path)?;
    let question = BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: BatteryInformation,
        AtRate: 0,
    };
    let answer: BATTERY_INFORMATION = ask(*battery, IOCTL_BATTERY_QUERY_INFORMATION, &question)?;
    Some(Information {
        capabilities: answer.Capabilities,
        designed: answer.DesignedCapacity,
        full: answer.FullChargedCapacity,
        cycles: answer.CycleCount,
    })
}

/// Nothing when the driver does not fill the whole answer.
#[cfg(windows)]
fn ask<Question, Answer: Default>(
    device: windows::Win32::Foundation::HANDLE,
    code: u32,
    question: &Question,
) -> Option<Answer> {
    use windows::Win32::System::IO::DeviceIoControl;

    let mut answer = Answer::default();
    let mut length = 0;
    // SAFETY: both pointers are valid for the whole call, with the sizes of what they point to.
    unsafe {
        DeviceIoControl(
            device,
            code,
            Some(std::ptr::from_ref(question).cast()),
            size_of::<Question>() as u32,
            Some(std::ptr::from_mut(&mut answer).cast()),
            size_of::<Answer>() as u32,
            Some(&mut length),
            None,
        )
    }
    .ok()?;
    (length as usize == size_of::<Answer>()).then_some(answer)
}

/// The fields of `BATTERY_INFORMATION` that are read.
#[cfg(any(windows, test))]
#[derive(Clone, Copy)]
struct Information {
    capabilities: u32,
    designed: u32,
    full: u32,
    cycles: u32,
}

#[cfg(any(windows, test))]
impl Information {
    /// Whether it is a battery of the machine, and not one such as a UPS.
    fn is_own(&self) -> bool {
        const SYSTEM_BATTERY: u32 = 0x8000_0000;
        const SHORT_TERM: u32 = 0x2000_0000;

        self.capabilities & (SYSTEM_BATTERY | SHORT_TERM) == SYSTEM_BATTERY
    }

    /// Whether its numbers are in a unit that nobody knows.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn is_relative(&self) -> bool {
        self.capabilities & 0x4000_0000 != 0
    }
}

/// Of all batteries together, as Windows shows them. Nothing when one of them does not tell.
/// Compiled for tests on every system.
#[cfg(any(windows, test))]
fn watts_of_windows(rates: &[Option<i32>]) -> Option<f32> {
    const UNKNOWN_RATE: i32 = i32::MIN;

    let mut all = 0;
    for rate in rates {
        all += i64::from(rate.filter(|rate| *rate != UNKNOWN_RATE)?);
    }
    (all != 0).then(|| (all.abs() as f64 / 1000.0) as f32)
}

/// Compiled for tests on every system.
#[cfg(any(windows, test))]
fn wear_of_windows(batteries: &[Information]) -> Wear {
    const UNKNOWN_CAPACITY: u32 = u32::MAX;

    let own: Vec<_> = batteries
        .iter()
        .filter(|battery| battery.is_own())
        .collect();
    // Without one of the numbers, the sum of the others would say something else.
    let is_known = |capacity| capacity != 0 && capacity != UNKNOWN_CAPACITY;
    let all_known = own
        .iter()
        .all(|battery| is_known(battery.designed) && is_known(battery.full));
    let sum = |capacity: fn(&Information) -> u32| {
        own.iter().map(|battery| f64::from(capacity(battery))).sum()
    };
    Wear {
        health: all_known
            .then(|| health(sum(|battery| battery.full), sum(|battery| battery.designed)))
            .flatten(),
        // The cycles of several batteries are no number of anything.
        cycles: match own[..] {
            [battery] => Some(battery.cycles).filter(|cycles| *cycles > 0),
            _ => None,
        },
    }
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
        health: None,
        cycles: None,
    })
}

/// From the driver of the battery. A Mac without one has no such entry.
#[cfg(target_os = "macos")]
pub(crate) fn read() -> Vec<Battery> {
    let output = std::process::Command::new("/usr/sbin/ioreg")
        .args(["-r", "-c", "AppleSmartBattery", "-d", "1", "-w", "0"])
        .stdin(std::process::Stdio::null())
        .output();
    let text = output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    from_ioreg(&text.unwrap_or_default()).into_iter().collect()
}

/// Reads lines such as `"CycleCount" = 212`. Compiled for tests on every system.
#[cfg(any(target_os = "macos", test))]
fn from_ioreg(text: &str) -> Option<Battery> {
    /// The time that is left while it is not known yet, in minutes.
    const UNKNOWN: f64 = 65535.0;

    let value = |name: &str| {
        text.lines().find_map(|line| {
            let (key, value) = line.trim().split_once(" = ")?;
            (key.trim_matches('"') == name).then_some(value)
        })
    };
    let number = |name: &str| value(name)?.parse::<u64>().ok();
    // Numbers below zero are written as if they had no sign.
    let amount = |name: &str| number(name).map(|number| number.cast_signed() as f64);
    let is = |name: &str| value(name) == Some("Yes");

    // On Apple silicon these two are percent, on Intel milliampere hours.
    let (now, full) = (amount("CurrentCapacity")?, amount("MaxCapacity")?);
    if value("BatteryInstalled") == Some("No") || full <= 0.0 {
        return None;
    }
    let state = if is("FullyCharged") {
        BatteryState::Full
    } else if is("IsCharging") {
        BatteryState::Charging
    } else if is("ExternalConnected") {
        BatteryState::Idle
    } else {
        BatteryState::Discharging
    };
    // Milliampere times millivolt are millionths of a watt.
    let watts = amount("Amperage").zip(amount("Voltage"));
    let watts = watts.map(|(current, voltage)| (current * voltage / 1e6).abs() as f32);
    let is_moving = matches!(state, BatteryState::Charging | BatteryState::Discharging);
    let minutes = amount("TimeRemaining").filter(|time| is_moving && (0.0..UNKNOWN).contains(time));
    let whole = amount("AppleRawMaxCapacity").unwrap_or(full);
    Some(Battery {
        percent: (now / full * 100.0).clamp(0.0, 100.0) as f32,
        state,
        watts: watts.filter(|watts| *watts > 0.0),
        seconds_left: minutes.map(|minutes| minutes as u64 * 60),
        health: amount("DesignCapacity").and_then(|design| health(whole, design)),
        cycles: number("CycleCount")
            .and_then(|cycles| cycles.try_into().ok())
            .filter(|cycles| *cycles > 0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_a_mac_says() {
        let text = "+-o AppleSmartBattery  <class AppleSmartBattery, id 0x100000a3f>\n    {\n      \
            \"ExternalConnected\" = No\n      \"TimeRemaining\" = 250\n      \
            \"AppleRawMaxCapacity\" = 4100\n      \"CurrentCapacity\" = 81\n      \
            \"MaxCapacity\" = 100\n      \"DesignCapacity\" = 5000\n      \
            \"Amperage\" = 18446744073709550616\n      \"Voltage\" = 12000\n      \
            \"IsCharging\" = No\n      \"FullyCharged\" = No\n      \"CycleCount\" = 212\n    }\n";
        let battery = from_ioreg(text).unwrap();
        assert_eq!(battery.percent, 81.0);
        assert_eq!(battery.state, BatteryState::Discharging);
        assert_eq!(battery.watts, Some(12.0));
        assert_eq!(battery.seconds_left, Some(15_000));
        assert_eq!((battery.health, battery.cycles), (Some(82.0), Some(212)));

        // Plugged in, on Intel, where the capacity is no percentage.
        let text = text
            .replace("\"ExternalConnected\" = No", "\"ExternalConnected\" = Yes")
            .replace("\"AppleRawMaxCapacity\" = 4100", "\"Other\" = 1")
            .replace("\"CurrentCapacity\" = 81", "\"CurrentCapacity\" = 2050")
            .replace("\"MaxCapacity\" = 100", "\"MaxCapacity\" = 4100");
        let battery = from_ioreg(&text).unwrap();
        assert_eq!((battery.percent, battery.state), (50.0, BatteryState::Idle));
        assert_eq!((battery.health, battery.seconds_left), (Some(82.0), None));
        assert_eq!(from_ioreg(""), None);
    }

    #[test]
    fn adds_up_the_power_of_all_batteries_of_windows() {
        assert_eq!(watts_of_windows(&[Some(-12_500)]), Some(12.5));
        assert_eq!(watts_of_windows(&[Some(-9_000), Some(-1_000)]), Some(10.0));
        assert_eq!(watts_of_windows(&[Some(5_000), Some(i32::MIN)]), None);
        assert_eq!(watts_of_windows(&[Some(5_000), None]), None);
        assert_eq!(watts_of_windows(&[Some(0)]), None);
        assert_eq!(watts_of_windows(&[]), None);
    }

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
        let batteries = Batteries::new(root.clone()).read(&mut Vec::new());
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!(
            batteries,
            [
                Battery {
                    percent: 50.0,
                    state: BatteryState::Discharging,
                    watts: Some(15.0),
                    seconds_left: Some(7200),
                    health: None,
                    cycles: None,
                },
                Battery {
                    percent: 80.0,
                    state: BatteryState::Charging,
                    watts: Some(20.0),
                    seconds_left: Some(1800),
                    health: None,
                    cycles: None,
                },
            ]
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_how_worn_a_battery_is() {
        let root = std::env::temp_dir().join(format!("pocketop-wear-{}", std::process::id()));
        let wear = |files: &[(&str, &str)]| {
            supply(&root, "BAT0", files);
            let wear = wear_of(&root.join("BAT0"));
            std::fs::remove_dir_all(&root).unwrap();
            (wear.health, wear.cycles)
        };
        let charge = |full, design| [("charge_full", full), ("charge_full_design", design)];

        assert_eq!(wear(&charge("3550000", "5675000")), (Some(63.0), None));
        assert_eq!(wear(&charge("5200000", "5000000")), (Some(100.0), None));
        assert_eq!(wear(&charge("3550000", "0")), (None, None));
        assert_eq!(wear(&charge("0", "5675000")), (None, None));
        assert_eq!(wear(&[("charge_full", "3550000")]), (None, None));
        assert_eq!(
            wear(&[("charge_full_design", "1"), ("cycle_count", "0")]),
            (None, None)
        );
        assert_eq!(
            wear(&[
                ("energy_full", "40000000"),
                ("energy_full_design", "50000000"),
                ("cycle_count", "212"),
            ]),
            (Some(80.0), Some(212))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_battery_has_its_wear() {
        let root = std::env::temp_dir().join(format!("pocketop-worn-{}", std::process::id()));
        let files = [
            ("type", "Battery"),
            ("status", "Full"),
            ("capacity", "100"),
            ("charge_full", "3000000"),
            ("charge_full_design", "4000000"),
            ("cycle_count", "7"),
        ];
        supply(&root, "BAT0", &files);
        let mut batteries = Batteries::new(root.clone());
        let mut buffer = Vec::new();
        for _ in 0..2 {
            let found = batteries.read(&mut buffer);
            assert_eq!((found[0].health, found[0].cycles), (Some(75.0), Some(7)));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_older_agent_does_not_say_how_worn_it_is() {
        let text = r#"{"percent":50.0,"state":"full","watts":null,"secondsLeft":null}"#;
        let battery: Battery = serde_json::from_str(text).unwrap();
        assert_eq!((battery.health, battery.cycles), (None, None));
    }

    #[test]
    fn adds_up_how_worn_windows_batteries_are() {
        const OWN: u32 = 0x8000_0000;
        let battery = |capabilities, designed, full, cycles| Information {
            capabilities,
            designed,
            full,
            cycles,
        };
        let wear = |batteries: &[Information]| {
            let wear = wear_of_windows(batteries);
            (wear.health, wear.cycles)
        };

        assert_eq!(wear(&[]), (None, None));
        assert_eq!(
            wear(&[battery(OWN, 50_000, 40_000, 212)]),
            (Some(80.0), Some(212))
        );
        assert_eq!(
            wear(&[battery(OWN, 50_000, 52_000, 0)]),
            (Some(100.0), None)
        );
        assert_eq!(wear(&[battery(OWN, 0, 40_000, 0)]), (None, None));
        assert_eq!(wear(&[battery(OWN, u32::MAX, 40_000, 0)]), (None, None));
        let two = [
            battery(OWN, 30_000, 30_000, 3),
            battery(OWN, 70_000, 40_000, 9),
        ];
        assert_eq!(wear(&two), (Some(70.0), None));
        // A UPS is not part of the machine.
        let ups = battery(OWN | 0x2000_0000, 9_000, 1, 1);
        assert_eq!(wear(&[ups, battery(OWN, 10, 5, 0)]), (Some(50.0), None));
    }

    /// The runner of CI has no battery, so this only shows that asking for them works.
    #[cfg(windows)]
    #[test]
    fn asks_windows_for_its_batteries() {
        assert!(information().len() < 16);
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
