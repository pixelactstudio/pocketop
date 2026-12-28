//! Temperatures and fans, as the drivers of the mainboard, of disks and of graphics cards report
//! them. Only for Linux, because other systems tell the speed of fans only to their own drivers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::aside::{Files, InFolder, Texts};
use crate::collector::when;
use crate::gpu::is_suspended;
use crate::kept::{Folder, Kept};
use crate::{Fan, Temperature};

pub(crate) struct Sensors {
    classes: PathBuf,
    folder: Folder,
    chips: Vec<Chip>,
    /// Small boards can have zones instead of chips: the folder of each, and its name.
    zones: Vec<(PathBuf, String)>,
    files: Files,
}

struct Chip {
    path: PathBuf,
    name: String,
    /// Of a disk.
    model: Option<String>,
    /// Says whether the device sleeps. To ask a graphics card then would wake it.
    status: Kept,
    temperatures: Vec<Sensor>,
    fans: Vec<Sensor>,
}

struct Sensor {
    number: u32,
    /// What the driver calls it, and the value that is critical. They stay the same, so they are only
    /// asked for once.
    label: Option<String>,
    critical: Option<f32>,
    is_known: bool,
}

impl Default for Sensors {
    fn default() -> Self {
        Self::new("/sys/class".into())
    }
}

impl Sensors {
    fn new(classes: PathBuf) -> Self {
        Self {
            folder: Folder::new(classes.join("hwmon")),
            classes,
            chips: Vec::new(),
            zones: Vec::new(),
            files: Files::default(),
        }
    }

    pub(crate) fn read(
        &mut self,
        temperatures: bool,
        fans: bool,
        buffer: &mut Vec<u8>,
    ) -> (Vec<Temperature>, Vec<Fan>) {
        if !temperatures && !fans {
            return Default::default();
        }
        if self.folder.has_changed(buffer) {
            self.chips = chips(&self.classes.join("hwmon"));
            self.zones = zones(&self.classes.join("thermal"));
        }
        // Everything in one go, because waking the thread that asks costs more than the answers.
        let mut wanted = Vec::new();
        for chip in &mut self.chips {
            let is_asleep = chip.status.read(buffer).is_some_and(is_suspended);
            for (kind, is_wanted) in [(TEMPERATURE, temperatures), (FAN, fans)] {
                let names = chip.sensors(kind).iter();
                let names = names.flat_map(|sensor| sensor.files(kind, is_asleep));
                let names: Vec<_> = names.filter(|_| is_wanted).collect();
                if !names.is_empty() {
                    wanted.push(((chip.path.clone(), kind), names));
                }
            }
        }
        let folders: Vec<_> = wanted.iter().map(|(folder, _)| folder.clone()).collect();
        let answers = self.files.read(wanted);
        let answers = folders.into_iter().zip(answers);
        let answers = answers.filter_map(|(folder, texts)| Some((folder, texts?)));
        let answers: HashMap<_, _> = answers.collect();

        let mut found = when(temperatures, || self.temperatures(&answers));
        if temperatures && found.is_empty() {
            found = self.temperatures_of_zones();
        }
        (found, when(fans, || self.fans(&answers)))
    }

    /// The names are those that sysinfo has, because the history has them. It keeps one sensor of all
    /// that have the same name, such as those of two equal disks, and wakes graphics cards.
    fn temperatures(&mut self, answers: &HashMap<InFolder, Texts>) -> Vec<Temperature> {
        let mut found = Vec::new();
        for chip in &mut self.chips {
            let values = chip.values(TEMPERATURE, answers);
            let (name, model) = (&chip.name, &chip.model);
            for (sensor, now) in chip.temperatures.iter().zip(values) {
                let label = match (&sensor.label, model) {
                    (Some(label), Some(model)) => format!("{name} {label} {model}"),
                    (Some(label), None) => format!("{name} {label}"),
                    (None, Some(model)) => format!("{name} {model}"),
                    (None, None) => format!("{name} temp{}", sensor.number),
                };
                let now = now.map(|now| (now, sensor.critical));
                found.push((label.trim().to_owned(), now));
            }
        }
        as_temperatures(found)
    }

    /// Only for boards that have nothing else.
    fn temperatures_of_zones(&mut self) -> Vec<Temperature> {
        let wanted = self.zones.iter();
        let wanted = wanted.map(|(path, _)| ((path.clone(), "zone"), vec!["temp".into()]));
        let answers = self.files.read(wanted.collect());
        let found = self.zones.iter().zip(answers).map(|((_, label), texts)| {
            let now = texts.and_then(|texts| texts.get("temp")?.parse().ok());
            (label.clone(), now.map(|now| (now, None)))
        });
        as_temperatures(found.collect())
    }

    fn fans(&mut self, answers: &HashMap<InFolder, Texts>) -> Vec<Fan> {
        let mut fans = Vec::new();
        for chip in &mut self.chips {
            let values = chip.values(FAN, answers);
            for (sensor, rpm) in chip.fans.iter().zip(values) {
                let label = match &sensor.label {
                    Some(label) => format!("{} {label}", chip.name),
                    None => format!("{} fan{}", chip.name, sensor.number),
                };
                fans.push((label.trim().to_owned(), rpm.map(|rpm| rpm as u32)));
            }
        }
        // The second one becomes `amdgpu fan1 2`.
        let fans = distinct(fans, " ").into_iter();
        let mut fans: Vec<_> = fans.map(|(label, rpm)| Fan { label, rpm }).collect();
        fans.sort_by(|a, b| (a.label.len(), &a.label).cmp(&(b.label.len(), &b.label)));
        fans
    }
}

/// The names of the files start with these.
const TEMPERATURE: &str = "temp";
const FAN: &str = "fan";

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

fn chips(class: &Path) -> Vec<Chip> {
    let chips = devices(class).into_iter().map(|chip| {
        let files = std::fs::read_dir(&chip).into_iter().flatten().flatten();
        let files: Vec<_> = files.map(|file| file.file_name()).collect();
        let sensors = |kind: &str| {
            let numbers = files.iter().filter_map(|file| {
                let number = file.to_str()?.strip_prefix(kind)?.strip_suffix("_input")?;
                number.parse().ok()
            });
            let mut numbers: Vec<u32> = numbers.collect();
            numbers.sort_unstable();
            let sensors = numbers.into_iter().map(|number| Sensor {
                number,
                label: None,
                critical: None,
                is_known: false,
            });
            sensors.collect()
        };
        Chip {
            name: text(chip.join("name")).unwrap_or_default(),
            model: text(chip.join("device/model")),
            status: Kept::new(chip.join("device/power/runtime_status")),
            temperatures: sensors(TEMPERATURE),
            fans: sensors(FAN),
            path: chip,
        }
    });
    chips.collect()
}

fn zones(class: &Path) -> Vec<(PathBuf, String)> {
    let zones = devices(class).into_iter();
    let zones = zones.filter_map(|zone| {
        let label = text(zone.join("type"))?;
        Some((zone, label))
    });
    zones.collect()
}

impl Chip {
    fn sensors(&mut self, kind: &str) -> &mut Vec<Sensor> {
        match kind {
            FAN => &mut self.fans,
            _ => &mut self.temperatures,
        }
    }

    /// The value of each sensor of a kind in thousandths. Nothing while the chip sleeps or its driver
    /// does not answer. A sensor can also fail for a while, such as the one of a wireless card that is
    /// off.
    fn values(
        &mut self,
        kind: &'static str,
        answers: &HashMap<InFolder, Texts>,
    ) -> Vec<Option<f32>> {
        let folder = (self.path.clone(), kind);
        let texts = answers.get(&folder);
        let values = self.sensors(kind).iter_mut().map(|sensor| {
            let texts = texts?;
            let text = |what| texts.get(&format!("{kind}{}_{what}", sensor.number));
            let value = |what| text(what)?.parse::<f32>().ok();
            let now = value("input");
            if !sensor.is_known {
                sensor.label = text("label").cloned();
                sensor.critical = value("crit");
                // A chip that sleeps does not say what is critical.
                sensor.is_known = now.is_some();
            }
            now
        });
        values.collect()
    }
}

impl Sensor {
    /// The names do not wake the device.
    fn files(&self, kind: &'static str, is_asleep: bool) -> impl Iterator<Item = String> + use<> {
        let what: &[&str] = match (is_asleep, self.is_known) {
            (true, true) => &[],
            (true, false) => &["label"],
            (false, true) => &["input"],
            (false, false) if kind == TEMPERATURE => &["label", "input", "crit"],
            (false, false) => &["label", "input"],
        };
        let number = self.number;
        what.iter()
            .map(move |what| format!("{kind}{number}_{what}"))
    }
}

/// The value of a sensor in thousandths, and the one that is critical.
type Value = (f32, Option<f32>);

/// The files have thousandths of a degree.
fn as_temperatures(found: Vec<(String, Option<Value>)>) -> Vec<Temperature> {
    let found = distinct(found, " #").into_iter();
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
            ("hwmon/hwmon0/name", "nct6798"),
            ("hwmon/hwmon0/fan1_input", "0"),
            ("hwmon/hwmon0/fan2_input", "1240"),
            ("hwmon/hwmon0/fan2_label", "CPU Fan"),
            ("hwmon/hwmon0/fan2_min", "300"),
            ("hwmon/hwmon0/fan3_input", ""),
            ("hwmon/hwmon0/temp1_input", "40000"),
            ("hwmon/hwmon1/name", "amdgpu"),
            ("hwmon/hwmon1/fan1_input", "900"),
            ("hwmon/hwmon1/device/power/runtime_status", "suspended"),
            ("hwmon/hwmon2/name", "amdgpu"),
            ("hwmon/hwmon2/fan1_input", "700"),
            ("hwmon/hwmon3/name", "amdgpu"),
            ("hwmon/hwmon3/fan1_input", "800"),
        ] {
            write(&root.join(file), text);
        }
        let fans = Sensors::new(root.clone())
            .read(false, true, &mut Vec::new())
            .1;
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
            let mut sensors = Sensors::new(root.clone());
            let found = sensors.read(true, false, &mut Vec::new()).0;
            // The names come from memory this time.
            assert_eq!(sensors.read(true, false, &mut Vec::new()).0, found);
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
        write(&root.join("hwmon5/name"), "broken");
        let pipe = root.join("hwmon5/temp1_input");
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
