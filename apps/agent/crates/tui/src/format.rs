/// Short sizes in powers of 1024: `512B`, `1.5K`, `11.2G`.
pub fn bytes(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "K", "M", "G", "T"] {
        // 999.5 would print as four digits and break column widths.
        if value < 999.5 {
            return if unit == "B" || value >= 99.95 {
                format!("{value:.0}{unit}")
            } else {
                format!("{value:.1}{unit}")
            };
        }
        value /= 1024.0;
    }
    format!("{value:.1}P")
}

pub fn rate(bytes_per_second: f64) -> String {
    format!("{}/s", bytes(bytes_per_second as u64))
}

/// The two largest units: `3d 4h`, `4h 12m`, `12m 05s`.
pub fn duration(seconds: u64) -> String {
    let (days, hours) = (seconds / 86_400, seconds / 3_600 % 24);
    let (minutes, seconds) = (seconds / 60 % 60, seconds % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else {
        format!("{minutes}m {seconds:02}s")
    }
}

/// A moment as the clock on the wall shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub year: i64,
    /// From 0.
    pub month: usize,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

impl Local {
    pub fn new(millis: i64) -> Self {
        let seconds = millis.div_euclid(1000);
        Self::from_seconds(seconds + utc_offset(seconds))
    }

    /// Days to a date, after Howard Hinnant's `civil_from_days`. Years start in March there, so
    /// the leap day comes last.
    fn from_seconds(seconds: i64) -> Self {
        let days = seconds.div_euclid(86_400) + 719_468;
        let era = days.div_euclid(146_097);
        let day = days.rem_euclid(146_097);
        let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
        let day_of_year = day - (365 * year + year / 4 - year / 100);
        let month = (5 * day_of_year + 2) / 153;
        Self {
            year: era * 400 + year + i64::from(month >= 10),
            month: ((month + 2) % 12) as usize,
            day: day_of_year - (153 * month + 2) / 5 + 1,
            hour: seconds.div_euclid(3_600).rem_euclid(24),
            minute: seconds.div_euclid(60).rem_euclid(60),
            second: seconds.rem_euclid(60),
        }
    }
}

/// `14:05`
pub fn clock(millis: i64) -> String {
    let time = Local::new(millis);
    format!("{:02}:{:02}", time.hour, time.minute)
}

/// `Dec 22`
pub fn day(millis: i64) -> String {
    let time = Local::new(millis);
    format!("{} {}", MONTHS[time.month], time.day)
}

/// `Dec 22 14:05:09`, always 15 characters wide.
pub fn moment(millis: i64) -> String {
    let time = Local::new(millis);
    format!(
        "{} {:>2} {:02}:{:02}:{:02}",
        MONTHS[time.month], time.day, time.hour, time.minute, time.second
    )
}

/// Seconds that local time is ahead of UTC at a moment.
#[cfg(unix)]
pub fn utc_offset(seconds: i64) -> i64 {
    // SAFETY: `tm` is a C struct for which zeroes are valid, and the function only writes to it.
    unsafe {
        let mut local: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&(seconds as libc::time_t), &mut local).is_null() {
            return 0;
        }
        i64::from(local.tm_gmtoff as i32)
    }
}

/// Seconds that local time is ahead of UTC at a moment.
#[cfg(windows)]
pub fn utc_offset(seconds: i64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    };
    // Windows counts tenths of a microsecond since 1601.
    let ticks = (seconds + 11_644_473_600) as u64 * 10_000_000;
    let utc = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut system, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut shifted = FILETIME::default();
    // SAFETY: All pointers are to local variables that live through the calls.
    let done = unsafe {
        FileTimeToSystemTime(&utc, &mut system)
            .and_then(|()| SystemTimeToTzSpecificLocalTime(None, &system, &mut local))
            .and_then(|()| SystemTimeToFileTime(&local, &mut shifted))
    };
    if done.is_err() {
        return 0;
    }
    let shifted = u64::from(shifted.dwHighDateTime) << 32 | u64::from(shifted.dwLowDateTime);
    (shifted as i64 - ticks as i64) / 10_000_000
}

/// The part of the computer that a sensor belongs to. The names are those of the drivers of Linux, and
/// `thermal zone` on Windows.
pub fn part(label: &str) -> Option<&'static str> {
    // Most laptops only have one, around the processor. Some name other places, such as `GFXZ`.
    if let Some(zone) = label.strip_prefix("thermal zone ") {
        return Some(match zone.get(..3) {
            Some("GFX" | "GPU") => "GPU",
            Some("BAT" | "CHG" | "EXT" | "LOC" | "PCH") => "Mainboard",
            _ => "CPU",
        });
    }
    // A second card of the same kind has a number behind it, such as `iwlwifi_1`.
    let driver = label.split([' ', '_']).next()?;
    Some(match driver {
        "k10temp" | "coretemp" | "zenpower" | "cpu" => "CPU",
        "amdgpu" | "nouveau" | "nvidia" | "radeon" | "i915" | "xe" => "GPU",
        "nvme" | "drivetemp" => "Disk",
        "iwlwifi" | "ath10k" | "ath11k" | "ath12k" | "mt7921" | "mt7925" => "Wi-Fi",
        "r8169" | "igc" | "atlantic" | "ixgbe" => "Network",
        "acpitz" => "Mainboard",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_of_windows_is_the_processor_unless_it_says_otherwise() {
        let parts = ["TZ00", "CPUZ", "GFXZ", "BATZ", "É"];
        let parts = parts.map(|zone| part(&format!("thermal zone {zone}")).unwrap());
        assert_eq!(parts, ["CPU", "CPU", "GPU", "Mainboard", "CPU"]);
        assert_eq!(part("acpitz temp1"), Some("Mainboard"));
    }

    #[test]
    fn sizes_stay_within_five_characters() {
        for (size, text) in [
            (0, "0B"),
            (999, "999B"),
            (1_000, "1.0K"),
            (1_536, "1.5K"),
            (102_400, "100K"),
            (12_025_908_428, "11.2G"),
            (700 * 1024 * 1024 * 1024, "700G"),
            (u64::MAX, "16384.0P"),
        ] {
            assert_eq!(bytes(size), text);
        }
        for power in 0..57 {
            for size in [
                (1u64 << power) - 1,
                1 << power,
                (1 << power) + (1 << power) / 3,
            ] {
                assert!(bytes(size).len() <= 5, "{size}: {}", bytes(size));
            }
        }
    }

    #[test]
    fn durations_show_two_units() {
        assert_eq!(duration(5), "0m 05s");
        assert_eq!(duration(3_600 * 4 + 60 * 12), "4h 12m");
        assert_eq!(duration(86_400 * 3 + 3_600 * 4 + 59), "3d 4h");
    }

    #[test]
    fn dates_are_right_around_leap_days_and_years() {
        for (seconds, date) in [
            (0, (1970, 0, 1)),
            (951_782_400, (2000, 1, 29)),
            (1_709_251_199, (2024, 1, 29)),
            (1_709_251_200, (2024, 2, 1)),
            (1_798_761_599, (2026, 11, 31)),
            (1_798_761_600, (2027, 0, 1)),
        ] {
            let local = Local::from_seconds(seconds);
            assert_eq!((local.year, local.month, local.day), date, "{seconds}");
        }
        let time = Local::from_seconds(1_798_761_599);
        assert_eq!((time.hour, time.minute, time.second), (23, 59, 59));
    }

    #[test]
    fn the_time_zone_of_the_system_is_plausible() {
        let offset = utc_offset(1_798_761_600);
        assert!((-12 * 3600..=14 * 3600).contains(&offset), "{offset}");
        assert_eq!(offset % 900, 0, "{offset}");
        assert_eq!(moment(1_798_761_600_000).len(), 15);
    }
}
