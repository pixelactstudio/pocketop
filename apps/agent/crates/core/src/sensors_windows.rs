//! Temperatures, as far as Windows tells them without an administrator: those of thermal zones, which the
//! firmware of most laptops has around the processor, and those of NVMe drives. The speed of fans and the
//! sensors inside the processor are only for drivers of their own.

use std::collections::HashMap;

use windows::core::w;

use crate::Temperature;
use crate::aside::Aside;
use crate::collector::distinct;
use crate::counter::Counters;
use crate::health::windows::{IOCTL_STORAGE_QUERY_PROPERTY, about, control, open};

/// Another thread asks, because a drive that fails can make it wait for long.
pub(crate) struct Sensors(Aside<(), Vec<Temperature>>);

impl Default for Sensors {
    fn default() -> Self {
        Self(Aside::new("sensors", || {
            let mut counter = None;
            let mut zones = Zones::default();
            Box::new(move |()| {
                if counter.is_none() {
                    counter = Counters::open([w!(
                        r"\Thermal Zone Information(*)\High Precision Temperature"
                    )]);
                }
                let found = counter.as_ref().map(Counters::read);
                let [found] = found.unwrap_or_default();
                let mut temperatures = zones.alive(found);
                temperatures.extend(drives());
                temperatures
            })
        }))
    }
}

impl Sensors {
    pub(crate) fn read(&mut self) -> Vec<Temperature> {
        self.0.ask(()).unwrap_or_default()
    }
}

/// What each zone said first, and whether it has ever said something else.
#[derive(Default)]
struct Zones(HashMap<String, (f64, bool)>);

impl Zones {
    /// Many mainboards have a zone that always says the same, such as 27.9 °C, because nothing measures
    /// there. So a zone only counts once its value has changed.
    fn alive(&mut self, found: Vec<(String, f64)>) -> Vec<Temperature> {
        let alive = found.into_iter().filter_map(|(zone, tenths)| {
            let kelvin = tenths / 10.0;
            let (first, has_changed) = self.0.entry(zone.clone()).or_insert((kelvin, false));
            *has_changed |= *first != kelvin;
            let celsius = (kelvin - 273.15) as f32;
            let is_sane = *has_changed && (0.0..150.0).contains(&celsius);
            is_sane.then(|| Temperature {
                // Most are `\_TZ.TZ00`.
                label: format!(
                    "thermal zone {}",
                    zone.trim_start_matches('\\').trim_start_matches("_TZ.")
                ),
                celsius,
                critical: None,
            })
        });
        alive.collect()
    }
}

fn drives() -> Vec<Temperature> {
    /// Windows numbers them from zero, and leaves a gap where one was taken out.
    const MOST: u32 = 32;

    let found = (0..MOST).filter_map(drive).flatten();
    let found = found.map(|(label, celsius, critical)| (label, Some((celsius, critical))));
    let found = distinct(found.collect(), " #").into_iter();
    let temperatures = found.map(|(label, (celsius, critical))| Temperature {
        label,
        celsius,
        critical,
    });
    temperatures.collect()
}

/// A label, the degrees, and how many are critical.
type Found = (String, f32, Option<f32>);

fn drive(number: u32) -> Option<Vec<Found>> {
    const STORAGE_DEVICE_TEMPERATURE_PROPERTY: u32 = 52;

    let device = open(&format!(r"\\.\PhysicalDrive{number}"))?;
    let ask = |property, answer: &mut [u32]| {
        let question = [property, 0, 0];
        control(&device, IOCTL_STORAGE_QUERY_PROPERTY, &question, answer)
    };
    let model = nvme_model(&about(&device)?)?;
    let mut answer = [0; 64];
    let length = ask(STORAGE_DEVICE_TEMPERATURE_PROPERTY, &mut answer)?;
    Some(parse_drive(&answer[..length / 4], &model))
}

/// Nothing for other drives: a question could keep a hard disk from going to sleep.
fn nvme_model(about: &[u32]) -> Option<String> {
    const NVME: u32 = 17;
    /// What Intel's driver for storage says of NVMe drives.
    const RAID: u32 = 8;

    [NVME, RAID].contains(about.get(7)?).then(|| model(about))?
}

/// From a `STORAGE_DEVICE_DESCRIPTOR`.
pub(crate) fn model(about: &[u32]) -> Option<String> {
    let bytes: Vec<u8> = about.iter().flat_map(|part| part.to_le_bytes()).collect();
    let model = match about[4] as usize {
        0 => &[],
        start => bytes.get(start..)?,
    };
    let model = model.split(|byte| *byte == 0).next().unwrap_or_default();
    Some(String::from_utf8_lossy(model).trim().to_owned())
}

/// From a `STORAGE_TEMPERATURE_DATA_DESCRIPTOR`, under the names that Linux has for the same sensors.
fn parse_drive(answer: &[u32], model: &str) -> Vec<Found> {
    /// Two numbers stand in each part.
    fn halves(part: u32) -> [i16; 2] {
        [part as i16, (part >> 16) as i16]
    }
    /// Where the sensors begin, and how long each one is.
    const START: usize = 6;
    const SENSOR: usize = 4;

    if answer.len() < START {
        return Vec::new();
    }
    // Windows says -32768 for what the drive does not tell, and some drives zero.
    let critical = Some(halves(answer[2])[0]).filter(|critical| *critical > 0);
    let count = halves(answer[3])[0].max(0) as usize;
    let sensors = answer[START..].as_chunks::<SENSOR>().0.iter().take(count);
    let found = sensors.filter_map(|sensor| {
        let [index, celsius] = halves(sensor[0]);
        let (name, critical) = match index {
            0 => ("Composite".to_owned(), critical.map(f32::from)),
            index => (format!("Sensor {index}"), None),
        };
        let label = format!("nvme {name} {model}").trim_end().to_owned();
        (celsius != i16::MIN).then_some((label, celsius.into(), critical))
    });
    found.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_counts_once_its_value_changes() {
        let mut zones = Zones::default();
        let mut read = |kelvin| {
            let found = [(r"\_TZ.TZ00", kelvin), (r"\_SB.PC00.THRM", 301.0)];
            let found = found.map(|(zone, kelvin)| (zone.to_owned(), kelvin * 10.0));
            let found = zones.alive(found.to_vec()).into_iter();
            found
                .map(|zone| (zone.label, zone.celsius.round()))
                .collect::<Vec<_>>()
        };
        assert_eq!(read(330.15), []);
        let hot = |celsius| [("thermal zone TZ00".to_owned(), celsius)];
        assert_eq!(read(331.15), hot(58.0));
        assert_eq!(read(330.15), hot(57.0), "the first value is as good");
        assert_eq!(read(0.0), [], "no temperature that there is");
    }

    #[test]
    fn reads_what_a_drive_says() {
        // 84 is critical, 81 is a warning, and the last of three sensors says nothing.
        let mut answer = vec![1, 72, 81 << 16 | 84, 3, 0, 0];
        for (index, celsius) in [(0, 41), (1, 47), (2, 0x8000)] {
            answer.extend([celsius << 16 | index, 0, 0, 0]);
        }
        let expected = [
            ("nvme Composite SSD 1TB".to_owned(), 41.0, Some(84.0)),
            ("nvme Sensor 1 SSD 1TB".to_owned(), 47.0, None),
        ];
        assert_eq!(parse_drive(&answer, "SSD 1TB"), expected);
        answer[2] = 0x8000_8000;
        assert_eq!(
            parse_drive(&answer[..10], ""),
            [("nvme Composite".to_owned(), 41.0, None)]
        );
        assert_eq!(parse_drive(&[], ""), []);
    }

    #[test]
    fn only_asks_nvme_drives() {
        let mut about = [0; 16];
        about[4] = 40;
        about[7] = 17;
        about[10..12]
            .copy_from_slice(&[u32::from_le_bytes(*b"SSD "), u32::from_le_bytes(*b"1T \0")]);
        assert_eq!(nvme_model(&about).unwrap(), "SSD 1T");
        about[7] = 11;
        assert_eq!(nvme_model(&about), None);
    }
}
