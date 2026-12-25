//! What needs a look now, how it came to that, the rules that watch the machine, and when they spoke
//! before.

use kit::clock::DAY;
use kit::{Alert, Event, Point, Rule, Trouble, condition};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::land;
use crate::lists;
use crate::paint::*;
use crate::processes::{find_button, top};
use crate::records::slots;
use crate::scene::Axis;
use crate::sheets;
use crate::stage::{Head, heading, mood, shelf};
use crate::words::{bytes, count, per_second, short, to_minutes, weekday, width};

/// What fires now, the worst first.
pub fn firing(app: &App) -> Vec<Alert> {
    let mut all = app.extra().alerts.clone();
    all.sort_by_key(|alert| {
        let trouble = Trouble::of(&alert.severity);
        std::cmp::Reverse((trouble, alert.since))
    });
    all.retain(|alert| app.fits_filter(&[&alert.rule, &alert.subject, &alert.message]));
    all
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.order.clear();
    let mood = mood(app, Page::Alerts);
    let number = app.extra().alerts.len();
    let rules = app.extra().rules.iter().filter(|rule| rule.on).count();
    let watch = format!(
        "{} this machine",
        count(rules, "rule watches", "rules watch")
    );
    let watch = app.extra().missing.or_brief(kit::Topic::Rules, watch);
    let (about, says) = match () {
        () if !app.has_agent() => ("", vec![("Nobody watches this machine.".into(), TEXT)]),
        () if number == 0 => ("none now", vec![(watch, TEXT)]),
        () => ("now", vec![(watch, TEXT)]),
    };
    let head = Head {
        number: number.to_string(),
        unit: "",
        title: if number == 1 { "Alert" } else { "Alerts" }.into(),
        about: about.into(),
        says,
        facts: Vec::new(),
    };
    let (y, (x, row)) = top(buf, area, &head, mood);
    let body = Rect {
        y,
        height: area.bottom() - y,
        ..area
    };
    if !app.has_agent() {
        sheets::no_agent(
            app,
            buf,
            body,
            "There are no alerts without the agent.",
            mood,
        );
        app.scroll(Vec::new(), 1);
        return;
    }
    let spot = button(buf, x, row, "space switch a rule", false, mood);
    app.hit(spot, Hit::Key(KeyCode::Char(' ')));
    find_button(app, buf, spot.right() + 1, row, area, mood);
    app.past.need(area.width.into());
    let y = now(app, buf, body);
    let y = rules_part(app, buf, body, y);
    earlier(app, buf, body, y);
    // The page does not scroll as a whole, so everything in sight can be picked.
    let order = std::mem::take(&mut app.order);
    let fits = order.len();
    app.scroll(order, fits);
}

/// Metric and limit of a rule that compares a number.
fn limit_of(rule: &Rule) -> Option<(&str, f64)> {
    let mut words = rule.settings.when.split_whitespace();
    let (metric, sign, limit) = (words.next()?, words.next()?, words.next()?);
    let limit: f64 = limit.parse().ok()?;
    (sign.starts_with('>') && limit > 0.0).then_some((metric, limit))
}

/// What needs a look, each with its way to there. Returns the row after it, as all parts of this page do.
fn now(app: &mut App, buf: &mut Buffer, body: Rect) -> u16 {
    let firing = firing(app);
    let mut y = body.y;
    let room = body.width - 4;
    if firing.is_empty() {
        let text = if app.extra().alerts.is_empty() {
            "No rule has anything to say now."
        } else {
            "None of them has this name."
        };
        bold(buf, body.x + 2, y + 1, room, text, HIGH);
        return y + 3;
    }
    for (n, alert) in firing.iter().enumerate() {
        let records = behind(app, alert);
        let high = match body.height {
            _ if records.is_none() => 0,
            0..34 => 0,
            34..56 => 5,
            _ => 12,
        };
        // The rules need some room too.
        if y + high + 8 >= body.bottom() && n > 0 {
            let text = format!("and {} more", firing.len() - n);
            put(buf, body.x + 2, y, room, &text, HIGH);
            return y + 2;
        }
        let pick = Pick::Alert(n);
        let color = trouble(Trouble::of(&alert.severity));
        let spot = Rect {
            y,
            height: 3 + high,
            ..body
        };
        let is_on = app.picked.as_ref() == Some(&pick);
        fill(buf, spot, mix(GROUND, color, if is_on { 0.3 } else { 0.1 }));
        for y in spot.top()..spot.bottom() {
            sign(buf, spot.x, y, "▌", color);
        }
        let x = bold(buf, body.x + 2, y, room, &alert.message, color) + 2;
        let ago = short((app.model.now.time - alert.since) / 1000);
        let end = body.right() - 2;
        put(
            buf,
            x,
            y,
            end.saturating_sub(x),
            &format!("for {ago}"),
            HIGH,
        );
        let since = format!("{} {}", weekday(alert.since), to_minutes(alert.since));
        let word = &alert.severity;
        let text = format!("{word} since {since}, by the rule “{}”", alert.rule);
        put(buf, body.x + 2, y + 1, room, &text, TEXT);
        if n == 0 && width(&text) + 40 < room {
            right(buf, end, y + 1, "enter shows in History when it began", DIM);
        }
        app.hit(spot, Hit::Pick(pick.clone()));
        app.order.push(pick);
        if let Some((points, limit)) = records.filter(|_| high > 0) {
            let graph = Rect {
                y: y + 2,
                height: high,
                ..body
            };
            trend(app, buf, graph, &points, limit, color);
        }
        y = spot.bottom();
    }
    y
}

/// The records behind an alert and its limit, over the whole archive, when it is about a percentage.
fn behind(app: &App, alert: &Alert) -> Option<(Vec<Point>, f64)> {
    let mut rules = app.extra().rules.iter();
    let rule = rules.find(|rule| rule.settings.name == alert.rule)?;
    let (metric, limit) = limit_of(rule)?;
    let mut all = app.past.whole.series.iter();
    let series = all.find(|series| {
        let is_meant = series.label == alert.subject || series.label.is_empty();
        series.metric == metric && metric.ends_with("percent") && is_meant
    })?;
    Some((series.points.clone(), limit))
}

/// How it came to this: a percentage over the whole archive, and its limit.
fn trend(app: &App, buf: &mut Buffer, area: Rect, points: &[Point], limit: f64, color: Rgb) {
    let (from, to) = (app.past.oldest, app.past.now);
    let graph = Rect {
        height: area.height - 1,
        ..area
    };
    let step = (to - from) as f64 / f64::from(graph.width.max(1));
    let axis = Axis::new(from, step, graph.width);
    let mood = mood(app, Page::Now(crate::app::Part::Disk));
    fill(buf, graph, mix(GROUND, color, 0.05));
    land::marks(buf, graph, &axis);
    let slots = slots(points, from, to, graph.width);
    for (x, slot) in (graph.x..).zip(slots) {
        if let Some((value, _)) = slot {
            let tone = if value >= limit {
                color
            } else {
                mix(mood, GROUND, 0.25)
            };
            land::pile(buf, x, graph, &[(value / 100.0, tone)], false);
        }
    }
    let row = graph.bottom()
        - 1
        - ((limit / 100.0 * f64::from(graph.height)) as u16).min(graph.height - 1);
    for x in graph.left()..graph.right() {
        if buf.cell((x, row)).is_some_and(|cell| cell.symbol() == " ") {
            sign(buf, x, row, "╌", HIGH);
        }
    }
    over(buf, area.x + 2, row, &format!("limit {limit:.0}%"), true);
    let times = Rect {
        y: graph.bottom(),
        height: 1,
        ..area
    };
    land::times(buf, times, &axis, None, color);
}

/// Where the parts of a rule stand.
struct RuleCols {
    name: u16,
    when: u16,
    graph: Option<Rect>,
    number: u16,
    tells: u16,
}

impl RuleCols {
    /// `longest` is the width of the longest condition.
    fn new(area: Rect, longest: u16) -> Self {
        let wide = area.width - 4;
        let (name, when, number, tells) = match wide {
            0..76 => (22, wide.saturating_sub(22), 0, 0),
            76..120 => (24, 40, 8, 0),
            _ => (30, 52, 10, 18),
        };
        let left = wide.saturating_sub(name + when + number + tells);
        // A long condition gets what the graphs can spare.
        let more = (longest + 2)
            .saturating_sub(when)
            .min(left.saturating_sub(18));
        let (when, left) = (when + more, left - more);
        let x = area.x + 2;
        Self {
            name: x,
            when: x + name,
            graph: (left >= 10).then(|| Rect::new(x + name + when, 0, left - 1, 1)),
            number: x + name + when + left + number,
            tells: x + name + when + left + number + 2,
        }
    }
}

fn rules_part(app: &mut App, buf: &mut Buffer, body: Rect, y: u16) -> u16 {
    if y + 3 > body.bottom() {
        return y;
    }
    let mood = mood(app, Page::Services);
    let is_shown = |rule: &&Rule| app.fits_filter(&[&rule.settings.name, &rule.settings.when]);
    let rules: Vec<Rule> = app.extra().rules.iter().filter(is_shown).cloned().collect();
    let left = body.bottom() - y - 1;
    // With room, each rule has two rows, and its graph more height.
    let each = if left > rules.len() as u16 * 2 + 8 {
        2
    } else {
        1
    };
    let longest = rules.iter().map(|rule| {
        let settings = &rule.settings;
        let lasting = settings.lasting.as_ref().map_or(0, |time| width(time) + 6);
        width(&condition(&settings.when, bytes)) + if each == 1 { lasting } else { 0 }
    });
    let places = RuleCols::new(body, longest.max().unwrap_or(0));
    let head = Rect {
        y,
        height: 1,
        ..body
    };
    fill(buf, head, mix(GROUND, mood, 0.13));
    heading(buf, head, y, "RULES", "", mood);
    put(buf, places.when, y, 20, "speaks when", DIM);
    if let Some(graph) = places.graph {
        let words = if graph.width >= 30 {
            "its value in the last 24 hours"
        } else {
            "last 24 h"
        };
        put(buf, graph.x, y, graph.width, words, DIM);
        right(buf, places.number, y, "highest", DIM);
        if places.tells + 6 < body.right() {
            put(
                buf,
                places.tells,
                y,
                body.right() - places.tells,
                "tells",
                DIM,
            );
        }
    }
    let mut row = y + 1;
    for rule in rules.iter().take(usize::from(left / each)) {
        let spot = Rect {
            y: row,
            height: each,
            ..body
        };
        one_rule(app, buf, spot, rule, &places, mood);
        row += each;
    }
    if rules.is_empty() {
        let text = app
            .extra()
            .missing
            .or(kit::Topic::Rules, "There are no rules like that.");
        let room = body.right().saturating_sub(places.name + 1);
        put(buf, places.name, row, room, &text, DIM);
        row += 1;
    }
    row
}

fn one_rule(
    app: &mut App,
    buf: &mut Buffer,
    spot: Rect,
    rule: &Rule,
    places: &RuleCols,
    mood: Rgb,
) {
    let settings = &rule.settings;
    let pick = Pick::Rule(settings.name.clone());
    let y = spot.y;
    if app.picked.as_ref() == Some(&pick) {
        fill(buf, spot, mix(GROUND, mood, 0.3));
    }
    app.hit(spot, Hit::Pick(pick.clone()));
    app.order.push(pick);
    // A click on the switch turns the rule on or off.
    app.hit(Rect { width: 6, ..spot }, Hit::Rule(settings.name.clone()));
    let mut alerts = app.extra().alerts.iter();
    let firing = alerts.find(|alert| alert.rule == settings.name);
    let firing = firing.map(|alert| Trouble::of(&alert.severity));
    let light = if rule.on { mood } else { FAINT };
    let switch = if rule.on { "●" } else { "○" };
    sign(buf, places.name, y, switch, firing.map_or(light, trouble));
    let tone = if rule.on { TEXT } else { DIM };
    let x = places.name + 2;
    let room = places.when - x - 1;
    if firing.is_some() {
        bold(buf, x, y, room, &settings.name, HIGH);
    } else {
        put(buf, x, y, room, &settings.name, tone);
    }
    let room = places.graph.map_or(spot.right() - 1, |graph| graph.x) - places.when - 1;
    let mut words = condition(&settings.when, bytes);
    if let Some(lasting) = &settings.lasting {
        if spot.height == 1 {
            words.push_str(&format!(", for {lasting}"));
        } else {
            let text = format!("and stays so for {lasting}");
            put(buf, places.when, y + 1, room, &text, DIM);
        }
    }
    if spot.height > 1 {
        put(buf, x, y + 1, places.when - x - 1, &settings.severity, DIM);
    }
    if !rule.on {
        words = format!("switched off: {words}");
    }
    put(buf, places.when, y, room, &words, tone);
    let Some(graph) = places.graph else { return };
    let graph = Rect {
        y,
        height: spot.height,
        ..graph
    };
    ground(buf, graph, shelf(mood));
    let text = value(app, buf, graph, rule, mood);
    right_bold(buf, places.number, y, &text, tone);
    if places.tells + 6 < spot.right() {
        let to = if rule.goes_to.is_empty() {
            "nobody".into()
        } else {
            rule.goes_to.join(", ")
        };
        put(
            buf,
            places.tells,
            y,
            spot.right() - 1 - places.tells,
            &to,
            DIM,
        );
    }
}

/// The values that a rule looks at, in its color where they were over the limit. Returns the highest.
fn value(app: &App, buf: &mut Buffer, area: Rect, rule: &Rule, mood: Rgb) -> String {
    let now = app.model.now.time;
    let Some((metric, limit)) = limit_of(rule) else {
        return spoke(app, buf, area, rule);
    };
    // Of several drives or sensors, the one that is nearest to the limit.
    let mut all: Vec<Option<f64>> = vec![None; area.width.into()];
    for series in app
        .extra()
        .history
        .iter()
        .filter(|one| one.metric == metric)
    {
        let slots = slots(&series.points, now - DAY, now, area.width);
        for (most, slot) in all.iter_mut().zip(slots) {
            let value = slot.map(|slot| slot.0);
            *most = most.zip(value).map(|(a, b)| a.max(b)).or(*most).or(value);
        }
    }
    let Some(highest) = all.iter().flatten().copied().reduce(f64::max) else {
        return String::new();
    };
    let severity = trouble(Trouble::of(&rule.settings.severity));
    let severity = if severity == TEXT { HIGH } else { severity };
    // The limit is at three quarters of the height.
    for (x, value) in (area.x..).zip(all) {
        if let Some(value) = value {
            let color = match () {
                () if !rule.on => FAINT,
                () if value >= limit => severity,
                () => mood,
            };
            land::pile(buf, x, area, &[(value / limit * 0.75, color)], false);
        }
    }
    if metric.ends_with("_rate") {
        per_second(highest)
    } else if metric.ends_with("celsius") {
        format!("{highest:.0}°C")
    } else if metric.ends_with("percent") {
        format!("{highest:.0}%")
    } else {
        format!("{highest:.1}")
    }
}

/// A rule without a number has marks where it spoke. Returns how often that was.
fn spoke(app: &App, buf: &mut Buffer, area: Rect, rule: &Rule) -> String {
    let step = DAY as f64 / f64::from(area.width.max(1));
    let axis = Axis::new(app.model.now.time - DAY, step, area.width);
    let is_own =
        |event: &&Event| event.kind == "alertFiring" && event.subject == rule.settings.name;
    let own: Vec<(i64, Trouble)> = app
        .extra()
        .events
        .iter()
        .filter(is_own)
        .map(|event| (event.time, event.trouble()))
        .collect();
    for y in area.top()..area.bottom() {
        land::events(
            buf,
            Rect {
                y,
                height: 1,
                ..area
            },
            &axis,
            &own,
            HIGH,
        );
    }
    count(own.len(), "time", "times")
}

fn earlier(app: &mut App, buf: &mut Buffer, body: Rect, y: u16) {
    if y + 2 > body.bottom() {
        return;
    }
    let mood = mood(app, Page::Services);
    let whole = &app.past.whole.events;
    // Those of the last hours are there from the start.
    let all = if whole.is_empty() {
        &app.extra().events
    } else {
        whole
    };
    let is_alert = |event: &&Event| {
        event.kind.starts_with("alert") && app.fits_filter(&[&event.subject, &event.message])
    };
    let mut past: Vec<Event> = all.iter().filter(is_alert).cloned().collect();
    past.sort_by_key(|event| std::cmp::Reverse(event.time));
    let area = Rect {
        y,
        height: body.bottom() - y,
        ..body
    };
    let title = format!("{} BEFORE", count(past.len(), "TIME", "TIMES"));
    lists::told(app, buf, area, &title, &past, mood);
}

/// An alert in few words: the unit first, without its long endings.
pub fn plain(alert: &Alert) -> String {
    let name = crate::lists::unit(&alert.subject);
    let name = name.split('@').next().unwrap_or(name);
    let is_failure = ["failed", "has failed"]
        .iter()
        .any(|end| alert.message.ends_with(end));
    if is_failure && !name.is_empty() {
        format!("{name} failed")
    } else {
        alert.message.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_service_has_a_short_name() {
        let alert = |subject: &str, message: &str| Alert {
            subject: subject.into(),
            message: message.into(),
            ..Alert::default()
        };
        let long = alert("dump@20-8364.service", "Service dump@20-8364: failed");
        assert_eq!(plain(&long), "dump failed");
        let full = alert("/backup", "/backup is 94% full");
        assert_eq!(plain(&full), "/backup is 94% full");
    }

    #[test]
    fn only_numbers_have_a_limit() {
        let rule = |when: &str| Rule {
            settings: kit::RuleSettings {
                when: when.into(),
                ..Default::default()
            },
            ..Rule::default()
        };
        assert_eq!(
            limit_of(&rule("disk.used_percent > 90")),
            Some(("disk.used_percent", 90.0))
        );
        assert_eq!(limit_of(&rule("service failed")), None);
        assert_eq!(limit_of(&rule("battery.percent < 10")), None);
    }
}
