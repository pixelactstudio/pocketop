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

#[cfg(test)]
mod tests {
    use super::*;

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
}
