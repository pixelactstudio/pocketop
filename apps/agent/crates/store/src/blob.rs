//! The compact form of one interval.
//!
//! The first byte is the version of the format, and the rest is variable-length numbers. Lists are
//! sorted by ID, and only the distance to the ID before is written.

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;
use std::net::{IpAddr, Ipv6Addr};

use pocketop_core::ProcessUsage;

const VERSION: u8 = 1;

/// The most program-address pairs that one row lists, when it can list `names` processes.
pub fn remotes(names: usize) -> usize {
    names / 5
}

/// Stands for everything that was cut off.
pub const OTHER: u32 = 0;

/// One metric over some time.
#[derive(Debug, Clone, Copy, Default)]
pub struct Value {
    /// Values times milliseconds.
    pub sum: f64,
    /// Milliseconds in which there was a value.
    pub weight: u64,
    pub peak: f64,
}

impl Value {
    pub fn new(value: f64, weight: u64) -> Self {
        Self {
            sum: value * weight as f64,
            weight,
            peak: value,
        }
    }

    pub fn follow(&mut self, later: Self) {
        self.peak = if self.weight == 0 {
            later.peak
        } else {
            self.peak.max(later.peak)
        };
        self.sum += later.sum;
        self.weight += later.weight;
    }

    /// The same value over a part of the time.
    pub fn part(self, share: f64) -> Self {
        let weight = (self.weight as f64 * share).ceil() as u64;
        Self {
            sum: self.average() * weight as f64,
            weight,
            ..self
        }
    }

    pub fn average(&self) -> f64 {
        self.sum / self.weight.max(1) as f64
    }
}

/// What a process or app used over some time.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    /// CPU milliseconds, then bytes read, written, received and sent.
    pub amounts: [u64; 5],
    /// Bytes times milliseconds.
    pub memory: f64,
    /// Bytes.
    pub peak: u64,
}

impl Usage {
    pub fn of(process: &ProcessUsage, weight: u64) -> Self {
        Self {
            amounts: [
                process.cpu_ms,
                process.read_bytes,
                process.written_bytes,
                process.down_bytes,
                process.up_bytes,
            ],
            memory: process.memory as f64 * weight as f64,
            peak: process.memory,
        }
    }

    pub fn traffic(down: u64, up: u64) -> Self {
        Self {
            amounts: [0, 0, 0, down, up],
            ..Self::default()
        }
    }

    /// Did nothing, and is too small to matter.
    pub fn idle(&self) -> bool {
        self.amounts == [0; 5] && self.peak < 1 << 20
    }

    /// Adds what someone else used at the same time.
    pub fn join(&mut self, other: &Self) {
        self.add(other);
        self.peak += other.peak;
    }

    /// Adds what was used later.
    pub fn follow(&mut self, later: &Self) {
        self.add(later);
        self.peak = self.peak.max(later.peak);
    }

    fn add(&mut self, other: &Self) {
        for (sum, amount) in self.amounts.iter_mut().zip(other.amounts) {
            *sum = sum.saturating_add(amount);
        }
        self.memory += other.memory;
    }
}

/// Program and address. No address stands for all that were cut off.
pub type Remote = (u32, Option<IpAddr>);

/// Everything that was used in an interval.
#[derive(Debug, Default)]
pub struct Totals {
    pub weight: u64,
    /// By session.
    pub processes: HashMap<u32, Usage>,
    /// What is not listed by process.
    pub apps: HashMap<u32, Usage>,
    pub remotes: HashMap<Remote, Usage>,
}

impl Totals {
    pub fn insert(&mut self, item: Item) {
        match item {
            Item::Process(session, usage) => {
                self.processes.entry(session).or_default().join(&usage)
            }
            Item::App(app, usage) => self.apps.entry(app).or_default().join(&usage),
            Item::Remote(remote, usage) => self.remotes.entry(remote).or_default().join(&usage),
        }
    }

    pub fn follow(&mut self, later: Self) {
        fn all<K: Eq + Hash>(sums: &mut HashMap<K, Usage>, later: HashMap<K, Usage>) {
            for (key, usage) in later {
                sums.entry(key).or_default().follow(&usage);
            }
        }
        self.weight += later.weight;
        all(&mut self.processes, later.processes);
        all(&mut self.apps, later.apps);
        all(&mut self.remotes, later.remotes);
    }

    /// Adds up what does not fit: processes by app, apps as "other", addresses by program.
    /// `names` processes fit, and half as many apps.
    pub fn trim<E>(
        &mut self,
        names: usize,
        mut app_of: impl FnMut(u32) -> Result<u32, E>,
    ) -> Result<(), E> {
        for (session, usage) in cut(&mut self.processes, names) {
            self.apps.entry(app_of(session)?).or_default().join(&usage);
        }
        for (_, usage) in cut(&mut self.apps, names / 2) {
            self.apps.entry(OTHER).or_default().join(&usage);
        }
        for ((program, _), usage) in cut(&mut self.remotes, remotes(names)) {
            self.remotes
                .entry((program, None))
                .or_default()
                .join(&usage);
        }
        Ok(())
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![VERSION];
        put(&mut out, self.weight);
        for list in [&self.processes, &self.apps] {
            let mut ids: Vec<_> = list.keys().copied().collect();
            ids.sort_unstable();
            put(&mut out, ids.len() as u64);
            let mut last = 0;
            for id in ids {
                put(&mut out, u64::from(id - last));
                last = id;
                put_usage(&mut out, &list[&id], self.weight);
            }
        }
        let mut remotes: Vec<_> = self.remotes.keys().copied().collect();
        remotes.sort_unstable();
        put(&mut out, remotes.len() as u64);
        let mut last = (0, [0; 16]);
        for (program, ip) in remotes {
            let (kind, bytes) = match ip {
                None => (0, [0; 16]),
                Some(IpAddr::V4(ip)) => (1, ip.to_ipv6_mapped().octets()),
                Some(IpAddr::V6(ip)) => (2, ip.octets()),
            };
            put(&mut out, u64::from(program - last.0) << 2 | kind);
            if kind > 0 {
                // Neighbors have a common start: a mapped address at least its first 12 bytes.
                let equal = |(a, b): &(&u8, &u8)| a == b;
                let common = bytes.iter().zip(&last.1).take_while(equal).count();
                out.push(common as u8);
                out.extend_from_slice(&bytes[common..]);
                last.1 = bytes;
            }
            last.0 = program;
            let [.., down, up] = self.remotes[&(program, ip)].amounts;
            put(&mut out, down);
            put(&mut out, up);
        }
        out
    }
}

/// Keeps the entries with the largest shares of everything, and returns the others.
pub fn cut<K: Clone + Eq + Hash>(list: &mut HashMap<K, Usage>, limit: usize) -> Vec<(K, Usage)> {
    if list.len() <= limit {
        return Vec::new();
    }
    let mut total = Usage::default();
    list.values().for_each(|usage| total.join(usage));
    let share = |usage: &Usage| {
        let amounts = usage.amounts.iter().zip(total.amounts);
        amounts
            .map(|(a, b)| *a as f64 / b.max(1) as f64)
            .sum::<f64>()
            + usage.peak as f64 / total.peak.max(1) as f64
    };
    let mut ranked: Vec<_> = list
        .iter()
        .map(|(key, usage)| (share(usage), key.clone()))
        .collect();
    ranked.select_nth_unstable_by(limit, |a, b| b.0.total_cmp(&a.0));
    ranked
        .drain(limit..)
        .filter_map(|(_, key)| list.remove_entry(&key))
        .collect()
}

/// One entry of a row about processes.
pub enum Item {
    Process(u32, Usage),
    App(u32, Usage),
    Remote(Remote, Usage),
}

/// Calls `each` for everything in a row, and returns its duration. Nothing when the row is
/// damaged or was written by a newer version.
pub fn read_totals(data: &[u8], mut each: impl FnMut(Item)) -> Option<u64> {
    let (mut data, weight) = open(data)?;
    for item in [Item::Process, Item::App] {
        let mut id = 0u32;
        for _ in 0..take(&mut data)? {
            id = id.checked_add(take(&mut data)?.try_into().ok()?)?;
            each(item(id, take_usage(&mut data, weight)?));
        }
    }
    let (mut program, mut bytes) = (0u32, [0; 16]);
    for _ in 0..take(&mut data)? {
        let head = take(&mut data)?;
        program = program.checked_add((head >> 2).try_into().ok()?)?;
        let mut address = None;
        if head & 3 > 0 {
            let rest = bytes.get_mut(usize::from(*data.split_off_first()?)..)?;
            rest.copy_from_slice(data.split_off(..rest.len())?);
            let ip = Ipv6Addr::from(bytes);
            address = Some(if head & 3 == 1 {
                ip.to_canonical()
            } else {
                ip.into()
            });
        }
        let usage = Usage::traffic(take(&mut data)?, take(&mut data)?);
        each(Item::Remote((program, address), usage));
    }
    Some(weight)
}

pub fn write_values(weight: u64, values: &BTreeMap<u32, Value>) -> Vec<u8> {
    let mut out = vec![VERSION];
    put(&mut out, weight);
    let mut last = 0;
    for (id, value) in values {
        let average = pack(value.average());
        let peak = pack(value.peak);
        let partial = value.weight != weight;
        let distance = u64::from(id - last);
        last = *id;
        put(
            &mut out,
            distance << 2 | u64::from(partial) << 1 | u64::from(peak != average),
        );
        put(&mut out, average.into());
        if peak != average {
            put(&mut out, peak.into());
        }
        if partial {
            put(&mut out, value.weight);
        }
    }
    out
}

/// Like [`read_totals`], for a row with metrics.
pub fn read_values(data: &[u8], mut each: impl FnMut(u32, Value)) -> Option<u64> {
    let (mut data, row_weight) = open(data)?;
    let mut id = 0u32;
    while !data.is_empty() {
        let head = take(&mut data)?;
        id = id.checked_add((head >> 2).try_into().ok()?)?;
        let average = unpack(take(&mut data)?)?;
        let peak = match head & 1 {
            0 => average,
            _ => unpack(take(&mut data)?)?,
        };
        let weight = match head & 2 {
            0 => row_weight,
            _ => take(&mut data)?,
        };
        each(
            id,
            Value {
                sum: average * weight as f64,
                weight,
                peak,
            },
        );
    }
    Some(row_weight)
}

fn open(data: &[u8]) -> Option<(&[u8], u64)> {
    let mut data = data.strip_prefix(&[VERSION])?;
    let weight = take(&mut data)?;
    Some((data, weight))
}

/// Six digits are plenty for a chart. The bits are reversed, so that round numbers become short.
fn pack(value: f64) -> u32 {
    ((value as f32).to_bits().saturating_add(8) & !15).reverse_bits()
}

fn unpack(bits: u64) -> Option<f64> {
    Some(f32::from_bits(u32::try_from(bits).ok()?.reverse_bits()).into())
}

const MEMORY: u8 = 1 << 5;
const PEAK: u8 = 1 << 6;

/// Unit for memory.
const BLOCK: u64 = 16 << 10;

/// Most amounts are zero, so a byte says which are not.
fn put_usage(out: &mut Vec<u8>, usage: &Usage, weight: u64) {
    let memory = (usage.memory / weight.max(1) as f64 / BLOCK as f64).round() as u64;
    let peak = usage.peak.saturating_add(BLOCK / 2) / BLOCK;
    let start = out.len();
    out.push(0);
    for (bit, amount) in usage.amounts.into_iter().enumerate() {
        if amount > 0 {
            out[start] |= 1 << bit;
            put(out, amount);
        }
    }
    for (bit, amount) in [(MEMORY, memory), (PEAK, peak.saturating_sub(memory))] {
        if amount > 0 {
            out[start] |= bit;
            put(out, amount);
        }
    }
}

fn take_usage(data: &mut &[u8], weight: u64) -> Option<Usage> {
    let flags = *data.split_off_first()?;
    let mut usage = Usage::default();
    for (bit, amount) in usage.amounts.iter_mut().enumerate() {
        if flags & 1 << bit != 0 {
            *amount = take(data)?;
        }
    }
    let memory = if flags & MEMORY != 0 { take(data)? } else { 0 };
    let above = if flags & PEAK != 0 { take(data)? } else { 0 };
    usage.peak = memory.checked_add(above)?.checked_mul(BLOCK)?;
    usage.memory = (memory * BLOCK) as f64 * weight as f64;
    Some(usage)
}

fn put(out: &mut Vec<u8>, mut number: u64) {
    while number > 0x7f {
        out.push(number as u8 | 0x80);
        number >>= 7;
    }
    out.push(number as u8);
}

fn take(data: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let byte = *data.split_off_first()?;
        number |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(number);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_values_survive() {
        for number in [0, 1, 127, 128, 300, 1 << 35, u64::MAX] {
            let mut out = Vec::new();
            put(&mut out, number);
            assert_eq!(take(&mut out.as_slice()), Some(number));
        }
        for value in [0.0, 1.0, -7.5, 0.1, 99.9, 63.215, 7.9e12, -0.001] {
            let back = unpack(pack(value).into()).unwrap();
            assert!((back - value).abs() <= value.abs() * 1e-6, "{value} {back}");
        }
        assert_eq!(pack(0.0), 0);
        let mut out = Vec::new();
        put(&mut out, pack(45.0).into());
        assert!(out.len() <= 2, "round numbers are short");
    }

    #[test]
    fn damaged_rows_end_early() {
        let mut totals = Totals {
            weight: 30_000,
            ..Totals::default()
        };
        let usage = Usage {
            amounts: [1, 2, 0, 4, 500],
            memory: (2 * BLOCK) as f64 * 30_000.0,
            peak: 3 * BLOCK,
        };
        totals.processes.insert(7, usage);
        totals.apps.insert(OTHER, usage);
        for address in ["1.2.3.4", "1.2.4.4", "2a00::1", "2a00::2:1", "::1.2.3.4"] {
            let remote = (3, Some(address.parse().unwrap()));
            totals.remotes.insert(remote, Usage::traffic(5, 6));
        }
        totals.remotes.insert((3, None), Usage::traffic(1, 0));
        let data = totals.encode();

        let mut back = Totals::default();
        back.weight = read_totals(&data, |item| back.insert(item)).unwrap();
        assert_eq!(back.processes, totals.processes);
        assert_eq!(back.apps, totals.apps);
        assert_eq!(back.remotes, totals.remotes);

        for length in 0..data.len() {
            assert_eq!(read_totals(&data[..length], |_| ()), None);
        }
        let mut newer = data;
        newer[0] += 1;
        assert_eq!(read_totals(&newer, |_| ()), None);
        assert_eq!(read_totals(&[0xff; 40], |_| ()), None);
        read_values(&[VERSION, 0xff, 0xff, 1, 9, 9, 9, 9, 9], |_, _| ());
    }
}
