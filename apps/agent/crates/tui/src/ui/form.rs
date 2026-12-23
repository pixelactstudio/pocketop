//! Draws the forms of the alerts: the fields on top, and below them what helps with the one that
//! has the keys.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};

use super::overlay::{Button, draw_box, draw_keys};
use super::{Choice, Targets, draw_choices, draw_split, wrap};
use crate::app::Action;
use crate::form::{Field, Form, Value};
use crate::theme;

/// The mark in front, the label and a space.
const LABEL: u16 = 12;

pub fn draw(frame: &mut Frame, targets: &mut Targets, area: Rect, form: &mut Form) {
    let count = form.fields.len() as u16;
    // Always the same height, so nothing jumps while someone types.
    let help = if form.is_rule() { 11 } else { 6 };
    let size = (76, count + help + 5);
    let inner = draw_box(frame, targets, area, size, &form.title());
    let [fields, _, help, _, bottom] = Layout::vertical([
        Constraint::Length(count.min(inner.height.saturating_sub(6)).max(1)),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    let first = (form.focus + 1).saturating_sub(fields.height.into());
    for (row, place) in fields.rows().zip(first..form.fields.len()) {
        draw_field(frame, targets, row, form, place);
    }
    draw_help(frame, targets, help, form);

    let buttons: &[Button] = if form.leaving {
        &[
            (
                "y",
                "Throw away what you typed",
                Some(Action::Confirm(false)),
            ),
            ("Esc", "Go on typing", Some(Action::Close)),
        ]
    } else if form.saving.is_some() {
        &[
            ("", "Saving…", None),
            ("Esc", "Cancel", Some(Action::Close)),
        ]
    } else if form.is_read_only() {
        &[
            ("Tab", "Next field", None),
            ("Esc", "Close", Some(Action::Close)),
        ]
    } else {
        &[
            ("Ctrl-S", "Save", Some(Action::Save)),
            ("Tab", "Next field", None),
            ("Esc", "Cancel", Some(Action::Close)),
        ]
    };
    draw_keys(frame, targets, bottom, buttons);
}

fn draw_field(frame: &mut Frame, targets: &mut Targets, row: Rect, form: &Form, place: usize) {
    let field = &form.fields[place];
    let is_focus = form.focus == place;
    targets.push((row, Action::Field(place)));
    let [label, value] =
        Layout::horizontal([Constraint::Length(LABEL), Constraint::Min(0)]).areas(row);

    let is_wrong = !field.fixed && !is_empty(field) && form.mistake(place).is_some();
    let mark = match (is_wrong, is_focus) {
        (true, _) => "! ".fg(theme::BAD).bold(),
        (false, true) => "› ".fg(theme::ACCENT).bold(),
        (false, false) => "  ".into(),
    };
    let name = if is_focus {
        field.label.fg(theme::ACCENT).bold()
    } else {
        field.label.fg(theme::DIM)
    };
    frame.render_widget(Line::from(vec![mark, name]), label);

    let choices: Vec<(String, Choice)> = match &field.value {
        Value::Text(text) => {
            return draw_text(frame, value, form, place, text);
        }
        Value::Secret(text) => {
            let dots = "•".repeat(text.chars().count());
            return draw_text(frame, value, form, place, &dots);
        }
        Value::One(names, at) => {
            let names = names.iter().enumerate();
            names
                .map(|(index, name)| {
                    let choice = match (index == *at, is_focus) {
                        (true, true) => Choice::Active,
                        (true, false) => Choice::Shown,
                        _ => Choice::Other,
                    };
                    ((*name).to_owned(), choice)
                })
                .collect()
        }
        Value::To(to) => {
            let names = form.choices(to).into_iter().enumerate();
            names
                .map(|(index, (name, chosen))| {
                    let choice = match (is_focus && index == form.cursor, chosen) {
                        (true, _) => Choice::Active,
                        (_, true) => Choice::Shown,
                        _ => Choice::Other,
                    };
                    let mark = if chosen { "x" } else { " " };
                    (format!("[{mark}] {name}"), choice)
                })
                .collect()
        }
    };
    // The first ones make place for the one that is chosen.
    let at = choices
        .iter()
        .position(|(_, choice)| *choice == Choice::Active);
    let mut first = 0;
    if let Some(at) = at {
        let width = |choices: &[(String, Choice)]| -> usize {
            let names = choices.iter();
            names.map(|(name, _)| Span::raw(name).width() + 2).sum()
        };
        while first < at && width(&choices[first..=at]) > value.width.into() {
            first += 1;
        }
    }
    let choices = choices.into_iter().enumerate().skip(first);
    let choices = choices.map(|(index, (name, choice))| (name, choice, Action::Mark(place, index)));
    draw_choices(frame, targets, value, choices);
}

fn is_empty(field: &Field) -> bool {
    match &field.value {
        Value::Text(text) | Value::Secret(text) => text.is_empty(),
        _ => false,
    }
}

fn draw_text(frame: &mut Frame, area: Rect, form: &Form, place: usize, text: &str) {
    let field = &form.fields[place];
    let has_cursor = form.focus == place && !field.fixed;
    if text.is_empty() {
        let cursor = if has_cursor { "█ " } else { "" };
        let empty = Line::from(vec![cursor.fg(theme::ACCENT), field.empty.fg(theme::DIM)]);
        frame.render_widget(empty, area);
        return;
    }
    // In characters. A secret has a dot for each of its own.
    let cursor = match &field.value {
        Value::Text(text) | Value::Secret(text) if has_cursor => {
            text[..form.cursor].chars().count()
        }
        _ => 0,
    };
    let wrong = form.marked(place);
    let letters: Vec<(char, usize)> = text
        .chars()
        .map(|char| {
            (
                char,
                Span::raw(char.encode_utf8(&mut [0; 4]) as &str).width(),
            )
        })
        .collect();
    // As much before the cursor as fits.
    let mut free = usize::from(area.width).saturating_sub(2);
    let before = letters[..cursor.min(letters.len())].iter().rev();
    let fitting = before.take_while(|(_, width)| {
        let fits = *width <= free;
        free = free.saturating_sub(*width);
        fits
    });
    let first = cursor - fitting.count();
    let spans = letters.iter().enumerate().skip(first);
    let spans = spans.take(area.width.into()).map(|(index, (char, _))| {
        let mut style = Style::new().fg(theme::TEXT);
        if wrong.contains(&index) && !field.fixed {
            style = style.fg(theme::BAD).underlined();
        }
        if has_cursor && index == cursor {
            style = style.fg(theme::ACCENT).reversed();
        }
        Span::styled(char.to_string(), style)
    });
    let mut line: Line = spans.collect();
    if has_cursor && cursor == letters.len() {
        line.push_span("█".fg(theme::ACCENT));
    }
    frame.render_widget(line, area);
}

fn draw_help(frame: &mut Frame, targets: &mut Targets, area: Rect, form: &mut Form) {
    let width = usize::from(area.width);
    let mut lines: Vec<Line> = Vec::new();
    let mut say = |text: &str, color: Color, most: usize| {
        let text = wrap(text, width).into_iter().take(most);
        lines.extend(text.map(|line| Line::from(line).fg(color)));
    };
    let field = &form.fields[form.focus];
    if form.is_read_only() {
        let path = pocketop_config::path();
        let text = format!("From {}, and can only be changed there.", path.display());
        say(&text, theme::WARN, 3);
        if let Value::Text(text) = &field.value
            && Span::raw(text).width() > width.saturating_sub(LABEL.into())
        {
            say(text, theme::TEXT, usize::MAX);
        }
    } else {
        if form.is_replacement() {
            let text = "The agent never shows addresses and tokens, so fill in everything again.";
            say(text, theme::WARN, 2);
        }
        if let Some(problem) = &form.problem {
            say(problem, theme::BAD, 5);
        } else if form.list.is_empty()
            && !field.fixed
            && !is_empty(field)
            && let Some(mistake) = form.mistake(form.focus)
        {
            say(&mistake, theme::WARN, 2);
        }
    }
    if !form.is_read_only() || matches!(field.value, Value::To(None)) {
        let hint = form.hint();
        let hint = if form.is_read_only() {
            hint.trim_start_matches("← and → move, Space chooses. ")
        } else {
            &hint
        };
        say(hint, theme::DIM, 2);
    }
    let used = (lines.len() as u16).min(area.height);
    frame.render_widget(Text::from(lines), area);

    let list = Rect {
        y: area.y + used,
        height: area.height - used,
        ..area
    };
    let page = usize::from(list.height);
    if let Some(pick) = form.pick
        && page > 0
    {
        let first = (pick + 1).saturating_sub(page);
        form.offset = form.offset.clamp(first, pick);
    }
    let shown = form.list.iter().enumerate().skip(form.offset);
    for (row, (index, one)) in list.rows().zip(shown) {
        let mut about = Line::from(format!("  {}", one.about)).fg(theme::TEXT);
        if form.pick == Some(index) {
            frame
                .buffer_mut()
                .set_style(row, Style::new().bg(theme::SELECTED));
            about = Line::from(format!("› {}", one.about))
                .fg(theme::ACCENT)
                .bold();
        }
        draw_split(frame, row, about, Line::from(one.example).fg(theme::DIM));
        targets.push((row, Action::Choose(index)));
    }
    super::table::draw_scrollbar(frame, list, form.offset, form.list.len());
}
