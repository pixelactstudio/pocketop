//! A close look at one process.

use std::collections::VecDeque;

use pocketop_core::PortProtocol;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span, Text};

use super::graph::draw_bar;
use super::table::draw_scrollbar;
use super::{draw_panel, draw_split, panel, wrap};
use crate::app::{App, Details, Trend};
use crate::table::Entry;
use crate::{entries, format, theme};

/// Width of the names of the facts.
const LABEL: usize = 14;

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let Some(details) = &mut app.details else {
        return;
    };
    let process = &details.process;
    let running = (app.snapshot.time / 1000).saturating_sub_unsigned(process.started);
    let state = match details.alive {
        Some(true) => format!(
            " ● running for {} ",
            format::duration(running.max(0) as u64)
        )
        .fg(theme::GOOD),
        Some(false) => " ✖ has ended ".fg(theme::BAD),
        None => " looking for it… ".fg(theme::DIM),
    };
    let block = panel(format!("{}  PID {}", process.name, process.pid))
        .title(Line::from(state).right_aligned());
    let inner = draw_panel(frame, area, block);

    let with_past = inner.height >= 24 && details.past.iter().any(Option::is_some);
    let graphs = if inner.height >= 14 { 5 } else { 1 };
    let gap = u16::from(inner.height >= 14);
    let [live, past, below] = Layout::vertical([
        Constraint::Length(graphs + gap),
        Constraint::Length(if with_past { graphs + gap } else { 0 }),
        Constraint::Min(0),
    ])
    .areas(inner);
    let halves = |area: Rect| -> [Rect; 2] {
        let area = Rect {
            height: area.height.saturating_sub(gap),
            ..area
        };
        let halves = [Constraint::Fill(1), Constraint::Fill(1)];
        Layout::horizontal(halves).spacing(3).areas(area)
    };
    let load = |value: f64| theme::load(value / 100.0);
    // Below this, a graph stays low. One percent of a core is not much.
    const BUSY: f64 = 10.0;
    let calm = |_: f64| theme::DOWN;
    let percent = |value: f64| format!("{value:.0}%");
    let bytes = |value: f64| format::bytes(value as u64);

    let nothing = Trend::default();
    let trend = app.trends.get(&process.key()).unwrap_or(&nothing);
    let [cpu, memory] = halves(live);
    // One column per reading, with the newest on the right.
    let newest = |values: &VecDeque<f64>, width: u16| -> Vec<Option<f64>> {
        let empty = usize::from(width).saturating_sub(values.len());
        let shown = values
            .iter()
            .skip(values.len().saturating_sub(width.into()));
        let empty = std::iter::repeat_n(None, empty);
        empty.chain(shown.map(|value| Some(*value))).collect()
    };
    let now = vec![
        "CPU ".fg(theme::DIM),
        format!("{:.1}%", process.cpu).fg(theme::TEXT).bold(),
    ];
    draw_trend(
        frame,
        cpu,
        now,
        &newest(&trend.cpu, cpu.width),
        BUSY,
        percent,
        load,
    );
    let now = vec![
        "Memory ".fg(theme::DIM),
        format::bytes(process.memory).fg(theme::TEXT).bold(),
    ];
    let values = newest(&trend.memory, memory.width);
    draw_trend(frame, memory, now, &values, 1.0, bytes, calm);
    if with_past {
        let [cpu, memory] = halves(past);
        let range = details.past_range();
        let length = match (range.to - range.from) / 1000 {
            86_400.. => "last 24 hours".to_owned(),
            seconds => format!("last {}", format::duration(seconds.max(0) as u64)),
        };
        // Stretched to the full width.
        let all = |width: u16, value: fn((f64, f64)) -> f64| -> Vec<Option<f64>> {
            let step = |column| usize::from(column) * details.past.len() / usize::from(width);
            (0..width)
                .map(|column| details.past[step(column)].map(value))
                .collect()
        };
        for (area, name, value) in [
            (cpu, "CPU", (|(cpu, _)| cpu) as fn((f64, f64)) -> f64),
            (memory, "Memory", |(_, memory)| memory),
        ] {
            let title = vec![format!("{name}, {length}").fg(theme::DIM)];
            let values = all(area.width, value);
            if name == "CPU" {
                draw_trend(frame, area, title, &values, BUSY, percent, load);
            } else {
                draw_trend(frame, area, title, &values, 1.0, bytes, calm);
            }
        }
    }

    // Facts and lists next to each other, or below each other. They scroll together.
    let columns = if below.width >= 100 {
        let halves = [Constraint::Fill(1), Constraint::Fill(1)];
        let [left, right] = Layout::horizontal(halves).spacing(3).areas(below);
        vec![
            (left, facts(details, left.width)),
            (right, lists(details, right.width)),
        ]
    } else {
        let mut lines = facts(details, below.width);
        lines.push(Line::default());
        lines.extend(lists(details, below.width));
        vec![(below, lines)]
    };
    let height = usize::from(below.height);
    let longest = columns.iter().map(|(_, lines)| lines.len()).max();
    let longest = longest.unwrap_or(0);
    details.offset = details.offset.min(longest.saturating_sub(height));
    for (place, lines) in columns {
        let offset = details.offset.min(lines.len().saturating_sub(height));
        let visible: Vec<Line> = lines.into_iter().skip(offset).take(height).collect();
        frame.render_widget(Text::from(visible), place);
    }
    draw_scrollbar(frame, below, details.offset, longest);
}

/// One value per column.
fn draw_trend(
    frame: &mut Frame,
    area: Rect,
    title: Vec<Span>,
    values: &[Option<f64>],
    least: f64,
    show: impl Fn(f64) -> String,
    color: impl Fn(f64) -> Color,
) {
    let [text, graph] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let peak = values.iter().flatten().copied().fold(0.0, f64::max);
    let right = Line::from(format!("peak {}", show(peak))).fg(theme::DIM);
    draw_split(frame, text, title.into(), right);
    // Some space above, or a steady value looks like a full one.
    let scale = peak.max(least) * 1.25;
    for (column, value) in values.iter().enumerate() {
        if let Some(value) = value {
            draw_bar(frame, graph, column as u16, value / scale, color(*value));
        }
    }
}

fn facts(details: &Details, width: u16) -> Vec<Line<'static>> {
    let process = &details.process;
    let more = details.more.as_deref();
    let mut lines = Vec::new();
    let mut fact = |name: &str, text: Option<String>| {
        let Some(text) = text.filter(|text| !text.is_empty()) else {
            return;
        };
        for (index, part) in wrap(&text, usize::from(width).saturating_sub(LABEL))
            .into_iter()
            .enumerate()
        {
            let label = if index == 0 { name } else { "" };
            lines.push(Line::from(vec![
                format!("{label:<LABEL$}").fg(theme::DIM),
                part.fg(theme::TEXT),
            ]));
        }
    };
    let command = more.map(|more| more.command.clone());
    let command = command.filter(|command| !command.is_empty());
    fact("Command", command.or_else(|| Some(process.command.clone())));
    fact("Program", more.and_then(|more| more.program.clone()));
    fact("Directory", more.and_then(|more| more.directory.clone()));
    fact("User", Some(process.user.clone()));
    fact("Service", process.service.clone());
    fact("Container", process.container.clone());
    fact("Control group", more.and_then(|more| more.group.clone()));
    let started = i64::try_from(process.started).unwrap_or(0) * 1000;
    fact("Started", (started > 0).then(|| format::moment(started)));
    let parents = more.map(|more| {
        let parents = more.parents.iter().rev();
        let parents: Vec<String> = parents.map(|(pid, name)| format!("{name} {pid}")).collect();
        parents.join(" › ")
    });
    fact("Started by", parents);
    fact(
        "Threads",
        more.and_then(|more| Some(more.threads?.to_string())),
    );
    let disk = format!(
        "read {}, write {}",
        format::rate(process.read_rate),
        format::rate(process.write_rate)
    );
    fact("Disk", Some(disk));
    if let (Some(down), Some(up)) = (process.down_rate, process.up_rate) {
        fact(
            "Network",
            Some(format!("↓ {}, ↑ {}", format::rate(down), format::rate(up))),
        );
    }
    lines
}

fn lists(details: &Details, width: u16) -> Vec<Line<'static>> {
    let Some(more) = &details.more else {
        let text = match details.alive {
            Some(false) => "Open files and connections are only known while it runs",
            _ => "Looking closer…",
        };
        return vec![Line::from(text).fg(theme::DIM)];
    };
    let mut lines = Vec::new();
    // `more` is how many there are that are not in the list.
    let mut section = |name: &str, entries: Option<Vec<Line<'static>>>, more: usize| {
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        let count = entries.as_ref().map_or(0, Vec::len) + more;
        lines.push(Line::from(vec![
            Span::from(name.to_owned()).fg(theme::ACCENT).bold(),
            format!(" {count}").fg(theme::DIM),
        ]));
        match entries {
            None => lines.push(Line::from("not permitted for this user").fg(theme::WARN)),
            Some(entries) if entries.is_empty() => lines.push(Line::from("none").fg(theme::DIM)),
            Some(entries) => {
                lines.extend(entries);
                if more > 0 {
                    lines.push(Line::from(format!("and {more} more")).fg(theme::DIM));
                }
            }
        }
    };
    let protocol =
        |protocol: PortProtocol| format!("{} ", entries::protocol(protocol)).fg(theme::DIM);
    let ports = more.ports.iter().map(|port| {
        Line::from(vec![
            protocol(port.protocol),
            format!("{} ", port.port).fg(theme::TEXT).bold(),
            format!("on {}", port.address).fg(theme::DIM),
        ])
    });
    section("Listening ports", Some(ports.collect()), 0);
    let connections = more.connections.iter().map(|connection| {
        Line::from(vec![
            protocol(connection.protocol),
            format!("{} → {} ", connection.local, connection.remote).fg(theme::TEXT),
            connection.state.to_lowercase().fg(theme::DIM),
        ])
    });
    let hidden = (more.connection_count as usize).saturating_sub(more.connections.len());
    section("Connections", Some(connections.collect()), hidden);
    let files = more.files.as_ref().map(|files| {
        let files = files.iter().flat_map(|file| wrap(file, width.into()));
        files.map(|file| Line::from(file).fg(theme::TEXT)).collect()
    });
    let shown = more.files.as_ref().map_or(0, Vec::len);
    let hidden = more.file_count.unwrap_or(0) as usize;
    section("Open files", files, hidden.saturating_sub(shown));
    lines
}
