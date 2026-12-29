//! The state of the History screen: which part of the past is visible, where the cursor is, and
//! what to ask the agent for it.

use pocketop_core::protocol::Request;
use pocketop_core::{
    Event, GroupBy, HistoryQuery, Metric, Process, ProcessesAt, Series, TimeRange, UsageTotal,
};
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::lookup::{Lookup, Outbox};
use crate::processes;
use crate::table::Table;
use crate::theme;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// How much time can be visible.
pub const SPANS: [(&str, i64); 9] = [
    ("5m", 5 * MINUTE),
    ("15m", 15 * MINUTE),
    ("1h", HOUR),
    ("6h", 6 * HOUR),
    ("1d", DAY),
    ("7d", 7 * DAY),
    ("30d", 30 * DAY),
    ("90d", 90 * DAY),
    ("1y", 365 * DAY),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Percent,
    Rate,
    Celsius,
}

pub struct Chart {
    pub name: &'static str,
    pub metric: Metric,
    pub unit: Unit,
    pub color: Color,
    /// The column that explains it, for processes and for totals.
    pub sort: (&'static str, &'static str),
}

const fn chart(
    name: &'static str,
    metric: Metric,
    unit: Unit,
    color: Color,
    sort: (&'static str, &'static str),
) -> Chart {
    Chart {
        name,
        metric,
        unit,
        color,
        sort,
    }
}

pub const CHARTS: [Chart; 8] = {
    use Metric::*;
    use Unit::*;
    use theme::{ACCENT, CPU, DISK, DOWN, GPU, MEMORY, UP};
    let cpu = ("CPU%", "CPU TIME");
    [
        chart("CPU", CpuUsed, Percent, CPU, cpu),
        chart("Memory", MemoryUsed, Percent, MEMORY, ("MEM", "MEM AVG")),
        chart("Download", NetworkDown, Rate, DOWN, ("DOWN/s", "DOWN")),
        chart("Upload", NetworkUp, Rate, UP, ("UP/s", "UP")),
        chart("Disk read", DiskRead, Rate, DISK, ("READ/s", "READ")),
        chart("Disk write", DiskWrite, Rate, DISK, ("WRITE/s", "WRITTEN")),
        chart("GPU", GpuUsed, Percent, GPU, cpu),
        chart("Hottest", Metric::Temperature, Celsius, ACCENT, cpu),
    ]
};

pub const GROUPS: [(&str, GroupBy); 5] = [
    ("App", GroupBy::App),
    ("User", GroupBy::User),
    ("Service", GroupBy::Service),
    ("Container", GroupBy::Container),
    ("Address", GroupBy::Remote),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// What ran at the cursor.
    Moment,
    Totals,
    Events,
}

pub const PANES: [(&str, Pane); 3] = [
    ("At the cursor", Pane::Moment),
    ("Totals", Pane::Totals),
    ("Events", Pane::Events),
];

/// What one column of a chart shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub average: f64,
    pub peak: f64,
}

/// The answer to `ProcessesAt`.
pub struct Moment {
    pub range: TimeRange,
    pub exact: bool,
    pub processes: Vec<Process>,
}

impl From<ProcessesAt> for Moment {
    fn from(at: ProcessesAt) -> Self {
        Self {
            range: at.range,
            exact: at.exact,
            processes: processes::past(at),
        }
    }
}

pub struct Past {
    /// The time of the last update.
    pub now: i64,
    /// The start of everything that was recorded, if the agent has said so.
    pub oldest: Option<i64>,
    pub span: i64,
    /// The right edge. Nothing follows the clock.
    pub end: Option<i64>,
    /// Nothing is the right edge.
    pub cursor: Option<i64>,
    /// Position in `CHARTS` of the one that gets the most space.
    pub focus: usize,
    pub pane: Pane,
    /// Position in `GROUPS`.
    pub group: usize,
    /// Totals of only this program.
    pub app: Option<String>,

    pub series: Lookup<Vec<Series>>,
    pub events: Lookup<Vec<Event>>,
    pub moment: Lookup<Moment>,
    pub usage: Lookup<Vec<UsageTotal>>,
    pub moment_table: Table,
    pub usage_table: Table,
    pub events_table: Table,

    /// Where the timeline is on screen, set while drawing.
    pub plot: Rect,
    /// The column and the right edge where dragging began.
    drag: Option<(u16, i64)>,
}

impl Past {
    pub fn new() -> Self {
        Self {
            now: 0,
            oldest: None,
            span: HOUR,
            end: None,
            cursor: None,
            focus: 0,
            pane: Pane::Moment,
            group: 0,
            app: None,
            series: Lookup::default(),
            events: Lookup::default(),
            moment: Lookup::default(),
            usage: Lookup::default(),
            moment_table: Table::new::<Process>(CHARTS[0].sort.0),
            usage_table: Table::new::<UsageTotal>(CHARTS[0].sort.1),
            events_table: Table::new::<Event>("TIME"),
            plot: Rect::ZERO,
            drag: None,
        }
    }

    /// While the right edge follows the clock, it moves in steps of about a column. Otherwise
    /// every second would be a new question.
    fn step(&self) -> i64 {
        (self.span / 200).max(5_000)
    }

    pub fn range(&self) -> TimeRange {
        let step = self.step();
        let to = self
            .end
            .unwrap_or_else(|| (self.now.div_euclid(step) + 1) * step);
        TimeRange {
            from: to - self.span,
            to,
        }
    }

    /// The moment under the cursor.
    pub fn at(&self) -> i64 {
        self.cursor.unwrap_or_else(|| {
            let now = self.now - self.now.rem_euclid(self.step());
            self.end.map_or(now, |end| end - 1)
        })
    }

    pub fn table(&mut self) -> &mut Table {
        match self.pane {
            Pane::Moment => &mut self.moment_table,
            Pane::Totals => &mut self.usage_table,
            Pane::Events => &mut self.events_table,
        }
    }

    pub fn update_rows(&mut self) {
        let now = self.now;
        match self.pane {
            Pane::Moment => {
                let processes = self.moment.answer.as_ref();
                let processes = processes.map_or(&[][..], |moment| &moment.processes);
                self.moment_table.update(processes, now);
            }
            Pane::Totals => {
                let totals = self.usage.answer.as_deref().unwrap_or_default();
                self.usage_table.update(totals, now);
            }
            Pane::Events => {
                let events = self.events.answer.as_deref().unwrap_or_default();
                self.events_table.update(events, now);
            }
        }
    }

    /// Asks for what is on screen. Costs nothing when that has not changed.
    pub fn ask(&mut self, outbox: &mut Outbox) {
        if self.plot.width == 0 || self.now == 0 {
            return;
        }
        let range = self.range();
        let query = HistoryQuery {
            range,
            points: self.plot.width.into(),
            metrics: CHARTS.iter().map(|chart| chart.metric).collect(),
        };
        self.series.ask(Request::History { query }, outbox);
        let events = Request::Events {
            range,
            kinds: Vec::new(),
            limit: 500,
        };
        self.events.ask(events, outbox);
        match self.pane {
            Pane::Moment => {
                let time = self.at();
                self.moment.ask(Request::ProcessesAt { time }, outbox);
            }
            Pane::Totals => {
                let by = GROUPS[self.group].1;
                let app = self.app.clone();
                self.usage.ask(Request::Usage { range, by, app }, outbox);
            }
            Pane::Events => {}
        }
    }

    pub fn forget(&mut self) {
        self.series.forget();
        self.events.forget();
        self.moment.forget();
        self.usage.forget();
    }

    pub fn time_at(&self, column: u16) -> i64 {
        let range = self.range();
        let column = i64::from(column.saturating_sub(self.plot.x));
        // The middle of the column.
        range.from + (column * 2 + 1) * self.span / (i64::from(self.plot.width.max(1)) * 2)
    }

    /// The column of a moment, counted from the left edge of the timeline.
    pub fn column_of(&self, time: i64) -> Option<u16> {
        let range = self.range();
        if time < range.from || time >= range.to {
            return None;
        }
        Some(((time - range.from) * i64::from(self.plot.width) / self.span) as u16)
    }

    /// Shows `span` around a moment, which gets the cursor.
    pub fn go_to(&mut self, time: i64, span: i64) {
        self.span = span;
        self.cursor = Some(time);
        self.set_end(time + span / 2);
        self.keep_cursor();
    }

    pub fn back_to_now(&mut self) {
        self.end = None;
        self.cursor = None;
    }

    fn set_end(&mut self, end: i64) {
        // There is nothing to see before the first record, and it is easy to get lost there.
        let first = self.oldest.map_or(i64::MIN, |oldest| oldest + self.span);
        let end = end.max(first);
        // The right edge sticks to the clock.
        self.end = (end < self.now).then_some(end);
    }

    /// Moves the cursor by columns, and the timeline with it at the edges.
    pub fn step_cursor(&mut self, by: isize) {
        let width = self.plot.width.max(1);
        let range = self.range();
        let now = self.column_of(self.at()).unwrap_or(width - 1);
        let column = i64::from(now) + by as i64;
        let time = range.from + (column * 2 + 1) * self.span / (i64::from(width) * 2);
        if time >= self.now {
            self.back_to_now();
            return;
        }
        let time = time.max(self.oldest.unwrap_or(i64::MIN));
        self.cursor = Some(time);
        if time < range.from {
            self.set_end(range.to - (range.from - time) - self.span / 10);
        } else if time >= range.to {
            self.set_end(time + self.span / 10);
        }
    }

    /// Moves the timeline by tenths of what is visible.
    pub fn pan(&mut self, by: isize) {
        let to = self.range().to + self.span / 10 * by as i64;
        self.set_end(to);
        self.keep_cursor();
    }

    /// The cursor is never out of sight.
    fn keep_cursor(&mut self) {
        let range = self.range();
        if let Some(cursor) = &mut self.cursor {
            *cursor = (*cursor).clamp(range.from, range.to - 1);
        }
    }

    /// Shows less time with a positive number. The moment stays where it is on screen.
    pub fn zoom(&mut self, by: isize, around: Option<i64>) {
        let now = SPANS.iter().position(|(_, span)| *span >= self.span);
        let next = now.unwrap_or(SPANS.len() - 1).saturating_add_signed(-by);
        // The first one that shows everything is far enough.
        let recorded = self.oldest.map_or(i64::MAX, |oldest| self.now - oldest);
        let all = SPANS.iter().position(|(_, span)| *span >= recorded);
        let most = all.unwrap_or(SPANS.len() - 1).max(now.unwrap_or(0));
        self.set_span(SPANS[next.min(most)].1, around);
    }

    pub fn set_span(&mut self, span: i64, around: Option<i64>) {
        let range = self.range();
        let moment = around.or(self.cursor);
        if let Some(moment) = moment.map(|moment| moment.max(self.oldest.unwrap_or(i64::MIN))) {
            let part = (moment - range.from) as f64 / self.span as f64;
            let part = part.clamp(0.0, 1.0);
            self.span = span;
            self.set_end(moment + ((1.0 - part) * span as f64) as i64);
        } else {
            self.span = span;
            if let Some(end) = self.end {
                self.set_end(end);
            }
        }
        self.keep_cursor();
    }

    pub fn focus_on(&mut self, chart: usize) {
        self.focus = chart;
        let (process, total) = CHARTS[chart].sort;
        self.moment_table.sort_by_name(process);
        self.usage_table.sort_by_name(total);
    }

    /// The next chart that has data.
    pub fn next_chart(&mut self) {
        let next = (1..=CHARTS.len()).map(|by| (self.focus + by) % CHARTS.len());
        if let Some(chart) = next.into_iter().find(|chart| self.has_data(*chart)) {
            self.focus_on(chart);
        }
    }

    pub fn has_data(&self, chart: usize) -> bool {
        self.series
            .answer
            .iter()
            .flatten()
            .any(|series| series.metric == CHARTS[chart].metric && !series.points.is_empty())
    }

    /// Puts the cursor on the highest peak of the chart in focus.
    pub fn go_to_peak(&mut self) {
        let bars = self.bars(self.focus);
        let peaks = bars.iter().enumerate();
        let peaks = peaks.filter_map(|(column, bar)| Some((column, (*bar)?)));
        // Of equal peaks the busiest moment, and then the first one, where it began.
        let highest = peaks.rev().max_by(|(_, a), (_, b)| {
            let order = a.peak.total_cmp(&b.peak);
            order.then(a.average.total_cmp(&b.average))
        });
        let Some((column, _)) = highest else { return };
        // Points can be closer together than columns, so look for the exact one.
        let column = column as u16;
        let metric = CHARTS[self.focus].metric;
        let series = self.series.answer.iter().flatten();
        let exact = series
            .filter(|series| series.metric == metric)
            .flat_map(|series| &series.points)
            .filter(|point| self.column_of(point.time) == Some(column))
            .max_by(|a, b| a.peak.total_cmp(&b.peak))
            .map(|point| point.time);
        self.cursor = Some(exact.unwrap_or_else(|| self.time_at(self.plot.x + column)));
    }

    /// One entry per column of the timeline, with nothing where nothing was recorded.
    pub fn bars(&self, chart: usize) -> Vec<Option<Bar>> {
        let series = self.series.answer.as_deref().unwrap_or_default();
        let metric = CHARTS[chart].metric;
        bars(series, metric, self.range(), self.plot.width.into())
    }

    /// The most severe event in a column.
    pub fn event_in(&self, column: u16) -> Option<&Event> {
        let events = self.events.answer.iter().flatten();
        events
            .filter(|event| self.column_of(event.time) == Some(column))
            .max_by_key(|event| event.severity)
    }

    pub fn press(&mut self, column: u16) {
        self.cursor = Some(self.time_at(column).min(self.now));
        self.drag = Some((column, self.range().to));
    }

    pub fn drag_to(&mut self, column: u16) -> bool {
        let Some((start, end)) = self.drag else {
            return false;
        };
        let moved = i64::from(start) - i64::from(column);
        self.set_end(end + moved * self.span / i64::from(self.plot.width.max(1)));
        true
    }

    pub fn release(&mut self) {
        self.drag = None;
    }
}

/// All series of a metric as one row of columns.
pub fn bars(all: &[Series], metric: Metric, range: TimeRange, width: usize) -> Vec<Option<Bar>> {
    let mut bars = vec![None; width];
    for series in all.iter().filter(|series| series.metric == metric) {
        for (bar, own) in bars.iter_mut().zip(columns(series, range, width)) {
            *bar = match (*bar, own) {
                (Some(all), Some(own)) => Some(combine(metric, all, own)),
                (one, None) | (None, one) => one,
            };
        }
    }
    bars
}

/// Rates of several disks or interfaces add up. Of anything else, the highest counts.
fn combine(metric: Metric, a: Bar, b: Bar) -> Bar {
    use Metric::{DiskRead, DiskWrite, NetworkDown, NetworkUp};
    let add = matches!(metric, DiskRead | DiskWrite | NetworkDown | NetworkUp);
    let combine = |a: f64, b: f64| if add { a + b } else { a.max(b) };
    Bar {
        average: combine(a.average, b.average),
        peak: combine(a.peak, b.peak),
    }
}

/// Spreads the points of a series over the columns of a chart. The points can be closer together
/// than the columns, or much further apart.
fn columns(series: &Series, range: TimeRange, width: usize) -> Vec<Option<Bar>> {
    let points = &series.points;
    // The interval of a point is not part of it, so the smallest distance between two has to do.
    let interval = points
        .windows(2)
        .map(|pair| pair[1].time - pair[0].time)
        .filter(|distance| *distance > 0)
        .min()
        .unwrap_or(MINUTE);
    let span = range.to - range.from;
    let mut next = 0;
    let mut bars = Vec::with_capacity(width);
    for column in 0..width as i64 {
        let from = range.from + column * span / width as i64;
        let to = range.from + (column + 1) * span / width as i64;
        // Skip what ends before this column.
        while next < points.len() && points[next].time + interval <= from {
            next += 1;
        }
        let inside = points[next..].iter().take_while(|point| point.time < to);
        let (mut sum, mut count, mut peak) = (0.0, 0.0, f64::MIN);
        for point in inside {
            sum += point.average;
            count += 1.0;
            peak = peak.max(point.peak);
        }
        bars.push((count > 0.0).then_some(Bar {
            average: sum / count,
            peak,
        }));
    }
    bars
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketop_core::Point;

    fn series(metric: Metric, points: &[(i64, f64)]) -> Series {
        Series {
            metric,
            label: String::new(),
            points: points
                .iter()
                .map(|&(time, value)| Point {
                    time,
                    average: value,
                    peak: value * 2.0,
                })
                .collect(),
        }
    }

    fn past(now: i64) -> Past {
        Past {
            now,
            plot: Rect::new(10, 5, 100, 10),
            ..Past::new()
        }
    }

    fn averages(bars: &[Option<Bar>]) -> Vec<Option<f64>> {
        bars.iter().map(|bar| Some((*bar)?.average)).collect()
    }

    #[test]
    fn points_fill_the_columns_they_cover_and_gaps_stay_empty() {
        let range = TimeRange { from: 0, to: 100 };
        // One point every 20, with 40 to 60 missing.
        let coarse = series(
            Metric::CpuUsed,
            &[(0, 1.0), (20, 2.0), (60, 4.0), (80, 5.0)],
        );
        let bars = columns(&coarse, range, 10);
        let expected = [1.0, 1.0, 2.0, 2.0, 0.0, 0.0, 4.0, 4.0, 5.0, 5.0];
        let expected = expected.map(|value| (value > 0.0).then_some(value));
        assert_eq!(averages(&bars), expected);

        let fine: Vec<(i64, f64)> = (0..100).map(|time| (time, (time % 10) as f64)).collect();
        let bars = columns(&series(Metric::CpuUsed, &fine), range, 10);
        assert_eq!(averages(&bars), [Some(4.5); 10]);
        assert_eq!(bars[0].unwrap().peak, 18.0, "peaks are not averaged away");
        assert!(columns(&series(Metric::CpuUsed, &[]), range, 3) == [None; 3]);
    }

    #[test]
    fn nobody_gets_lost_before_the_first_record() {
        let now = 900 * DAY;
        let mut past = past(now);
        past.oldest = Some(now - 2 * DAY);
        // Out as far as it goes, and in again where nothing can be.
        past.zoom(-20, None);
        assert_eq!(past.span, 7 * DAY, "more would only add emptiness");
        past.set_span(365 * DAY, None);
        past.zoom(1, Some(now - 300 * DAY));
        past.zoom(1, Some(now - 80 * DAY));
        for _ in 0..4 {
            let far = past.range().from;
            past.zoom(1, Some(far));
        }
        assert!(past.range().from >= now - 2 * DAY - HOUR);
        for _ in 0..100 {
            past.pan(-9);
            past.step_cursor(-50);
        }
        assert_eq!(past.range().from, now - 2 * DAY);
        assert_eq!(past.at(), now - 2 * DAY);
        past.go_to(now - 500 * DAY, HOUR);
        assert_eq!(past.range().from, now - 2 * DAY);
        assert!(past.column_of(past.at()).is_some());
    }

    #[test]
    fn interfaces_add_up_and_sensors_do_not() {
        let mut past = past(DAY);
        let from = past.range().from;
        past.series.answer = Some(vec![
            series(Metric::NetworkDown, &[(from, 10.0)]),
            series(Metric::NetworkDown, &[(from, 5.0)]),
            series(Metric::Temperature, &[(from, 40.0)]),
            series(Metric::Temperature, &[(from, 70.0)]),
        ]);
        assert_eq!(past.bars(2)[0].unwrap().average, 15.0);
        assert_eq!(past.bars(7)[0].unwrap().average, 70.0);
        assert_eq!(past.bars(0)[0], None);
        past.next_chart();
        assert_eq!(past.focus, 2, "skips charts without data");
        assert_eq!(
            past.usage_table.columns[past.usage_table.sort].name, "DOWN",
            "the totals explain the chart"
        );
    }

    #[test]
    fn the_right_edge_follows_the_clock_in_steps() {
        let mut past = past(DAY);
        let range = past.range();
        past.now += 1_000;
        assert_eq!(past.range(), range);
        past.now += MINUTE;
        assert!(past.range().to > range.to);
    }

    #[test]
    fn zooming_keeps_the_cursor_where_it_is() {
        let mut past = past(400 * DAY);
        past.cursor = Some(past.time_at(60));
        let before = past.column_of(past.at()).unwrap();
        past.zoom(1, None);
        assert_eq!(past.span, 15 * MINUTE);
        assert!(past.column_of(past.at()).unwrap().abs_diff(before) <= 1);
        past.zoom(-1, None);
        assert!(past.column_of(past.at()).unwrap().abs_diff(before) <= 1);
        for _ in 0..20 {
            past.zoom(-1, None);
        }
        assert_eq!(past.span, 365 * DAY);
        for _ in 0..20 {
            past.zoom(1, None);
        }
        assert_eq!(past.span, 5 * MINUTE);
        assert!(past.column_of(past.at()).is_some());
    }

    #[test]
    fn the_cursor_moves_the_timeline_at_its_edges() {
        let mut past = past(DAY);
        past.step_cursor(-1);
        assert!(past.cursor.is_some() && past.end.is_none());
        past.step_cursor(-200);
        assert!(past.end.is_some());
        assert!(past.column_of(past.at()).is_some());
        past.step_cursor(10_000);
        assert_eq!((past.cursor, past.end), (None, None), "back at now");
        past.pan(-10);
        assert!(past.end.is_some());
        past.pan(10);
        assert_eq!(past.end, None);
    }

    #[test]
    fn dragging_moves_the_timeline_with_the_mouse() {
        let mut past = past(DAY);
        past.press(50);
        let moment = past.cursor;
        assert!(past.drag_to(70));
        assert_eq!(past.cursor, moment);
        let column = past.column_of(moment.unwrap()).unwrap() + past.plot.x;
        assert!(column.abs_diff(70) <= 1, "{column}");
        past.release();
        assert!(!past.drag_to(10));
    }

    #[test]
    fn finds_where_the_highest_peak_began() {
        let mut past = past(DAY);
        let from = past.range().from;
        let points: Vec<(i64, f64)> = (0..60)
            .map(|minute| {
                let busy = (20..25).contains(&minute);
                (from + minute * MINUTE, if busy { 90.0 } else { 5.0 })
            })
            .collect();
        past.series.answer = Some(vec![series(Metric::CpuUsed, &points)]);
        past.go_to_peak();
        let minutes = (past.at() - from) as f64 / MINUTE as f64;
        assert!((20.0..21.0).contains(&minutes), "{minutes}");
    }

    #[test]
    fn asks_only_when_the_question_changes() {
        let mut past = past(DAY);
        let mut outbox = Outbox::default();
        past.ask(&mut outbox);
        assert_eq!(outbox.asks.len(), 3, "series, events and the moment");
        past.ask(&mut outbox);
        assert_eq!(outbox.asks.len(), 3);
        past.pane = Pane::Totals;
        past.ask(&mut outbox);
        assert_eq!(outbox.asks.len(), 4);
        past.plot = Rect::ZERO;
        past.forget();
        past.ask(&mut outbox);
        assert_eq!(outbox.asks.len(), 4, "not before the width is known");
    }
}
