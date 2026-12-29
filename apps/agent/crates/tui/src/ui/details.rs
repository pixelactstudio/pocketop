//! A close look at one process: what it uses in four boxes, and below them what is known about it.

use pocketop_core::{PortProtocol, Process};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders};

use super::graph::{draw_bar, draw_dots};
use super::table::draw_scrollbar;
use super::{Targets, draw_panel, draw_split, percent, section, wrap};
use crate::app::{Action, App, Details, Use};
use crate::table::Entry;
use crate::{entries, format, theme};

/// Width of the names of the facts.
const LABEL: usize = 14;
/// From this width on, the four boxes are next to each other, and then the texts as well.
const WIDE: u16 = 140;
const WIDEST: u16 = 200;
/// Lines of a box from which on it also has the last day.
const WITH_PAST: u16 = 13;
/// Lines of a box from which on more does not help.
const TALLEST: u16 = 32;
/// Lines of the boxes of what does not happen.
const QUIET: u16 = 4;

/// Something that a process uses.
struct Card {
    name: &'static str,
    color: Color,
    now: String,
    /// What the number means, where there is room for it.
    note: String,
    /// Position in `Use`.
    index: usize,
    /// Below this, a graph stays low, because it would make a mountain out of nothing.
    least: f64,
    show: fn(f64) -> String,
    /// Said instead of the graph.
    unknown: Option<&'static str>,
}

pub fn draw(frame: &mut Frame, app: &mut App, targets: &mut Targets, area: Rect) {
    let Some(mut details) = app.details.take() else {
        return;
    };
    draw_all(frame, app, &mut details, targets, area);
    app.details = Some(details);
}

fn draw_all(
    frame: &mut Frame,
    app: &App,
    details: &mut Details,
    targets: &mut Targets,
    area: Rect,
) {
    let [title, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    draw_title(frame, app, details, title);

    let cards = cards(app, &details.process);
    let live: Vec<Option<Use>> = match app.trends.get(&details.process.key()) {
        Some(trend) => trend.newest(area.width.into()).collect(),
        None => Vec::new(),
    };
    // Most processes read and send nothing, and then the boxes for it need no room.
    let is_quiet = {
        let mut all = live.iter().chain(&details.past).flatten();
        all.all(|[_, _, disk, network]| disk + network < 1.0)
    };
    let columns = if area.width >= WIDE && !is_quiet {
        4
    } else {
        2
    };
    // Without room for two rows, disk and network are among the facts.
    let shown = if columns == 4 || body.height >= 28 {
        4
    } else {
        2
    };

    let texts = match area.width {
        WIDEST.. => 4,
        100.. => 2,
        _ => 1,
    };
    let width = (area.width / texts).saturating_sub(4);
    let texts = texts_in(app, details, texts, width, shown < cards.len());
    let longest = texts.iter().map(|(_, lines)| lines.len()).max();
    let rows = shown as u16 / columns;
    // The text gets what it needs, and the graphs all others, so little stays empty.
    let below = (longest.unwrap_or(0) as u16 + 2).clamp(5, (body.height / 2).max(5));
    let above = body
        .height
        .saturating_sub(below)
        .min(rows * TALLEST)
        .max(rows * QUIET)
        .min(body.height);
    let heights = match rows {
        2 if is_quiet => vec![(above - QUIET).min(TALLEST), QUIET],
        2 => vec![above.div_ceil(2), above / 2],
        _ => vec![above],
    };
    let mut y = body.y;
    for (cards, height) in cards[..shown].chunks(columns.into()).zip(heights) {
        let line = Rect { y, height, ..body };
        let places = Layout::horizontal(vec![Constraint::Fill(1); cards.len()]).split(line);
        for (card, place) in cards.iter().zip(places.iter()) {
            draw_card(frame, card, details, &live, targets, *place);
        }
        y += height;
    }

    let below = Rect {
        y,
        height: body.bottom().saturating_sub(y),
        ..body
    };
    // They scroll together.
    let height = usize::from(below.height).saturating_sub(2);
    let most = longest.unwrap_or(0).saturating_sub(height);
    details.offset = details.offset.min(most);
    let places = Layout::horizontal(vec![Constraint::Fill(1); texts.len()]).split(below);
    for ((title, lines), place) in texts.into_iter().zip(places.iter()) {
        let inner = draw_panel(frame, *place, section(title, theme::ACCENT));
        let total = lines.len();
        let offset = details.offset.min(total.saturating_sub(height));
        let visible: Vec<Line> = lines.into_iter().skip(offset).take(height).collect();
        frame.render_widget(Text::from(visible), inner);
        draw_scrollbar(frame, inner, offset, total);
    }
}

fn draw_title(frame: &mut Frame, app: &App, details: &Details, area: Rect) {
    let process = &details.process;
    let running = (app.snapshot.time / 1000).saturating_sub_unsigned(process.started);
    let state = match details.alive {
        Some(true) => {
            let running = format::duration(running.max(0) as u64);
            Line::from(vec![
                "● ".fg(theme::GOOD),
                format!("running for {running} ").fg(theme::TEXT),
            ])
        }
        Some(false) => "✖ has ended ".fg(theme::BAD).bold().into(),
        None => "looking for it… ".fg(theme::DIM).into(),
    };
    let mut name = Line::from(vec![
        format!(" {} ", process.name).fg(theme::ACCENT).bold(),
        format!(" PID {}", process.pid).fg(theme::TEXT),
    ]);
    if !process.user.is_empty() {
        name.push_span(format!("  user {}", process.user).fg(theme::DIM));
    }
    match (&process.container, &process.service) {
        (Some(container), _) => {
            name.push_span(format!("  container {container}").fg(theme::DIM));
        }
        (_, Some(service)) => name.push_span(format!("  service {service}").fg(theme::DIM)),
        _ => {}
    }
    draw_split(frame, area, name, state);
}

fn cards(app: &App, process: &Process) -> [Card; 4] {
    let memory = app.snapshot.memory.as_ref();
    let share = memory.map(|memory| percent(process.memory, memory.total));
    let network = process.down_rate.zip(process.up_rate);
    let unknown = match network {
        Some(_) => None,
        None if app.has_agent() => Some("Not measured. A click on `agent` below says why"),
        None => Some("Needs the agent"),
    };
    let rate = |value: f64| match value {
        ..1.0 => "nothing".to_owned(),
        _ => format::rate(value),
    };
    [
        Card {
            name: "CPU",
            color: theme::CPU,
            now: format!("{:.1}%", process.cpu),
            note: "of one core".into(),
            index: 0,
            least: 10.0,
            show: |value| format!("{value:.0}%"),
            unknown: None,
        },
        Card {
            name: "Memory",
            color: theme::MEMORY,
            now: format::bytes(process.memory),
            note: share.map_or(String::new(), |share| format!("{share:.1}% of all")),
            index: 1,
            least: 1.0,
            show: |value| format::bytes(value as u64),
            unknown: None,
        },
        Card {
            name: "Disk",
            color: theme::DISK,
            now: rate(process.read_rate + process.write_rate),
            note: format!(
                "read {}, write {}",
                rate(process.read_rate),
                rate(process.write_rate)
            ),
            index: 2,
            least: 100.0 * 1024.0,
            show: format::rate,
            unknown: None,
        },
        Card {
            name: "Network",
            color: theme::DOWN,
            now: network.map_or("unknown".into(), |(down, up)| rate(down + up)),
            note: network.map_or(String::new(), |(down, up)| {
                format!("↓ {}, ↑ {}", rate(down), rate(up))
            }),
            index: 3,
            least: 10.0 * 1024.0,
            show: format::rate,
            unknown,
        },
    ]
}

/// The last minutes, and below them the last day.
fn draw_card(
    frame: &mut Frame,
    card: &Card,
    details: &Details,
    live: &[Option<Use>],
    targets: &mut Targets,
    area: Rect,
) {
    let value = |values: &Option<Use>| values.map(|values| f64::from(values[card.index]));
    let columns = area.width.saturating_sub(4);
    let first = live.len().saturating_sub(columns.into());
    let newest: Vec<Option<f64>> = live[first..].iter().map(value).collect();
    let peak = |values: &[Option<f64>]| values.iter().flatten().copied().fold(0.0, f64::max);
    let is_idle = card.index > 1 && peak(&newest) < 1.0;

    let mut title = Line::from(vec![
        format!(" {} ", card.name).fg(card.color).bold(),
        format!(" {} ", card.now).fg(theme::TEXT).bold(),
    ]);
    let right = match is_idle {
        true => String::new(),
        false => format!(" peak {} ", (card.show)(peak(&newest))),
    };
    let free = usize::from(area.width).saturating_sub(title.width() + right.len() + 6);
    let has_note = !card.note.is_empty() && !(is_idle && card.index > 1);
    if has_note && card.note.chars().count() <= free {
        title.push_span(format!("{} ", card.note).fg(theme::DIM));
    }
    let mut block = section("", card.color).title(title);
    if !right.is_empty() {
        block = block.title(Line::from(right).fg(theme::DIM).right_aligned());
    }
    let inner = draw_panel(frame, area, block);

    let has_past = area.height >= WITH_PAST && details.past.iter().any(Option::is_some);
    let axis = u16::from(inner.height >= 4);
    let past = if has_past { inner.height * 2 / 5 } else { 0 };
    let [graph, axis, past] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(axis),
        Constraint::Length(past),
    ])
    .areas(inner);
    draw_graph(frame, card, graph, &newest);
    let seconds = newest.iter().flatten().count();
    match card.unknown {
        Some(text) => frame.render_widget(Line::from(text).fg(theme::DIM), graph),
        None if is_idle => {
            let text = Line::from("Nothing in the last minutes").fg(theme::DIM);
            frame.render_widget(text, graph);
        }
        None => {}
    }
    if axis.height > 0 && seconds > 0 {
        draw_ago(frame, axis, seconds);
    }
    if past.height == 0 {
        return;
    }

    // Stretched to the full width.
    let count = details.past.len();
    let step = |column: u16| usize::from(column) * count / usize::from(past.width.max(1));
    let values: Vec<_> = (0..past.width)
        .map(|column| value(&details.past[step(column)]))
        .collect();
    let range = details.past_range();
    let length = match (range.to - range.from) / 1000 {
        86_400.. => " Last 24 hours ".to_owned(),
        seconds => format!(" Last {} ", format::duration(seconds.max(0) as u64)),
    };
    let highest = format!(" peak {} ", (card.show)(peak(&values)));
    let rule = Block::new()
        .borders(Borders::TOP)
        .border_style(theme::BORDER)
        .title(Line::from(length).fg(theme::DIM))
        .title(Line::from(highest).fg(theme::DIM).right_aligned());
    let graph = rule.inner(past);
    frame.render_widget(rule, past);
    draw_graph(frame, card, graph, &values);
    // Processor, memory, download and disk reads are what the history can show of it.
    let chart = [0, 1, 4, 2][card.index];
    for column in 0..graph.width {
        let part = (f64::from(column) + 0.5) / f64::from(graph.width);
        let time = range.from + ((range.to - range.from) as f64 * part) as i64;
        let place = Rect::new(graph.x + column, graph.y, 1, graph.height);
        targets.push((place, Action::GoBack(time, Some(chart))));
    }
}

/// One value per column, with the newest on the right. A line at the bottom where there is nothing.
fn draw_graph(frame: &mut Frame, card: &Card, area: Rect, values: &[Option<f64>]) {
    let peak = values.iter().flatten().copied().fold(0.0, f64::max);
    // Some space above, or a steady value looks like a full one.
    let scale = peak.max(card.least) * 1.15;
    let missing = usize::from(area.width).saturating_sub(values.len());
    for (column, value) in values.iter().enumerate() {
        let value = value.unwrap_or(0.0);
        let color = match card.index {
            0 => theme::status(card.color, value / 100.0),
            _ => card.color,
        };
        draw_bar(frame, area, (missing + column) as u16, value / scale, color);
    }
    for column in 0..area.width {
        draw_dots(frame, area, column, 0.001, theme::BORDER);
    }
}

/// How far back the live graph goes, below its first column.
fn draw_ago(frame: &mut Frame, line: Rect, seconds: usize) {
    let left = match seconds {
        ..120 => format!("{seconds} s ago"),
        _ => format!("{} min ago", seconds / 60),
    };
    let width = usize::from(line.width);
    let start = width.saturating_sub(seconds);
    if start + left.len() + 4 <= width {
        let x = start as u16;
        let place = Rect {
            x: line.x + x,
            width: line.width - x,
            ..line
        };
        frame.render_widget(left.fg(theme::DIM), place);
    }
    frame.render_widget(Line::from("now").fg(theme::DIM).right_aligned(), line);
}

/// A name, and the lines below it.
type Part = (String, Vec<Line<'static>>);

/// Everything there is to say, in this many columns. Each has the name of its first part.
fn texts_in(app: &App, details: &Details, columns: u16, width: u16, with_rates: bool) -> Vec<Part> {
    let about = ("About".to_owned(), facts(details, width, with_rates));
    let children = children(app, &details.process);
    let [ports, connections, files] = lists(details, width);
    let columns = match columns {
        4 => vec![
            vec![about],
            vec![children],
            vec![ports, connections],
            vec![files],
        ],
        2 => vec![vec![about, children], vec![ports, connections, files]],
        _ => vec![vec![about, children, ports, connections, files]],
    };
    let join = |parts: Vec<Part>| {
        let mut parts = parts.into_iter();
        let (title, mut lines) = parts.next().unwrap_or_default();
        for (name, own) in parts {
            lines.push(Line::default());
            lines.push(Line::from(name).fg(theme::ACCENT).bold());
            lines.extend(own);
        }
        (title, lines)
    };
    columns.into_iter().map(join).collect()
}

fn none() -> Vec<Line<'static>> {
    vec![Line::from("none").fg(theme::DIM)]
}

fn children(app: &App, process: &Process) -> Part {
    let all = app.snapshot.processes.iter();
    let children = all.filter(|child| child.parent == Some(process.pid));
    let lines: Vec<Line> = children
        .map(|child| {
            Line::from(vec![
                format!("{:>5.1}%", child.cpu).fg(theme::TEXT),
                format!(" {:>7}  ", format::bytes(child.memory)).fg(theme::TEXT),
                child.name.to_string().fg(theme::TEXT).bold(),
                format!(" {}", child.pid).fg(theme::DIM),
            ])
        })
        .collect();
    let title = format!("Processes it started {}", lines.len());
    (title, if lines.is_empty() { none() } else { lines })
}

fn facts(details: &Details, width: u16, with_rates: bool) -> Vec<Line<'static>> {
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
    fact(
        "Command",
        command.or_else(|| Some(process.command.to_string())),
    );
    fact("Program", more.and_then(|more| more.program.clone()));
    fact("Directory", more.and_then(|more| more.directory.clone()));
    fact("User", Some(process.user.to_string()));
    fact("Service", process.service.as_deref().map(str::to_owned));
    fact("Container", process.container.as_deref().map(str::to_owned));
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
    if !with_rates {
        return lines;
    }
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

/// Its ports, connections and files.
fn lists(details: &Details, width: u16) -> [Part; 3] {
    const NAMES: [&str; 3] = ["Listening ports", "Connections", "Open files"];
    let Some(more) = &details.more else {
        let text = match details.alive {
            Some(false) => "Only known while it runs",
            _ => "Looking closer…",
        };
        return NAMES.map(|name| (name.into(), vec![Line::from(text).fg(theme::DIM)]));
    };
    // `more` is how many there are that are not in the list.
    let part = |name: &str, count: usize, mut lines: Vec<Line<'static>>, more: usize| {
        if more > 0 {
            lines.push(Line::from(format!("and {more} more")).fg(theme::DIM));
        }
        let lines = if lines.is_empty() { none() } else { lines };
        (format!("{name} {}", count + more), lines)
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
    let connections = more.connections.iter().map(|connection| {
        Line::from(vec![
            protocol(connection.protocol),
            format!("{} → {} ", connection.local, connection.remote).fg(theme::TEXT),
            connection.state.to_lowercase().fg(theme::DIM),
        ])
    });
    let count = more.connections.len();
    let hidden = (more.connection_count as usize).saturating_sub(count);
    let files = match &more.files {
        None => {
            let text = Line::from("not permitted for this user").fg(theme::WARN);
            (NAMES[2].to_owned(), vec![text])
        }
        Some(files) => {
            let lines = files.iter().flat_map(|file| wrap(file, width.into()));
            let lines = lines.map(|file| Line::from(file).fg(theme::TEXT)).collect();
            let hidden = more.file_count.unwrap_or(0) as usize;
            part(
                NAMES[2],
                files.len(),
                lines,
                hidden.saturating_sub(files.len()),
            )
        }
    };
    [
        part(NAMES[0], more.ports.len(), ports.collect(), 0),
        part(NAMES[1], count, connections.collect(), hidden),
        files,
    ]
}
