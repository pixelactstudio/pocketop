//! Local time. The standard library only knows UTC.

use std::str::FromStr;

const MINUTE: i64 = 60_000;

/// A moment on the clock on the wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Local {
    pub year: i32,
    pub month: u16,
    pub day: u16,
    /// Since midnight.
    pub minute: u16,
}

#[cfg(unix)]
pub fn local(time: i64) -> Option<Local> {
    let seconds = libc::time_t::try_from(time.div_euclid(1000)).ok()?;
    // SAFETY: both pointers are valid for the whole call. `tzset` makes `localtime_r` notice that
    // the machine moved to another time zone, and nothing here changes the environment.
    let parts = unsafe {
        let mut parts: libc::tm = std::mem::zeroed();
        tzset();
        if libc::localtime_r(&seconds, &mut parts).is_null() {
            return None;
        }
        parts
    };
    Some(Local {
        year: parts.tm_year + 1900,
        month: parts.tm_mon as u16 + 1,
        day: parts.tm_mday as u16,
        minute: (parts.tm_hour * 60 + parts.tm_min) as u16,
    })
}

#[cfg(unix)]
unsafe extern "C" {
    /// In POSIX, but not in the libc crate for every system.
    fn tzset();
}

#[cfg(windows)]
pub fn local(time: i64) -> Option<Local> {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

    // Windows counts steps of 100 ns since 1601.
    let ticks = time.checked_add(11_644_473_600_000)?.checked_mul(10_000)?;
    let ticks = u64::try_from(ticks).ok()?;
    let file_time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: all pointers are valid for the whole call.
    unsafe {
        FileTimeToSystemTime(&file_time, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(Local {
        year: local.wYear.into(),
        month: local.wMonth,
        day: local.wDay,
        minute: local.wHour * 60 + local.wMinute,
    })
}

/// Minutes since midnight, in UTC if the system does not know its time zone.
pub fn minute(time: i64) -> u16 {
    local(time).map_or_else(
        || time.div_euclid(MINUTE).rem_euclid(24 * 60) as u16,
        |local| local.minute,
    )
}

/// Minutes that local time is ahead of UTC.
pub fn utc_offset(time: i64) -> Option<i32> {
    local(time).map(|local| ahead(local, time))
}

fn ahead(local: Local, time: i64) -> i32 {
    // Days since 1970, after Howard Hinnant's `days_from_civil`. Years start in March there.
    let year = i64::from(local.year) - i64::from(local.month < 3);
    let month = (i64::from(local.month) + 9) % 12;
    let of_year = (153 * month + 2) / 5 + i64::from(local.day) - 1;
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let minutes = (era * 146_097 + of_era - 719_468) * 24 * 60 + i64::from(local.minute);
    (minutes - time.div_euclid(MINUTE)) as i32
}

/// `14:05`, or `2026-12-22 14:05` when that was not on the same day as `now`.
pub fn clock(time: i64, now: i64) -> String {
    let Some(then) = local(time) else {
        let minute = minute(time);
        return format!("{:02}:{:02} UTC", minute / 60, minute % 60);
    };
    let clock = format!("{:02}:{:02}", then.minute / 60, then.minute % 60);
    let today = local(now).map(|now| (now.year, now.month, now.day));
    if today == Some((then.year, then.month, then.day)) {
        clock
    } else {
        format!("{}-{:02}-{:02} {clock}", then.year, then.month, then.day)
    }
}

/// `2h 5m`, with the two largest units.
pub fn duration(millis: i64) -> String {
    let seconds = millis.max(0) / 1000;
    let units = [(86_400, "d"), (3600, "h"), (60, "m"), (1, "s")];
    let mut parts = units
        .iter()
        .map(|(size, name)| (seconds / size, size, name))
        .skip_while(|(count, ..)| *count == 0);
    let Some((count, size, name)) = parts.next() else {
        return "0s".into();
    };
    match parts.next().map(|(_, size, name)| (size, name)) {
        Some((smaller, smaller_name)) if seconds % size >= *smaller => {
            format!("{count}{name} {}{smaller_name}", seconds % size / smaller)
        }
        _ => format!("{count}{name}"),
    }
}

/// Written as `22:00-07:00`. The end is not part of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuietHours {
    from: u16,
    to: u16,
}

impl QuietHours {
    pub fn contains(self, minute: u16) -> bool {
        if self.from < self.to {
            (self.from..self.to).contains(&minute)
        } else {
            minute >= self.from || minute < self.to
        }
    }
}

impl FromStr for QuietHours {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let minute = |text: &str| {
            let (hour, minute) = text.trim().split_once(':')?;
            let two_digits = |text: &str| {
                let is_number = text.len() <= 2 && text.bytes().all(|b| b.is_ascii_digit());
                is_number.then(|| text.parse::<u16>().ok()).flatten()
            };
            let (hour, minute) = (two_digits(hour)?, two_digits(minute)?);
            (hour < 24 && minute < 60).then_some(hour * 60 + minute)
        };
        text.split_once('-')
            .and_then(|(from, to)| {
                Some(Self {
                    from: minute(from)?,
                    to: minute(to)?,
                })
            })
            .filter(|hours| hours.from != hours.to)
            .ok_or_else(|| format!("`{text}` is no time span such as `22:00-07:00`"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours_can_cross_midnight() {
        let night: QuietHours = "22:00-07:00".parse().unwrap();
        for (minute, quiet) in [
            (0, true),
            (419, true),
            (420, false),
            (1319, false),
            (1320, true),
        ] {
            assert_eq!(night.contains(minute), quiet, "{minute}");
        }
        let lunch: QuietHours = "12:30 - 13:00".parse().unwrap();
        assert!(!lunch.contains(749) && lunch.contains(750) && !lunch.contains(780));
        for wrong in [
            "",
            "22-7",
            "22:00",
            "24:00-07:00",
            "22:60-07:00",
            "7:00-7:00",
            "+1:00-2:00",
        ] {
            assert!(wrong.parse::<QuietHours>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn local_time_follows_the_system() {
        let time = 1_798_000_000_000;
        let now = local(time).unwrap();
        assert_eq!((now.year, now.month), (2026, 12));
        let later = local(time + 60 * MINUTE).unwrap();
        assert_eq!((now.minute + 60) % 1440, later.minute);
        assert_eq!(clock(time, time).len(), "14:05".len());
        assert!(clock(time - 3 * 24 * 60 * MINUTE, time).starts_with("2026-12-"));
        assert!(local(i64::MAX).is_none_or(|local| local.minute < 1440));
    }

    #[test]
    fn the_offset_can_reach_into_another_day() {
        // 2027-01-01 00:30 UTC.
        let time = 1_798_763_400_000;
        let at = |year, month, day, minute| Local {
            year,
            month,
            day,
            minute,
        };
        for (local, offset) in [
            (at(2027, 1, 1, 30), 0),
            (at(2027, 1, 1, 14 * 60 + 30), 14 * 60),
            (at(2026, 12, 31, 14 * 60 + 30), -10 * 60),
            (at(2027, 1, 1, 6 * 60), 330),
        ] {
            assert_eq!(ahead(local, time), offset, "{local:?}");
        }
        // 2028-02-29 23:30 UTC, a leap day.
        assert_eq!(ahead(at(2028, 3, 1, 30), 1_835_479_800_000), 60);
        assert!(utc_offset(time).is_some_and(|offset| offset.abs() <= 14 * 60));
    }

    #[test]
    fn durations_show_two_units() {
        for (seconds, text) in [
            (0, "0s"),
            (59, "59s"),
            (60, "1m"),
            (3_665, "1h 1m"),
            (3_605, "1h"),
            (90_061, "1d 1h"),
        ] {
            assert_eq!(duration(seconds * 1000), text);
        }
    }
}
