//! All that the graphs of the past need, over the columns of the window.

use std::rc::Rc;

use kit::clock::MINUTE;
use kit::{Part, Series};

use crate::app::App;
use crate::live::Live;
use crate::model::{Column, Gid, Model, Use, What, add, count, is_of_processor, per_second};

/// Average and highest value of one column. Nothing where nothing was recorded.
pub type Slot = Option<(f64, f64)>;

/// Puts records into columns. A record holds until the next one is due, and `step` is the usual time
/// between two of them. Several series add up, and their highest value is that of a single one or more.
pub fn slots(series: &[&Series], from: i64, to: i64, width: usize, step: i64) -> Vec<Slot> {
    let mut sum: Vec<Slot> = vec![None; width];
    let span = (to - from).max(1) as f64;
    // Records can stand at the very start of a column, and rounding must not move them out.
    let place = |time: i64| ((time - from) as f64 / span * width as f64 + 0.02).floor() as i64;
    for one in series {
        // Sum, highest value, and how many records begin here.
        let mut own: Vec<Option<(f64, f64, f64)>> = vec![None; width];
        for point in &one.points {
            let first = place(point.time);
            let last = place(point.time + step * 5 / 4).min(width as i64 - 1);
            for column in first.max(0)..=last {
                let begins = column == first || (column == 0 && point.time < from);
                let slot = &mut own[column as usize];
                match slot {
                    Some(all) if all.2 > 0.0 => {
                        if begins {
                            *all = (all.0 + point.average, all.1.max(point.peak), all.2 + 1.0);
                        }
                    }
                    _ => *slot = Some((point.average, point.peak, f64::from(u8::from(begins)))),
                }
            }
        }
        // The archive takes its finer records also when they start up to a minute after the window.
        if let (Some(first), Some(point)) =
            (own.iter().position(Option::is_some), one.points.first())
            && point.time - from <= MINUTE
        {
            let value = own[first];
            own[..first].fill(value);
        }
        for (sum, own) in sum.iter_mut().zip(own) {
            if let Some((total, peak, records)) = own {
                let before = sum.unwrap_or_default();
                *sum = Some((before.0 + total / records.max(1.0), before.1.max(peak)));
            }
        }
    }
    for slot in sum.iter_mut().flatten() {
        slot.1 = slot.1.max(slot.0);
    }
    sum
}

/// The usual time between two records.
pub fn step_of(series: &[&Series]) -> i64 {
    let points = series.first().map_or(&[][..], |one| &one.points);
    let mut gaps: Vec<i64> = points
        .windows(2)
        .map(|two| two[1].time - two[0].time)
        .collect();
    gaps.sort_unstable();
    gaps.get(gaps.len() / 2).copied().unwrap_or(0)
}

/// What each group used in one part of the past, per second.
pub struct Who {
    pub groups: Vec<(Gid, Use)>,
    /// What belongs to no service and no container.
    other: Use,
}

impl Who {
    pub fn new(model: &Model, part: &Part) -> Self {
        let seconds = (part.to - part.from) as f64 / 1000.0;
        let (mut groups, mut other) = (Vec::new(), Use::default());
        for used in &part.groups {
            let all = per_second(used, seconds, model.cores);
            match model.of_unit(&used.name) {
                Some(id) => count(&mut groups, id, &all),
                None => add(&mut other, &all, 1.0),
            }
        }
        Self { groups, other }
    }

    /// Gives what belongs to nobody to the loose programs. Those are known for longer times only, so
    /// they get no more than there is.
    fn divide(mut self, loose: &[(Gid, Use)]) -> Vec<(Gid, Use)> {
        let mut all = Use::default();
        loose.iter().for_each(|(_, used)| add(&mut all, used, 1.0));
        let part: Use = std::array::from_fn(|of| (self.other[of] / all[of].max(1e-9)).min(1.0));
        for (id, used) in loose {
            count(
                &mut self.groups,
                *id,
                &std::array::from_fn(|of| used[of] * part[of]),
            );
        }
        self.groups
    }
}

pub struct Picture {
    pub from: i64,
    pub to: i64,
    pub width: usize,
    /// The column of the cursor.
    pub cursor: Option<usize>,
    pub cpu: Vec<Slot>,
    /// In bytes, like the live one.
    pub memory: Vec<Slot>,
    pub read: Vec<Slot>,
    pub written: Vec<Slot>,
    pub down: Vec<Slot>,
    pub up: Vec<Slot>,
    pub load: Vec<Slot>,
    pub swap: Vec<Slot>,
    pub heat: Vec<Slot>,
    pub cards: Vec<Slot>,
    pub battery: Vec<Slot>,
    /// How full the shown drive was, or the fullest one of all.
    pub space: Option<(String, Vec<Slot>)>,
    pub live: Live,
}

impl Picture {
    pub fn new(app: &App, width: u16) -> Self {
        let past = &app.history.past;
        let (from, to) = (past.from, past.to);
        let long = (to - from).max(1);
        let all = &past.window.series;
        let of = |metric: &str| -> Vec<&Series> {
            all.iter().filter(|one| one.metric == metric).collect()
        };
        let step = step_of(&of("cpu.used_percent")).max(long / i64::from(width.max(1)));
        let put = |list: &[&Series]| slots(list, from, to, usize::from(width), step);
        // Only the drives and the adapters that are chosen.
        let shown = |what: What| app.choice.shown(what, &app.model.now).names;
        let (drives, adapters) = (shown(What::Disk), shown(What::Network));
        let some = |metric: &str, names: &[String]| {
            let mut list = of(metric);
            list.retain(|one| names.contains(&one.label));
            list
        };
        let last = |one: &&Series| one.points.last().map_or(0.0, |point| point.average);
        let highest = |list: Vec<&Series>| {
            let list = list.into_iter();
            list.max_by(|a, b| last(a).total_cmp(&last(b)))
                .map(|one| (one.label.clone(), put(&[one])))
        };
        let mut heat = of("temperature.celsius");
        heat.retain(|one| is_of_processor(&one.label));
        let change = |slots: Vec<Slot>, how: &dyn Fn(f64, f64) -> (f64, f64)| -> Vec<Slot> {
            let one = |slot: Slot| slot.map(|(average, peak)| how(average, peak));
            slots.into_iter().map(one).collect()
        };
        let memory = app.model.now.memory.as_ref();
        let percent = memory.map_or(0.0, |memory| memory.total as f64 / 100.0);
        let cards = of("gpu.used_percent");
        let count = cards.len().max(1) as f64;
        let mut picture = Self {
            from,
            to,
            width: usize::from(width),
            cursor: past.cursor.map(|at| {
                let part = (at - from) as f64 / long as f64;
                ((part * f64::from(width)) as usize).min(usize::from(width.max(1)) - 1)
            }),
            cpu: put(&of("cpu.used_percent")),
            memory: change(put(&of("memory.used_percent")), &|average, peak| {
                (average * percent, peak * percent)
            }),
            read: put(&some("disk.read_rate", &drives)),
            written: put(&some("disk.write_rate", &drives)),
            down: put(&some("network.down_rate", &adapters)),
            up: put(&some("network.up_rate", &adapters)),
            load: put(&of("cpu.load")),
            swap: put(&of("swap.used_percent")),
            heat: highest(heat).map_or_else(|| put(&[]), |heat| heat.1),
            cards: change(put(&cards), &|sum, peak| {
                (sum / count, peak.max(sum / count))
            }),
            battery: put(&of("battery.percent")),
            space: highest(some("disk.used_percent", &drives)),
            live: Live {
                columns: Rc::default(),
                step: (long / i64::from(width.max(1))).max(1),
                from,
            },
        };
        let columns = (0..picture.width).map(|column| picture.column(app, column));
        picture.live.columns = Rc::new(columns.collect());
        picture.silence(app);
        picture
    }

    /// A record holds until the next one is due, but not into a time in which nothing ran.
    fn silence(&mut self, app: &App) {
        for at in 0..self.width {
            let part = app.history.past.part(self.middle(at));
            if self.live.columns[at].is_known || part.is_none_or(|part| !part.groups.is_empty()) {
                continue;
            }
            Rc::make_mut(&mut self.live.columns)[at].seconds = 0;
            for slots in [
                &mut self.cpu,
                &mut self.memory,
                &mut self.read,
                &mut self.written,
                &mut self.down,
                &mut self.up,
                &mut self.heat,
                &mut self.cards,
                &mut self.battery,
            ] {
                slots[at] = None;
            }
        }
    }

    pub fn time(&self, column: usize) -> i64 {
        self.from + (self.to - self.from) * column as i64 / self.width.max(1) as i64
    }

    fn middle(&self, column: usize) -> i64 {
        i64::midpoint(self.time(column), self.time(column + 1))
    }

    fn total(&self, column: usize) -> Use {
        let all = [
            &self.cpu,
            &self.memory,
            &self.read,
            &self.written,
            &self.down,
            &self.up,
        ];
        all.map(|slots| slots[column].map_or(0.0, |slot| slot.0))
    }

    fn column(&self, app: &App, at: usize) -> Column {
        let groups = live_at(&app.model, self.time(at), self.time(at + 1)).or_else(|| {
            let time = self.middle(at);
            let part = app.history.past.part(time)?;
            if part.groups.is_empty() {
                return None;
            }
            let groups = Who::new(&app.model, part).divide(app.history.loose.at(time));
            Some(self.fitted(groups, part, at))
        });
        Column {
            seconds: usize::from(self.cpu[at].is_some()),
            is_known: groups.is_some(),
            total: self.total(at),
            groups: groups.unwrap_or_default(),
            ..Column::default()
        }
    }

    /// A part can span several columns. The groups then follow the height of each of them, and never get
    /// more than the whole.
    fn fitted(&self, mut groups: Vec<(Gid, Use)>, part: &Part, at: usize) -> Vec<(Gid, Use)> {
        let is_inside = |column: &usize| (part.from..part.to).contains(&self.middle(*column));
        let is_known = |column: &usize| self.cpu[*column].is_some();
        let columns = (0..self.width).filter(is_inside).filter(is_known);
        let (mut mean, mut n) = (Use::default(), 0.0);
        for column in columns {
            add(&mut mean, &self.total(column), 1.0);
            n += 1.0;
        }
        let mut known = Use::default();
        groups
            .iter()
            .for_each(|group| add(&mut known, &group.1, 1.0));
        let total = self.total(at);
        let times: Use = std::array::from_fn(|of| {
            let whole = known[of].max(mean[of] / f64::max(n, 1.0));
            if whole > 0.0 { total[of] / whole } else { 0.0 }
        });
        for (_, used) in &mut groups {
            *used = std::array::from_fn(|of| used[of] * times[of]);
        }
        groups
    }

    /// The value at the cursor, or over the whole window: average and highest.
    pub fn read(&self, slots: &[Slot]) -> Slot {
        if let Some(at) = self.cursor {
            return slots[at];
        }
        let known: Vec<(f64, f64)> = slots.iter().flatten().copied().collect();
        let sum: f64 = known.iter().map(|slot| slot.0).sum();
        let highest = known.iter().map(|slot| slot.1).reduce(f64::max)?;
        Some((sum / known.len() as f64, highest))
    }
}

/// Who ran in the last minutes between two times, if those cover it.
fn live_at(model: &Model, from: i64, to: i64) -> Option<Vec<(Gid, Use)>> {
    let first = model.frames.partition_point(|frame| frame.time < from);
    let last = model.frames.partition_point(|frame| frame.time < to);
    let frames = || model.frames.range(first..last);
    let is_known = frames().all(|frame| !frame.groups.is_empty());
    if first == last || !is_known || (last - first) as i64 * 1500 < to - from {
        return None;
    }
    let mut sum = Vec::new();
    for (id, used) in frames().flat_map(|frame| &frame.groups) {
        count(
            &mut sum,
            *id,
            &used.map(|used| used / (last - first) as f64),
        );
    }
    Some(sum)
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
        // One record per minute, and none between the third and the ninth.
        let one = series(&[0, 60_000, 120_000, 480_000, 540_000]);
        assert_eq!(step_of(&[&one]), 60_000);
        let all = slots(&[&one], 0, 600_000, 10, 60_000);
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
        let all = slots(&[&one], 600_000, 1_200_000, 20, 3_600_000);
        assert!(all.iter().all(|slot| *slot == Some((1.0, 3.0))));
    }

    #[test]
    fn several_series_add_up() {
        let one = series(&[0, 60_000]);
        let all = slots(&[&one, &one], 0, 120_000, 2, 60_000);
        assert_eq!(all, [Some((2.0, 3.0)), Some((2.0, 3.0))]);
    }
}
