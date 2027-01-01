//! Temperatures, as far as Windows tells them without an administrator: those of thermal zones, which the
//! firmware of most laptops has around the processor, and those of NVMe drives. The speed of fans and the
//! sensors inside the processor are only for drivers of their own.

use std::collections::HashMap;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows::core::w;

use crate::Temperature;
use crate::aside::Aside;
use crate::collector::distinct;
use crate::health::windows::{IOCTL_STORAGE_QUERY_PROPERTY, control, open};

/// Another thread asks, because a drive that fails can make it wait for long.
pub(crate) struct Sensors(Aside<(), Vec<Temperature>>);

impl Default for Sensors {
    fn default() -> Self {
        Self(Aside::new("sensors", || {
            let mut counter = None;
            let mut zones = Zones::default();
            Box::new(move |()| {
                if counter.is_none() {
                    counter = Counter::open();
                }
                let found = counter.as_ref().map(Counter::read).unwrap_or_default();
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
        let alive = found.into_iter().filter_map(|(zone, kelvin)| {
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

/// The performance counter of all thermal zones.
struct Counter {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Counter {
    fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: the query outlives the call.
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != ERROR_SUCCESS.0 {
            return None;
        }
        // From here on, dropping it closes the query.
        let mut this = Self {
            query,
            counter: PDH_HCOUNTER::default(),
        };
        let path = w!(r"\Thermal Zone Information(*)\High Precision Temperature");
        // SAFETY: the query is open, and the path is constant.
        let added = unsafe { PdhAddEnglishCounterW(query, path, 0, &mut this.counter) };
        (added == ERROR_SUCCESS.0).then_some(this)
    }

    /// The name of each zone and its temperature in kelvin. Nothing on machines without zones.
    fn read(&self) -> Vec<(String, f64)> {
        const ITEM: usize = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let (mut bytes, mut count) = (0, 0);
        // SAFETY: the query is open. Without a buffer, the second call only asks for the size.
        let asked = unsafe {
            if PdhCollectQueryData(self.query) != ERROR_SUCCESS.0 {
                return Vec::new();
            }
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None)
        };
        if asked != PDH_MORE_DATA {
            return Vec::new();
        }
        // The names stand behind the items, in the same buffer.
        let room = (bytes as usize).div_ceil(ITEM);
        let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); room];
        // SAFETY: the buffer has at least as many bytes as `bytes` says.
        let read = unsafe {
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                Some(items.as_mut_ptr()),
            )
        };
        if read != ERROR_SUCCESS.0 {
            return Vec::new();
        }
        let items = items.iter().take(count as usize);
        let items = items.filter(|item| item.FmtValue.CStatus == ERROR_SUCCESS.0);
        // SAFETY: Windows filled in the names, which end with a zero in the buffer that is still there,
        // and the values as the kind that was asked for. It counts in tenths.
        let zones = items.filter_map(|item| unsafe {
            let tenths = item.FmtValue.Anonymous.doubleValue;
            Some((item.szName.to_string().ok()?, tenths / 10.0))
        });
        zones.collect()
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        // SAFETY: nothing uses the query afterwards.
        unsafe { PdhCloseQuery(self.query) };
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
    const STORAGE_DEVICE_PROPERTY: u32 = 0;
    const STORAGE_DEVICE_TEMPERATURE_PROPERTY: u32 = 52;

    let device = open(&format!(r"\\.\PhysicalDrive{number}"))?;
    let ask = |property, answer: &mut [u32]| {
        let question = [property, 0, 0];
        control(&device, IOCTL_STORAGE_QUERY_PROPERTY, &question, answer)
    };
    let mut about = [0; 256];
    ask(STORAGE_DEVICE_PROPERTY, &mut about)?;
    let model = nvme_model(&about)?;
    let mut answer = [0; 64];
    let length = ask(STORAGE_DEVICE_TEMPERATURE_PROPERTY, &mut answer)?;
    Some(parse_drive(&answer[..length / 4], &model))
}

/// From a `STORAGE_DEVICE_DESCRIPTOR`. Nothing for other drives: a question could keep a hard disk from
/// going to sleep.
fn nvme_model(about: &[u32]) -> Option<String> {
    const NVME: u32 = 17;
    /// What Intel's driver for storage says of NVMe drives.
    const RAID: u32 = 8;

    if ![NVME, RAID].contains(about.get(7)?) {
        return None;
    }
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
            let found = found.map(|(zone, kelvin)| (zone.to_owned(), kelvin));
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
