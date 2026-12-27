//! The time that a page shows: its columns, who did what in them, and the moment that the words and
//! numbers are about.

use std::rc::Rc;

use crate::model::{Column, Field, Gid, Model};
use crate::words;

/// The time over all graphs of a page.
#[derive(Debug, Clone)]
pub struct Axis {
    pub from: i64,
    /// Milliseconds of one column.
    pub step: f64,
    pub width: u16,
    /// The column of the cursor.
    pub cursor: Option<u16>,
    /// The time of the cursor. It stays the same on pages with other columns.
    pub moment: i64,
    /// Round times, with the columns that they stand in.
    pub ticks: Vec<(u16, String)>,
    /// The right end is now.
    pub is_now: bool,
}

impl Axis {
    pub fn new(from: i64, step: f64, width: u16) -> Self {
        let to = from + (step * f64::from(width)) as i64;
        let mut axis = Self {
            from,
            step,
            width,
            cursor: None,
            moment: to,
            ticks: Vec::new(),
            is_now: true,
        };
        axis.ticks = words::ticks(from, to, (step * 12.0) as i64)
            .into_iter()
            .filter_map(|(time, text)| Some((axis.column(time)?, text)))
            .collect();
        axis
    }

    pub fn column(&self, time: i64) -> Option<u16> {
        let at = (time - self.from) as f64 / self.step;
        (at >= 0.0 && at < f64::from(self.width)).then_some(at as u16)
    }

    /// The time in the middle of a column.
    pub fn time(&self, column: u16) -> i64 {
        self.from + ((f64::from(column) + 0.5) * self.step) as i64
    }

    pub fn span(&self) -> i64 {
        (self.step * f64::from(self.width)) as i64
    }
}

pub struct Scene {
    pub axis: Axis,
    pub columns: Vec<Rc<Column>>,
    /// What the numbers say: the last seconds, the average of a time in the past, or the column of the
    /// cursor.
    pub here: Rc<Column>,
    /// The columns are averages of a longer time, and have higher values in them.
    pub is_past: bool,
}

/// The program that did the most in one column, and how much of all it was, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lead {
    pub id: Gid,
    pub part: f64,
}

/// How much of a graph an own part has to be before it stays the leading one against a slightly larger
/// one. Without it, two equal programs would change places in every column.
const HOLD: f64 = 0.8;

impl Scene {
    pub fn live(model: &Model, cursor: Option<i64>, width: u16) -> Self {
        let step = Model::step(width);
        let from = (model.newest().div_euclid(step) - i64::from(width) + 1) * step;
        let columns = model.columns(width);
        let mut axis = Axis::new(from, step as f64, width);
        axis.cursor = cursor
            .and_then(|time| axis.column(time))
            .filter(|at| columns[usize::from(*at)].is_there);
        axis.moment = cursor.unwrap_or(axis.moment);
        let here = match axis.cursor {
            Some(at) => columns[usize::from(at)].clone(),
            None => Rc::new(model.recent()),
        };
        Self {
            axis,
            columns,
            here,
            is_past: false,
        }
    }

    pub fn highest(&self, of: impl Fn(&Column) -> f64) -> f64 {
        self.columns
            .iter()
            .map(|column| of(column))
            .fold(0.0, f64::max)
    }

    /// The highest value, with the middle of its column. The first one, when there are several.
    pub fn peak(&self, of: impl Fn(&Column) -> f64) -> Option<(i64, f64, &Column)> {
        let there = (0..).zip(&self.columns).filter(|one| one.1.is_there);
        let values = there.map(|(at, column)| (at, of(column), &**column));
        let peak = values.reduce(|most, one| if one.1 > most.1 { one } else { most })?;
        Some((self.axis.time(peak.0), peak.1, peak.2))
    }

    /// Who did the most of something in each column. With `only`, it is about this program alone.
    pub fn leads(&self, field: Field, only: Option<Gid>) -> Vec<Option<Lead>> {
        let mut last: Option<Gid> = None;
        let columns = self.columns.iter().map(|column| {
            let whole = column.total[field];
            let of = |id: Gid| column.group(id)[field];
            let id = only.or_else(|| {
                let most = most(column, field)?;
                Some(
                    last.filter(|last| of(*last) >= most.1 * HOLD)
                        .unwrap_or(most.0),
                )
            })?;
            last = Some(id);
            let used = of(id);
            (used > 0.0 && whole > 0.0).then(|| Lead {
                id,
                part: (used / whole).min(1.0),
            })
        });
        columns.collect()
    }
}

/// The program that used the most of something in this time.
pub fn most(column: &Column, field: Field) -> Option<(Gid, f64)> {
    let all = column.groups.iter().map(|(id, used)| (*id, used[field]));
    all.filter(|one| one.1 > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CPU, Use};

    fn scene(shares: &[(f64, f64)]) -> Scene {
        let used = |cpu: f64| -> Use {
            let mut used = Use::default();
            used[CPU] = cpu;
            used
        };
        let columns = shares.iter().map(|(a, b)| {
            Rc::new(Column {
                is_there: true,
                total: used(100.0),
                groups: vec![(0, used(*a)), (1, used(*b))],
                ..Column::default()
            })
        });
        Scene {
            axis: Axis::new(0, 1000.0, shares.len() as u16),
            columns: columns.collect(),
            here: Rc::default(),
            is_past: false,
        }
    }

    #[test]
    fn a_leader_stays_until_it_is_clearly_beaten() {
        let scene = scene(&[(50.0, 10.0), (30.0, 32.0), (10.0, 32.0), (0.0, 0.0)]);
        let ids = |only| -> Vec<Option<Gid>> {
            let leads = scene.leads(CPU, only);
            leads.iter().map(|lead| lead.map(|lead| lead.id)).collect()
        };
        assert_eq!(ids(None), [Some(0), Some(0), Some(1), None]);
        assert_eq!(ids(Some(1)), [Some(1), Some(1), Some(1), None]);
        // Of two equal ones, the peak is the first.
        assert_eq!(
            scene.peak(|column| column.group(1)[CPU]).map(|one| one.0),
            Some(1500)
        );
    }
}
