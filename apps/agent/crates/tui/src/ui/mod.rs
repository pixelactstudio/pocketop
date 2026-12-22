//! Draws the state. The only thing it changes is what depends on the screen size: click targets
//! and scrolling.

mod overview;
mod table;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::{Action, App, Screen};
use crate::{format, theme};

const SMALLEST: (u16, u16) = (40, 10);

pub fn draw(frame: &mut Frame, app: &mut App) {
    app.targets.clear();
    let area = frame.area();
    if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
        let text = format!("Needs at least {}x{}", SMALLEST.0, SMALLEST.1);
        frame.render_widget(Paragraph::new(text).centered(), area);
        return;
    }
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    draw_header(frame, app, header);
    match app.screen {
        Screen::Overview => overview::draw(frame, app, body),
        Screen::Processes => table::draw(frame, app, body),
    }
    draw_footer(frame, app, footer);
}

fn draw_header(frame: &mut Frame, app: &mut App, area: Rect) {
    let mut tabs = vec![(" pocketop ".bold().fg(theme::ACCENT), None)];
    for (title, screen) in [
        (" 1 Overview ", Screen::Overview),
        (" 2 Processes ", Screen::Processes),
    ] {
        let style = if app.screen == screen {
            Style::new()
                .fg(theme::ACCENT)
                .bg(theme::SELECTED)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme::DIM)
        };
        tabs.push((Span::styled(title, style), Some(Action::Show(screen))));
    }
    let used = draw_buttons(frame, app, area, tabs);

    // Most important first. What does not fit is left out.
    let mut parts: Vec<Vec<Span>> = Vec::new();
    if let Some(cpu) = &app.snapshot.cpu {
        parts.push(labelled("CPU", cpu.usage.into()));
    }
    if let Some(memory) = &app.snapshot.memory {
        parts.push(labelled("MEM", percent(memory.used, memory.total)));
    }
    if app.ready {
        parts.push(vec![
            "↓".fg(theme::DOWN),
            format::rate(app.down_rate).fg(theme::TEXT),
            " ↑".fg(theme::UP),
            format::rate(app.up_rate).fg(theme::TEXT),
        ]);
        parts.push(vec![app.host.clone().fg(theme::DIM)]);
        let uptime = format::duration(app.snapshot.uptime_secs);
        parts.push(vec![format!("up {uptime}").fg(theme::DIM)]);
    }
    let mut line = Line::default();
    for part in parts {
        let part = Line::from(part);
        if used as usize + line.width() + part.width() + 3 > area.width as usize {
            continue;
        }
        line.spans.extend(part.spans);
        line.spans.push("  ".into());
    }
    frame.render_widget(line.right_aligned(), area);
}

fn labelled(label: &'static str, percent: f64) -> Vec<Span<'static>> {
    vec![
        format!("{label} ").fg(theme::DIM),
        format!("{percent:>3.0}%").fg(theme::load(percent / 100.0)),
    ]
}

fn draw_footer(frame: &mut Frame, app: &mut App, area: Rect) {
    let hints: &[(&str, &str, Option<Action>)] = match app.screen {
        Screen::Overview => &[
            ("q", "Quit", Some(Action::Quit)),
            ("Tab", "Processes", Some(Action::Show(Screen::Processes))),
        ],
        Screen::Processes if app.filtering => &[
            ("Enter", "Keep filter", None),
            ("Esc", "Clear filter", Some(Action::Clear)),
        ],
        Screen::Processes => &[
            ("q", "Quit", Some(Action::Quit)),
            ("/", "Filter", Some(Action::Filter)),
            ("t", "Tree", Some(Action::ToggleTree)),
            ("← →", "Sort", Some(Action::NextSort(1))),
            ("r", "Reverse", Some(Action::Reverse)),
            ("Esc", "Clear", Some(Action::Clear)),
        ],
    };
    let mut buttons = Vec::new();
    for (key, label, action) in hints {
        buttons.push((format!(" {key}").fg(theme::ACCENT), *action));
        buttons.push((format!(" {label} ").fg(theme::DIM), *action));
    }
    draw_buttons(frame, app, area, buttons);
}

/// Draws clickable texts next to each other and returns the width they used.
fn draw_buttons(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    buttons: Vec<(Span, Option<Action>)>,
) -> u16 {
    let mut x = area.x;
    for (text, action) in buttons {
        let width = (text.width() as u16).min(area.right().saturating_sub(x));
        let place = Rect::new(x, area.y, width, 1);
        frame.render_widget(text, place);
        if let Some(action) = action
            && width > 0
        {
            app.targets.push((place, action));
        }
        x += width;
    }
    x - area.x
}

fn panel(title: impl Into<String>) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::BORDER)
        .title(Line::from(format!(" {} ", title.into())).fg(theme::ACCENT))
}

/// Draws a panel and returns the space inside it, with a column free on each side.
fn draw_panel(frame: &mut Frame, area: Rect, block: Block) -> Rect {
    let inner = block.inner(area);
    frame.render_widget(block, area);
    Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        ..inner
    }
}

/// `label ■■■■···· text`, exactly `width` wide.
fn meter(label: &str, percent: f64, text: &str, width: u16) -> Line<'static> {
    let label = if label.is_empty() {
        String::new()
    } else {
        format!("{label} ")
    };
    let text = format!(" {text}");
    let used = Span::raw(&label).width() + Span::raw(&text).width();
    let bar = (width as usize).saturating_sub(used);
    let ratio = (percent / 100.0).clamp(0.0, 1.0);
    let filled = (bar as f64 * ratio).round() as usize;
    Line::from(vec![
        label.fg(theme::DIM),
        "■".repeat(filled).fg(theme::load(ratio)),
        "·".repeat(bar - filled).fg(theme::BORDER),
        text.fg(theme::TEXT),
    ])
}

/// Text on the left and on the right. The left side is cut when both do not fit.
fn draw_split(frame: &mut Frame, area: Rect, left: Line, right: Line) {
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(right.width() as u16)])
            .spacing(1)
            .areas(area);
    frame.render_widget(left, left_area);
    frame.render_widget(right.alignment(Alignment::Right), right_area);
}

/// A panel title that says so when not every entry fits.
fn counted(title: &str, shown: usize, total: usize) -> String {
    if shown < total {
        format!("{title}, {shown} of {total}")
    } else {
        title.to_owned()
    }
}

fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64 * 100.0
    }
}

fn celsius(value: f32, critical: Option<f32>) -> Span<'static> {
    // Without a limit from the sensor, 100 °C is where most chips slow down or stop.
    let limit = critical.filter(|limit| *limit > 0.0).unwrap_or(100.0);
    let color: Color = theme::load((value / limit).into());
    format!("{value:.0}°C").fg(color)
}

#[cfg(test)]
mod tests;
