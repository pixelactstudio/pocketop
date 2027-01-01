//! What lies on top of the screen: the palette, the help and dialogs.

use pocketop_core::actions::{Signal, priority_name};
use pocketop_core::protocol::Telemetry;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Text};
use ratatui::widgets::Clear;

use super::{Targets, draw_buttons, draw_panel, draw_split, form, panel, wrap};
use crate::app::{Action, App, Confirm, Overlay, Screen, Source, Target, telemetry_choices};
use crate::commands::{COMMANDS, Command};
use crate::palette::Palette;
use crate::{format, theme};

pub fn draw(frame: &mut Frame, app: &mut App, targets: &mut Targets, area: Rect) {
    let place = app.place();
    let about = matches!(app.overlay, Some(Overlay::About)).then(|| about(app));
    let Some(overlay) = &mut app.overlay else {
        return;
    };
    // Everything behind it steps back, and a click there closes it.
    for cell in &mut frame.buffer_mut().content {
        theme::flatten(cell);
        cell.set_fg(theme::BORDER);
    }
    targets.push((area, Action::Close));
    match overlay {
        Overlay::Palette(palette) => draw_palette(frame, targets, area, palette),
        Overlay::Name(name) => {
            let line = Line::from(vec![name.clone().fg(theme::TEXT), "█".fg(theme::ACCENT)]);
            let buttons = [
                ("Enter", "Save", None),
                ("Esc", "Cancel", Some(Action::Close)),
            ];
            draw_dialog(
                frame,
                targets,
                area,
                "Name of the view",
                vec![line],
                &buttons,
            );
        }
        Overlay::Help(offset) => draw_help(frame, targets, area, offset, place),
        Overlay::About => {
            let text = about.unwrap_or_default();
            let buttons = [("Esc", "Close", Some(Action::Close))];
            draw_dialog(frame, targets, area, "The agent", text, &buttons);
        }
        Overlay::Message { title, text } => {
            let text = text
                .lines()
                .map(|line| Line::from(line.to_owned()))
                .collect();
            let buttons = [("Esc", "Close", Some(Action::Close))];
            draw_dialog(frame, targets, area, title, text, &buttons);
        }
        Overlay::Form(form) => form::draw(frame, targets, area, form),
        Overlay::Confirm(confirm) => draw_confirm(frame, targets, area, confirm),
    }
}

/// Clears a place in the middle, or a little above it, and draws a panel there.
pub fn draw_box(
    frame: &mut Frame,
    targets: &mut Targets,
    area: Rect,
    size: (u16, u16),
    title: &str,
) -> Rect {
    let width = size.0.min(area.width);
    let height = size.1.min(area.height);
    let place = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 3,
        width,
        height,
    };
    frame.render_widget(Clear, place);
    // A click inside does nothing, instead of closing it.
    targets.push((place, Action::Scroll(0)));
    draw_panel(frame, place, panel(title).border_style(theme::ACCENT))
}

pub type Button = (&'static str, &'static str, Option<Action>);

fn draw_dialog(
    frame: &mut Frame,
    targets: &mut Targets,
    area: Rect,
    title: &str,
    text: Vec<Line<'static>>,
    buttons: &[Button],
) {
    let width = 64.min(area.width);
    let mut lines = Vec::new();
    for line in text {
        // Lines of one style can be broken, the others are short.
        if line.width() + 4 > width.into() {
            let style = line.spans.first().map_or(Style::new(), |span| span.style);
            let whole: String = line.spans.iter().map(|span| &*span.content).collect();
            let parts = wrap(&whole, usize::from(width.saturating_sub(4)));
            lines.extend(parts.into_iter().map(|part| Line::from(part).style(style)));
        } else {
            lines.push(line);
        }
    }
    let height = (lines.len() as u16).saturating_add(4);
    let inner = draw_box(frame, targets, area, (width, height), title);
    if inner.height < 2 {
        return;
    }
    let text = Rect {
        height: inner.height - 2,
        ..inner
    };
    frame.render_widget(Text::from(lines).fg(theme::TEXT), text);
    let bottom = Rect {
        y: inner.bottom() - 1,
        height: 1,
        ..inner
    };
    draw_keys(frame, targets, bottom, buttons);
}

pub fn draw_keys(frame: &mut Frame, targets: &mut Targets, area: Rect, buttons: &[Button]) {
    // Closer together where the last one would be cut off.
    let width = buttons
        .iter()
        .map(|(key, label, _)| key.chars().count() + label.chars().count() + 4)
        .sum::<usize>();
    let gap = match width.saturating_sub(3) <= area.width.into() {
        true => "   ",
        false => " ",
    };
    let mut parts = Vec::new();
    for (key, label, action) in buttons {
        parts.push((format!("{key} ").fg(theme::ACCENT).bold(), *action));
        parts.push((format!("{label}{gap}").fg(theme::TEXT), *action));
    }
    draw_buttons(frame, targets, area, parts);
}

fn draw_confirm(frame: &mut Frame, targets: &mut Targets, area: Rect, confirm: &Confirm) {
    let cancel = ("Esc", "Cancel", Some(Action::Close));
    match confirm {
        Confirm::End {
            target,
            gone,
            signal,
        } => {
            let mut text = vec![process(target), Line::default()];
            if *gone {
                text.push(Line::from("It has already ended.").fg(theme::GOOD));
                draw_dialog(frame, targets, area, "End this process?", text, &[cancel]);
                return;
            }
            let others = ("←→", "Signal", Some(Action::Adjust(1)));
            if let Some(signal) = *signal {
                let (send, about) = words(signal);
                text.push(Line::from(format!("Signal {}", signal.name())).fg(theme::TEXT));
                text.push(Line::from(about).fg(theme::DIM));
                let yes = ("Enter", send, Some(Action::Confirm(false)));
                let buttons = [yes, others, cancel];
                draw_dialog(frame, targets, area, "Send a signal?", text, &buttons);
                return;
            }
            text.push(
                Line::from("Ending asks it to close, so it can save its work.").fg(theme::DIM),
            );
            text.push(
                Line::from("Force ends it at once, and unsaved work is lost.").fg(theme::DIM),
            );
            let buttons = [
                ("y", "End", Some(Action::Confirm(false))),
                ("f", "Force", Some(Action::Confirm(true))),
                others,
                cancel,
            ];
            // Windows has no signals.
            let buttons: Vec<Button> = buttons
                .into_iter()
                .filter(|button| cfg!(unix) || button.2 != others.2)
                .collect();
            draw_dialog(frame, targets, area, "End this process?", text, &buttons);
        }
        Confirm::Priority {
            target,
            gone,
            now,
            nice,
        } => {
            let title = "Change the priority?";
            // A high nice value is a low priority.
            let (left, right) = match cfg!(windows) {
                true => ("Higher", "Lower"),
                false => ("Lower", "Higher"),
            };
            let mut text = vec![process(target), Line::default()];
            if *gone {
                text.push(Line::from("It has already ended.").fg(theme::GOOD));
                draw_dialog(frame, targets, area, title, text, &[cancel]);
                return;
            }
            text.push(Line::from(priority_name(*nice)).fg(theme::TEXT));
            text.push(
                Line::from(if cfg!(windows) {
                    "From High to Low. The lower, the more it lets others go first."
                } else {
                    "From -20 to 19. The higher, the more it lets others go first."
                })
                .fg(theme::DIM),
            );
            text.push(
                Line::from(if cfg!(windows) {
                    format!("It is {} now.", priority_name(*now))
                } else {
                    format!("It is {now} now. A lower number needs more rights.")
                })
                .fg(theme::DIM),
            );
            let buttons = [
                ("Enter", "Set", Some(Action::Confirm(false))),
                ("←", left, Some(Action::Adjust(-1))),
                ("→", right, Some(Action::Adjust(1))),
                cancel,
            ];
            draw_dialog(frame, targets, area, title, text, &buttons);
        }
        Confirm::Restart(name) => {
            let text = vec![
                Line::from(name.clone()).fg(theme::ACCENT).bold(),
                Line::default(),
                Line::from("It stops for a moment. This uses your own rights.").fg(theme::DIM),
            ];
            let buttons = [("y", "Restart", Some(Action::Confirm(false))), cancel];
            draw_dialog(
                frame,
                targets,
                area,
                "Restart this service?",
                text,
                &buttons,
            );
        }
        Confirm::RemoveRule { name, is_changed } => {
            let (title, about, yes) = if *is_changed {
                let about = "It comes with Pocketop, so the original comes back.";
                ("Undo the changes to this rule?", about, "Undo them")
            } else {
                (
                    "Remove this rule?",
                    "Nothing watches for this then.",
                    "Remove",
                )
            };
            let text = vec![
                Line::from(name.clone()).fg(theme::ACCENT).bold(),
                Line::default(),
                Line::from(about).fg(theme::DIM),
            ];
            let buttons = [("y", yes, Some(Action::Confirm(false))), cancel];
            draw_dialog(frame, targets, area, title, text, &buttons);
        }
        Confirm::Telemetry(state) => draw_telemetry(frame, targets, area, state),
        Confirm::RemoveReceiver(name) => {
            let about = "Rules that only go there go where the config says instead.";
            let text = vec![
                Line::from(name.clone()).fg(theme::ACCENT).bold(),
                Line::default(),
                Line::from("It gets no more messages, and its address is forgotten.")
                    .fg(theme::DIM),
                Line::from(about).fg(theme::DIM),
            ];
            let buttons = [("y", "Remove", Some(Action::Confirm(false))), cancel];
            let title = "Remove this receiver?";
            draw_dialog(frame, targets, area, title, text, &buttons);
        }
    }
}

/// The line that says which process a dialog is about.
fn process(target: &Target) -> Line<'static> {
    Line::from(vec![
        target.name.clone().fg(theme::ACCENT).bold(),
        format!("  PID {}", target.pid).fg(theme::TEXT).bold(),
    ])
}

/// The button for a signal, and what it does for somebody who does not know it by name.
fn words(signal: Signal) -> (&'static str, &'static str) {
    let same = "Each program decides what this means. Many end.";
    match signal {
        Signal::Hup => (
            "Send HUP",
            "Many services read their settings again. Other programs end.",
        ),
        Signal::Int => ("Send INT", "The same as Ctrl-C in its terminal."),
        Signal::Stop => ("Send STOP", "Freezes it until it gets CONT."),
        Signal::Cont => ("Send CONT", "Lets a frozen process go on."),
        Signal::Usr1 => ("Send USR1", same),
        Signal::Usr2 => ("Send USR2", same),
        Signal::Term => ("Send TERM", "Asks it to close, so it can save its work."),
        Signal::Kill => ("Send KILL", "Ends it at once, and unsaved work is lost."),
    }
}

fn draw_telemetry(frame: &mut Frame, targets: &mut Targets, area: Rect, state: &Telemetry) {
    let list = pocketop_telemetry::list();
    let on = |on| if on { "on" } else { "off" };
    let first = match state {
        Telemetry {
            chosen: true,
            usage,
            crashes,
            ..
        } => {
            let (usage, crashes) = (on(*usage), on(*crashes));
            format!("Usage data is {usage}. Crash reports are {crashes}.")
        }
        Telemetry {
            asks: Some(false), ..
        } => list.notice.clone(),
        _ => list.question.clone(),
    };
    let mut text = vec![
        Line::from(first).fg(theme::ACCENT).bold(),
        Line::default(),
        Line::from(&*list.why),
        Line::default(),
        Line::from(&*list.safe),
        Line::default(),
        Line::from("Exactly what is sent: pocketop telemetry show").fg(theme::DIM),
        Line::from("All about it: pocketop.damnlabs.com/privacy").fg(theme::DIM),
    ];
    if !state.in_file.is_empty() {
        let about = "What the config file turns off can only be turned on there.";
        text.push(Line::from(about).fg(theme::DIM));
    }
    let choices = telemetry_choices(state);
    let mut buttons: Vec<Button> = choices
        .into_iter()
        .map(|(key, label, action)| (key, label, Some(action)))
        .collect();
    buttons.push(("Esc", "Close", Some(Action::Close)));
    draw_dialog(frame, targets, area, "Usage data", text, &buttons);
}

fn draw_palette(frame: &mut Frame, targets: &mut Targets, area: Rect, palette: &mut Palette) {
    let size = (72, (area.height * 2 / 3).max(8));
    let inner = draw_box(frame, targets, area, size, "Commands");
    let mut rows = inner.rows();
    let Some(first) = rows.next() else { return };
    let typed = Line::from(vec![
        "› ".fg(theme::ACCENT).bold(),
        palette.typed.clone().fg(theme::TEXT),
        "█".fg(theme::ACCENT),
    ]);
    let count = Line::from(palette.found.len().to_string()).fg(theme::DIM);
    draw_split(frame, first, typed, count);

    let page = usize::from(inner.height.saturating_sub(1));
    palette.offset = palette
        .offset
        .clamp((palette.cursor + 1).saturating_sub(page), palette.cursor);
    let visible = palette.found.iter().enumerate().skip(palette.offset);
    for (line, (place, &index)) in rows.zip(visible) {
        let item = &palette.items[index];
        let mut left = Line::from(vec![
            format!("{:<9}", item.kind).fg(theme::DIM),
            item.text.clone().fg(theme::TEXT),
        ]);
        let mut right = Line::from(item.keys.clone()).fg(theme::ACCENT);
        if place == palette.cursor {
            frame
                .buffer_mut()
                .set_style(line, Style::new().bg(theme::SELECTED));
            left = left.bold();
            right = right.bold();
        }
        draw_split(frame, line, left, right);
        targets.push((line, Action::Choose(place)));
    }
    if palette.found.is_empty() {
        let line = Rect {
            y: (inner.y + 1).min(inner.bottom() - 1),
            height: 1,
            ..inner
        };
        frame.render_widget(Line::from("Nothing matches").fg(theme::DIM), line);
    }
}

fn draw_help(
    frame: &mut Frame,
    targets: &mut Targets,
    area: Rect,
    offset: &mut usize,
    place: Screen,
) {
    let line = |command: &Command| {
        Line::from(vec![
            format!("{:>14}  ", command.key_names()).fg(theme::ACCENT),
            command.about.fg(theme::TEXT),
        ])
    };
    let with_keys = COMMANDS.iter().filter(|command| !command.keys.is_empty());
    let (everywhere, here): (Vec<_>, Vec<_>) = with_keys
        .filter(|command| command.works_on(place))
        .partition(|command| command.on.is_empty());
    let mut lines = Vec::new();
    if !here.is_empty() {
        lines.push(Line::from(place.title()).fg(theme::ACCENT).bold());
        lines.extend(here.into_iter().map(line));
        lines.push(Line::default());
    }
    lines.push(Line::from("Everywhere").fg(theme::ACCENT).bold());
    lines.extend(everywhere.into_iter().map(line));
    lines.push(Line::default());
    lines.push(Line::from("Mouse").fg(theme::ACCENT).bold());
    for (what, does) in [
        ("Click", "Tabs, rows, column titles, and these hints"),
        ("Click again", "Open the selected row"),
        ("Click a graph", "Go back to that moment"),
        ("Wheel", "Scroll, or go through the time in the history"),
        ("Right click", "Zoom in there, in the history"),
        (
            "Middle click",
            "Zoom out, and so does the wheel on the ranges",
        ),
        ("Drag", "Move the timeline"),
    ] {
        lines.push(Line::from(vec![
            format!("{what:>14}  ").fg(theme::ACCENT),
            does.fg(theme::TEXT),
        ]));
    }

    let height = (lines.len() as u16 + 2).min(area.height);
    let width = lines.iter().map(Line::width).max().unwrap_or(0) as u16 + 4;
    let inner = draw_box(frame, targets, area, (width, height), "Keys");
    *offset = (*offset).min(lines.len().saturating_sub(inner.height.into()));
    let total = lines.len();
    let visible: Vec<Line> = lines.into_iter().skip(*offset).collect();
    frame.render_widget(Text::from(visible), inner);
    super::table::draw_scrollbar(frame, inner, *offset, total);
}

fn about(app: &App) -> Vec<Line<'static>> {
    let status = match (&app.source, &app.status.answer) {
        (Source::Agent { .. }, Some(status)) => status,
        (Source::Agent { .. }, None) => return vec!["Asking the agent…".into()],
        (Source::Starting, _) => return vec!["Looking for the agent…".into()],
        (Source::Here(problem), _) => {
            let mut text = vec![Line::from("This program reads all numbers itself.")];
            text.push(Line::default());
            match problem {
                Some(problem) => text.push(Line::from(problem.clone()).fg(theme::WARN)),
                None => text.push("No agent runs. History and alerts need one:".into()),
            }
            if problem.is_none() {
                text.push(Line::from("pocketop install").fg(theme::ACCENT).bold());
            }
            return text;
        }
    };
    let fact = |name: &str, text: String| {
        Line::from(vec![
            format!("{name:<10}").fg(theme::DIM),
            text.fg(theme::TEXT),
        ])
    };
    let running = (app.snapshot.time - status.started) / 1000;
    let version = match &status.update {
        Some(update) => format!("{}. {update} is out: pocketop update", status.version),
        None => status.version.clone(),
    };
    let mut text = vec![
        fact("Version", version),
        fact("System", status.system.clone()),
        fact("Running", format::duration(running.max(0) as u64)),
        fact(
            "Uses",
            format!(
                "{:.1}% of a core, {}",
                status.cpu,
                format::bytes(status.memory)
            ),
        ),
        fact("Recorded", format::bytes(status.database_bytes)),
    ];
    if let Some(oldest) = status.oldest {
        text.push(fact("Since", format::moment(oldest)));
    }
    if let Some(address) = &status.address {
        text.push(fact("Devices", address.clone()));
    }
    for problem in &status.problems {
        text.push(Line::default());
        text.push(Line::from(problem.clone()).fg(theme::WARN));
    }
    text
}
