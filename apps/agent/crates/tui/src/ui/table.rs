use pocketop_core::Process;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Cell, Row, Table};

use super::{draw_panel, panel};
use crate::app::{Action, App};
use crate::processes::Column;
use crate::{format, theme};

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let total = app.snapshot.processes.len();
    let count = if app.view.filter.is_empty() {
        format!("Processes {total}")
    } else {
        format!("Processes {} of {total}", app.rows.len())
    };
    let mut block = panel(count);
    if app.filtering || !app.view.filter.is_empty() {
        let cursor = if app.filtering { "█" } else { "" };
        let filter = format!(" filter: {}{cursor} ", app.view.filter);
        block = block.title(Line::from(filter).fg(theme::TEXT));
    }
    let sort = format!(
        " {}sorted by {} ",
        if app.view.tree { "tree, " } else { "" },
        app.view.sort.title()
    );
    block = block.title(Line::from(sort).fg(theme::DIM).right_aligned());
    let inner = draw_panel(frame, area, block);

    let columns = columns(inner.width);
    let widths: Vec<Constraint> = columns.iter().map(|column| width(*column)).collect();
    let [header, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    app.scroll_into_view(body.height as usize);

    let places = Layout::horizontal(&widths).spacing(1).split(header);
    for (&column, &place) in columns.iter().zip(places.iter()) {
        app.targets.push((place, Action::Sort(column)));
    }
    let visible = app.rows.iter().enumerate().skip(app.offset);
    let mut rows = Vec::new();
    for ((index, row), place) in visible.zip(body.rows()) {
        let process = &app.snapshot.processes[row.index];
        let cells = columns
            .iter()
            .map(|column| cell(*column, process, &row.branch, app.snapshot.time));
        let mut style = Style::new().fg(theme::TEXT);
        if app.selected == Some(process.pid) {
            style = style.bg(theme::SELECTED).bold();
        }
        rows.push(Row::new(cells).style(style));
        app.targets.push((place, Action::Select(index)));
    }
    let message = match (rows.is_empty(), total) {
        (false, _) => None,
        (true, 0) => Some("Reading processes…"),
        (true, _) => Some("No process matches the filter"),
    };

    let titles = columns.iter().map(|column| title(*column, app));
    let table = Table::new(rows, widths)
        .column_spacing(1)
        .header(Row::new(titles));
    frame.render_widget(table, inner);
    if let Some(message) = message {
        frame.render_widget(Line::from(message).fg(theme::DIM), body);
    }
}

/// Narrow terminals leave out the least important columns.
fn columns(width: u16) -> Vec<Column> {
    Column::ALL
        .into_iter()
        .filter(|column| match column {
            Column::Read | Column::Write => width >= 90,
            Column::User | Column::Time => width >= 60,
            _ => true,
        })
        .collect()
}

fn width(column: Column) -> Constraint {
    match column {
        Column::Pid => Constraint::Length(7),
        Column::User => Constraint::Length(12),
        Column::Cpu | Column::Memory => Constraint::Length(6),
        Column::Read | Column::Write | Column::Time => Constraint::Length(8),
        Column::Command => Constraint::Fill(1),
    }
}

fn is_number(column: Column) -> bool {
    !matches!(column, Column::User | Column::Command)
}

fn title(column: Column, app: &App) -> Cell<'static> {
    let mut text = column.title().to_owned();
    let mut style = Style::new().fg(theme::DIM);
    if column == app.view.sort {
        text.push(if app.view.descending { '▼' } else { '▲' });
        style = Style::new().fg(theme::ACCENT).bold();
    }
    align(column, Span::styled(text, style).into())
}

fn cell(column: Column, process: &Process, branch: &str, now: i64) -> Cell<'static> {
    // Zero is the normal case, so it steps back.
    let rate = |rate: f64| {
        let color = if rate < 1.0 {
            theme::BORDER
        } else {
            theme::TEXT
        };
        format::bytes(rate as u64).fg(color)
    };
    let text = match column {
        Column::Pid => process.pid.to_string().fg(theme::DIM).into(),
        Column::User => process.user.clone().fg(theme::DIM).into(),
        Column::Cpu if process.cpu < 0.05 => "0.0".fg(theme::BORDER).into(),
        Column::Cpu => {
            let color = theme::load(f64::from(process.cpu) / 100.0);
            format!("{:.1}", process.cpu).fg(color).into()
        }
        Column::Memory => format::bytes(process.memory).into(),
        Column::Read => rate(process.read_rate).into(),
        Column::Write => rate(process.write_rate).into(),
        Column::Time => {
            let running = (now / 1000).saturating_sub_unsigned(process.started);
            format::duration(running.max(0) as u64)
                .fg(theme::DIM)
                .into()
        }
        Column::Command => Line::from(vec![
            branch.to_owned().fg(theme::DIM),
            process.command.clone().into(),
        ]),
    };
    align(column, text)
}

fn align(column: Column, line: Line<'static>) -> Cell<'static> {
    let text = Text::from(line);
    Cell::from(if is_number(column) {
        text.right_aligned()
    } else {
        text
    })
}
