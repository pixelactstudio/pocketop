//! What the graphs of a page share: the time over them, and who did what in it.

use std::rc::Rc;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::model::{Column, Model};
use crate::paint::*;
use crate::words::{self, width};

/// The time over the graphs.
#[derive(Debug, Clone)]
pub struct Axis {
    pub from: i64,
    /// Milliseconds of one column.
    pub step: f64,
    pub width: u16,
    /// The column of the cursor.
    pub cursor: Option<u16>,
    /// The right end is now.
    pub is_now: bool,
    /// Round times, with the columns that they stand in.
    ticks: Vec<(u16, String)>,
}

impl Axis {
    pub fn new(from: i64, step: f64, width: u16) -> Self {
        let to = from + (step * f64::from(width)) as i64;
        let mut axis = Self {
            from,
            step,
            width,
            cursor: None,
            is_now: true,
            ticks: Vec::new(),
        };
        axis.ticks = words::ticks(from, to, (step * 13.0) as i64)
            .into_iter()
            .filter_map(|(time, text)| Some((axis.column(time)?, text)))
            .collect();
        axis
    }

    pub fn column(&self, time: i64) -> Option<u16> {
        let at = (time - self.from) as f64 / self.step;
        (at >= 0.0 && at < f64::from(self.width)).then_some(at as u16)
    }

    pub fn time(&self, column: u16) -> i64 {
        self.from + (f64::from(column) * self.step) as i64
    }

    /// Faint lines of time in a graph.
    pub fn lines(&self, buf: &mut Buffer, graph: Rect) {
        for (at, _) in &self.ticks {
            let line = Rect {
                x: graph.x + at,
                width: 1,
                ..graph
            };
            ground(buf, line, TICK);
        }
    }

    /// The words of time over a graph. `flag` is the time of the cursor, and lies on top of them.
    pub fn times(&self, buf: &mut Buffer, x: u16, y: u16, flag: Option<&str>) {
        let end = x + self.width;
        let last = if self.is_now { 4 } else { 0 };
        let flag = flag.zip(self.cursor).map(|(text, at)| {
            let long = width(text) + 2;
            let most = end.saturating_sub(long).max(x);
            let left = (x + at).saturating_sub(long / 2).clamp(x, most);
            (Rect::new(left, y, long, 1), text)
        });
        let is_free = |x: u16, long: u16| {
            flag.as_ref()
                .is_none_or(|(flag, _)| x + long < flag.x || x > flag.right())
        };
        let mut next = x;
        for (at, text) in &self.ticks {
            let (at, long) = (x + at, width(text));
            if at >= next && at + long + last < end && is_free(at, long) {
                next = put(buf, at, y, long, text, DIM) + 2;
            }
        }
        if self.is_now && is_free(end.saturating_sub(3), 3) {
            right(buf, end, y, "now", TEXT);
        }
        if let Some((spot, text)) = flag {
            fill(buf, spot, HIGH);
            bold(buf, spot.x + 1, y, spot.width, text, GROUND);
        }
    }

    /// Makes the column of the cursor lighter, over everything that was drawn.
    pub fn cursor(&self, buf: &mut Buffer, graph: Rect) {
        let Some(at) = self.cursor else { return };
        let light = |color: Color| match color {
            Color::Rgb(r, g, b) => mix(Rgb(r, g, b), HIGH, 0.4).into(),
            other => other,
        };
        for y in graph.top()..graph.bottom() {
            if let Some(cell) = buf.cell_mut((graph.x + at, y)) {
                (cell.fg, cell.bg) = (light(cell.fg), light(cell.bg));
            }
        }
    }
}

/// The records behind the graphs of a page.
pub struct Scene {
    pub axis: Axis,
    pub columns: Vec<Rc<Column>>,
    /// What the numbers say: the last seconds, the average of a time in the past, or the column of the
    /// cursor.
    pub here: Rc<Column>,
    /// The columns are averages of a longer time. Their highest values stand behind them.
    pub is_past: bool,
}

impl Scene {
    pub fn live(model: &Model, width: u16) -> Self {
        let step = Model::step(width);
        let from = (model.newest().div_euclid(step) - i64::from(width) + 1) * step;
        Self {
            axis: Axis::new(from, step as f64, width),
            columns: model.columns(width),
            here: model.recent(),
            is_past: false,
        }
    }

    /// All of the time in fewer columns.
    pub fn narrow(&self, width: u16) -> Self {
        let step = self.axis.step * f64::from(self.axis.width) / f64::from(width.max(1));
        let mut axis = Axis::new(self.axis.from, step, width);
        axis.is_now = self.axis.is_now;
        let place = |at: u16| usize::from(at) * self.columns.len() / usize::from(width.max(1));
        let columns = (0..width).map(|at| {
            let (from, to) = (place(at), place(at + 1).max(place(at) + 1));
            let columns = self.columns.get(from..to).unwrap_or_default();
            Rc::new(Column::average(
                columns.iter().map(|one| &**one).filter(|one| one.is_there),
            ))
        });
        let columns = columns.collect();
        let cursor = self.axis.cursor.map(|at| self.axis.time(at));
        axis.cursor = cursor.and_then(|time| axis.column(time));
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

    pub fn average(&self, of: impl Fn(&Column) -> f64) -> f64 {
        let there = || self.columns.iter().filter(|column| column.is_there);
        there().map(|column| of(column)).sum::<f64>() / there().count().max(1) as f64
    }
}
