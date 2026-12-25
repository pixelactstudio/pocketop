//! A window of the past, ready to draw: what the archive knows, spread over the columns of the graphs.

use kit::{Event, Part, Past, Series};

use crate::app::App;
use crate::model::{Column, Gid, Model, Use, add, count, is_of_processor, use_in};

/// Average and highest value of one column. Nothing where nothing was recorded.
pub type Slot = Option<(f64, f64)>;

pub struct Span {
    pub from: i64,
    pub to: i64,
    /// Milliseconds of a column.
    pub step: i64,
    pub cursor: Option<usize>,
    pub cpu: Vec<Slot>,
    pub memory: Vec<Slot>,
    /// What was read, written, came down and went up: of the chosen devices, or of all.
    pub rates: [Vec<Slot>; 4],
    pub load: Vec<Slot>,
    pub swap: Vec<Slot>,
    pub heat: Vec<Slot>,
    /// How full the chosen drive was, or the fullest one.
    pub space: Option<(String, Vec<Slot>)>,
    /// How busy each graphics card was.
    pub cards: Vec<Vec<Slot>>,
    pub card_memory: Vec<Vec<Slot>>,
    /// The computer and its programs in each column.
    pub columns: Vec<Column>,
}

impl Span {
    pub fn new(app: &mut App, width: u16) -> Self {
        let past = &app.past;
        let model = &app.model;
        let (from, to, width) = (past.from, past.to, usize::from(width));
        let all = &past.window.series;
        let step = ((to - from) / width as i64).max(1);
        let gap = gap(all).max(step);
        let spread = |list: &[&Series]| slots(list, (from, to), width, gap);
        let of = |metric: &str| -> Vec<&Series> {
            all.iter().filter(|one| one.metric == metric).collect()
        };
        let each = |metric: &str| -> Vec<Vec<Slot>> {
            of(metric).iter().map(|one| spread(&[*one])).collect()
        };
        let drive = app.drive.map(|at| model.drives[at].as_str());
        let adapter = app.adapter.map(|at| model.adapters[at].0.as_str());
        let is_real = |name: &str| model.adapters.iter().all(|one| one.0 != name || one.1);
        let is_all = |one: &Series| !one.metric.starts_with("network") || is_real(&one.label);
        let metrics = [
            "disk.read_rate",
            "disk.write_rate",
            "network.down_rate",
            "network.up_rate",
        ];
        let whole = metrics.map(|metric| {
            let mut list = of(metric);
            list.retain(|one| is_all(one));
            spread(&list)
        });
        let rates = std::array::from_fn(|at| {
            let name = if at < 2 { drive } else { adapter };
            let Some(name) = name else {
                return whole[at].clone();
            };
            let mut list = of(metrics[at]);
            list.retain(|one| one.label == name);
            spread(&list)
        });
        let last = |one: &&Series| one.points.last().map_or(0.0, |point| point.average);
        let space = of("disk.used_percent")
            .into_iter()
            .filter(|one| drive.is_none_or(|drive| drive == one.label))
            .max_by(|a, b| last(a).total_cmp(&last(b)))
            .map(|one| (one.label.clone(), spread(&[one])));
        let mut heat = of("temperature.celsius");
        heat.retain(|one| is_of_processor(&one.label));
        heat.truncate(1);
        let total = model.now.memory.as_ref();
        let total = total.map_or(1.0, |memory| memory.total as f64) / 100.0;
        let mut memory = spread(&of("memory.used_percent"));
        for slot in memory.iter_mut().flatten() {
            *slot = (slot.0 * total, slot.1 * total);
        }
        let last = width.saturating_sub(1);
        let mut span = Self {
            from,
            to,
            step,
            cursor: past
                .cursor
                .map(|at| (((at - from) / step).max(0) as usize).min(last)),
            cpu: spread(&of("cpu.used_percent")),
            memory,
            rates,
            load: spread(&of("cpu.load")),
            swap: spread(&of("swap.used_percent")),
            heat: spread(&heat),
            space,
            cards: each("gpu.used_percent"),
            card_memory: each("gpu.memory_used_percent"),
            columns: Vec::new(),
        };
        let totals: Vec<Use> = (0..width).map(|at| span.total(at, &whole)).collect();
        let mut who = None;
        let columns = (0..width).map(|at| span.column(app, at, &totals, &mut who));
        span.columns = columns.collect();
        span
    }

    fn total(&self, at: usize, rates: &[Vec<Slot>; 4]) -> Use {
        let of = |slots: &[Slot]| slots[at].map_or(0.0, |slot| slot.0);
        let [read, written, down, up] = rates.each_ref().map(|slots| of(slots));
        [of(&self.cpu), of(&self.memory), read, written, down, up]
    }

    pub fn time(&self, column: usize) -> i64 {
        self.from + (self.to - self.from) * column as i64 / self.cpu.len().max(1) as i64
    }

    fn middle(&self, column: usize) -> i64 {
        i64::midpoint(self.time(column), self.time(column + 1))
    }

    /// The column of a time inside of the window.
    pub fn place(&self, time: i64) -> Option<usize> {
        let part = (time - self.from) as f64 / (self.to - self.from).max(1) as f64;
        let is_inside = (0.0..1.0).contains(&part);
        is_inside.then_some((part * self.cpu.len() as f64) as usize)
    }

    /// `who` is that of the column before, because a part can span several columns.
    fn column(
        &self,
        app: &mut App,
        at: usize,
        totals: &[Use],
        who: &mut Option<(i64, Who)>,
    ) -> Column {
        let (from, to, middle) = (self.time(at), self.time(at + 1), self.middle(at));
        let live = app.model.programs_between(from, to);
        let groups = live.or_else(|| {
            let part = app.past.part(middle)?;
            let loose = app.background.loose(middle);
            // Both kinds of parts have ends of their own.
            let start = part.from.max(loose.map_or(i64::MIN, |loose| loose.from));
            if who.as_ref().is_none_or(|known| known.0 != start) {
                *who = Some((start, Who::new(&mut app.model, part, loose)));
            }
            let (_, who) = who.as_ref()?;
            // The programs follow the height of each column of their part.
            let near = (0..totals.len()).filter(|at| {
                (part.from..part.to).contains(&self.middle(*at)) && self.cpu[*at].is_some()
            });
            let near: Vec<Use> = near.map(|at| totals[at]).collect();
            (!who.groups.is_empty()).then(|| who.divide(&totals[at], &near))
        });
        Column {
            count: usize::from(self.cpu[at].is_some()),
            is_known: groups.is_some(),
            total: totals[at],
            groups: groups.unwrap_or_default(),
            ..Column::default()
        }
    }

    /// The value at the cursor, or over the whole window: average and highest.
    pub fn read(&self, slots: &[Slot]) -> Slot {
        if let Some(at) = self.cursor {
            return slots.get(at).copied().flatten();
        }
        let known: Vec<(f64, f64)> = slots.iter().flatten().copied().collect();
        if known.is_empty() {
            return None;
        }
        let sum: f64 = known.iter().map(|slot| slot.0).sum();
        let highest = known.iter().map(|slot| slot.1).fold(f64::MIN, f64::max);
        Some((sum / known.len() as f64, highest))
    }

    /// What each program used at the cursor, or on average over the time that was recorded.
    pub fn programs(&self) -> Vec<(Gid, Use)> {
        let columns = match self.cursor {
            Some(at) => &self.columns[at..=at],
            None => &self.columns[..],
        };
        let known = columns.iter().filter(|one| one.is_known && one.count > 0);
        let share = 1.0 / known.clone().count().max(1) as f64;
        let mut sums = Vec::new();
        for (id, used) in known.flat_map(|column| &column.groups) {
            count(&mut sums, *id, used, share);
        }
        sums
    }

    /// Seconds in which something was recorded.
    pub fn seconds(&self) -> f64 {
        self.cpu.iter().flatten().count() as f64 * self.step as f64 / 1000.0
    }

    /// The columns of the events, if they are in this window.
    pub fn events<'a>(&'a self, past: &'a Past) -> impl Iterator<Item = (usize, &'a Event)> {
        let events = past.window.events.iter();
        events.filter_map(|event| Some((self.place(event.time)?, event)))
    }
}

/// What each program used in a part of the past, per second.
struct Who {
    /// Services and containers.
    groups: Vec<(Gid, Use)>,
    /// Programs that are neither. They are known for longer times only.
    loose: Vec<(Gid, Use)>,
    /// Processor use of all that is neither, in percent.
    other: f64,
}

impl Who {
    fn new(model: &mut Model, part: &Part, loose: Option<&Part>) -> Self {
        let cores = model.cores();
        let long = part.to - part.from;
        let mut who = Self {
            groups: Vec::new(),
            loose: Vec::new(),
            other: 0.0,
        };
        for usage in &part.groups {
            let used = use_in(usage, long, cores);
            match model
                .of_archive(&usage.name)
                .filter(|_| usage.name != "other")
            {
                Some(id) => count(&mut who.groups, id, &used, 1.0),
                None => who.other += used[0],
            }
        }
        for usage in loose.iter().flat_map(|part| &part.groups) {
            let long = loose.map_or(1, |part| part.to - part.from);
            if let Some(id) = model.of_program(&usage.name) {
                count(&mut who.loose, id, &use_in(usage, long, cores), 1.0);
            }
        }
        who
    }

    /// Divides what the computer did in a column among the programs. `near` is what it did in all
    /// columns of this part. The loose programs get no more than what the others leave, and the programs
    /// together never more than the whole.
    fn divide(&self, total: &Use, near: &[Use]) -> Vec<(Gid, Use)> {
        let sum = |all: &[(Gid, Use)]| {
            let mut sum = Use::default();
            all.iter().for_each(|one| add(&mut sum, &one.1, 1.0));
            sum
        };
        let mut mean = Use::default();
        for one in near {
            add(&mut mean, one, 1.0 / near.len() as f64);
        }
        let named = sum(&self.groups);
        let mut loose = self.loose.clone();
        loose.retain(|one| self.groups.iter().all(|group| group.0 != one.0));
        let more = sum(&loose);
        let share: Use = std::array::from_fn(|at| {
            let left = if at == 0 {
                self.other
            } else {
                (mean[at] - named[at]).max(0.0)
            };
            (left / more[at].max(1e-9)).min(1.0)
        });
        let mut groups = self.groups.clone();
        groups.extend(loose.iter().map(|(id, used)| {
            let used = std::array::from_fn(|at| used[at] * share[at]);
            (*id, used)
        }));
        let programs = named[0] + self.other.max(more[0] * share[0]);
        let times: Use = std::array::from_fn(|at| {
            let whole = if at == 0 {
                mean[0].max(programs)
            } else {
                mean[at]
            };
            if whole > 0.0 { total[at] / whole } else { 0.0 }
        });
        for (_, used) in &mut groups {
            *used = std::array::from_fn(|at| used[at] * times[at]);
        }
        groups
    }
}

/// The usual time between two records.
fn gap(all: &[Series]) -> i64 {
    let cpu = all.iter().find(|one| one.metric == "cpu.used_percent");
    let points = cpu.map_or(&[][..], |one| &one.points);
    let mut gaps: Vec<i64> = points
        .windows(2)
        .map(|two| two[1].time - two[0].time)
        .collect();
    gaps.sort_unstable();
    gaps.get(gaps.len() / 2).copied().unwrap_or(0)
}

/// Puts records into columns. A record holds until the next one is due. Several series add up.
fn slots(series: &[&Series], range: (i64, i64), width: usize, gap: i64) -> Vec<Slot> {
    let mut out: Vec<Slot> = vec![None; width];
    let (from, to) = range;
    let span = (to - from).max(1) as f64;
    // Records can stand at the very start of a column, and rounding must not move them out.
    let place = |time: i64| ((time - from) as f64 / span * width as f64 + 0.02).floor() as i64;
    for one in series {
        // Sum, highest, and how many records begin here. None of them do where one is only carried on.
        let mut own: Vec<Option<(f64, f64, u32)>> = vec![None; width];
        for point in &one.points {
            let first = place(point.time);
            let last = place(point.time + gap * 5 / 4).min(width as i64 - 1);
            for at in first.max(0)..=last {
                let begins = at == first || at == 0;
                let slot = &mut own[at as usize];
                *slot = match *slot {
                    Some((sum, peak, count)) if begins && count > 0 => {
                        Some((sum + point.average, peak.max(point.peak), count + 1))
                    }
                    Some(known) if !begins && known.2 > 0 => Some(known),
                    _ => Some((point.average, point.peak, u32::from(begins))),
                };
            }
        }
        // The archive takes its finer records also when they start up to a minute after the window.
        if let (Some(first), Some(point)) =
            (own.iter().position(Option::is_some), one.points.first())
            && point.time - from <= 60_000
        {
            let value = own[first];
            own[..first].fill(value);
        }
        for (all, own) in out.iter_mut().zip(own) {
            if let Some((sum, peak, count)) = own {
                let average = sum / f64::from(count.max(1));
                let (others, highest) = all.unwrap_or((0.0, f64::MIN));
                *all = Some((others + average, highest.max(peak)));
            }
        }
    }
    for slot in out.iter_mut().flatten() {
        slot.1 = slot.1.max(slot.0);
    }
    out
}

/// The whole archive in so many columns: how busy the processor was.
pub fn whole(past: &Past, width: u16) -> Vec<Slot> {
    let all = &past.whole.series;
    let cpu: Vec<&Series> = all
        .iter()
        .filter(|one| one.metric == "cpu.used_percent")
        .collect();
    slots(&cpu, (past.oldest, past.now), usize::from(width), gap(all))
}

#[cfg(test)]
mod tests {
    use kit::Point;

    use super::*;

    fn series(times: &[i64]) -> Series {
        let point = |time: &i64| Point {
            time: *time,
            average: 1.0,
            peak: 3.0,
        };
        Series {
            points: times.iter().map(point).collect(),
            ..Series::default()
        }
    }

    #[test]
    fn silence_stays_empty() {
        // One record per minute, and none between the third and the eighth.
        let one = series(&[0, 60_000, 120_000, 480_000, 540_000]);
        let all = slots(&[&one], (0, 600_000), 10, 60_000);
        let known: Vec<bool> = all.iter().map(Option::is_some).collect();
        assert_eq!(
            known,
            [
                true, true, true, true, false, false, false, false, true, true
            ]
        );
    }

    #[test]
    fn long_steps_fill_a_short_window() {
        let one = series(&[-3_600_000, 0, 3_600_000]);
        let all = slots(&[&one], (600_000, 1_200_000), 20, 3_600_000);
        assert!(all.iter().all(|slot| *slot == Some((1.0, 3.0))));
    }

    #[test]
    fn two_series_add_up() {
        let one = series(&[0, 60_000]);
        let all = slots(&[&one, &one], (0, 120_000), 2, 60_000);
        assert_eq!(all, [Some((2.0, 3.0)), Some((2.0, 3.0))]);
    }

    #[test]
    fn programs_get_what_the_computer_did() {
        let used = |cpu: f64, memory: f64| [cpu, memory, 0.0, 0.0, 0.0, 0.0];
        let who = Who {
            groups: vec![(0, used(10.0, 100.0))],
            loose: vec![(1, used(60.0, 400.0)), (0, used(5.0, 5.0))],
            other: 30.0,
        };
        // The column was twice as busy as its part on average.
        let all = who.divide(&used(80.0, 300.0), &[used(80.0, 300.0), used(0.0, 300.0)]);
        assert_eq!(all[0], (0, used(20.0, 100.0)));
        assert_eq!(all[1], (1, used(60.0, 200.0)));
    }
}
