//! What needs a look now, the rules that watch the machine, and when they spoke before.

use kit::{Alert, Event, Point, Rule, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::grid::{Air, Grid, Stack, Want, columns, pad};
use crate::paint::*;
use crate::piles::{Pile, Stand, piles};
use crate::records::slots;
use crate::shell;
use crate::words::{bytes, count, fit, long, short, to_minutes, weekday, width};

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

/// The line under the pages.
pub fn tools(app: &App, buf: &mut Buffer, line: Rect) {
    if !app.has_agent() {
        return;
    }
    let all = &app.extra().alerts;
    let worst = all.iter().map(|alert| Trouble::of(&alert.severity)).max();
    let (text, color) = match all.len() {
        0 => ("Nothing needs a look".into(), HIGH),
        number => (
            count(number, "thing needs a look", "things need a look"),
            worst.map_or(HIGH, trouble),
        ),
    };
    let room = |x: u16| line.right().saturating_sub(x);
    let x = bold(buf, line.x + 1, line.y, room(line.x + 1), &text, color) + 3;
    let rules = app.extra().rules.iter().filter(|rule| rule.on).count();
    let text = format!(
        "{} this machine",
        count(rules, "rule watches", "rules watch")
    );
    let text = app.extra().missing.or_brief(kit::Topic::Rules, text);
    let x = put(buf, x, line.y, room(x), &text, TEXT) + 3;
    if !app.rows.filter.is_empty() && !app.is_typing {
        let x = put(buf, x, line.y, room(x), "with ", DIM);
        bold(buf, x, line.y, room(x), &app.rows.filter, HIGH);
    }
}

/// Rows of an alert with a graph of how it came to this, and without one.
const HIGH_ONE: u16 = 6;
const LOW_ONE: u16 = 2;
/// Rows of a rule on a full screen: its condition, a graph of when it spoke, and one of air.
const RULE: u16 = 4;

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    app.order.clear();
    if !app.has_agent() {
        shell::no_agent(app, buf, body, "There are no alerts without the agent.");
        return;
    }
    let air = Air::new(body);
    let two = columns(body);
    let wide = two.map_or(body, |two| two[0]);
    let grid = Grid::new(wide);
    app.past.need(grid.width.into());
    let firing = firing(app);
    let is_high = body.height >= 34;
    // Every alert has a panel of its own, and the rules keep some room too.
    let want = |alert: &Alert| match behind(app, alert) {
        Some(_) if two.is_some() => Want {
            least: HIGH_ONE,
            most: HIGH_ONE * 2,
            share: 1,
            rank: 3,
        },
        Some(_) if is_high => fixed(HIGH_ONE, 3),
        _ => fixed(LOW_ONE, 3),
    };
    let mut wants: Vec<Want> = firing.iter().map(want).collect();
    if firing.is_empty() {
        wants.push(fixed(1, 3));
    }
    let rules = app.extra().rules.len() as u16;
    let above: u16 = wants.iter().map(|want| want.least + air.around()).sum();
    let left = body.height.saturating_sub(above + air.around());
    let all = |each: &u16| rules.saturating_mul(*each) + 1;
    let high = Some(RULE).filter(|each| two.is_some() && all(each) <= left);
    let rows = high.map_or(all(&1).min(body.height / 2), |each| all(&each));
    wants.push(fixed(rows, 0));
    let past = past(app);
    let lines = past.len().min(1000) as u16 + 1;
    let rest = Want {
        least: lines.min(3),
        most: lines,
        share: 1,
        rank: 4,
    };
    if two.is_none() {
        wants.push(rest);
    }
    let mut stack = Stack::new(wide, air, &wants);
    if firing.is_empty()
        && let Some(panel) = stack.next(buf)
    {
        bold(buf, grid.x, panel.y, grid.left, "NOW", HIGH);
        put(buf, grid.chart, panel.y, 40, "All is well.", TEXT);
    }
    for (n, alert) in firing.iter().enumerate() {
        if let Some(panel) = stack.next(buf) {
            now(app, buf, panel, grid, n, alert);
        }
    }
    if let Some(panel) = stack.next(buf) {
        rules_panel(app, buf, panel, grid);
    }
    let long = fixed(lines.min(body.height.saturating_sub(air.around())), 0);
    let mut beside = two.map(|two| Stack::new(two[1], air, &[long]));
    if let Some(panel) = beside.as_mut().unwrap_or(&mut stack).next(buf) {
        earlier(app, buf, panel, &past);
    }
    app.fits = app.order.len().max(1);
}

fn fixed(rows: u16, rank: u8) -> Want {
    Want {
        least: rows,
        most: rows,
        share: 0,
        rank,
    }
}

/// One alert: how bad it is and since when, how it came to this, and the rule.
fn now(app: &mut App, buf: &mut Buffer, area: Rect, grid: Grid, n: usize, alert: &Alert) {
    let pick = Pick::Alert(n);
    if app.picked.as_ref() == Some(&pick) {
        ground(buf, area, LIT);
    }
    let color = trouble(Trouble::of(&alert.severity));
    for y in area.top()..area.bottom() {
        dot(buf, area.x, y, "▌", color);
    }
    let severity = alert.severity.to_uppercase();
    bold(buf, grid.x, area.y, grid.left, &severity, color);
    let age = short((app.model.now.time - alert.since) / 1000);
    put(
        buf,
        grid.x,
        area.y + 1,
        grid.left,
        &format!("for {age}"),
        TEXT,
    );
    let room = grid.end - grid.chart;
    bold(buf, grid.chart, area.y, room, &alert.message, HIGH);
    let since = format!("{} {}", weekday(alert.since), to_minutes(alert.since));
    let text = format!("since {since}, by the rule “{}”", alert.rule);
    let records = behind(app, alert).filter(|_| area.height >= HIGH_ONE);
    if let Some((points, limit)) = records {
        // How it came to this: the records of the whole archive, and the limit as a line.
        let graph = grid.graph(Rect {
            y: area.y + 2,
            height: area.height - 2,
            ..area
        });
        trend(app, buf, graph, &points, limit, color);
        let last = points.last().map_or(0.0, |point| point.average);
        let y = area.y + 2;
        said(
            buf,
            grid.right,
            grid.end,
            y,
            "now",
            &format!("{last:.0}%"),
            color,
        );
        said(
            buf,
            grid.right,
            grid.end,
            y + 1,
            "limit",
            &format!("{limit:.0}%"),
            HIGH,
        );
        let whole = long(app.past.now - app.past.oldest);
        said(buf, grid.right, grid.end, y + 2, "shown", &whole, HIGH);
    }
    put(buf, grid.chart, area.y + 1, room, &text, TEXT);
    app.hit(area, Hit::Pick(pick.clone()));
    app.order.push(pick);
}

/// The records behind an alert and its limit, over the whole archive, when it is about a percentage.
fn behind(app: &App, alert: &Alert) -> Option<(Vec<Point>, f64)> {
    let mut rules = app.extra().rules.iter();
    let rule = rules.find(|rule| rule.settings.name == alert.rule)?;
    let mut words = rule.settings.when.split_whitespace();
    let (metric, limit) = (words.next()?, words.nth(1)?.parse().ok()?);
    let mut all = app.past.whole.series.iter();
    let series = all.find(|series| {
        let is_meant = series.label == alert.subject || series.label.is_empty();
        series.metric == metric && metric.ends_with("percent") && is_meant
    })?;
    Some((series.points.clone(), limit))
}

/// A percentage over the whole archive. What is over the limit has the color of the alert.
fn trend(app: &App, buf: &mut Buffer, graph: Rect, points: &[Point], limit: f64, color: Rgb) {
    let (from, to) = (app.past.oldest, app.past.now);
    let pile = |slot: Option<(f64, f64)>| {
        slot.map_or(Pile::new(), |(value, _)| {
            let part = (value / 100.0).clamp(0.0, 1.0);
            vec![(if value >= limit { color } else { FULL }, part)]
        })
    };
    let slots = slots(points, from, to, graph.width);
    let all: Vec<Pile> = slots.into_iter().map(pile).collect();
    fill(buf, graph, HEAD);
    piles(buf, graph, &all, Stand::default());
    let edge = graph.x.saturating_sub(1);
    right(buf, edge, graph.y, "100%", DIM);
}

/// Where the parts of a rule stand: its name, its condition, how long that has to last, a graph of when
/// it spoke, and whom it tells.
struct Places {
    when: Rect,
    lasting: u16,
    graph: Option<Rect>,
    tells: Rect,
}

impl Places {
    fn new(grid: Grid) -> Self {
        let from = grid.x + grid.left + 1;
        let left = grid.end.saturating_sub(from);
        let spot = |x: u16, width: u16| Rect::new(x, 0, width, 1);
        let (when, tells) = match left {
            0..60 => (left.saturating_sub(9), 0),
            60..90 => (36, 14),
            _ => (50, 16),
        };
        let lasting = from + when + 1;
        let graph = left.saturating_sub(when + tells + 14);
        Self {
            when: spot(from, when),
            lasting,
            graph: (graph >= 12 && tells > 0).then(|| spot(lasting + 9, graph)),
            tells: spot(grid.end - tells, tells),
        }
    }
}

fn rules_panel(app: &mut App, buf: &mut Buffer, area: Rect, grid: Grid) {
    let rules: Vec<Rule> = app.extra().rules.clone();
    let whole = long(app.past.now - app.past.oldest);
    let room = area.height.saturating_sub(1);
    let is_high = usize::from(room) >= rules.len() * usize::from(RULE);
    let each = if is_high { RULE } else { 1 };
    let y = area.y;
    bold(buf, grid.x, y, grid.left, "RULES", HIGH);
    if rules.is_empty() {
        let text = app
            .extra()
            .missing
            .or(kit::Topic::Rules, "No rule watches this machine.");
        let room = area.right().saturating_sub(grid.chart + 1);
        put(buf, grid.chart, y, room, &text, TEXT);
        return;
    }
    let places = Places::new(grid);
    if is_high {
        let text = format!("when each of them spoke, in {whole}");
        put(buf, grid.chart, y, grid.width, &text, DIM);
    } else {
        let say = |buf: &mut Buffer, spot: Rect, text: &str| {
            put(buf, spot.x, y, spot.width, text, DIM);
        };
        say(buf, places.when, "speaks when");
        put(buf, places.lasting, y, 8, "after", DIM);
        say(buf, places.tells, "tells");
        if let Some(graph) = places.graph {
            let texts = [format!("when it spoke, in {whole}"), "it spoke".into()];
            let text = texts.iter().find(|text| width(text) <= graph.width);
            say(buf, graph, text.map_or("", String::as_str));
        }
    }
    let picks = rules
        .iter()
        .map(|rule| Pick::Rule(rule.settings.name.clone()));
    let picks: Vec<Pick> = picks.collect();
    // The one that is picked stays in sight.
    let fits = usize::from(room / each);
    let at = picks
        .iter()
        .position(|pick| app.picked.as_ref() == Some(pick));
    let first = at.map_or(0, |at| (at + 1).saturating_sub(fits));
    let rows = (y + 1..area.bottom()).step_by(each.into()).take(fits);
    for (n, (y, rule)) in rows.zip(&rules[first..]).enumerate() {
        let line = Rect {
            y,
            height: each,
            ..area
        };
        if at == Some(first + n) {
            ground(buf, line, LIT);
        }
        app.hit(line, Hit::Pick(picks[first + n].clone()));
        // The switch: a click on it turns the rule on or off.
        let switch = Rect {
            width: grid.x + 2 - area.x,
            height: 1,
            ..line
        };
        app.hit(switch, Hit::Rule(rule.settings.name.clone()));
        if is_high {
            high_rule(app, buf, line, grid, rule);
        } else {
            low_rule(app, buf, line, grid, &places, rule);
        }
    }
    app.order.extend(picks);
}

/// The switch and the name of a rule. Returns the color of its words.
fn name_of(app: &App, buf: &mut Buffer, y: u16, grid: Grid, rule: &Rule) -> Rgb {
    let firing = app.extra().alerts.iter();
    let firing = firing.filter(|alert| alert.rule == rule.settings.name);
    let worst = firing.map(|alert| Trouble::of(&alert.severity)).max();
    let (calm, tone) = if rule.on { (OUT, TEXT) } else { (DIM, DIM) };
    let sign = if rule.on { "●" } else { "○" };
    dot(buf, grid.x, y, sign, worst.map_or(calm, trouble));
    let name = if worst.is_some() { HIGH } else { tone };
    put(buf, grid.x + 2, y, grid.left - 2, &rule.settings.name, name);
    tone
}

fn whom(rule: &Rule) -> String {
    match (rule.on, rule.goes_to.is_empty()) {
        (false, _) => "switched off".into(),
        (_, true) => "only this page".into(),
        _ => rule.goes_to.join(", "),
    }
}

fn lasting(rule: &Rule) -> &str {
    rule.settings.lasting.as_deref().unwrap_or("at once")
}

/// A rule in one row.
fn low_rule(app: &App, buf: &mut Buffer, line: Rect, grid: Grid, places: &Places, rule: &Rule) {
    let y = line.y;
    let tone = name_of(app, buf, y, grid, rule);
    let when = kit::condition(&rule.settings.when, bytes);
    put(buf, places.when.x, y, places.when.width, &when, tone);
    put(buf, places.lasting, y, 8, lasting(rule), tone);
    put(
        buf,
        places.tells.x,
        y,
        places.tells.width,
        &whom(rule),
        tone,
    );
    if let Some(graph) = places.graph {
        spoken(app, buf, Rect { y, ..graph }, &rule.settings.name);
    }
}

/// A rule with the three parts that every panel has.
fn high_rule(app: &App, buf: &mut Buffer, line: Rect, grid: Grid, rule: &Rule) {
    let y = line.y;
    let tone = name_of(app, buf, y, grid, rule);
    let when = kit::condition(&rule.settings.when, bytes);
    put(buf, grid.chart, y, grid.width, &when, tone);
    let graph = grid.graph(Rect {
        y: y + 1,
        height: line.height - 2,
        ..line
    });
    let times = spoken(app, buf, graph, &rule.settings.name);
    said(buf, grid.right, grid.end, y, "after", lasting(rule), tone);
    let whom = whom(rule);
    let whom = fit(&whom, grid.end - grid.right - 6);
    said(buf, grid.right, grid.end, y + 1, "tells", &whom, tone);
    let mut firing = app.extra().alerts.iter();
    let is_firing = firing.any(|alert| alert.rule == rule.settings.name);
    let times = match times {
        0 if is_firing => "now".into(),
        0 => "never".into(),
        _ => count(times, "time", "times"),
    };
    said(buf, grid.right, grid.end, y + 2, "spoke", &times, tone);
}

/// How often a rule spoke, over the whole archive. Returns the number of times.
fn spoken(app: &App, buf: &mut Buffer, graph: Rect, rule: &str) -> usize {
    let (from, to) = (app.past.oldest, app.past.now);
    let mut columns = vec![(0_u16, Trouble::None); graph.width.into()];
    let events = app.past.whole.events.iter();
    let own = events.filter(|event| event.kind == "alertFiring" && event.subject == rule);
    let mut times = 0;
    for event in own {
        times += 1;
        let part = (event.time - from) as f64 / (to - from).max(1) as f64;
        let at = (part.clamp(0.0, 1.0) * f64::from(graph.width)) as usize;
        let last = columns.len().saturating_sub(1);
        if let Some((number, worst)) = columns.get_mut(at.min(last)) {
            *number = number.saturating_add(1);
            *worst = Trouble::of(&event.severity).max(*worst);
        }
    }
    let most = columns.iter().map(|column| column.0).fold(3, u16::max);
    let pile = |(number, worst): (u16, Trouble)| {
        if number == 0 {
            return vec![(ZERO, 2e-5)];
        }
        let color = if worst == Trouble::None {
            OUT
        } else {
            trouble(worst)
        };
        vec![(color, f64::from(number) / f64::from(most))]
    };
    let all: Vec<Pile> = columns.into_iter().map(pile).collect();
    piles(buf, graph, &all, Stand::default());
    times
}

/// Every time that a rule spoke, newest first.
fn past(app: &App) -> Vec<Event> {
    let whole = &app.past.whole.events;
    // Those of the last hours are there from the start.
    let all = if whole.is_empty() {
        &app.extra().events
    } else {
        whole
    };
    let is_alert = |event: &&Event| event.kind.starts_with("alert");
    let mut past: Vec<Event> = all.iter().filter(is_alert).cloned().collect();
    past.sort_by_key(|event| std::cmp::Reverse(event.time));
    past
}

/// What spoke before. A click on a line leads to its time.
fn earlier(app: &mut App, buf: &mut Buffer, area: Rect, past: &[Event]) {
    let (x, end) = (area.x + pad(area), area.right() - pad(area));
    let after = bold(buf, x, area.y, 20, "EARLIER", HIGH);
    let note = if past.is_empty() {
        app.extra()
            .missing
            .or(kit::Topic::Events, "no rule spoke before")
    } else {
        let times = count(past.len(), "time", "times");
        format!("{times}, a click shows it in History")
    };
    put(
        buf,
        after + 2,
        area.y,
        end.saturating_sub(after + 2),
        &note,
        DIM,
    );
    for (y, event) in (area.y + 1..area.bottom()).zip(past) {
        let time = format!("{:<11} {}", weekday(event.time), to_minutes(event.time));
        put(buf, x, y, 18, &time, DIM);
        let color = match event.trouble() {
            Trouble::None => OUT,
            how => trouble(how),
        };
        dot(buf, x + 19, y, "●", color);
        let room = end.saturating_sub(x + 21);
        put(buf, x + 21, y, room, &event.sentence(), TEXT);
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        app.hit(line, Hit::Time(event.time));
    }
}

/// An alert in few words: the unit first, without its long endings.
pub fn plain(alert: &Alert) -> String {
    let name = crate::lists::unit(&alert.subject);
    let name = name.split('@').next().unwrap_or(name);
    if alert.message.ends_with(" failed") && !name.is_empty() {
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
}
