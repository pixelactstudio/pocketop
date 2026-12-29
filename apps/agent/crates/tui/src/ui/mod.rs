//! Draws the state. The only things it changes are those that depend on the screen size: click
//! targets, scrolling, and how much of the past fits.

mod alerts;
mod details;
mod form;
mod graph;
mod history;
mod logs;
mod overlay;
mod overview;
mod table;

use std::mem::take;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::{Action, App, Panel, Screen, Source};
use crate::commands::{self, COMMANDS};
use crate::{format, theme};
use table::Look;

const SMALLEST: (u16, u16) = (40, 10);

type Targets = Vec<(Rect, Action)>;

pub fn draw(frame: &mut Frame, app: &mut App) {
    // Apart from the rest, so drawing can add to them while it reads the state.
    let mut targets = take(&mut app.targets);
    targets.clear();
    let area = frame.area();
    if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
        let text = format!("Needs at least {}x{}", SMALLEST.0, SMALLEST.1);
        frame.render_widget(Paragraph::new(text).centered(), area);
    } else {
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .areas(area);
        draw_header(frame, app, &mut targets, header);
        draw_body(frame, app, &mut targets, body);
        draw_footer(frame, app, &mut targets, footer);
        overlay::draw(frame, app, &mut targets, area);
    }
    app.targets = targets;
    clean(frame.buffer_mut());
    app.theme.apply(frame.buffer_mut());
}

/// Names come from anyone who can start a process. ratatui leaves out control characters, but not
/// those that turn the direction of the text around, which would mix up the whole line.
fn clean(buffer: &mut Buffer) {
    let turns = |char: char| {
        char.is_control()
            || matches!(char, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    for cell in &mut buffer.content {
        if !cell.symbol().is_ascii() && cell.symbol().contains(turns) {
            let symbol = cell.symbol().replace(turns, "");
            cell.set_symbol(if symbol.is_empty() { " " } else { &symbol });
        }
    }
}

fn draw_body(frame: &mut Frame, app: &mut App, targets: &mut Targets, area: Rect) {
    let look = |empty| Look {
        now: app.snapshot.time,
        filtering: app.filtering,
        empty,
        focus: None,
    };
    match app.place() {
        Screen::Overview => overview::draw(frame, app, targets, area),
        Screen::Details => details::draw(frame, app, targets, area),
        Screen::History => history::draw(frame, app, targets, area),
        Screen::Alerts | Screen::Rules | Screen::Receivers => {
            alerts::draw(frame, app, targets, area)
        }
        Screen::Logs => logs::draw(frame, app, targets, area),
        Screen::Processes => {
            let look = look("Reading processes…");
            let items = &app.steady.processes;
            table::draw(
                frame,
                targets,
                area,
                "Processes",
                &mut app.processes,
                items,
                look,
            );
            // Between the count and the order.
            let left = table::count("Processes", &app.processes).len() as u16 + 4;
            let right = table::order(&app.processes).len() as u16 + 2;
            if app.processes.filter.is_empty() && !app.filtering {
                let free = Rect {
                    x: area.x + left,
                    width: area.width.saturating_sub(left + right),
                    height: 1,
                    ..area
                };
                draw_paces(frame, app, targets, free);
            }
        }
        Screen::Services => {
            let look = look("No services yet. Reading them can take a moment");
            let items = &app.snapshot.services;
            table::draw(
                frame,
                targets,
                area,
                "Services",
                &mut app.services,
                items,
                look,
            );
        }
        Screen::Containers => {
            let look = look(
                "No containers. If there should be some, this user may not open the Docker or \
                 Podman socket",
            );
            let items = &app.snapshot.containers;
            table::draw(
                frame,
                targets,
                area,
                "Containers",
                &mut app.containers,
                items,
                look,
            );
        }
        Screen::Ports => {
            let look = look("Nothing listens on a port");
            let items = &app.snapshot.ports;
            table::draw(frame, targets, area, "Ports", &mut app.ports, items, look);
        }
    }
}

fn draw_header(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    let firing = &app.alerts.firing;
    let worst = firing.iter().map(|alert| alert.severity).max();
    let badge = worst.map(|worst| {
        let (mark, color) = table::mark(worst);
        // Not right next to the light of the current tab.
        let gap = if app.screen == Screen::Alerts {
            " "
        } else {
            ""
        };
        format!("{gap}{mark}{} ", firing.len()).fg(color).bold()
    });
    // Clear to see, because nothing else changes on the screen. A click goes on.
    let mark = |text: &'static str| {
        app.paused().then(|| {
            let style = Modifier::BOLD | Modifier::REVERSED;
            Span::styled(text, Style::new().fg(theme::WARN).add_modifier(style))
        })
    };
    // With numbers, without them, and only the current one by name.
    let label = |detail: u8, index: usize, tab: Screen| match detail {
        0 => format!(" {} {} ", index + 1, tab.title()),
        1 => format!(" {} ", tab.title()),
        _ if app.screen == tab => format!(" {} {} ", index + 1, tab.title()),
        _ => format!(" {} ", index + 1),
    };
    let width = |detail, paused: &Option<Span>| -> usize {
        let tabs = Screen::TABS.iter().enumerate();
        let tabs: usize = tabs
            .map(|(index, tab)| label(detail, index, *tab).len())
            .sum();
        let marks = badge.iter().chain(paused).map(Span::width);
        tabs + marks.sum::<usize>()
    };
    let free = usize::from(area.width);
    // A shorter mark where the long one would take the names of the tabs away.
    let mut paused = mark(" PAUSED ");
    if width(1, &paused) > free {
        paused = mark(" ‖ ");
    }
    // The numbers have to leave space for the readings on the right.
    let detail = match free {
        _ if width(0, &paused) + 40 <= free => 0,
        _ if width(1, &paused) <= free => 1,
        _ => 2,
    };

    let mut tabs = Vec::new();
    if let Some(paused) = paused {
        tabs.push((paused, Some(Action::Pause)));
    }
    for (index, tab) in Screen::TABS.into_iter().enumerate() {
        let style = if app.screen == tab {
            let style = Modifier::BOLD | Modifier::REVERSED;
            Style::new().fg(theme::ACCENT).add_modifier(style)
        } else {
            Style::new().fg(theme::DIM)
        };
        let action = Some(Action::Show(tab));
        tabs.push((Span::styled(label(detail, index, tab), style), action));
        if tab == Screen::Alerts
            && let Some(badge) = badge.clone()
        {
            tabs.push((badge, action));
        }
    }
    let used = draw_buttons(frame, targets, area, tabs);

    // Not twice on one screen.
    let shown = |panel| app.place() == Screen::Overview && app.layout.has(panel);
    let mut parts: Vec<Line> = Vec::new();
    if let Some(cpu) = &app.snapshot.cpu
        && !shown(Panel::Cpu)
    {
        parts.push(labelled("CPU", cpu.usage.into()));
    }
    if let Some(memory) = &app.snapshot.memory
        && !shown(Panel::Memory)
    {
        parts.push(labelled("MEM", percent(memory.used, memory.total)));
    }
    if app.ready && !shown(Panel::Network) {
        // Always as wide, so the readings next to it do not move all the time.
        parts.push(Line::from(vec![
            "↓".fg(theme::DOWN),
            format!("{:<7} ", format::rate(app.down_rate)).fg(theme::TEXT),
            "↑".fg(theme::UP),
            format!("{:<7}", format::rate(app.up_rate)).fg(theme::TEXT),
        ]));
    }
    draw_parts(frame, area, used, parts);
}

fn draw_footer(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    if let Some((_, text, problem)) = &app.notice {
        let (mark, color) = if *problem {
            (" ! ", theme::BAD)
        } else {
            (" ✓ ", theme::GOOD)
        };
        let line = Line::from(vec![mark.fg(color).bold(), text.clone().fg(theme::TEXT)]);
        frame.render_widget(line, area);
        return;
    }
    let source = match &app.source {
        Source::Starting => "".into(),
        Source::Here(_) => "○ no agent".fg(theme::DIM),
        Source::Agent { silent: false } => {
            let status = app.status.answer.as_ref();
            if status.is_some_and(|status| !status.problems.is_empty()) {
                "● agent !".fg(theme::WARN)
            } else if let Some(update) = status.and_then(|status| status.update.as_ref()) {
                format!("● {update} is out").fg(theme::ACCENT)
            } else {
                "● agent".fg(theme::DIM)
            }
        }
        Source::Agent { silent: true } => "◌ agent does not answer".fg(theme::WARN),
    };
    let place = app.place();
    let mut buttons = Vec::new();
    let mut free = usize::from(area.width);
    let mut add = |key: String, hint: &str, action, reserve: usize| {
        let parts = [
            (format!(" {key}").fg(theme::TEXT).bold(), action),
            (format!(" {hint} ").fg(theme::DIM), action),
        ];
        let width: usize = parts.iter().map(|(text, _)| text.width()).sum();
        if width + reserve <= free {
            free -= width;
            buttons.extend(parts);
        }
    };
    if app.filtering {
        add("Enter".into(), "Keep the filter", None, 0);
        add("Esc".into(), "Clear it", Some(Action::Clear), 0);
    } else {
        // Those that work everywhere always fit, and so does the source.
        let everywhere = 30 + source.width() + 3;
        for command in COMMANDS.iter().filter(|command| command.works_on(place)) {
            if let Some(hint) = command.hint {
                let key = commands::key_name(command.keys[0]);
                let reserve = if command.on.is_empty() { 0 } else { everywhere };
                add(key, hint, Some(command.action), reserve);
            }
        }
    }
    let used = draw_buttons(frame, targets, area, buttons);

    let mut parts = vec![Line::from(source)];
    if app.ready {
        let uptime = format::duration(app.snapshot.uptime_secs);
        parts.push(Line::from(format!("up {uptime}")).fg(theme::DIM));
        parts.push(Line::from(app.host.clone()).fg(theme::DIM));
    }
    if let Some(Some(place)) = draw_parts(frame, area, used, parts).first() {
        targets.push((*place, Action::About));
    }
}

/// Texts on the right side of a line, most important first. What does not fit is left out.
/// Returns where each one was drawn.
fn draw_parts(frame: &mut Frame, area: Rect, used: u16, parts: Vec<Line>) -> Vec<Option<Rect>> {
    const GAP: u16 = 2;
    let mut free = area.width.saturating_sub(used + 1);
    let fits: Vec<bool> = parts
        .iter()
        .map(|part| {
            let width = part.width() as u16 + GAP;
            let fits = width <= free && width > GAP;
            free -= if fits { width } else { 0 };
            fits
        })
        .collect();
    let mut x = area.x + used + free + GAP;
    parts
        .into_iter()
        .zip(fits)
        .map(|(part, fits)| {
            let place = Rect::new(x, area.y, part.width() as u16, 1);
            fits.then(|| {
                x += place.width + GAP;
                frame.render_widget(part, place);
                place
            })
        })
        .collect()
}

fn labelled(label: &'static str, percent: f64) -> Line<'static> {
    Line::from(vec![
        format!("{label} ").fg(theme::DIM),
        format!("{percent:>3.0}%").fg(theme::level(percent / 100.0)),
    ])
}

/// Draws clickable texts next to each other and returns the width they used.
fn draw_buttons(
    frame: &mut Frame,
    targets: &mut Targets,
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
            targets.push((place, action));
        }
        x += width;
    }
    x - area.x
}

/// How a choice in the border of a panel looks.
#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Other,
    /// On screen, but something else has the keys.
    Shown,
    Active,
}

impl From<bool> for Choice {
    fn from(active: bool) -> Self {
        if active { Self::Active } else { Self::Other }
    }
}

/// Draws clickable choices next to each other and returns the width they used.
fn draw_choices<'a>(
    frame: &mut Frame,
    targets: &mut Targets,
    area: Rect,
    choices: impl Iterator<Item = (String, Choice, Action)> + 'a,
) -> u16 {
    let buttons = choices.map(|(name, choice, action)| {
        let style = match choice {
            Choice::Active => Style::new().fg(theme::ACCENT).bg(theme::SELECTED).bold(),
            Choice::Shown => Style::new().fg(theme::TEXT).bold(),
            Choice::Other => Style::new().fg(theme::DIM),
        };
        (Span::styled(format!(" {name} "), style), Some(action))
    });
    draw_buttons(frame, targets, area, buttons.collect())
}

/// How often the lists of processes change, at the right end of a free part of a border.
fn draw_paces(frame: &mut Frame, app: &App, targets: &mut Targets, free: Rect) {
    const LABEL: &str = " every ";
    let steady = &app.steady;
    let name = |pace: i64| format!("{pace}s");
    let width = |paces: &[i64]| -> u16 {
        let names = paces.iter().map(|pace| name(*pace).len() + 2);
        (LABEL.len() + names.sum::<usize>()) as u16
    };
    // In a narrow window only the current one, and a click goes to the next.
    let has_all = width(&steady.paces) + 12 <= free.width;
    let shown = if has_all {
        &steady.paces[..]
    } else {
        &[steady.pace]
    };
    let width = width(shown);
    if width > free.width {
        return;
    }
    let mut place = Rect {
        x: free.right() - width,
        width,
        ..free
    };
    frame.render_widget(LABEL.fg(theme::DIM), place);
    place.x += LABEL.len() as u16;
    place.width -= LABEL.len() as u16;
    let longer = steady.paces.iter().find(|pace| **pace > steady.pace);
    let next = longer.or(steady.paces.first()).copied();
    let choices = shown.iter().map(|&pace| {
        let action = Action::Pace(if has_all { pace } else { next.unwrap_or(pace) });
        (name(pace), (pace == steady.pace).into(), action)
    });
    draw_choices(frame, targets, place, choices);
}

/// A box, so that it is plain to see where a part of a screen starts and ends.
fn panel(title: impl Into<String>) -> Block<'static> {
    section(title, theme::ACCENT)
}

/// The same with a name in the color of what is in it.
fn section(title: impl Into<String>, color: Color) -> Block<'static> {
    let title = title.into();
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::faded(theme::DIM));
    if title.is_empty() {
        return block;
    }
    block.title(Line::from(format!(" {title} ")).fg(color).bold())
}

/// The place for names and choices in the upper border of a box.
fn border_of(area: Rect) -> Rect {
    Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        height: area.height.min(1),
        ..area
    }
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

/// Says why there is nothing to see without the agent, and what to do about it.
fn draw_agent_needed(frame: &mut Frame, app: &App, area: Rect, what: &str, title: &str) {
    let inner = draw_panel(frame, area, panel(title));
    let mut text = vec![
        Line::from(what.to_owned()).fg(theme::TEXT).bold(),
        Line::default(),
    ];
    match &app.source {
        Source::Starting => text = vec![Line::from("Looking for the agent…").fg(theme::DIM)],
        Source::Here(Some(problem)) => {
            let lines = wrap(problem, inner.width.into());
            text.extend(
                lines
                    .into_iter()
                    .map(|line| Line::from(line).fg(theme::WARN)),
            );
        }
        _ => {
            text.push(Line::from("The agent records in the background.").fg(theme::DIM));
            for (what, command) in [
                ("Set it up with ", "pocketop install"),
                ("If it is there, start it with ", "pocketop start"),
            ] {
                let command = command.fg(theme::ACCENT).bold();
                text.push(Line::from(vec![what.fg(theme::DIM), command]));
            }
        }
    }
    let height = (text.len() as u16).min(inner.height);
    let place = Rect {
        y: inner.y + (inner.height - height) / 2,
        height,
        ..inner
    };
    frame.render_widget(Text::from(text).centered(), place);
}

/// `label ━━━╾──── text`, exactly `width` wide. The bar has the color until it needs a look.
fn meter(color: Color, label: &str, percent: f64, text: &str, width: u16) -> Line<'static> {
    let label = if label.is_empty() {
        String::new()
    } else {
        format!("{label} ")
    };
    let text = format!(" {text}");
    let used = Span::raw(&label).width() + Span::raw(&text).width();
    let bar = (width as usize).saturating_sub(used);
    let ratio = (percent / 100.0).clamp(0.0, 1.0);
    // In halves of a cell, and something that is there never looks like nothing.
    let halves = (bar as f64 * 2.0 * ratio).ceil() as usize;
    let filled = "━".repeat(halves / 2) + if halves % 2 == 1 { "╾" } else { "" };
    Line::from(vec![
        label.fg(theme::DIM),
        filled.fg(theme::status(color, ratio)),
        "─".repeat(bar - halves.div_ceil(2)).fg(theme::BORDER),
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

/// Lines of at most `width` columns, broken at spaces where possible. Line breaks stay.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split_inclusive(' ') {
            let needed = Span::raw(word.trim_end()).width();
            if used > 0 && used + needed > width {
                lines.push(take(&mut line));
                used = 0;
            }
            if needed <= width {
                line.push_str(word);
                used += Span::raw(word).width();
                continue;
            }
            // Longer than a line, such as a path.
            for char in word.chars() {
                let needed = Span::raw(char.encode_utf8(&mut [0; 4]) as &str).width();
                if used + needed > width {
                    lines.push(take(&mut line));
                    used = 0;
                }
                line.push(char);
                used += needed;
            }
        }
        lines.push(line);
    }
    lines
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
    let color: Color = theme::level((value / limit).into());
    format!("{value:.0}°C").fg(color)
}

#[cfg(test)]
mod tests;
