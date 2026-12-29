//! The log of the system, with the whole text of the selected line below.

use pocketop_core::Severity;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Text};

use super::table::{Look, count, draw_in, filter, mark};
use super::{Targets, draw_panel, panel, wrap};
use crate::app::App;
use crate::{format, theme};

pub fn draw(frame: &mut Frame, app: &mut App, targets: &mut Targets, area: Rect) {
    let logs = &mut app.logs;
    let selected = logs.selected().map(|line| {
        let width = usize::from(area.width.saturating_sub(4));
        let (mark, color) = mark(line.severity);
        let title = format!(" {mark} {}  {} ", line.source, format::moment(line.time));
        (wrap(&line.message, width), Line::from(title).fg(color))
    });
    let height = match &selected {
        Some((text, _)) if area.height >= 12 => (text.len() as u16 + 2).min(area.height / 3),
        _ => 0,
    };
    let [list, whole] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(height)]).areas(area);

    let name = logs.service.as_deref().unwrap_or("all services");
    let mut block = panel(count(&format!("Logs of {name}"), &logs.table));
    if let Some(filter) = filter(&logs.table, app.filtering) {
        block = block.title(filter);
    }
    let mut state = Vec::new();
    match logs.table.least {
        Severity::Info => {}
        Severity::Warning => state.push(" ● warnings and worse ".fg(theme::WARN)),
        Severity::Critical => state.push(" ▲ only critical ".fg(theme::BAD)),
    }
    state.push(if logs.follow {
        " following ".fg(theme::GOOD)
    } else {
        " paused, f follows ".fg(theme::WARN)
    });
    block = block.title(Line::from(state).right_aligned());
    let empty = match &logs.problem {
        Some(problem) => problem.as_str(),
        None if logs.ready => "No lines",
        None => "Reading logs…",
    };
    let look = Look {
        now: app.snapshot.time,
        filtering: app.filtering,
        empty,
        focus: None,
    };
    draw_in(
        frame,
        targets,
        list,
        block,
        &mut logs.table,
        &logs.lines,
        look,
    );

    if let Some((text, title)) = selected
        && height > 0
    {
        let inner = draw_panel(frame, whole, panel("").title(title));
        let text: Vec<Line> = text.into_iter().map(Line::from).collect();
        frame.render_widget(Text::from(text).fg(theme::TEXT), inner);
    }
}
