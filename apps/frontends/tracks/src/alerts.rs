//! What needs a look now, the rules that watch the machine, and when they spoke before.

use kit::{Alert, Event, Point, Rule, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::paint::*;
use crate::piles::{Pile, Stand, mark, piles};
use crate::records::slots;
use crate::scene::Cols;
use crate::shell;
use crate::track;
use crate::words::{count, date, long, short, to_minutes, weekday};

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

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    app.order.clear();
    if !app.has_agent() {
        shell::no_agent(app, buf, body, "There are no alerts without the agent.");
        return;
    }
    let cols = Cols::new(body);
    app.past.need(cols.width.into());
    let y = now(app, buf, body, cols);
    let y = rules(app, buf, body, cols, y);
    earlier(app, buf, body, cols, y);
    // The pages with alerts do not scroll as a whole, so everything in sight can be picked.
    let order = std::mem::take(&mut app.order);
    let fits = order.len();
    app.scroll(order, fits);
}

fn surface(buf: &mut Buffer, area: Rect, cols: Cols, is_on: bool) {
    let head = Rect {
        width: cols.head,
        ..area
    };
    let well = Rect {
        x: area.x + cols.head,
        width: area.width - cols.head,
        ..area
    };
    fill(buf, head, if is_on { LIT } else { HEAD });
    fill(buf, well, if is_on { mix(WELL, LIT, 0.4) } else { WELL });
}

/// Returns the row after it, as all parts of this page do.
fn now(app: &mut App, buf: &mut Buffer, body: Rect, cols: Cols) -> u16 {
    let (x, end) = cols.words();
    let well = cols.well() + 1;
    let room = cols.end.saturating_sub(well + 1);
    let firing = firing(app);
    let mut y = body.y;
    bold(buf, x, y, end - x, "NOW", HIGH);
    if !firing.is_empty() {
        let text = "enter shows the time when it began";
        put(buf, well, y, room, text, DIM);
    }
    y += 1;
    if firing.is_empty() {
        let line = Rect {
            y,
            height: 1,
            ..body
        };
        surface(buf, line, cols, false);
        put(buf, well, y, room, "All is well.", TEXT);
        return y + 2;
    }
    for (n, alert) in firing.iter().enumerate() {
        let records = behind(app, alert);
        let is_high = records.is_some() && body.height >= 34;
        let rows = if is_high { 6 } else { 2 };
        // The rules need some room too.
        if y + rows + 5 >= body.bottom() {
            let text = format!("and {} more", firing.len() - n);
            put(buf, well, y, room, &text, HIGH);
            return y + 2;
        }
        let area = Rect {
            y,
            height: rows,
            ..body
        };
        let pick = Pick::Alert(n);
        surface(buf, area, cols, app.picked.as_ref() == Some(&pick));
        let color = trouble(Trouble::of(&alert.severity));
        for y in area.top()..area.bottom() {
            dot(buf, cols.x, y, "▌", color);
        }
        bold(buf, x + 1, y, end - x - 1, &alert.severity, color);
        let age = short((app.model.now.time - alert.since) / 1000);
        put(buf, x + 1, y + 1, end - x - 1, &format!("for {age}"), TEXT);
        bold(buf, well, y, room, &alert.message, HIGH);
        let since = format!("{} {}", weekday(alert.since), to_minutes(alert.since));
        let text = format!("since {since}, by the rule “{}”", alert.rule);
        put(buf, well, y + 1, room, &text, TEXT);
        if let (true, Some((points, limit))) = (is_high, records) {
            // How it came to this: the records of the whole archive, and the limit as a line.
            let graph = Rect::new(well, y + 3, room, 3);
            trend(app, buf, graph, &points, limit, color);
            let last = points.last().map_or(0.0, |point| point.average);
            for (y, word, value) in [(y + 3, "limit", limit), (y + 4, "now", last)] {
                track::said(buf, x + 1, end, y, word, &format!("{value:.0}%"), HIGH);
            }
        }
        app.hit(area, Hit::Pick(pick.clone()));
        app.order.push(pick);
        y += rows + 1;
    }
    y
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

/// A percentage over the whole archive, on a scale from its lowest value to all, with its limit.
fn trend(app: &App, buf: &mut Buffer, graph: Rect, points: &[Point], limit: f64, color: Rgb) {
    let (from, to) = (app.past.oldest, app.past.now);
    let slots = slots(points, from, to, graph.width);
    let averages = slots.iter().flatten().map(|slot| slot.0);
    let low = averages.fold(100.0, f64::min).min(limit - 5.0) - 3.0;
    let part = |value: f64| ((value - low) / (100.0 - low)).clamp(0.0, 1.0);
    let pile = |slot: &Option<(f64, f64)>| {
        slot.map_or(Pile::new(), |(value, _)| {
            let quiet = mix(ABOVE, WELL, 0.35);
            vec![(if value >= limit { color } else { quiet }, part(value))]
        })
    };
    let all: Vec<Pile> = slots.iter().map(pile).collect();
    piles(buf, graph, &all, Stand::default());
    for n in 0..graph.width {
        mark(buf, graph, n, part(limit), false, HIGH);
    }
    let words = format!("{} to now, from {low:.0}% to 100%", date(from));
    put(buf, graph.x, graph.y - 1, graph.width, &words, DIM);
}

/// Where the parts of a rule stand: its condition, how long it has to last, whom it tells, and a graph of
/// when it spoke, if there is room for one.
struct RuleCols {
    when: Rect,
    lasting: u16,
    tells: Rect,
    graph: Option<Rect>,
}

impl RuleCols {
    fn new(cols: Cols) -> Self {
        let from = cols.well() + 1;
        let left = cols.end.saturating_sub(from + 1);
        let spot = |x: u16, width: u16| Rect::new(x, 0, width, 1);
        if left < 60 {
            return Self {
                when: spot(from, left.saturating_sub(10)),
                lasting: from + left.saturating_sub(8),
                tells: spot(from, 0),
                graph: None,
            };
        }
        let (when, tells) = if left > 120 { (46, 34) } else { (30, 12) };
        let lasting = from + when + 1;
        let graph = left.saturating_sub(when + tells + 14);
        Self {
            when: spot(from, when),
            lasting,
            tells: spot(cols.end - 1 - tells, tells),
            graph: (graph >= 16).then(|| spot(lasting + 10, graph)),
        }
    }
}

fn rules(app: &mut App, buf: &mut Buffer, body: Rect, cols: Cols, y: u16) -> u16 {
    let (x, end) = cols.words();
    let places = RuleCols::new(cols);
    let at = |spot: Rect, y: u16| Rect { y, ..spot };
    let say = |buf: &mut Buffer, spot: Rect, y: u16, text: &str, color: Rgb| {
        put(buf, spot.x, y, spot.width, text, color);
    };
    bold(buf, x, y, end - x, "RULES", HIGH);
    if app.extra().rules.is_empty() {
        let text = app.extra().missing.or(kit::Topic::Rules, "There are none.");
        put(
            buf,
            places.when.x,
            y,
            body.right() - places.when.x,
            &text,
            TEXT,
        );
        return y + 2;
    }
    say(buf, places.when, y, "speaks when", DIM);
    put(buf, places.lasting, y, 9, "after", DIM);
    say(buf, places.tells, y, "tells", DIM);
    if let Some(graph) = places.graph {
        let whole = long(app.past.now - app.past.oldest);
        say(buf, graph, y, &format!("when it spoke, in {whole}"), DIM);
        if graph.width >= 34 {
            right(buf, graph.right(), y, "now", DIM);
        }
    }
    let rules: Vec<Rule> = app.extra().rules.clone();
    let left = usize::from(body.bottom().saturating_sub(y + 6));
    let is_firing = |name: &str| {
        let mut all = app.machine.extra.alerts.iter();
        all.find(|alert| alert.rule == name)
            .map(|alert| Trouble::of(&alert.severity))
    };
    let firing: Vec<_> = rules
        .iter()
        .map(|rule| is_firing(&rule.settings.name))
        .collect();
    let mut row = y + 1;
    for (rule, firing) in rules.iter().zip(firing).take(left.max(1)) {
        let settings = &rule.settings;
        let pick = Pick::Rule(settings.name.clone());
        let line = Rect {
            y: row,
            height: 1,
            ..body
        };
        surface(buf, line, cols, app.picked.as_ref() == Some(&pick));
        app.hit(line, Hit::Pick(pick.clone()));
        app.order.push(pick);
        // The switch: a click on it turns the rule on or off.
        let switch = Rect { width: 4, ..line };
        app.hit(switch, Hit::Rule(settings.name.clone()));
        let quiet = mix(BELOW, HEAD, if rule.on { 0.2 } else { 0.6 });
        let color = firing.map_or(quiet, trouble);
        dot(buf, x, row, if rule.on { "●" } else { "○" }, color);
        let tone = if rule.on { TEXT } else { DIM };
        let name = if firing.is_some() { HIGH } else { tone };
        put(buf, x + 2, row, end - x - 2, &settings.name, name);
        say(buf, places.when, row, &in_words(&settings.when), tone);
        let lasting = settings.lasting.as_deref().unwrap_or("at once");
        put(buf, places.lasting, row, 8, lasting, tone);
        let whom = match (rule.on, rule.goes_to.is_empty()) {
            (false, _) => "switched off".into(),
            (_, true) => "only this page".into(),
            _ => rule.goes_to.join(", "),
        };
        say(buf, places.tells, row, &whom, tone);
        if let Some(graph) = places.graph {
            spoken(app, buf, at(graph, row), &settings.name);
        }
        row += 1;
    }
    row + 1
}

/// When a rule spoke, over the whole archive.
fn spoken(app: &App, buf: &mut Buffer, graph: Rect, rule: &str) {
    let (from, to) = (app.past.oldest, app.past.now);
    let mut all = vec![track::zero(); graph.width.into()];
    for event in &app.past.whole.events {
        if event.kind != "alertFiring" || event.subject != rule {
            continue;
        }
        let part = (event.time - from) as f64 / (to - from).max(1) as f64;
        let at = (part.clamp(0.0, 1.0) * f64::from(graph.width)) as usize;
        if let Some(pile) = all.get_mut(at) {
            let color = match Trouble::of(&event.severity) {
                Trouble::None => ABOVE,
                how => trouble(how),
            };
            *pile = vec![(color, 0.8)];
        }
    }
    piles(buf, graph, &all, Stand::default());
}

/// The condition of a rule in words: `disk.used_percent > 90` is `disk used over 90%`.
fn in_words(when: &str) -> String {
    let mut before = String::new();
    let one = |part: &str| {
        let words: Vec<&str> = part.split_whitespace().collect();
        let [metric, sign @ (">" | "<"), value] = words[..] else {
            return part.replace("[\"", " ").replace("\"]", "");
        };
        let unit = if metric.contains("percent") {
            "%"
        } else if metric.contains("celsius") {
            "°C"
        } else {
            ""
        };
        let value = match value.parse::<f64>() {
            Ok(rate) if metric.ends_with("_rate") => crate::words::per_second(rate),
            _ => value.into(),
        };
        let mut name = metric.to_owned();
        for dull in ["_percent", ".percent", ".celsius", "_bytes", "_rate"] {
            name = name.replace(dull, "");
        }
        let name = name.replace(['.', '_'], " ");
        let sign = if sign == ">" { "over" } else { "under" };
        // `over 97°C and under 120°C` says it without the name again.
        let is_again = std::mem::replace(&mut before, name.clone()) == name;
        match value.as_str() {
            "0" => name,
            _ if is_again => format!("{sign} {value}{unit}"),
            _ => format!("{name} {sign} {value}{unit}"),
        }
    };
    when.split(" and ")
        .map(one)
        .collect::<Vec<_>>()
        .join(" and ")
}

fn earlier(app: &mut App, buf: &mut Buffer, body: Rect, cols: Cols, y: u16) {
    if y + 2 > body.bottom() {
        return;
    }
    let (x, end) = cols.words();
    let well = cols.well() + 1;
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
    bold(buf, x, y, end - x, "EARLIER", HIGH);
    put(buf, well, y, 60, "a click shows that time", DIM);
    // On a full screen the list goes on in a second half.
    let halves = if cols.who > 0 { 2 } else { 1 };
    let half = body.width / halves;
    let rows = (past.len().max(1) as u16)
        .div_ceil(halves)
        .min(body.bottom() - y - 1);
    for n in 0..halves {
        let area = Rect {
            x: body.x + n * half,
            y: y + 1,
            width: half - u16::from(n + 1 < halves),
            height: rows,
        };
        surface(buf, area, cols, false);
    }
    if past.is_empty() {
        let text = app
            .extra()
            .missing
            .or(kit::Topic::Events, "No rule spoke before.");
        put(buf, well, y + 1, body.right() - well - 1, &text, TEXT);
    }
    for (n, event) in (0..rows * halves).zip(&past) {
        let over = n / rows * half;
        let row = y + 1 + n % rows;
        let time = format!("{:<11} {}", weekday(event.time), to_minutes(event.time));
        put(buf, x + over, row, end - x, &time, DIM);
        let color = match event.trouble() {
            Trouble::None => BELOW,
            how => trouble(how),
        };
        dot(buf, well + over, row, "●", color);
        let room = half.saturating_sub(cols.head + 5);
        put(buf, well + over + 2, row, room, &event.sentence(), TEXT);
        // Each of them leads to its time.
        let line = Rect::new(body.x + over, row, half, 1);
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

    #[test]
    fn rules_in_words() {
        for (when, words) in [
            (
                "disk.used_percent > 90 and disk.free_bytes < 10GB",
                "disk used over 90% and disk free under 10GB",
            ),
            (
                "temperature.celsius > 97 and temperature.celsius < 120",
                "temperature over 97°C and under 120°C",
            ),
            ("service[\"nginx\"] stopped", "service nginx stopped"),
            ("network.up_rate > 52428800", "network up over 50M/s"),
            (
                "battery.percent < 10 and battery.discharging > 0",
                "battery under 10% and battery discharging",
            ),
        ] {
            assert_eq!(in_words(when), words);
        }
    }
}
