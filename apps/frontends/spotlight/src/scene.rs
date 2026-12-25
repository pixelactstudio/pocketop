//! What all graphs of a picture share: the time, and who did what in each of its columns.

use std::rc::Rc;

use crate::model::{Column, Model};
use crate::words;

/// The time below the graphs.
#[derive(Debug, Clone)]
pub struct Axis {
    pub from: i64,
    /// Milliseconds of one cell.
    pub step: f64,
    pub width: u16,
    /// The cell of the cursor.
    pub cursor: Option<u16>,
    /// Round times, with the cells that they stand in.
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
            ticks: Vec::new(),
            is_now: true,
        };
        axis.ticks = words::ticks(from, to, (step * 14.0) as i64)
            .into_iter()
            .filter_map(|(time, text)| Some((axis.cell(time)?, text)))
            .collect();
        axis
    }

    pub fn cell(&self, time: i64) -> Option<u16> {
        let at = (time - self.from) as f64 / self.step;
        (at >= 0.0 && at < f64::from(self.width)).then_some(at as u16)
    }

    pub fn time(&self, cell: u16) -> i64 {
        self.from + (f64::from(cell) * self.step) as i64
    }
}

/// The records behind the graphs of a page, with one column for each cell.
pub struct Scene {
    pub axis: Axis,
    pub columns: Vec<Rc<Column>>,
    /// What the numbers say: the last seconds, the average of a time in the past, or the column of the
    /// cursor.
    pub here: Rc<Column>,
    /// The columns are averages of a longer time.
    pub is_past: bool,
}

impl Scene {
    pub fn live(model: &Model, cursor: Option<i64>, width: u16) -> Self {
        let step = Model::step(width);
        let to = (model.newest().div_euclid(step) + 1) * step;
        let columns = model.columns(width);
        let mut axis = Axis::new(to - step * i64::from(width), step as f64, width);
        let is_there = |at: &u16| {
            let column = columns.get(usize::from(*at));
            column.is_some_and(|column| column.is_there)
        };
        axis.cursor = cursor.and_then(|time| axis.cell(time)).filter(is_there);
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

    /// The same time in fewer columns, for the graphs in the rows of a list.
    pub fn narrow(&self, width: u16) -> Self {
        let step = self.axis.step * f64::from(self.axis.width) / f64::from(width.max(1));
        let mut axis = Axis::new(self.axis.from, step, width);
        axis.is_now = self.axis.is_now;
        let place = |at: usize| at * self.columns.len() / usize::from(width.max(1));
        let columns = (0..usize::from(width)).map(|at| {
            let to = place(at + 1).max(place(at) + 1);
            let columns = self.columns.get(place(at)..to).unwrap_or_default();
            if let [one] = columns {
                return one.clone();
            }
            let there = columns.iter().map(|one| &**one);
            Rc::new(Column::average(there.filter(|one| one.is_there)))
        });
        let columns = columns.collect();
        let cursor = self.axis.cursor.map(|at| self.axis.time(at));
        axis.cursor = cursor.and_then(|time| axis.cell(time));
        Self {
            axis,
            columns,
            here: self.here.clone(),
            is_past: self.is_past,
        }
    }

    pub fn highest(&self, of: impl Fn(&Column) -> f64) -> f64 {
        self.columns
            .iter()
            .map(|column| of(column))
            .fold(0.0, f64::max)
    }
}
