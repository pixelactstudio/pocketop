//! The time that the graphs of a page show, and who did what in it.

use std::rc::Rc;

use crate::model::{Column, Model};

/// All graphs of a page have the same width and the same time, so a peak in a head stands right over its
/// cause in the rows.
pub struct Scene {
    /// Time of the left edge.
    pub from: i64,
    /// Milliseconds of one column.
    pub step: f64,
    pub columns: Vec<Rc<Column>>,
    /// What the numbers say: the last seconds, the average of a time in the past, or the column of the
    /// cursor.
    pub here: Rc<Column>,
    /// The column of the cursor.
    pub cursor: Option<u16>,
    /// The columns are averages of a longer time, with a highest value of their own.
    pub is_past: bool,
    /// The right edge is now.
    pub is_now: bool,
}

impl Scene {
    pub fn live(model: &Model, cursor: Option<i64>, width: u16) -> Self {
        let step = Model::step(width);
        let mut scene = Self {
            from: (model.newest().div_euclid(step) - i64::from(width) + 1) * step,
            step: step as f64,
            columns: model.columns(width),
            here: Rc::default(),
            cursor: None,
            is_past: false,
            is_now: true,
        };
        scene.cursor = cursor
            .and_then(|time| scene.place(time))
            .filter(|at| scene.columns[usize::from(*at)].is_there);
        scene.here = match scene.cursor {
            Some(at) => scene.columns[usize::from(at)].clone(),
            None => Rc::new(model.recent()),
        };
        scene
    }

    pub fn width(&self) -> u16 {
        self.columns.len() as u16
    }

    /// The column of a time.
    pub fn place(&self, time: i64) -> Option<u16> {
        let at = (time - self.from) as f64 / self.step;
        (at >= 0.0 && at < f64::from(self.width())).then_some(at as u16)
    }

    /// The time in the middle of a column.
    pub fn time(&self, column: u16) -> i64 {
        self.from + ((f64::from(column) + 0.5) * self.step) as i64
    }

    pub fn to(&self) -> i64 {
        self.from + (self.step * f64::from(self.width())) as i64
    }

    pub fn highest(&self, of: impl Fn(&Column) -> f64) -> f64 {
        self.columns
            .iter()
            .map(|column| of(column))
            .fold(0.0, f64::max)
    }
}
