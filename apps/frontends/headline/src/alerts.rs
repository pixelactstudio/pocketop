//! What needs a look now, the rules that watch the machine, and what they said before.

use kit::clock;
use kit::{Alert, Event, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph::{piles, track};
use crate::grid::{Stack, inside, split};
use crate::paint::{
    DIM, GROUND, HIGH, IN, LIT, TEXT, WARN, bold, ground, mix, put, right, width, wrap,
};
use crate::shell::{color_of, no_agent};
use crate::words::{ago, bytes, count};
use crate::{events, history};

impl App {
    /// The alerts that are firing, worst first.
    pub fn alerts(&self) -> Vec<Alert> {
        let mut all = self.model.extra.alerts.clone();
        all.sort_by_key(|alert| {
            let trouble = Trouble::of(&alert.severity);
            std::cmp::Reverse((trouble, alert.since))
        });
        all.retain(|alert| self.is_wanted(&[&alert.rule, &alert.subject, &alert.message]));
        all
    }

    /// The places of the rules that fit what one searches for.
    fn rules(&self) -> Vec<usize> {
        let rules = self.model.extra.rules.iter().enumerate();
        let is_wanted =
            |rule: &kit::Rule| self.is_wanted(&[&rule.settings.name, &rule.settings.when]);
        rules
            .filter(|(_, rule)| is_wanted(rule))
            .map(|(at, _)| at)
            .collect()
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool) {
    let mut stack = Stack::new(body, airy);
    if !app.has_agent() {
        app.scroll(Vec::new(), 1);
        return without_agent(app, buf, &mut stack, inside(body).width);
    }
    history::prepare(app, body);
    let firing = app.alerts();
    let rules = app.rules();
    let alerts = (0..firing.len()).map(Pick::Alert);
    let all = alerts.chain(rules.iter().map(|at| Pick::Rule(*at)));
    app.scroll(all.collect(), usize::from(body.height));

    let each: u16 = if body.height >= 30 { 3 } else { 2 };
    let wanted = firing.len() as u16 * each + 4 - each;
    let area = stack.panel(buf, wanted.max(3).min(body.height / 2));
    firing_now(app, buf, area, &firing, each);
    let wanted = rules.len() as u16 + 1;
    let area = stack.panel(buf, wanted.max(2).min(stack.left()));
    list_rules(app, buf, area, &rules, &firing);
    if stack.left() >= 3 {
        let area = stack.panel(buf, stack.left());
        earlier(app, buf, inside(area));
    }
}

fn without_agent(app: &App, buf: &mut Buffer, stack: &mut Stack, room: u16) {
    const MORE: &str = "It follows rules such as “disk almost full” all the time, also when nobody \
                        looks, and can send what it finds to your phone.";
    let mut lines = wrap(&no_agent(app, "there are no alerts"), room);
    lines.extend(wrap(MORE, room));
    let area = inside(stack.panel(buf, lines.len() as u16 + 1));
    bold(
        buf,
        area.x,
        area.y,
        room,
        "NOBODY WATCHES THIS MACHINE",
        HIGH,
    );
    for (y, line) in (area.y + 1..area.bottom()).zip(&lines) {
        put(buf, area.x, y, room, line, TEXT);
    }
}

fn firing_now(app: &mut App, buf: &mut Buffer, area: Rect, firing: &[Alert], each: u16) {
    if area.height < 3 {
        return;
    }
    let row = inside(area);
    let x = bold(buf, row.x, area.y, 20, "NEEDS A LOOK NOW", HIGH) + 3;
    let rules = app.model.extra.rules.iter();
    let watching = count(
        rules.filter(|rule| rule.on).count(),
        "rule watches",
        "rules watch",
    );
    let text = format!("{watching} this machine");
    let text = app.model.extra.missing.or_brief(kit::Topic::Rules, text);
    put(buf, x, area.y, 60, &text, DIM);
    if firing.is_empty() {
        put(
            buf,
            row.x,
            area.y + 2,
            row.width,
            "Nothing. All is well.",
            TEXT,
        );
    }
    for (n, alert) in firing.iter().enumerate() {
        let y = area.y + 2 + n as u16 * each;
        if y + 1 >= area.bottom() {
            break;
        }
        let spot = Rect {
            y,
            height: 2,
            ..area
        };
        let pick = Pick::Alert(n);
        if app.picked == Some(pick) {
            ground(buf, spot, LIT);
        }
        let color = color_of(Trouble::of(&alert.severity));
        put(buf, row.x, y, 1, "▌", color);
        put(buf, row.x, y + 1, 1, "▌", color);
        let since = clock::text(alert.since, "since %a %-d %b %H:%M");
        let room = row.width.saturating_sub(width(&since) + 4);
        bold(buf, row.x + 2, y, room, &alert.message, color);
        right(buf, row.right(), y, &since, TEXT);
        let long = ago((app.model.now.time - alert.since) / 1000);
        let text = format!(
            "{} for {long}, from the rule “{}”",
            alert.severity, alert.rule
        );
        let hint = "enter shows that time";
        let end = put(buf, row.x + 2, y + 1, row.width - 2, &text, TEXT);
        if end + width(hint) + 2 < row.right() {
            right(buf, row.right(), y + 1, hint, DIM);
        }
        app.hit(spot, Hit::Pick(pick));
    }
}

/// The rules, with their limits as they stand in the settings. Each has a switch.
fn list_rules(app: &mut App, buf: &mut Buffer, area: Rect, rules: &[usize], firing: &[Alert]) {
    let row = inside(area);
    let is_wide = row.width >= 170;
    let (names, last, to) = match row.width {
        170.. => (50, 88, 60),
        _ => (33, 27, 17),
    };
    let (when, last, to) = (row.x + names, row.right() - last, row.right() - to);
    let has_columns = row.width >= 90;
    let x = bold(buf, row.x, row.y, 20, "RULES", HIGH) + 3;
    put(buf, x, row.y, 24, "enter switches one", DIM);
    if has_columns {
        put(buf, when, row.y, 20, "warns when", DIM);
        let word = if is_wide { "for at least" } else { "lasting" };
        put(buf, last, row.y, 12, word, DIM);
        put(buf, to, row.y, 13, "tells", DIM);
    }
    let fits = usize::from(area.height).saturating_sub(1);
    let picked = rules
        .iter()
        .position(|at| app.picked == Some(Pick::Rule(*at)));
    let first = picked.map_or(0, |at| (at + 1).saturating_sub(fits));
    for (y, at) in (row.y + 1..).zip(rules.iter().skip(first).take(fits)) {
        let rule = app.model.extra.rules[*at].clone();
        let set = &rule.settings;
        let spot = Rect {
            y,
            height: 1,
            ..area
        };
        if app.picked == Some(Pick::Rule(*at)) {
            ground(buf, spot, LIT);
        }
        app.hit(spot, Hit::Pick(Pick::Rule(*at)));
        let switch = Rect::new(row.x, y, 6, 1);
        let (knob, word, color) = if rule.on {
            ("━●", "on", IN[1])
        } else {
            ("●━", "off", DIM)
        };
        put(buf, row.x, y, 2, knob, color);
        put(buf, row.x + 3, y, 3, word, if rule.on { TEXT } else { DIM });
        app.hit(switch, Hit::Rule(*at));
        let fires = firing.iter().find(|alert| alert.rule == set.name);
        let color = match fires {
            Some(alert) => color_of(Trouble::of(&alert.severity)),
            None if rule.on => HIGH,
            None => DIM,
        };
        put(buf, row.x + 8, y, names - 10, &set.name, color);
        let words = kit::condition(&set.when, bytes);
        if !has_columns {
            put(buf, when, y, row.right() - when, &words, TEXT);
            continue;
        }
        put(buf, when, y, last - when - 2, &words, TEXT);
        let lasting = set.lasting.as_deref().unwrap_or("at once");
        put(buf, last, y, 8, lasting, DIM);
        let whom = match (rule.on, rule.goes_to.is_empty()) {
            (false, _) => "switched off".into(),
            (_, true) => "only this page".into(),
            _ => rule.goes_to.join(", "),
        };
        let color = if rule.on { TEXT } else { DIM };
        put(buf, to, y, row.right() - to, &whom, color);
    }
    if rules.is_empty() {
        let text = if app.filter.is_empty() {
            app.model
                .extra
                .missing
                .or(kit::Topic::Rules, "There are none.")
        } else {
            "None has this name.".into()
        };
        put(buf, row.x, row.y + 1, row.width, &text, TEXT);
    }
}

fn earlier(app: &mut App, buf: &mut Buffer, area: Rect) {
    let past = &app.history.past;
    let all = if past.whole.events.is_empty() {
        &app.model.extra.events
    } else {
        &past.whole.events
    };
    let mut events: Vec<Event> = all
        .iter()
        .filter(|event| event.kind.starts_with("alert"))
        .cloned()
        .collect();
    events.sort_by_key(|event| std::cmp::Reverse(event.time));
    let x = bold(buf, area.x, area.y, 20, "EARLIER", HIGH) + 3;
    if events.is_empty() {
        let text = app
            .model
            .extra
            .missing
            .or(kit::Topic::Events, "No rule spoke before.");
        put(buf, area.x, area.y + 1, area.width, &text, TEXT);
        return;
    }
    let mut top = area.y + 1;
    let months = months(&events, past.oldest, past.now);
    let has_months = area.height >= 18 && months.len() >= 3;
    if has_months {
        let rows = if area.height >= 34 { 6 } else { 4 };
        let spot = Rect {
            y: area.y + 2,
            height: rows,
            ..area
        };
        draw_months(buf, spot, &months);
        top += rows + 2;
    }
    let text = if has_months {
        "how often in each month, then newest first"
    } else {
        "newest first"
    };
    put(buf, x, area.y, 50, text, DIM);
    let rows = Rect {
        y: top,
        height: area.bottom().saturating_sub(top),
        ..area
    };
    events::list(app, buf, rows, &events);
}

/// How often a rule spoke in each of the last 13 months: name and count.
fn months(events: &[Event], from: i64, to: i64) -> Vec<(String, usize)> {
    let month_of = |time: i64| {
        let date = clock::date(time);
        i32::from(date.year()) * 12 + i32::from(date.month()) - 1
    };
    let mut months: Vec<(i32, String, usize)> = Vec::new();
    let mut date = clock::date(from).first_of_month();
    while date <= clock::date(to) {
        let start = clock::start_of(date);
        months.push((month_of(start), clock::text(start, "%b"), 0));
        let Ok(next) = date.last_of_month().tomorrow() else {
            break;
        };
        date = next;
    }
    for event in events.iter().filter(|event| event.kind == "alertFiring") {
        let own = month_of(event.time);
        if let Some(month) = months.iter_mut().find(|month| month.0 == own) {
            month.2 += 1;
        }
    }
    let skip = months.len().saturating_sub(13);
    let all = months.into_iter().skip(skip);
    all.map(|(_, name, count)| (name, count)).collect()
}

fn draw_months(buf: &mut Buffer, area: Rect, months: &[(String, usize)]) {
    let most = months.iter().map(|month| month.1).max().unwrap_or(0).max(1);
    let graph = Rect {
        height: area.height - 1,
        ..area
    };
    let y = graph.bottom();
    for (card, (name, count)) in split(graph, months.len() as u16).into_iter().zip(months) {
        track(buf, card);
        let part = *count as f64 / most as f64;
        let pile = vec![(mix(WARN, GROUND, 0.25), part)];
        piles(buf, card, &vec![pile; usize::from(card.width)]);
        put(buf, card.x, y, 3, name, DIM);
        right(buf, card.right(), y, &count.to_string(), HIGH);
    }
}
