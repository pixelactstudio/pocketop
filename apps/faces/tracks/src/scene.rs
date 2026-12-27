//! What all graphs of a page share: the places of their parts, the time, and who did what in it.

use std::rc::Rc;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::model::{Column, Model};
use crate::paint::*;
use crate::words::{self, width};

/// The places in a track. They are the same in all tracks of a page, so a peak in one stands over its
/// cause in the next.
#[derive(Debug, Clone, Copy)]
pub struct Cols {
    pub x: u16,
    pub head: u16,
    /// Where the graphs start, right of their scales.
    pub chart: u16,
    pub width: u16,
    /// Cells for who it was, at the end. None in a window that is not wide.
    pub who: u16,
    pub end: u16,
}

impl Cols {
    pub fn new(area: Rect) -> Self {
        let (head, scale, who) = match area.width {
            0..96 => (21, 5, 0),
            96..125 => (28, 5, 0),
            125..160 => (30, 6, 0),
            160..200 => (30, 6, 30),
            _ => (32, 6, 36),
        };
        let chart = area.x + head + scale;
        Self {
            x: area.x,
            head,
            chart,
            width: area.right().saturating_sub(who + chart),
            who,
            end: area.right(),
        }
    }

    /// Where the words of a head start and end.
    pub fn words(&self) -> (u16, u16) {
        (self.x + 1, self.x + self.head - 1)
    }

    /// Where the graphs end, and the names begin.
    pub fn right(&self) -> u16 {
        self.chart + self.width
    }

    /// Everything right of the heads.
    pub fn well(&self) -> u16 {
        self.x + self.head
    }

    pub fn chart(&self, area: Rect) -> Rect {
        Rect {
            x: self.chart,
            width: self.width,
            ..area
        }
    }
}

/// The time over the graphs.
#[derive(Debug, Clone)]
pub struct Axis {
    pub from: i64,
    /// Milliseconds of one column.
    pub step: f64,
    pub width: u16,
    /// The column of the cursor.
    pub cursor: Option<u16>,
    /// Round times, with the columns that they stand in.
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

    /// Faint lines of time in a graph, and the line of the cursor.
    pub fn lines(&self, buf: &mut Buffer, graph: Rect) {
        let line = |at: u16| Rect {
            x: graph.x + at,
            width: 1,
            ..graph
        };
        for (at, _) in &self.ticks {
            ground(buf, line(*at), TICK);
        }
        if let Some(at) = self.cursor {
            ground(buf, line(at), LIT);
        }
    }

    /// The words of time over a graph. The time of the cursor lies on top of them.
    pub fn times(&self, buf: &mut Buffer, x: u16, y: u16, cursor: Option<&str>) {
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
            Color::Rgb(r, g, b) if Rgb(r, g, b) != LIT => mix(Rgb(r, g, b), HIGH, 0.45).into(),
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
    /// The columns are averages of a longer time. Their highest values stand above them.
    pub is_past: bool,
}

impl Scene {
    pub fn live(model: &Model, cursor: Option<i64>, width: u16) -> Self {
        let step = Model::step(width);
        let from = (model.newest().div_euclid(step) - i64::from(width) + 1) * step;
        let columns = model.columns(width);
        let mut axis = Axis::new(from, step as f64, width);
        axis.cursor = cursor
            .and_then(|time| axis.column(time))
            .filter(|at| columns[usize::from(*at)].is_there);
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
        let place = |at: u16| usize::from(at) * self.columns.len() / usize::from(width.max(1));
        let columns = (0..width).map(|at| {
            let (from, to) = (place(at), place(at + 1).max(place(at) + 1));
            let columns = self.columns.get(from..to).unwrap_or_default();
            Rc::new(Column::average(
                columns.iter().map(|one| &**one).filter(|one| one.is_there),
            ))
        });
        let columns = columns.collect();
        axis.cursor = self
            .axis
            .cursor
            .and_then(|at| axis.column(self.axis.time(at)));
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
