//! Words and numbers for people, and making text from the machine harmless.

use crate::condition::{Quantity, Unit};
use pocketop_core::Metric;

/// Text from the machine, such as the name of a process, is chosen by whoever started it. This
/// takes out line breaks, invisible characters that can turn text around, and what is too long.
pub fn clean(text: &str, longest: usize) -> String {
    let is_invisible = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let text = text.replace(['\n', '\r', '\t'], " ");
    let mut chars = text.chars().filter(|c| !is_invisible(*c));
    let mut kept: String = chars.by_ref().take(longest).collect();
    if chars.next().is_some() {
        kept.pop();
        kept.push('…');
    }
    kept
}

/// Replaces `{name}` by its value. Values are not looked at again, so one that contains `{title}`
/// stays as it is.
pub fn fill(template: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut filled = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        filled.push_str(&rest[..start]);
        rest = &rest[start..];
        let name = placeholder(rest);
        if let Some((name, value)) = name.and_then(|name| Some((name, value(name)?))) {
            filled.push_str(&value);
            rest = &rest[name.len() + 2..];
        } else {
            filled.push('{');
            rest = &rest[1..];
        }
    }
    filled + rest
}

/// The name in braces that `text` starts with. The braces of JSON do not look like that.
pub fn placeholder(text: &str) -> Option<&str> {
    let (name, _) = text.strip_prefix('{')?.split_once('}')?;
    let is_name = !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    is_name.then_some(name)
}

pub fn check_template(template: &str, names: &[&str]) -> Result<(), String> {
    let mut starts = template.match_indices('{');
    let unknown = starts
        .find_map(|(at, _)| placeholder(&template[at..]).filter(|name| !names.contains(name)));
    match unknown {
        Some(name) => Err(format!(
            "there is nothing to fill in for `{{{name}}}`. Possible: `{{{}}}`",
            names.join("}`, `{")
        )),
        None => Ok(()),
    }
}

/// What a subject is called in a message, such as `Disk /home`.
pub fn thing(group: Option<&str>, area: &str, subject: &str) -> String {
    match (group, area) {
        (None, "cpu") => "CPU".into(),
        (None, "memory") => "Memory".into(),
        (None, _) => "Swap".into(),
        (Some("temperature"), _) => format!("Sensor {subject}"),
        (Some("gpu"), _) => format!("Graphics card {subject}"),
        (Some("service"), _) => {
            let name = subject.strip_suffix(".service").unwrap_or(subject);
            format!("Service {name}")
        }
        (Some("battery"), _) if subject == "0" => "Battery".into(),
        (Some(group), _) => {
            let first = group[..1].to_uppercase();
            format!("{first}{} {subject}", &group[1..])
        }
    }
}

/// A value with what it means, such as `93% used`.
pub fn amount(quantity: Quantity, value: f64) -> String {
    let state = match quantity {
        Quantity::Metric(Metric::BatteryDischarging) => Some(["not discharging", "discharging"]),
        Quantity::Metric(Metric::DiskFailing) => Some(["not failing", "failing"]),
        _ => None,
    };
    if let Some(state) = state {
        return state[usize::from(value > 0.0)].into();
    }
    let number = match quantity.unit() {
        // Rounded down, so a disk with space left is never 100% full.
        Unit::Percent => format!("{:.0}%", value.floor()),
        Unit::Bytes => bytes(value),
        Unit::Rate => format!("{}/s", bytes(value)),
        Unit::Celsius => format!("{value:.0} °C"),
        Unit::Watts => format!("{value:.0} W"),
        Unit::Rpm => format!("{value:.0} rpm"),
        Unit::None if quantity == Quantity::Metric(Metric::BatteryCycles) => format!("{value:.0}"),
        Unit::None => format!("{value:.1}"),
    };
    let meaning = match quantity {
        Quantity::Metric(metric) => match metric {
            Metric::CpuLoad => " load",
            Metric::DiskFree => " free",
            Metric::DiskRead => " read",
            Metric::DiskWrite => " written",
            Metric::DiskBusy => " busy",
            Metric::DiskInodesUsed => " of inodes used",
            Metric::DiskWear => " worn",
            Metric::NetworkDown => " down",
            Metric::NetworkUp => " up",
            Metric::GpuMemoryUsed => " of its memory used",
            Metric::BatteryCharge => " left",
            Metric::BatteryHealth => " of its original capacity",
            Metric::BatteryCycles => " charge cycles",
            Metric::Temperature
            | Metric::GpuTemperature
            | Metric::GpuPower
            | Metric::CpuPower
            | Metric::FanSpeed
            | Metric::BatteryPower => "",
            _ => " used",
        },
        Quantity::ProcessCpu => " CPU",
        Quantity::ProcessMemory => " of memory",
        Quantity::ProcessMemoryPercent => " of the memory",
    };
    number + meaning
}

fn bytes(value: f64) -> String {
    let mut value = value;
    let mut unit = "B";
    for larger in ["KB", "MB", "GB", "TB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = larger;
    }
    if value < 10.0 && unit != "B" {
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_the_machine_becomes_one_short_line() {
        assert_eq!(clean("a\r\nb\u{1b}[31m\u{202e}c", 99), "a  b[31mc");
        assert_eq!(clean("äöüß", 4), "äöüß");
        assert_eq!(clean("äöüßx", 4), "äöü…");
    }

    #[test]
    fn templates_are_filled_once() {
        let value = |name: &str| match name {
            "a" => Some("{b}".to_owned()),
            "b" => Some("2".to_owned()),
            _ => None,
        };
        assert_eq!(
            fill(r#"{"x": "{a}, {b}", {c} {"#, value),
            r#"{"x": "{b}, 2", {c} {"#
        );
        let problem = check_template(r#"{"x": "{message} {mesage}"}"#, &["message", "host"]);
        assert!(
            problem
                .unwrap_err()
                .contains("`{mesage}`. Possible: `{message}`, `{host}`")
        );
        assert_eq!(
            check_template(r#"{"x": {"y": "{host}"}}"#, &["host"]),
            Ok(())
        );
    }

    #[test]
    fn amounts_say_what_they_mean() {
        let amount = |metric, value| amount(Quantity::Metric(metric), value);
        assert_eq!(amount(Metric::DiskUsed, 99.9), "99% used");
        assert_eq!(amount(Metric::DiskBusy, 97.0), "97% busy");
        assert_eq!(amount(Metric::DiskInodesUsed, 91.0), "91% of inodes used");
        assert_eq!(amount(Metric::DiskWear, 91.0), "91% worn");
        assert_eq!(amount(Metric::DiskFailing, 1.0), "failing");
        assert_eq!(amount(Metric::DiskFailing, 0.0), "not failing");
        assert_eq!(
            amount(Metric::DiskFree, 4.25 * 1024_f64.powi(3)),
            "4.2 GB free"
        );
        assert_eq!(
            amount(Metric::NetworkDown, 52.0 * 1024_f64.powi(2)),
            "52 MB/s down"
        );
        assert_eq!(amount(Metric::DiskFree, 0.0), "0 B free");
        assert_eq!(
            amount(Metric::BatteryHealth, 58.0),
            "58% of its original capacity"
        );
        assert_eq!(amount(Metric::BatteryCycles, 812.0), "812 charge cycles");
        assert_eq!(thing(Some("disk"), "disk", "/home"), "Disk /home");
        assert_eq!(thing(Some("CPU core"), "cpu", "3"), "CPU core 3");
    }
}
