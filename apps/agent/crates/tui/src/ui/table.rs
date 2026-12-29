//! Draws any table.

use pocketop_core::{ServiceState, Severity};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Cell, Row, Table as Widget};

use super::{Targets, draw_panel, panel};
use crate::app::Action;
use crate::table::{Entry, Table, Value};
use crate::{format, theme};

/// From this width on, two free columns keep the columns of a table apart.
const ROOMY: u16 = 120;

/// Draws a table in a panel of its own.
pub fn draw<T: Entry>(
    frame: &mut Frame,
    targets: &mut Targets,
    area: Rect,
    title: &str,
    table: &mut Table,
    items: &[T],
    look: Look,
) {
    let mut block = panel(count(title, table));
    if let Some(filter) = filter(table, look.filtering) {
        block = block.title(filter);
    }
    block = block.title(Line::from(order(table)).fg(theme::DIM).right_aligned());
    draw_in(frame, targets, area, block, table, items, look);
}

pub fn order(table: &Table) -> String {
    let tree = if table.tree { "tree, " } else { "" };
    format!(" {tree}sorted by {} ", table.columns[table.sort].name)
}

pub struct Look<'a> {
    pub now: i64,
    /// The filter is being typed.
    pub filtering: bool,
    /// Without any items.
    pub empty: &'a str,
    /// The action for a click anywhere, when the table does not have the keys.
    pub focus: Option<Action>,
}

pub fn count(title: &str, table: &Table) -> String {
    if table.filter.is_empty() && table.rows.len() == table.total {
        format!("{title} {}", table.total)
    } else {
        format!("{title} {} of {}", table.rows.len(), table.total)
    }
}

pub fn filter(table: &Table, filtering: bool) -> Option<Line<'static>> {
    if !filtering && table.filter.is_empty() {
        return None;
    }
    let mut text = vec![
        " filter: ".fg(theme::DIM),
        table.filter.clone().fg(theme::TEXT),
        if filtering { "█ " } else { " " }.fg(theme::ACCENT),
    ];
    if table.similar {
        text.push("no exact match, these are similar ".fg(theme::WARN));
    }
    Some(Line::from(text))
}

/// Draws a table in a panel with a title of the caller's making.
pub fn draw_in<T: Entry>(
    frame: &mut Frame,
    targets: &mut Targets,
    area: Rect,
    block: Block,
    table: &mut Table,
    items: &[T],
    look: Look,
) {
    let inner = draw_panel(frame, area, block);
    if inner.is_empty() {
        return;
    }
    let shown = table.shown(items, inner.width);
    let columns: Vec<_> = shown.iter().map(|index| &table.columns[*index]).collect();
    let widths: Vec<Constraint> = columns.iter().map(|column| column.width).collect();
    let gap = if inner.width >= ROOMY { 2 } else { 1 };
    let [header, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    table.scroll_into_view(body.height.into());

    let places = Layout::horizontal(&widths).spacing(gap).split(header);
    for (&column, &place) in shown.iter().zip(places.iter()) {
        targets.push((place, Action::Sort(column)));
    }
    let branches = match T::BRANCHES {
        Some(name) => table.column(name),
        None => shown.last().copied(),
    };
    let mut rows = Vec::new();
    let visible = table.rows.iter().enumerate().skip(table.offset);
    for ((index, row), place) in visible.zip(body.rows()) {
        // The list can be newer than the rows for a moment.
        let Some(item) = items.get(row.index) else {
            continue;
        };
        let selected = table.selected.is_some() && table.cursor == index;
        let cells = shown.iter().map(|&column| {
            let info = &table.columns[column];
            let mut line = show(item.value(info.name, look.now));
            // What steps back would disappear on the selected line.
            for span in &mut line.spans {
                if selected && span.style.fg == Some(theme::BORDER) {
                    span.style.fg = Some(theme::DIM);
                }
            }
            if !row.branch.is_empty() && Some(column) == branches {
                line.spans.insert(0, row.branch.clone().fg(theme::DIM));
            }
            align(info.number, line)
        });
        let mut style = Style::new().fg(theme::TEXT);
        if selected {
            style = style.bg(theme::SELECTED).bold();
        }
        if selected && let Some(cell) = frame.buffer_mut().cell_mut((inner.x - 1, place.y)) {
            cell.set_symbol("▌").set_fg(theme::ACCENT);
        }
        rows.push(Row::new(cells).style(style));
        targets.push((place, Action::Select(index)));
    }
    let nothing = match (rows.is_empty(), table.total) {
        (false, _) => None,
        (true, 0) => Some(look.empty),
        (true, _) => Some("Nothing matches the filter. Esc clears it"),
    };

    let titles = shown.iter().map(|&column| {
        let info = &table.columns[column];
        let mut text = info.name.to_owned();
        let mut style = Style::new().fg(theme::DIM);
        if column == table.sort {
            text.push(if table.descending { '▼' } else { '▲' });
            style = Style::new().fg(theme::ACCENT).bold();
        }
        align(info.number, Span::styled(text, style).into())
    });
    let widget = Widget::new(rows, widths)
        .column_spacing(gap)
        .header(Row::new(titles));
    frame.render_widget(widget, inner);
    if let Some(text) = nothing {
        let text = super::wrap(text, body.width.into());
        let text: Vec<Line> = text.into_iter().map(Line::from).collect();
        frame.render_widget(Text::from(text).fg(theme::DIM), body);
    }
    draw_scrollbar(frame, body, table.offset, table.rows.len());
    if let Some(action) = look.focus {
        targets.push((area, action));
    }
    table.visible = shown;
}

/// In the free column to the right of a list, when not everything fits.
pub fn draw_scrollbar(frame: &mut Frame, area: Rect, offset: usize, total: usize) {
    let height = usize::from(area.height);
    if total <= height || height == 0 {
        return;
    }
    let length = (height * height / total).max(1);
    let start = (offset * (height - length)).div_ceil(total - height);
    let x = area.right();
    for y in start..(start + length).min(height) {
        if let Some(cell) = frame.buffer_mut().cell_mut((x, area.y + y as u16)) {
            cell.set_symbol("┃").set_fg(theme::DIM);
        }
    }
}

fn align(number: bool, line: Line<'static>) -> Cell<'static> {
    let text = Text::from(line);
    Cell::from(if number { text.right_aligned() } else { text })
}

/// The more it is, the brighter, so the few that matter are found without reading every number.
fn weight(text: String, value: f64, some: f64, much: f64) -> Span<'static> {
    match value {
        _ if value >= much => text.fg(theme::TEXT).bold(),
        _ if value >= some => text.fg(theme::TEXT),
        _ => text.fg(theme::DIM),
    }
}

/// Zero is the normal case, so it steps back.
fn show(value: Value) -> Line<'static> {
    const MB: f64 = 1024.0 * 1024.0;
    // Most services run, so only the mark has the color, or the whole list would.
    let on = |text: &'static str| Line::from(vec!["● ".fg(theme::GOOD), text.into()]);
    let span: Span = match value {
        Value::State(ServiceState::Running) | Value::Running(true) => return on("running"),
        Value::On(true) => return on("on"),
        Value::Missing => "–".fg(theme::BORDER),
        Value::Text(text) => text.to_owned().into(),
        Value::Aside(text) => text.to_owned().fg(theme::DIM),
        Value::Id(id) => id.to_string().fg(theme::DIM),
        Value::Count(0) => "0".fg(theme::BORDER),
        Value::Count(count) => count.to_string().into(),
        Value::Cpu(cpu) if cpu < 0.05 => "0.0".fg(theme::BORDER),
        Value::Cpu(cpu) if cpu >= 75.0 => format!("{cpu:.1}").fg(theme::level(cpu / 100.0)).bold(),
        // As it is shown, so that the same number never has two looks.
        Value::Cpu(cpu) => weight(format!("{cpu:.1}"), (cpu * 10.0).round() / 10.0, 1.0, 10.0),
        Value::Bytes(0) => "·".fg(theme::BORDER),
        Value::Bytes(bytes) => weight(format::bytes(bytes), bytes as f64, 100.0 * MB, 1024.0 * MB),
        Value::Rate(rate) if rate < 1.0 => "·".fg(theme::BORDER),
        Value::Rate(rate) => weight(format::bytes(rate as u64), rate, 0.1 * MB, MB),
        Value::Seconds(seconds) => format::duration(seconds).fg(theme::DIM),
        Value::Moment(time) => format::moment(time).fg(theme::DIM),
        Value::Severity(value) => return severity(value),
        Value::State(state) => match state {
            ServiceState::Running | ServiceState::Stopped => "○ stopped".fg(theme::DIM),
            ServiceState::Failed => "✖ failed".fg(theme::BAD),
            ServiceState::Changing => "◐ changing".fg(theme::WARN),
        },
        Value::Running(_) => "○ stopped".fg(theme::DIM),
        Value::On(_) => "○ off".fg(theme::DIM),
        Value::Flag(true) => "yes".fg(theme::DIM),
        Value::Flag(false) => "no".fg(theme::BORDER),
    };
    span.into()
}

/// Most of them are over, so the mark has the color, and the word only when it is critical.
fn severity(value: Severity) -> Line<'static> {
    let name = match value {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Critical => "critical",
    };
    let (mark, color) = mark(value);
    let name = match value {
        Severity::Warning => name.fg(theme::TEXT),
        _ => name.fg(color),
    };
    Line::from(vec![format!("{mark} ").fg(color), name])
}

/// Shape and color for a severity, because color alone is not enough.
pub fn mark(value: Severity) -> (&'static str, ratatui::style::Color) {
    match value {
        Severity::Info => ("·", theme::DIM),
        Severity::Warning => ("●", theme::WARN),
        Severity::Critical => ("▲", theme::BAD),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Modifier;

    #[test]
    fn numbers_are_brighter_the_more_they_are() {
        let look = |value| {
            let line = show(value);
            let style = line.spans[0].style;
            (style.fg, style.add_modifier.contains(Modifier::BOLD))
        };
        let steps = [
            (Some(theme::BORDER), false),
            (Some(theme::DIM), false),
            (Some(theme::TEXT), false),
            (Some(theme::TEXT), true),
        ];
        assert_eq!(
            [0.0, 0.5, 5.0, 50.0].map(|cpu| look(Value::Cpu(cpu))),
            steps
        );
        let bytes = [0, 5 << 20, 500 << 20, 5 << 30];
        assert_eq!(bytes.map(|bytes| look(Value::Bytes(bytes))), steps);
        let rates = [0.0, 5e3, 5e5, 5e6];
        assert_eq!(rates.map(|rate| look(Value::Rate(rate))), steps);
        assert_eq!(look(Value::Cpu(95.0)), (Some(theme::BAD), true));
        assert_eq!(
            look(Value::Cpu(9.96)),
            look(Value::Cpu(10.0)),
            "both are 10.0"
        );
    }
}
