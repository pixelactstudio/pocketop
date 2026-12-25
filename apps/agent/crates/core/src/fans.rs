//! Fans, as the drivers of the mainboard and of graphics cards report them.

use crate::Fan;

#[cfg(target_os = "linux")]
pub(crate) fn read() -> Vec<Fan> {
    read_from("/sys/class/hwmon".as_ref())
}

/// Other systems only tell their own drivers.
#[cfg(not(target_os = "linux"))]
pub(crate) fn read() -> Vec<Fan> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn read_from(root: &std::path::Path) -> Vec<Fan> {
    let text = |path: std::path::PathBuf| {
        let text = std::fs::read_to_string(path).ok()?;
        Some(text.trim().to_owned()).filter(|text| !text.is_empty())
    };
    let mut fans = Vec::new();
    let chips = std::fs::read_dir(root).into_iter().flatten().flatten();
    let mut chips: Vec<_> = chips.map(|chip| chip.path()).collect();
    // Always in the same order, for the numbers below.
    chips.sort_unstable();
    for chip in chips {
        // To ask a graphics card would wake it.
        if crate::gpu::is_asleep(&chip.join("device")) {
            continue;
        }
        let name = text(chip.join("name")).unwrap_or_default();
        for file in std::fs::read_dir(&chip).into_iter().flatten().flatten() {
            let file = file.file_name();
            let Some(fan) = file.to_str().and_then(|file| file.strip_suffix("_input")) else {
                continue;
            };
            if !fan.starts_with("fan") {
                continue;
            }
            // A driver can have a fan that it cannot read.
            let rpm = text(chip.join(format!("{fan}_input"))).and_then(|rpm| rpm.parse().ok());
            let label = text(chip.join(format!("{fan}_label"))).unwrap_or_else(|| fan.to_owned());
            fans.extend(rpm.map(|rpm| Fan {
                // The same form that temperatures have.
                label: format!("{name} {label}").trim().to_owned(),
                rpm,
            }));
        }
    }
    // Two cards of the same kind have the same names. The second one becomes `amdgpu fan1 2`.
    let mut seen = std::collections::HashMap::new();
    for fan in &mut fans {
        let count = seen.entry(fan.label.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            fan.label = format!("{} {count}", fan.label);
        }
    }
    fans.sort_by(|a, b| (a.label.len(), &a.label).cmp(&(b.label.len(), &b.label)));
    fans
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn reads_labels_and_leaves_sleeping_cards_alone() {
        let root = std::env::temp_dir().join(format!("pocketop-fans-{}", std::process::id()));
        for (file, text) in [
            ("hwmon0/name", "nct6798"),
            ("hwmon0/fan1_input", "0"),
            ("hwmon0/fan2_input", "1240"),
            ("hwmon0/fan2_label", "CPU Fan"),
            ("hwmon0/fan2_min", "300"),
            ("hwmon0/fan3_input", ""),
            ("hwmon0/temp1_input", "40000"),
            ("hwmon1/name", "amdgpu"),
            ("hwmon1/fan1_input", "900"),
            ("hwmon1/device/power/runtime_status", "suspended"),
            ("hwmon2/name", "amdgpu"),
            ("hwmon2/fan1_input", "700"),
            ("hwmon3/name", "amdgpu"),
            ("hwmon3/fan1_input", "800"),
        ] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("{text}\n")).unwrap();
        }
        let fans = read_from(&root);
        std::fs::remove_dir_all(&root).unwrap();
        let fan = |label: &str, rpm| Fan {
            label: label.into(),
            rpm,
        };
        let expected = [
            fan("amdgpu fan1", 700),
            fan("nct6798 fan1", 0),
            fan("amdgpu fan1 2", 800),
            fan("nct6798 CPU Fan", 1240),
        ];
        assert_eq!(fans, expected);
    }
}
