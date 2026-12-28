//! What the processor draws, from counters of the energy that it has used. Intel and AMD have them,
//! and only root and the agent may read them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::kept::{Folder, Kept};

/// Counts up to `range` and then starts over.
#[derive(Clone, Copy)]
struct Counter {
    /// Millionths of a joule.
    energy: u64,
    range: u64,
}

/// More than any processor draws. The counter can also start over because the machine was asleep.
const MOST_WATTS: f64 = 1_000.0;
/// Many counters start over after 65,000 joules, which a large processor uses in two minutes.
const COUNT_EVERY: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Power {
    packages: Packages,
    /// By package. A machine with two processors has two.
    before: HashMap<String, Counter>,
    counted_at: Option<Instant>,
    /// Since the last reading. Nothing when a part of it is not known.
    sum: Option<Sum>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Sum {
    joules: f64,
    seconds: f64,
}

impl Power {
    /// The average since the last reading. Nothing the first time, or when nobody says it.
    pub(crate) fn read(&mut self, buffer: &mut Vec<u8>) -> Option<f32> {
        self.count(buffer);
        let Sum { joules, seconds } = self.sum.replace(Sum::default())?;
        (seconds > 0.0).then_some((joules / seconds) as f32)
    }

    /// When to call [`Power::count`] if there is no reading before. Never without a counter.
    pub(crate) fn next_count(&self) -> Option<Instant> {
        let counted_at = self.counted_at.filter(|_| !self.before.is_empty());
        counted_at.map(|at| at + COUNT_EVERY)
    }

    /// Looks at the counters before they can start over twice.
    pub(crate) fn count(&mut self, buffer: &mut Vec<u8>) {
        let now = self.packages.read(buffer);
        let elapsed = crate::processes::elapsed(&mut self.counted_at);
        self.add(now, elapsed.unwrap_or(0.0));
    }

    fn add(&mut self, now: HashMap<String, Counter>, seconds: f64) {
        let before = std::mem::replace(&mut self.before, now);
        let watts = watts(&before, &self.before, seconds);
        self.sum = self.sum.zip(watts).map(|(sum, watts)| Sum {
            joules: sum.joules + f64::from(watts) * seconds,
            seconds: sum.seconds + seconds,
        });
    }
}

fn watts(
    before: &HashMap<String, Counter>,
    now: &HashMap<String, Counter>,
    seconds: f64,
) -> Option<f32> {
    let mut sum = None;
    for (package, now) in now {
        let before = before.get(package)?;
        // It can have started over twice, and nobody would notice.
        if seconds <= 0.0 || now.range as f64 / 1e6 / seconds < MOST_WATTS / 2.0 {
            return None;
        }
        let used = match now.energy.checked_sub(before.energy) {
            Some(used) => used,
            None => now.energy + now.range.saturating_sub(before.energy),
        };
        let watts = used as f64 / 1e6 / seconds;
        if watts > MOST_WATTS {
            return None;
        }
        *sum.get_or_insert(0.0) += watts as f32;
    }
    sum
}

/// The counters that the kernel has. They can come later, with the driver.
struct Packages {
    path: PathBuf,
    folder: Folder,
    found: Vec<Package>,
}

struct Package {
    id: String,
    energy: Kept,
    range: u64,
}

impl Default for Packages {
    fn default() -> Self {
        Self::new("/sys/class/powercap".into())
    }
}

impl Packages {
    fn new(path: PathBuf) -> Self {
        Self {
            folder: Folder::new(&path),
            path,
            found: Vec::new(),
        }
    }

    fn read(&mut self, buffer: &mut Vec<u8>) -> HashMap<String, Counter> {
        if self.folder.has_changed(buffer) {
            self.found = find(&self.path);
        }
        let packages = self.found.iter_mut().filter_map(|package| {
            let energy = package.energy.number(buffer)?;
            let range = package.range;
            Some((package.id.clone(), Counter { energy, range }))
        });
        packages.collect()
    }
}

/// Only whole packages. Cores and memory are parts of them, `psys` is the whole machine, and
/// `intel-rapl-mmio` counts the same package again.
fn find(root: &Path) -> Vec<Package> {
    let zones = std::fs::read_dir(root).into_iter().flatten().flatten();
    let packages = zones.filter_map(|zone| {
        let text = |name| std::fs::read_to_string(zone.path().join(name)).ok();
        let id = zone.file_name().to_string_lossy().into_owned();
        let is_package = id.starts_with("intel-rapl:") && text("name")?.starts_with("package");
        let range = text("max_energy_range_uj")?.trim().parse().ok()?;
        let energy = Kept::new(zone.path().join("energy_uj"));
        is_package.then_some(Package { id, energy, range })
    });
    packages.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters(list: &[(&str, u64)]) -> HashMap<String, Counter> {
        let range = 65_000_000_000;
        list.iter()
            .map(|(id, joules)| {
                let energy = joules * 1_000_000;
                ((*id).to_owned(), Counter { energy, range })
            })
            .collect()
    }

    #[test]
    fn packages_are_added_up_and_counters_start_over() {
        let before = counters(&[("a", 100), ("b", 64_900)]);
        // 500 joules each, one of them past the end of the counter.
        let now = counters(&[("a", 600), ("b", 400)]);
        assert_eq!(watts(&before, &now, 10.0), Some(100.0));
        assert_eq!(watts(&before, &now, 0.0), None);
        assert_eq!(watts(&before, &now, 600.0), None, "maybe more than once");
        assert_eq!(watts(&HashMap::new(), &now, 10.0), None, "the first time");
        assert_eq!(watts(&before, &HashMap::new(), 10.0), None);
        // After standby it counts from zero.
        let (before, now) = (counters(&[("a", 30_000)]), counters(&[("a", 1)]));
        assert_eq!(watts(&before, &now, 10.0), None);
    }

    #[test]
    fn an_average_goes_over_many_looks_at_the_counter() {
        fn look(power: &mut Power, joules: u64, seconds: f64) -> Option<Sum> {
            power.add(counters(&[("a", joules % 65_000)]), seconds);
            power.sum
        }
        let mut power = Power::default();
        assert_eq!(look(&mut power, 0, 0.0), None, "the first time");
        // As `read` does it.
        power.sum = Some(Sum::default());
        // 300 W for ten minutes, in which the counter starts over twice.
        let sums = (1..=10).map(|minute| look(&mut power, minute * 18_000, 60.0));
        let sum = sums.last().unwrap().unwrap();
        assert_eq!((sum.joules.round(), sum.seconds), (180_000.0, 600.0));
        // One part that nobody knows spoils the whole.
        assert_eq!(look(&mut power, 181_000, 600.0), None);
        assert_eq!(look(&mut power, 182_000, 10.0), None);
    }

    #[test]
    fn finds_only_packages() {
        let root = std::env::temp_dir().join(format!("pocketop-power-{}", std::process::id()));
        for (zone, name) in [
            ("intel-rapl:0", "package-0"),
            ("intel-rapl:0:0", "core"),
            ("intel-rapl:1", "psys"),
            ("intel-rapl-mmio:0", "package-0"),
            ("intel-rapl", ""),
        ] {
            let zone = root.join(zone);
            std::fs::create_dir_all(&zone).unwrap();
            for (file, text) in [
                ("name", name),
                ("energy_uj", "5"),
                ("max_energy_range_uj", "9"),
            ] {
                std::fs::write(zone.join(file), format!("{text}\n")).unwrap();
            }
        }
        let mut packages = Packages::new(root.clone());
        let found = packages.read(&mut Vec::new());
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), ["intel-rapl:0"]);
        assert!(packages.read(&mut Vec::new()).is_empty(), "it is gone");
        let counter = found["intel-rapl:0"];
        assert_eq!((counter.energy, counter.range), (5, 9));
    }
}
