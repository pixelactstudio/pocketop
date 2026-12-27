//! What all graphs of a page share: their places, the time, and who did what in it.

use std::rc::Rc;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::model::{Column, Model};
use crate::paint::*;
use crate::plot::{Trace, dots_per_sample};
use crate::words::{self, width};

/// The places in a part of a page. They are the same in all parts, so a peak in one line stands over its
/// cause in the next.
#[derive(Debug, Clone, Copy)]
pub struct Cols {
    pub x: u16,
    /// Where the graphs start, right of their scales.
    pub chart: u16,
    pub width: u16,
    /// Where the lines end, and their numbers and names begin.
    pub ends: u16,
    pub end: u16,
}

impl Cols {
    pub fn new(area: Rect) -> Self {
        let (scale, ends) = match area.width {
            0..96 => (6, 23),
            96..125 => (6, 27),
            125..160 => (6, 32),
            160..200 => (7, 40),
            _ => (7, 46),
        };
        let (x, end) = (area.x + 1, area.right() - 1);
        Self {
            x,
            chart: x + scale,
            width: (end - x).saturating_sub(scale + ends + 1),
            ends: end.saturating_sub(ends),
            end,
        }
    }

    pub fn chart(&self, y: u16, height: u16) -> Rect {
        Rect::new(self.chart, y, self.width, height)
    }

    pub fn ends(&self, y: u16, height: u16) -> Rect {
        Rect::new(self.ends, y, self.end - self.ends, height)
    }
}

/// The time over the graphs.
#[derive(Debug, Clone)]
pub struct Axis {
    pub from: i64,
    /// Milliseconds of one cell.
    pub step: f64,
    pub width: u16,
    /// The cell of the cursor.
    pub cursor: Option<u16>,
    /// Round times, with the cells that they stand in.
    ticks: Vec<(u16, String)>,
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
        axis.ticks = words::ticks(from, to, (step * 12.0) as i64)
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

    /// The ground of a graph, with round times and the cursor in it.
    pub fn plate(&self, buf: &mut Buffer, graph: Rect) {
        fill(buf, graph, PLATE);
        let line = |at: u16| Rect {
            x: graph.x + at,
            width: 1,
            ..graph
        };
        if graph.width == self.width {
            for (at, _) in &self.ticks {
                ground(buf, line(*at), TICK);
            }
        }
        let cursor = self
            .cursor
            .map(|at| u32::from(at) * u32::from(graph.width) / u32::from(self.width.max(1)));
        if let Some(at) = cursor {
            ground(buf, line(at as u16), LIT);
        }
    }

    /// Where the round times touch the ruled line over a graph.
    pub fn marks(&self, buf: &mut Buffer, x: u16, y: u16, color: Rgb) {
        for (at, _) in &self.ticks {
            sign(buf, x + at, y, "┬", color);
        }
    }

    /// The words of time on the line over a graph. The time of the cursor lies on top of them.
    pub fn times(&self, buf: &mut Buffer, x: u16, y: u16, free: u16, cursor: Option<&str>) {
        let end = x + self.width;
        let last = if self.is_now { 4 } else { 0 };
        let flag = cursor.zip(self.cursor).map(|(text, at)| {
            let long = width(text) + 2;
            let most = end.saturating_sub(long).max(x);
            let left = (x + at).saturating_sub(long / 2).clamp(x, most);
            (Rect::new(left, y, long, 1), text)
        });
        let is_free = |x: u16, long: u16| {
            flag.as_ref()
                .is_none_or(|(flag, _)| x + long < flag.x || x > flag.right())
        };
        let mut next = x.max(free);
        for (at, text) in &self.ticks {
            let (at, long) = (x + at, width(text));
            if at >= next && at + long + last < end && is_free(at, long) {
                if at > x {
                    sign(buf, at - 1, y, " ", DIM);
                }
                next = put(buf, at, y, long, text, TEXT) + 2;
                sign(buf, next - 2, y, " ", DIM);
            }
        }
        if self.is_now && free <= end && is_free(end.saturating_sub(4), 4) {
            right(buf, end, y, " now", TEXT);
            sign(buf, end, y, " ", TEXT);
        }
        if let Some((spot, text)) = flag {
            fill(buf, spot, KEY);
            bold(buf, spot.x + 1, y, spot.width, text, GROUND);
        }
    }

    /// Makes the cell of the cursor lighter, over the lines.
    pub fn light(&self, buf: &mut Buffer, graph: Rect) {
        let Some(at) = self.cursor.filter(|_| graph.width == self.width) else {
            return;
        };
        for y in graph.top()..graph.bottom() {
            if let Some(cell) = buf.cell_mut((graph.x + at, y))
                && let Color::Rgb(r, g, b) = cell.fg
            {
                cell.fg = mix(Rgb(r, g, b), HIGH, 0.6).into();
            }
        }
    }
}

/// The records behind the graphs of a page.
pub struct Scene {
    pub axis: Axis,
    /// From left to right. There can be fewer of them than dots.
    pub columns: Vec<Rc<Column>>,
    /// What the numbers say: the last seconds, the average of a time in the past, or the column of the
    /// cursor.
    pub here: Rc<Column>,
    /// The columns are averages of a longer time.
    pub is_past: bool,
}

impl Scene {
    pub fn live(model: &Model, cursor: Option<i64>, width: u16) -> Self {
        let per = dots_per_sample(width, Model::MOST);
        let samples = (width * 2).div_ceil(per);
        let step = Model::step(samples);
        let to = (model.newest().div_euclid(step) + 1) * step;
        let columns = model.columns(samples);
        let cell = step as f64 * 2.0 / f64::from(per);
        let mut axis = Axis::new(to - (cell * f64::from(width)) as i64, cell, width);
        let place =
            |at: u16| (usize::from(at) * 2 / usize::from(per)).min(columns.len().saturating_sub(1));
        axis.cursor = cursor
            .and_then(|time| axis.cell(time))
            .filter(|at| columns.get(place(*at)).is_some_and(|one| one.is_there));
        let here = match axis.cursor {
            Some(at) => columns[place(at)].clone(),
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
        let samples = self.columns.len().min(usize::from(width) * 2);
        let place = |at: usize| at * self.columns.len() / samples.max(1);
        let columns = (0..samples).map(|at| {
            let columns = self
                .columns
                .get(place(at)..place(at + 1))
                .unwrap_or_default();
            if let [one] = columns {
                return one.clone();
            }
            Rc::new(Column::average(
                columns.iter().map(|one| &**one).filter(|one| one.is_there),
            ))
        });
        let columns = columns.collect();
        axis.cursor = self
            .axis
            .cursor
            .and_then(|at| axis.cell(self.axis.time(at)));
        Self {
            axis,
            columns,
            here: self.here.clone(),
            is_past: self.is_past,
        }
    }

    /// The heights of a line. Times without a reading have none.
    pub fn trace(&self, of: impl Fn(&Column) -> Option<f64>) -> Trace {
        let known = |column: &Rc<Column>| column.is_there.then(|| of(column)).flatten();
        self.columns.iter().map(known).collect()
    }

    pub fn highest(&self, of: impl Fn(&Column) -> f64) -> f64 {
        self.columns
            .iter()
            .map(|column| of(column))
            .fold(0.0, f64::max)
    }
}
