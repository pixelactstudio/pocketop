//! What is wrong now on top, and below it what was wrong before, what is watched, and who gets told.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Text};

use super::table::{Look, draw_in, filter};
use super::{Choice, Targets, draw_agent_needed, draw_choices, panel, wrap};
use crate::app::{ALERT_PANES, Action, AlertPane, App};
use crate::theme;

pub fn draw(frame: &mut Frame, app: &mut App, targets: &mut Targets, area: Rect) {
    if !app.has_agent() {
        let what = "Alerts need the agent";
        draw_agent_needed(frame, app, area, what, "Alerts");
        return;
    }
    let alerts = &mut app.alerts;
    let rules = alerts.rules.answer.as_deref().unwrap_or_default();
    let events = alerts.events.answer.as_deref().unwrap_or_default();
    let receivers = alerts.receivers.answer.as_deref().unwrap_or_default();
    let look = |empty, pane, index| Look {
        now: app.snapshot.time,
        filtering: app.filtering && alerts.pane == pane,
        empty,
        focus: (alerts.pane != pane).then_some(Action::Pane(index)),
    };
    let quiet = match rules.iter().filter(|rule| rule.rule.on).count() {
        0 => "Nothing is wrong".to_owned(),
        count => format!("Nothing is wrong. {count} rules watch this machine"),
    };
    let firing_look = look(&quiet, AlertPane::Firing, 0);
    let events_look = look(
        alerts
            .events
            .problem
            .as_deref()
            .unwrap_or("No alert has fired yet"),
        AlertPane::History,
        1,
    );
    let rules_look = look(
        alerts
            .rules
            .problem
            .as_deref()
            .unwrap_or("There are no rules"),
        AlertPane::Rules,
        2,
    );
    let receivers_look = look(
        alerts
            .receivers
            .problem
            .as_deref()
            .unwrap_or("Press a to add one, such as ntfy, Telegram, Discord or email"),
        AlertPane::Receivers,
        3,
    );

    let lines = (alerts.firing.len() as u16 + 3).clamp(4, (area.height / 2).max(4));
    let warning = if alerts.has_no_receiver() {
        let key = if alerts.pane == AlertPane::Receivers {
            "a"
        } else {
            "m"
        };
        let text = format!(
            "Alerts are only shown here, nobody gets a message. Press {key} to add a receiver"
        );
        wrap(&text, area.width.saturating_sub(4).into())
    } else {
        Vec::new()
    };
    let [now, hint, below] = Layout::vertical([
        Constraint::Length(lines),
        Constraint::Length(warning.len() as u16),
        Constraint::Min(0),
    ])
    .areas(area);
    if !warning.is_empty() {
        let text: Vec<Line> = warning.into_iter().map(Line::from).collect();
        let place = Rect {
            x: hint.x + 2,
            width: hint.width.saturating_sub(4),
            ..hint
        };
        frame.render_widget(Text::from(text).fg(theme::WARN), place);
        targets.push((hint, Action::NewReceiver));
    }
    let titled = |filter| {
        let block = panel("");
        match filter {
            Some(filter) => block.title_bottom(filter),
            None => block,
        }
    };
    let block = titled(filter(&alerts.firing_table, firing_look.filtering));
    let (table, items) = (&mut alerts.firing_table, &alerts.firing);
    draw_in(frame, targets, now, block, table, items, firing_look);
    match alerts.pane {
        AlertPane::Rules => {
            let block = titled(filter(&alerts.rules_table, rules_look.filtering));
            let table = &mut alerts.rules_table;
            draw_in(frame, targets, below, block, table, rules, rules_look);
        }
        AlertPane::Receivers => {
            let block = titled(filter(&alerts.receivers_table, receivers_look.filtering));
            let table = &mut alerts.receivers_table;
            draw_in(
                frame,
                targets,
                below,
                block,
                table,
                receivers,
                receivers_look,
            );
        }
        AlertPane::Firing | AlertPane::History => {
            let block = titled(filter(&alerts.events_table, events_look.filtering));
            let table = &mut alerts.events_table;
            draw_in(frame, targets, below, block, table, events, events_look);
        }
    }

    let counts = [
        alerts.firing.len(),
        events.len(),
        rules.len(),
        receivers.len(),
    ];
    let choices = |panes: std::ops::Range<usize>| {
        panes.map(|index| {
            let (name, pane) = ALERT_PANES[index];
            let name = format!("{name} {}", counts[index]);
            let choice = if alerts.pane == AlertPane::Firing && pane == AlertPane::History {
                Choice::Shown
            } else {
                (alerts.pane == pane).into()
            };
            (name, choice, Action::Pane(index))
        })
    };
    for (area, panes) in [(now, 0..1), (below, 1..4)] {
        let border = Rect {
            x: area.x + 2,
            width: area.width.saturating_sub(4),
            height: area.height.min(1),
            ..area
        };
        draw_choices(frame, targets, border, choices(panes));
    }
}
