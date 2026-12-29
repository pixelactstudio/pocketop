//! The timeline, and below it what explains it.

use pocketop_core::{GroupBy, Severity};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use super::graph::{draw_bar, draw_dots};
use super::table::{Look, draw_in, filter, mark};
use super::{Targets, border_of, draw_agent_needed, draw_choices, draw_panel, draw_split, panel};
use crate::app::{Action, App};
use crate::past::{CHARTS, Chart, GROUPS, PANES, Pane, Past, SPANS, Unit};
use crate::{format, theme};

/// Names and values to the left of the charts, below each other or, from `WIDE` on, side by side.
const GUTTER: u16 = 13;
const WIDE_GUTTER: u16 = 23;
const WIDE: u16 = 100;
const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

pub fn draw(frame: &mut Frame, app: &mut App, targets: &mut Targets, area: Rect) {
    if !app.has_agent() {
        app.past.plot = Rect::ZERO;
        let what = "History needs the agent";
        draw_agent_needed(frame, app, area, what, "History");
        return;
    }
    // Two lines per chart at least, and room for a table below if there is any.
    let charts = (0..CHARTS.len()).filter(|chart| app.past.has_data(*chart));
    let charts: Vec<usize> = charts.collect();
    let wanted = charts.len().max(4) as u16 * 3 + 4;
    let table = if area.height < 12 {
        0
    } else {
        (area.height - wanted.min(area.height)).clamp(area.height * 2 / 5, area.height * 3 / 5)
    };
    let [timeline, below] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(table)]).areas(area);
    draw_timeline(frame, &mut app.past, targets, timeline, &charts);
    if table > 0 {
        draw_pane(frame, app, targets, below);
    }
}

fn draw_timeline(
    frame: &mut Frame,
    past: &mut Past,
    targets: &mut Targets,
    area: Rect,
    charts: &[usize],
) {
    let inner = draw_panel(frame, area, panel("History"));
    let border = border_of(area);
    let width: u16 = SPANS.iter().map(|(name, _)| name.len() as u16 + 2).sum();
    let place = Rect {
        x: border.right().saturating_sub(width + 2),
        width,
        ..border
    };
    if area.width > width + 14 {
        let spans = SPANS.iter().enumerate().map(|(index, (name, span))| {
            (
                (*name).to_owned(),
                (*span == past.span).into(),
                Action::Span(index),
            )
        });
        draw_choices(frame, targets, place, spans);
    }
    let range = past.range();
    let dates = Span::from(format!(" {} ", between(range.from, range.to))).fg(theme::TEXT);
    let left = Rect {
        x: border.x + 10,
        width: place.x.saturating_sub(border.x + 11),
        ..border
    };
    if usize::from(left.width) >= dates.width() {
        frame.render_widget(dates, left);
    }

    let gutter = match inner.width {
        WIDE.. => WIDE_GUTTER,
        _ => GUTTER,
    };
    let [_, right] =
        Layout::horizontal([Constraint::Length(gutter), Constraint::Min(0)]).areas(inner);
    // The marks for events and the labels for the time come below the charts.
    past.plot = Rect {
        height: inner.height.saturating_sub(1),
        ..right
    };
    if past.plot.is_empty() {
        return;
    }
    let rows = past.plot.height.saturating_sub(1);
    if let Some(problem) = &past.series.problem {
        let line = Line::from(problem.clone()).fg(theme::WARN);
        frame.render_widget(line, past.plot);
    } else if charts.is_empty() {
        let text = if past.series.answer.is_none() {
            "Reading history…"
        } else {
            "Nothing was recorded in this time"
        };
        frame.render_widget(Line::from(text).fg(theme::DIM), past.plot);
    }

    let cursor = past.column_of(past.at());
    let mut y = inner.y;
    for (chart, height) in share(charts, past.focus, rows) {
        let place = Rect { y, height, ..inner };
        draw_chart(frame, past, targets, place, chart, cursor);
        y += height;
    }

    let marks = Rect {
        y: past.plot.bottom() - 1,
        height: 1,
        ..past.plot
    };
    let mut events = 0;
    for column in 0..marks.width {
        if let Some(event) = past.event_in(column) {
            events += 1;
            let (symbol, color) = mark(event.severity);
            let symbol = if event.severity == Severity::Info {
                "•"
            } else {
                symbol
            };
            let place = Rect {
                x: marks.x + column,
                width: 1,
                ..marks
            };
            frame.render_widget(Span::from(symbol).fg(color), place);
        }
    }
    if events > 0 {
        let place = Rect {
            x: inner.x,
            width: gutter,
            ..marks
        };
        frame.render_widget("Events".fg(theme::DIM), place);
        targets.push((place, Action::Pane(2)));
    }
    if let Some(column) = cursor {
        for row in past.plot.y..past.plot.bottom() {
            let cell = &mut frame.buffer_mut()[(past.plot.x + column, row)];
            if cell.symbol() == " "
                || cell
                    .symbol()
                    .starts_with(|dot| ('\u{2800}'..'\u{2900}').contains(&dot))
            {
                cell.set_symbol("│");
            }
            theme::flatten(cell);
            // Not a color that a chart has.
            cell.set_fg(theme::TEXT);
        }
    }
    let axis = Rect {
        y: past.plot.bottom(),
        height: 1,
        ..past.plot
    };
    draw_axis(frame, past, axis, cursor);
}

/// Heights for as many charts as fit, always with the one in focus, which gets more.
fn share(charts: &[usize], focus: usize, rows: u16) -> Vec<(usize, u16)> {
    let fit = charts.len().min(usize::from(rows / 2));
    if fit == 0 {
        return Vec::new();
    }
    let place = charts.iter().position(|chart| *chart == focus).unwrap_or(0);
    let first = (place + 1).saturating_sub(fit);
    let mut shown: Vec<(usize, u16)> = charts[first..first + fit]
        .iter()
        .map(|chart| (*chart, 2))
        .collect();
    let mut spare = rows - fit as u16 * 2;
    let extra = spare.min(3);
    shown[place.saturating_sub(first)].1 += extra;
    spare -= extra;
    for index in (0..fit).cycle().take(spare.into()) {
        shown[index].1 += 1;
    }
    shown
}

fn draw_chart(
    frame: &mut Frame,
    past: &Past,
    targets: &mut Targets,
    area: Rect,
    index: usize,
    cursor: Option<u16>,
) {
    let chart = &CHARTS[index];
    let bars = past.bars(index);
    let top = bars
        .iter()
        .flatten()
        .map(|bar| bar.peak)
        .fold(0.0, f64::max);
    // A little space above, so a chart does not touch the one over it.
    let scale = match chart.unit {
        Unit::Percent => 104.0,
        Unit::Celsius => top.max(100.0) * 1.04,
        // A trickle is not a flood, even if nothing else happened.
        Unit::Rate => top.max(1e6) * 1.04,
    };
    let plot = Rect {
        x: past.plot.x,
        width: past.plot.width,
        ..area
    };
    let is_focus = index == past.focus;
    // A rate has no limit that it could be close to.
    let color = |value: f64| match chart.unit {
        Unit::Rate if is_focus => chart.color,
        Unit::Rate => theme::faded(chart.color),
        // The table below explains the chart in focus, so the others step back.
        _ if is_focus => theme::status(chart.color, value / 100.0),
        _ => theme::faded(theme::status(chart.color, value / 100.0)),
    };
    for (column, bar) in bars.iter().enumerate() {
        let Some(bar) = bar else { continue };
        let column = column as u16;
        let ratio = (bar.average / scale).max(0.001);
        draw_bar(frame, plot, column, ratio, color(bar.average));
        if bar.peak > bar.average {
            draw_dots(
                frame,
                plot,
                column,
                bar.peak / scale,
                theme::faded(color(bar.peak)),
            );
        }
    }

    let gutter = Rect {
        width: (plot.x - area.x).saturating_sub(1),
        ..area
    };
    targets.push((gutter, Action::Chart(index)));
    let name = if is_focus {
        chart.name.fg(theme::ACCENT).bold()
    } else {
        chart.name.fg(theme::DIM)
    };
    let here = cursor.and_then(|column| *bars.get(usize::from(column))?);
    let value = match here {
        Some(bar) => show(chart, bar.average).fg(color(bar.average)),
        None => "no data".fg(theme::BORDER),
    };
    let max = format!("max {}", show(chart, top)).fg(theme::DIM);
    if area.width >= WIDE {
        // The name and its numbers read as one, and the free line below keeps the charts apart.
        let mut lines = gutter.rows();
        let (Some(first), Some(second)) = (lines.next(), lines.next()) else {
            return;
        };
        draw_split(frame, first, name.into(), value.into());
        draw_split(frame, second, Line::default(), max.into());
        return;
    }
    for (line, text) in gutter.rows().zip([name, value, max]) {
        frame.render_widget(text, line);
    }
}

fn show(chart: &Chart, value: f64) -> String {
    match chart.unit {
        Unit::Percent => format!("{value:.0}%"),
        Unit::Celsius => format!("{value:.0}°C"),
        Unit::Rate => format::rate(value),
    }
}

/// `Dec 22 14:05 – 15:05`, or with both dates when they differ.
fn between(from: i64, to: i64) -> String {
    let (first, last) = (format::day(from), format::day(to));
    if to - from >= 60 * DAY {
        let (first, last) = (format::Local::new(from), format::Local::new(to));
        return format!(
            "{} {} – {} {}",
            format::day(from),
            first.year,
            format::day(to),
            last.year
        );
    }
    if first == last {
        format!("{first} {} – {}", format::clock(from), format::clock(to))
    } else if to - from >= 7 * DAY {
        format!("{first} – {last}")
    } else {
        format!(
            "{first} {} – {last} {}",
            format::clock(from),
            format::clock(to)
        )
    }
}

fn draw_axis(frame: &mut Frame, past: &Past, area: Rect, cursor: Option<u16>) {
    const STEPS: [i64; 17] = [
        MINUTE,
        2 * MINUTE,
        5 * MINUTE,
        10 * MINUTE,
        15 * MINUTE,
        30 * MINUTE,
        60 * MINUTE,
        120 * MINUTE,
        180 * MINUTE,
        360 * MINUTE,
        720 * MINUTE,
        DAY,
        2 * DAY,
        7 * DAY,
        14 * DAY,
        30 * DAY,
        60 * DAY,
    ];
    let range = past.range();
    let labels = i64::from(area.width / 11).max(1);
    let step = STEPS
        .into_iter()
        .find(|step| past.span / step <= labels)
        .unwrap_or(120 * DAY);
    // Steps start at local midnight.
    let ahead = format::utc_offset(range.from / 1000) * 1000;
    let mut time = (range.from + ahead).div_euclid(step) * step - ahead;
    // The label at the cursor is more important than the others.
    let own = cursor.map(|column| {
        let time = past.at();
        let text = if past.span < DAY {
            format::moment(time)[7..].to_owned()
        } else {
            format::moment(time)[..12].to_owned()
        };
        let width = text.len() as u16;
        let start = column
            .saturating_sub(width / 2)
            .min(area.width.saturating_sub(width));
        (start, width, text)
    });
    let mut free = 0;
    while time < range.to {
        if let Some(column) = past.column_of(time) {
            let midnight = (time + ahead).rem_euclid(DAY) == 0;
            let text = if step >= DAY || midnight {
                format::day(time)
            } else {
                format::clock(time)
            };
            let end = column + text.len() as u16;
            let clear = own
                .as_ref()
                .is_none_or(|(start, width, _)| end < *start || column > start + width);
            if column >= free && end <= area.width && clear {
                let place = Rect {
                    x: area.x + column,
                    width: text.len() as u16,
                    ..area
                };
                frame.render_widget(text.fg(theme::DIM), place);
                free = end + 2;
            }
        }
        time += step;
    }
    if let Some((start, width, text)) = own {
        let place = Rect {
            x: area.x + start,
            width: width.min(area.width),
            ..area
        };
        frame.render_widget(text.fg(theme::ACCENT).bold(), place);
    }
}

fn draw_pane(frame: &mut Frame, app: &mut App, targets: &mut Targets, area: Rect) {
    let filtering = app.filtering;
    let past = &mut app.past;
    let mut block = panel("");
    if let Some(filter) = filter(past.table(), filtering) {
        block = block.title_bottom(filter);
    }
    let look = |empty| Look {
        now: past.now,
        filtering,
        empty,
        focus: None,
    };
    let mut note = Vec::new();
    match past.pane {
        Pane::Moment => {
            let look = look(problem(
                &past.moment.problem,
                "Nothing was recorded at this moment",
            ));
            let answer = past.moment.answer.as_ref();
            // How long they had been running then, not now.
            let now = answer.map_or(past.now, |moment| moment.range.to);
            let look = Look { now, ..look };
            let items = answer.map_or(&[][..], |moment| &moment.processes);
            if let Some(moment) = answer {
                let (from, to) = (moment.range.from, moment.range.to);
                let seconds = (to - from) / 1000;
                note.push(format!("{} ", format::moment(from)).fg(theme::TEXT));
                let detail = if moment.exact {
                    format!("over {}", length(seconds))
                } else {
                    format!("average over {}", length(seconds))
                };
                note.push(detail.fg(theme::DIM));
            }
            draw_in(
                frame,
                targets,
                area,
                block,
                &mut past.moment_table,
                items,
                look,
            );
        }
        Pane::Totals => {
            let empty = if past.usage.is_waiting() {
                "Adding up…"
            } else if GROUPS[past.group].1 == GroupBy::Remote {
                "No network use was recorded. A click on `agent` below shows if it needs more rights"
            } else {
                "Nothing was recorded in this time"
            };
            let look = look(problem(&past.usage.problem, empty));
            let items = past.usage.answer.as_deref().unwrap_or_default();
            draw_in(
                frame,
                targets,
                area,
                block,
                &mut past.usage_table,
                items,
                look,
            );
        }
        Pane::Events => {
            let look = look(problem(
                &past.events.problem,
                "Nothing happened in this time",
            ));
            let items = past.events.answer.as_deref().unwrap_or_default();
            draw_in(
                frame,
                targets,
                area,
                block,
                &mut past.events_table,
                items,
                look,
            );
        }
    }

    let border = border_of(area);
    let events = past.events.answer.as_ref().map_or(0, Vec::len);
    let panes = PANES.iter().enumerate().map(|(index, (name, pane))| {
        let name = match pane {
            Pane::Events => format!("{name} {events}"),
            _ => (*name).to_owned(),
        };
        (name, (*pane == past.pane).into(), Action::Pane(index))
    });
    let used = draw_choices(frame, targets, border, panes);
    let rest = Rect {
        x: border.x + used + 1,
        width: border.width.saturating_sub(used + 1),
        ..border
    };
    if past.pane == Pane::Totals {
        let width: u16 = GROUPS.iter().map(|(name, _)| name.len() as u16 + 2).sum();
        // On a narrow screen only the current one, and a click goes to the next.
        let all = width <= rest.width && past.app.is_none();
        let label = |name: &str| match &past.app {
            Some(app) => format!("{app}: {}", name.to_lowercase()),
            None => name.to_lowercase(),
        };
        let groups = GROUPS
            .iter()
            .enumerate()
            .filter(|(index, _)| all || *index == past.group)
            .map(|(index, (name, _))| {
                let action = if all {
                    Action::Group(index)
                } else {
                    Action::NextGroup
                };
                (label(name), (index == past.group).into(), action)
            });
        let width = if all {
            width
        } else {
            Span::raw(label(GROUPS[past.group].0)).width() as u16 + 2
        };
        let place = Rect {
            x: rest.right().saturating_sub(width),
            ..rest
        };
        draw_choices(frame, targets, place, groups);
    } else if past.moment.is_waiting() && past.pane == Pane::Moment && note.is_empty() {
        note.push("reading…".fg(theme::DIM));
    }
    if !note.is_empty() {
        note.insert(0, " ".into());
        note.push(" ".into());
        let line = Line::from(note);
        if line.width() <= rest.width.into() {
            draw_split(frame, rest, Line::default(), line);
        }
    }
}

fn problem<'a>(problem: &'a Option<String>, otherwise: &'a str) -> &'a str {
    problem.as_deref().unwrap_or(otherwise)
}

fn length(seconds: i64) -> String {
    if seconds < 120 {
        format!("{seconds} s")
    } else {
        format!("{} min", seconds / 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charts_share_the_space_and_the_one_in_focus_is_always_there() {
        assert_eq!(share(&[0, 1, 2], 0, 6), [(0, 2), (1, 2), (2, 2)]);
        assert_eq!(share(&[0, 1, 2], 1, 11), [(0, 3), (1, 6), (2, 2)]);
        assert_eq!(share(&[0, 1, 2, 5], 5, 4), [(2, 2), (5, 2)]);
        assert_eq!(share(&[0, 1], 7, 5), [(0, 3), (1, 2)], "no data for it");
        assert!(share(&[0], 0, 1).is_empty() && share(&[], 0, 9).is_empty());
    }
}
