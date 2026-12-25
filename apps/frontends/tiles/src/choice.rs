//! Which drive and which network adapter the graphs show. The same choice holds on every page.

use kit::{Disk, Network, Snapshot};

use crate::model::What;

/// Nothing means all of them.
#[derive(Default, Clone, Debug)]
pub struct Choice {
    drive: Option<String>,
    adapter: Option<String>,
}

/// What a graph of drives or adapters shows, with its name in words.
pub struct Shown {
    pub title: String,
    /// The same in few letters.
    pub short: String,
    pub names: Vec<String>,
    /// The chosen one, when it is only one.
    pub one: Option<String>,
}

/// Real adapters first. The virtual ones that people know come before the many without a face.
pub fn adapters(now: &Snapshot) -> Vec<&Network> {
    let rank = |network: &Network| match network.name.as_str() {
        _ if network.physical => 0,
        name if name.starts_with("docker") => 2,
        name if name.starts_with("lo") => 3,
        name if name.starts_with("br-") => 4,
        name if name.starts_with("veth") => 5,
        _ => 1,
    };
    let mut all: Vec<&Network> = now.networks.iter().collect();
    all.sort_by_key(|network| (rank(network), &network.name));
    all
}

pub fn drives(now: &Snapshot) -> Vec<&Disk> {
    now.disks.iter().filter(|disk| disk.total > 0).collect()
}

/// All that one can switch between, in the order of the screen, and how many of them are real.
fn options(what: What, now: &Snapshot) -> (Vec<String>, usize) {
    if what == What::Disk {
        let all: Vec<String> = drives(now).iter().map(|disk| disk.mount.clone()).collect();
        let count = all.len();
        (all, count)
    } else {
        let all = adapters(now);
        let real = all.iter().filter(|network| network.physical).count();
        (
            all.iter().map(|network| network.name.clone()).collect(),
            real,
        )
    }
}

impl Choice {
    fn of(&mut self, what: What) -> &mut Option<String> {
        if what == What::Disk {
            &mut self.drive
        } else {
            &mut self.adapter
        }
    }

    /// The next one in a ring that starts with all, when there are more than one.
    pub fn step(&mut self, what: What, now: &Snapshot, by: isize) {
        let (list, real) = options(what, now);
        let mut ring: Vec<Option<String>> = list.into_iter().map(Some).collect();
        if real != 1 {
            ring.insert(0, None);
        }
        if ring.is_empty() {
            return;
        }
        let own = self.of(what);
        let at = ring.iter().position(|one| one == own).unwrap_or(0) as isize;
        let next = (at + by).rem_euclid(ring.len() as isize) as usize;
        *own = ring.swap_remove(next);
    }

    /// Shows only the one in this row of the list, or all again when it was chosen already.
    pub fn pick(&mut self, what: What, now: &Snapshot, row: usize) {
        let name = options(what, now).0.into_iter().nth(row);
        let own = self.of(what);
        *own = if *own == name { None } else { name };
    }

    pub fn shown(&self, what: What, now: &Snapshot) -> Shown {
        let (mut names, real) = options(what, now);
        let is_disk = what == What::Disk;
        let chosen = if is_disk { &self.drive } else { &self.adapter };
        // One that is gone is not chosen any more.
        let one = chosen.clone().filter(|name| names.contains(name));
        // A single one is named, and not called all.
        let one = one.or_else(|| names.first().filter(|_| real == 1).cloned());
        if let Some(one) = one {
            return Shown {
                title: one.clone(),
                short: one.clone(),
                names: vec![one.clone()],
                one: Some(one),
            };
        }
        names.truncate(real);
        let (title, short) = match (real, is_disk) {
            (0, true) => ("no drive".into(), "none".into()),
            (0, false) => ("no adapter".into(), "none".into()),
            (_, true) => (format!("all {real} drives"), format!("all {real}")),
            (_, false) => (format!("all {real} adapters"), format!("all {real}")),
        };
        Shown {
            title,
            short,
            names,
            one: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn networks(all: &[(&str, bool)]) -> Snapshot {
        let one = |(name, physical): &(&str, bool)| Network {
            name: (*name).into(),
            physical: *physical,
            ..Network::default()
        };
        Snapshot {
            networks: all.iter().map(one).collect(),
            ..Snapshot::default()
        }
    }

    #[test]
    fn real_adapters_come_first_and_all_means_only_them() {
        let now = networks(&[
            ("veth1", false),
            ("wlan0", true),
            ("lo", false),
            ("eth0", true),
        ]);
        let mut choice = Choice::default();
        let what = What::Network;
        assert_eq!(choice.shown(what, &now).names, ["eth0", "wlan0"]);
        let mut seen = Vec::new();
        for _ in 0..5 {
            choice.step(what, &now, 1);
            seen.push(choice.shown(what, &now).title);
        }
        assert_eq!(seen, ["eth0", "wlan0", "lo", "veth1", "all 2 adapters"]);
        choice.step(what, &now, -1);
        assert_eq!(choice.shown(what, &now).one.as_deref(), Some("veth1"));
        let later = networks(&[("eth0", true)]);
        assert_eq!(choice.shown(what, &later).title, "eth0", "veth1 went away");
    }

    #[test]
    fn the_same_adapter_again_shows_all() {
        let now = networks(&[("eth0", true), ("wlan0", true)]);
        let mut choice = Choice::default();
        choice.pick(What::Network, &now, 1);
        assert_eq!(choice.adapter.as_deref(), Some("wlan0"));
        choice.pick(What::Network, &now, 1);
        assert_eq!(choice.adapter, None);
    }
}
