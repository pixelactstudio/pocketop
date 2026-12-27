//! Temperatures and fans, as the drivers of the mainboard, of disks and of graphics cards report
//! them. Only for Linux, because other systems tell the speed of fans only to their own drivers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::aside::Files;
use crate::collector::when;
use crate::{Fan, Temperature};

#[derive(Default)]
pub(crate) struct Sensors {
    files: Files,
}

impl Sensors {
    pub(crate) fn read(&mut self, temperatures: bool, fans: bool) -> (Vec<Temperature>, Vec<Fan>) {
        (
            when(temperatures, || {
                temperatures_from("/sys/class".as_ref(), &mut self.files)
            }),
            when(fans, || {
                fans_from("/sys/class/hwmon".as_ref(), &mut self.files)
            }),
        )
    }
}

/// For what the driver knows without asking the device.
fn text(path: PathBuf) -> Option<String> {
    Some(std::fs::read_to_string(path).ok()?.trim_end().to_owned())
}

/// The folders of `class` in the order of the devices behind them, which stays the same when the
/// system starts again. The numbers in `hwmon0` do not.
fn devices(class: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(class).into_iter().flatten().flatten();
    let mut devices: Vec<_> = entries
        .map(|entry| {
            let path = entry.path();
            let device = path.join("device").canonicalize();
            (device.unwrap_or_default(), path)
        })
        .collect();
    devices.sort_unstable();
    devices.into_iter().map(|(_, path)| path).collect()
}

struct Chip {
    path: PathBuf,
    name: String,
    /// Of its sensors.
    numbers: Vec<u32>,
    /// To ask a graphics card that sleeps would wake it.
    asleep: bool,
}

/// Every chip, with its sensors of this kind.
fn chips(class: &Path, kind: &str) -> Vec<Chip> {
    let chips = devices(class).into_iter().map(|chip| {
        let files = std::fs::read_dir(&chip).into_iter().flatten().flatten();
        let mut numbers: Vec<u32> = files
            .filter_map(|file| {
                let file = file.file_name();
                let number = file.to_str()?.strip_prefix(kind)?.strip_suffix("_input")?;
                number.parse().ok()
            })
            .collect();
        numbers.sort_unstable();
        Chip {
            name: text(chip.join("name")).unwrap_or_default(),
            asleep: crate::gpu::is_asleep(&chip.join("device")),
            numbers,
            path: chip,
        }
    });
    chips.collect()
}

/// The value of a sensor in thousandths, and the one that is critical.
type Value = (f32, Option<f32>);

impl Chip {
    /// The name that the driver has for each sensor, if any, and its value. No value while the chip
    /// sleeps or its driver does not answer. A sensor can also fail for a while, such as the one of
    /// a wireless card that is off.
    fn read(&self, kind: &'static str, files: &mut Files) -> Vec<(Option<String>, Option<Value>)> {
        if self.numbers.is_empty() {
            return Vec::new();
        }
        let file = |number: &u32, what: &str| format!("{kind}{number}_{what}");
        // The names do not wake it.
        let what: &[&str] = match (self.asleep, kind) {
            (true, _) => &["label"],
            (false, "temp") => &["label", "input", "crit"],
            (false, _) => &["label", "input"],
        };
        let names = self.numbers.iter();
        let names = names.flat_map(|number| what.iter().map(move |what| file(number, what)));
        let texts = files.read(&self.path, kind, names.collect());
        let sensors = self.numbers.iter().map(|number| {
            let value = |what| texts.get(&file(number, what))?.parse::<f32>().ok();
            let now = value("input").map(|now| (now, value("crit")));
            (texts.get(&file(number, "label")).cloned(), now)
        });
        sensors.collect()
    }
}

fn fans_from(class: &Path, files: &mut Files) -> Vec<Fan> {
    let mut fans = Vec::new();
    for chip in chips(class, "fan") {
        for (number, (label, rpm)) in chip.numbers.iter().zip(chip.read("fan", files)) {
            let label = label.unwrap_or_else(|| format!("fan{number}"));
            let label = format!("{} {label}", chip.name).trim().to_owned();
            fans.push((label, rpm.map(|(rpm, _)| rpm as u32)));
        }
    }
    // The second one becomes `amdgpu fan1 2`.
    let fans = distinct(fans, " ").into_iter();
    let mut fans: Vec<_> = fans.map(|(label, rpm)| Fan { label, rpm }).collect();
    fans.sort_by(|a, b| (a.label.len(), &a.label).cmp(&(b.label.len(), &b.label)));
    fans
}

/// sysinfo keeps one sensor of all that have the same name, such as those of two equal disks, and
/// wakes graphics cards. The names are the same as there, because the history has them. Only the
/// zones of small boards had none.
fn temperatures_from(classes: &Path, files: &mut Files) -> Vec<Temperature> {
    let mut found = Vec::new();
    for chip in chips(&classes.join("hwmon"), "temp") {
        // Of a disk.
        let model = text(chip.path.join("device/model"));
        for (number, (label, now)) in chip.numbers.iter().zip(chip.read("temp", files)) {
            let name = &chip.name;
            let label = match (label, &model) {
                (Some(label), Some(model)) => format!("{name} {label} {model}"),
                (Some(label), None) => format!("{name} {label}"),
                (None, Some(model)) => format!("{name} {model}"),
                (None, None) => format!("{name} temp{number}"),
            };
            found.push((label.trim().to_owned(), now));
        }
    }
    // Some small boards only have these.
    if found.is_empty() {
        for zone in devices(&classes.join("thermal")) {
            if let Some(label) = text(zone.join("type")) {
                let texts = files.read(&zone, "zone", vec!["temp".into()]);
                let now = texts.get("temp").and_then(|now| now.parse().ok());
                found.push((label, now.map(|now| (now, None))));
            }
        }
    }
    let found = distinct(found, " #").into_iter();
    // The files have thousandths of a degree.
    let temperatures = found.map(|(label, (now, critical))| Temperature {
        label,
        celsius: now / 1000.0,
        critical: critical.map(|critical| critical / 1000.0),
    });
    temperatures.collect()
}

/// Tells sensors with the same name apart, because each one has a history of its own. Leaves out
/// those without a value, but only after they were counted: the others must keep their names.
fn distinct<T>(found: Vec<(String, Option<T>)>, mark: &str) -> Vec<(String, T)> {
    let mut seen = HashMap::new();
    let found = found.into_iter().filter_map(|(label, value)| {
        let count = seen.entry(label.clone()).or_insert(0);
        *count += 1;
        let label = match *count {
            1 => label,
            count => format!("{label}{mark}{count}"),
        };
        Some((label, value?))
    });
    found.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("{text}\n")).unwrap();
    }

    #[test]
    fn reads_labels_and_leaves_sleeping_cards_alone() {
        let root = std::env::temp_dir().join(format!("pocketop-sensors-{}", std::process::id()));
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
            write(&root.join(file), text);
        }
        let fans = fans_from(&root, &mut Files::default());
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

    #[test]
    fn reads_every_temperature_that_there_is() {
        let root = std::env::temp_dir().join(format!("pocketop-degrees-{}", std::process::id()));
        let read = || {
            let found = temperatures_from(&root, &mut Files::default());
            found
                .into_iter()
                .map(|found| (found.label, found.celsius, found.critical))
                .collect::<Vec<_>>()
        };
        write(&root.join("thermal/thermal_zone0/type"), "cpu-thermal");
        write(&root.join("thermal/thermal_zone0/temp"), "48312");
        write(&root.join("thermal/cooling_device0/type"), "Processor");
        assert_eq!(read(), [("cpu-thermal".into(), 48.312, None)]);

        // Two equal disks. The numbers of the chips are in another order than the disks.
        for (chip, disk, celsius) in [("hwmon7", "0000:02", "41850"), ("hwmon2", "0000:05", "")] {
            let device = root.join("devices").join(disk);
            write(&device.join("model"), "Disk 1TB       ");
            let chip = root.join("hwmon").join(chip);
            write(&chip.join("name"), "nvme");
            write(&chip.join("temp1_input"), celsius);
            write(&chip.join("temp1_label"), "Composite");
            write(&chip.join("temp1_crit"), "84850");
            write(&chip.join("temp10_input"), "-5000");
            write(&chip.join("temp3_label"), "no value");
            std::os::unix::fs::symlink(device, chip.join("device")).unwrap();
        }
        for (file, text) in [
            ("hwmon3/name", "k10temp"),
            ("hwmon3/temp1_input", "57125"),
            ("hwmon3/temp3_input", ""),
            ("hwmon4/name", "amdgpu"),
            ("hwmon4/temp1_input", "33000"),
            ("hwmon4/device/power/runtime_status", "suspended"),
        ] {
            write(&root.join("hwmon").join(file), text);
        }
        // Whoever opens a pipe waits until somebody writes to it, like a driver that hangs.
        write(&root.join("hwmon/hwmon5/name"), "broken");
        let pipe = root.join("hwmon/hwmon5/temp1_input");
        let pipe = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        // SAFETY: the pointer is valid for the whole call.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        let mut found = read();
        std::fs::remove_dir_all(&root).unwrap();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let expected = [
            ("k10temp temp1", 57.125, None),
            ("nvme Composite Disk 1TB", 41.85, Some(84.85)),
            ("nvme Disk 1TB", -5.0, None),
            ("nvme Disk 1TB #2", -5.0, None),
        ];
        assert_eq!(
            found,
            expected.map(|(label, celsius, critical)| (label.to_owned(), celsius, critical))
        );
    }
}
