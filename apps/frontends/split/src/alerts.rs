//! Alerts: what fires now, the rules, which can be turned on and off, and when they spoke before.

use std::collections::BTreeMap;

use kit::clock::{self, DAY, HOUR};
use kit::rows::Key;
use kit::{Alert, Event, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, row};
use crate::graph::{self, Look};
use crate::history::color_of;
use crate::paint::*;
use crate::parts::*;
use crate::processes::filter_text;
use crate::shell;
use crate::time::{self, ago, month, month_number};

/// Rules have their names as keys, and those do not contain line breaks.
fn key_of(alert: &Alert) -> String {
    format!("\n{}\n{}", alert.rule, alert.subject)
}

/// Since when an alert fires.
pub fn time_of(app: &App, key: &str) -> Option<i64> {
    let mut all = app.model.extra.alerts.iter();
    all.find(|alert| key_of(alert) == key)
        .map(|alert| alert.since)
}

/// What fires now, the most serious first.
fn firing(app: &App) -> Vec<&Alert> {
    let mut all: Vec<&Alert> = app.model.extra.alerts.iter().collect();
    all.sort_by_key(|alert| {
        let trouble = Trouble::of(&alert.severity);
        (std::cmp::Reverse(trouble), std::cmp::Reverse(alert.since))
    });
    all
}

fn color(alert: &Alert) -> Rgb {
    color_of(Trouble::of(&alert.severity)).unwrap_or(AQUA)
}

/// An alert in few words: the unit first, without its long endings.
fn plain(alert: &Alert) -> String {
    if alert.rule.contains("service failed") {
        let unit = alert.subject.trim_end_matches(".service");
        let unit = unit.split('@').next().unwrap_or(unit);
        return format!("{unit} failed");
    }
    alert.message.clone()
}

/// What needs a look, in one line for other pages.
pub fn in_short(app: &App, buf: &mut Buffer, row: Rect) {
    let source = &app.model.extra.source;
    if !source.agent {
        let text = match &source.problem {
            Some(problem) => format!("The agent cannot be used: {problem}"),
            None => "No agent, so no history and no alerts".into(),
        };
        let color = if source.problem.is_some() { WARN } else { DIM };
        put(buf, row.x, row.y, row.width, &text, color);
        return;
    }
    let alerts = firing(app);
    let Some(first) = alerts.first() else {
        put(buf, row.x, row.y, row.width, "Nothing needs a look.", TEXT);
        return;
    };
    let text = match alerts.len() {
        1 => "● 1 thing needs a look".into(),
        many => format!("● {many} things need a look"),
    };
    let mut x = bold(buf, row.x, row.y, row.width, &text, color(first)) + 2;
    // The same trouble twice is one thing to read.
    let mut said: Vec<(String, Rgb, usize)> = Vec::new();
    for alert in alerts {
        let text = plain(alert);
        match said.iter_mut().find(|one| one.0 == text) {
            Some(one) => one.2 += 1,
            None => said.push((text, color(alert), 1)),
        }
    }
    for (at, (text, color, times)) in said.into_iter().enumerate() {
        let text = if times > 1 {
            format!("{text} {times} times")
        } else {
            text
        };
        let room = row.right().saturating_sub(x);
        // Half a sentence helps nobody, except when it is the first.
        if room < 8 || at > 0 && width(&text) > room {
            return;
        }
        x = put(buf, x, row.y, room, &text, color) + 3;
    }
}

pub fn tools(app: &mut App, buf: &mut Buffer, row: Rect) {
    if !app.has_agent() {
        bold(
            buf,
            row.x + pad(row),
            row.y,
            row.width,
            "No rules are followed",
            HIGH,
        );
        return;
    }
    let alerts = firing(app);
    let (text, color) = match (alerts.first(), alerts.len()) {
        (None, _) => ("Nothing needs a look".into(), HIGH),
        (Some(first), 1) => ("● 1 thing needs a look".into(), color(first)),
        (Some(first), many) => (format!("● {many} things need a look"), color(first)),
    };
    let on = app.model.extra.rules.iter().filter(|rule| rule.on).count();
    let x = bold(buf, row.x + pad(row), row.y, row.width, &text, color) + 3;
    let text = format!("{on} rules watch this computer");
    let x = put(buf, x, row.y, row.right().saturating_sub(x), &text, TEXT) + 3;
    filter_text(app, buf, x, row);
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    app.list.clear();
    if !app.has_agent() {
        let mut left = body;
        let text = "Then its rules watch drives, memory, services, temperatures and more, also while nobody looks, and can send a message to your phone.";
        shell::no_agent(app, buf, &mut left, "NO ALERTS YET", text);
        return;
    }
    let alerts: Vec<Alert> = firing(app)
        .into_iter()
        .filter(|one| app.is_wanted(&[&one.rule, &one.subject, &one.message]))
        .cloned()
        .collect();
    let rules = app.model.extra.rules.len() as u16;
    let mut left = body;
    let now = within(alerts.len() as u16 * 3 + 1, 3, body.height / 2);
    if is_wide(body.width) {
        let [mut left, right] = sides(body);
        let area = take(&mut left, now);
        firing_now(app, buf, area, &alerts);
        let most = left.height.saturating_sub(9).max(left.height / 2);
        let area = take(&mut left, (rules * 3 + 1).min(most));
        rules_of(app, buf, area, &alerts);
        if left.height >= 6 {
            spoke(app, buf, left);
        }
        earlier(app, buf, right);
        return;
    }
    let area = take(&mut left, now);
    firing_now(app, buf, area, &alerts);
    let tall = if body.height >= 60 { 2 } else { 1 };
    let most = left.height.saturating_sub(4);
    let area = take(&mut left, (rules * tall + 1).min(most));
    rules_of(app, buf, area, &alerts);
    if left.height >= 24 {
        let area = take(&mut left, 10);
        spoke(app, buf, area);
    }
    if left.height >= 2 {
        earlier(app, buf, left);
    }
}

fn is_picked(app: &App, name: &str) -> bool {
    matches!(&app.rows.picked, Some(Key::Group(picked)) if picked == name)
}

fn firing_now(app: &mut App, buf: &mut Buffer, area: Rect, alerts: &[Alert]) {
    let body = card(buf, area, "NOW");
    if alerts.is_empty() {
        let text = "All is well. No rule has something to say.";
        put(buf, body.x, body.y, body.width, text, TEXT);
    }
    for (at, alert) in alerts.iter().enumerate() {
        let spot = Rect {
            y: body.y + at as u16 * 3,
            height: 2,
            ..area
        };
        if spot.bottom() > area.bottom() {
            break;
        }
        let (key, color) = (key_of(alert), color(alert));
        let is_on = is_picked(app, &key);
        ground(buf, spot, if is_on { LIT } else { mix(color, PANEL, 0.86) });
        for y in spot.top()..spot.bottom() {
            put(buf, area.x, y, 1, "▌", color);
        }
        let since = format!(
            "since {} {}",
            time::weekday(alert.since),
            time::hm(alert.since)
        );
        let room = body.width.saturating_sub(width(&since) + 3);
        bold(buf, body.x + 1, spot.y, room, &plain(alert), HIGH);
        right(buf, body.right(), spot.y, &since, TEXT);
        let long = ago((app.model.now.time - alert.since) / 1000);
        let text = format!(
            "{}, for {long}, from the rule “{}”",
            alert.severity, alert.rule
        );
        let next = put(buf, body.x + 1, spot.y + 1, body.width - 1, &text, TEXT);
        let hint = "enter shows that time";
        if next + width(hint) + 2 < body.right() {
            right(buf, body.right(), spot.y + 1, hint, DIM);
        }
        app.hit(spot, Hit::Pick(Key::Group(key.clone())));
        app.list.push(row(Key::Group(key)));
    }
}

/// The condition of a rule as a person would say it. What is not known stays as it is written.
fn condition(when: &str) -> String {
    let parts: Vec<String> = when.split(" and ").map(one_condition).collect();
    let parts: Vec<&str> = parts
        .iter()
        .map(|part| &**part)
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(" and ")
}

fn one_condition(part: &str) -> String {
    let words: Vec<&str> = part.split_whitespace().collect();
    let (metric, is_over, limit) = match words[..] {
        [metric, ">" | ">=", limit] => (metric, true, limit),
        [metric, "<" | "<=", limit] => (metric, false, limit),
        [what, event @ ("failed" | "stopped")] => {
            let (kind, name) = what.split_once('[').unwrap_or((what, ""));
            let name = name.trim_matches(['"', ']']);
            let name = if name.is_empty() {
                format!("a {kind}")
            } else {
                name.into()
            };
            return format!(
                "{name} {}",
                if event == "failed" { "fails" } else { "stops" }
            );
        }
        ["port", "opened"] => return "a program listens on a new port".into(),
        _ => return part.into(),
    };
    let than = if is_over { "more than" } else { "less than" };
    match metric {
        "disk.used_percent" => format!("a drive is {than} {limit}% full"),
        "disk.free_bytes" => format!("{than} {} is free on it", amount(limit)),
        "memory.used_percent" => format!("memory is {than} {limit}% full"),
        "swap.used_percent" => format!("swap is {than} {limit}% full"),
        "cpu.used_percent" => format!("the processor is {than} {limit}% busy"),
        "temperature.celsius" if is_over => format!("a sensor is hotter than {limit}°C"),
        "gpu.celsius" if is_over => format!("a graphics card is hotter than {limit}°C"),
        // Sensors that are broken say more than that.
        "temperature.celsius" | "gpu.celsius" => String::new(),
        "process.cpu_percent" => match limit.parse::<f64>() {
            Ok(limit) => format!("one process keeps {than} {:.0} cores busy", limit / 100.0),
            Err(_) => part.into(),
        },
        "process.memory_percent" => format!("one process has {than} {limit}% of the memory"),
        "battery.percent" => format!("the battery has {than} {limit}%"),
        "battery.discharging" => "is not charging".into(),
        "network.up_rate" => format!("{than} {}/s goes up", amount(limit)),
        "network.down_rate" => format!("{than} {}/s comes down", amount(limit)),
        _ => part.into(),
    }
}

/// Bytes can be written as a plain number, or with a unit.
fn amount(limit: &str) -> String {
    limit.parse().map_or_else(|_| limit.into(), bytes)
}

/// Cells for the switch of a rule.
const SWITCH: u16 = 5;

/// The rules, each with its condition in words and a switch.
fn rules_of(app: &mut App, buf: &mut Buffer, area: Rect, alerts: &[Alert]) {
    let body = card(buf, area, "RULES");
    let rules = app.model.extra.rules.clone();
    let wanted: Vec<_> = rules
        .iter()
        .filter(|rule| app.is_wanted(&[&rule.settings.name, &rule.settings.when]))
        .collect();
    let tall = (body.height / wanted.len().max(1) as u16).clamp(1, 3);
    let has_more = area.width >= 100;
    let name = body.x + SWITCH + 1;
    let when = if tall == 1 { name + 24 } else { name };
    let last = if has_more {
        body.right() - 26
    } else {
        body.right()
    };
    if tall == 1 {
        put(buf, when, area.y, 20, "speaks when", DIM);
    }
    if has_more {
        put(buf, last, area.y, 9, "lasting", DIM);
        put(buf, last + 9, area.y, 14, "tells", DIM);
    }
    for (at, rule) in wanted.into_iter().enumerate() {
        let set = &rule.settings;
        let spot = Rect {
            y: body.y + at as u16 * tall,
            height: tall.min(2),
            ..area
        };
        if spot.bottom() > area.bottom() {
            return;
        }
        let y = spot.y;
        let key = Key::Group(set.name.clone());
        let is_on = is_picked(app, &set.name);
        if is_on {
            ground(buf, spot, LIT);
        }
        app.hit(spot, Hit::Pick(key.clone()));
        app.list.push(row(key));
        // The switch.
        let switch = Rect::new(body.x, y, SWITCH, 1);
        fill(
            buf,
            switch,
            if rule.on { DEEP } else { mix(LIT, HIGH, 0.12) },
        );
        let word = if rule.on { "on" } else { "off" };
        bold(
            buf,
            body.x + 1,
            y,
            3,
            word,
            if rule.on { HIGH } else { DIM },
        );
        app.hit(switch, Hit::Rule(set.name.clone()));
        let (title, tone) = if rule.on { (HIGH, TEXT) } else { (DIM, DIM) };
        let text = condition(&set.when);
        let fires = alerts.iter().find(|alert| alert.rule == set.name);
        let title = fires.map_or(title, color);
        if tall == 1 {
            put(buf, name, y, when - name - 1, &set.name, title);
            put(buf, when, y, last.saturating_sub(when + 1), &text, tone);
        } else {
            let next = bold(buf, name, y, last - name - 1, &set.name, title) + 2;
            if fires.is_some() {
                put(buf, next, y, last.saturating_sub(next), "speaks now", title);
            }
            let text = format!("when {text}");
            put(buf, name, y + 1, last - name - 1, &text, tone);
        }
        if has_more {
            put(
                buf,
                last,
                y,
                8,
                set.lasting.as_deref().unwrap_or("at once"),
                DIM,
            );
            let whom = match (rule.on, rule.goes_to.is_empty()) {
                (false, _) => "nobody".into(),
                (_, true) => "only this page".into(),
                _ => rule.goes_to.join(", "),
            };
            put(buf, last + 9, y, body.right() - last - 9, &whom, tone);
        }
    }
}

/// When each rule spoke over the whole archive, one graph below the other on one axis of time.
fn spoke(app: &App, buf: &mut Buffer, area: Rect) {
    let past: Vec<&Event> = spoken(app)
        .filter(|event| event.kind == "alertFiring")
        .collect();
    let mut names: BTreeMap<&str, (usize, Trouble)> = BTreeMap::new();
    for event in &past {
        let one = names.entry(&event.subject).or_default();
        *one = (one.0 + 1, one.1.max(event.trouble()));
    }
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|one| std::cmp::Reverse(one.1.0));
    let (words, picture) = surface(buf, area, 0);
    let graph = graph_of(picture);
    let inner = aside(words);
    bold(
        buf,
        inner.x,
        area.y,
        inner.width,
        "HOW OFTEN THEY SPOKE",
        HIGH,
    );
    if names.is_empty() {
        put(buf, inner.x, area.y + 1, inner.width, "Never.", TEXT);
        return;
    }
    let first = app
        .model
        .events
        .last()
        .map_or(app.past.now, |event| event.time);
    let steps = buckets(first, app.past.now);
    let wide = (graph.width / steps.len().max(1) as u16).max(1);
    let words = steps.iter().map(|step| width(&step.1) + 1);
    let longest = words.max().unwrap_or(1);
    for (x, (_, word)) in (graph.x..).step_by(usize::from(wide)).zip(&steps) {
        // The words stand as close as they fit.
        let is_free = (x - graph.x).is_multiple_of(longest.next_multiple_of(wide));
        if is_free && x + longest <= graph.right() + 1 {
            put(buf, x, area.y, longest, word, DIM);
        }
    }
    let each = ((area.height - 1) / names.len() as u16).clamp(3, 14);
    for (at, (rule, (count, trouble))) in names.iter().enumerate() {
        let y = area.y + 1 + at as u16 * each;
        if y + each > area.bottom() + 1 {
            return;
        }
        let own: Vec<i64> = past
            .iter()
            .filter(|event| event.subject == **rule)
            .map(|event| event.time)
            .collect();
        put(buf, inner.x, y, inner.width, rule, TEXT);
        let text = if *count == 1 {
            "once".into()
        } else {
            format!("{count} times")
        };
        let next = put(buf, inner.x, y + 1, inner.width, &text, HIGH) + 2;
        if let Some(last) = own.first() {
            let text = format!("last {}", time::day(*last));
            put(
                buf,
                next,
                y + 1,
                inner.right().saturating_sub(next),
                &text,
                DIM,
            );
        }
        let mut sums = vec![0.0; steps.len()];
        for time in own {
            let at = steps
                .partition_point(|step| step.0 <= time)
                .saturating_sub(1);
            sums[at] += 1.0;
        }
        let most = sums.iter().copied().fold(1.0, f64::max);
        let color = color_of(*trouble).unwrap_or(AQUA);
        for (x, sum) in (graph.x..).step_by(usize::from(wide)).zip(sums) {
            let bar = Rect::new(x, y, wide - u16::from(wide > 2), each - 1);
            let bar = bar.intersection(area);
            let pile = vec![vec![(mix(color, WELL, 0.3), sum / most)]; usize::from(bar.width)];
            graph::layers(buf, bar, &pile, Look::default());
            if sum > 0.0 && bar.width >= 3 && bar.height > 0 {
                over(
                    buf,
                    x + bar.width / 2,
                    bar.bottom() - 1,
                    &format!("{sum:.0}"),
                    true,
                );
            }
        }
    }
}

/// Months, days or hours from the first record on, each with its start and its name.
fn buckets(from: i64, to: i64) -> Vec<(i64, String)> {
    let long = to - from;
    if long > 60 * DAY {
        let numbers = month_number(clock::date(from))..=month_number(clock::date(to));
        return numbers
            .map(|number| {
                let date = month(number);
                (clock::start_of(date), date.strftime("%b").to_string())
            })
            .collect();
    }
    let (step, name) = if long > 4 * DAY {
        (DAY, time::day as fn(i64) -> String)
    } else {
        (HOUR, time::hm as fn(i64) -> String)
    };
    let ahead = clock::ahead(from);
    let first = (from + ahead).div_euclid(step) * step - ahead;
    (first..=to)
        .step_by(step as usize)
        .map(|time| (time, name(time)))
        .collect()
}

/// When rules spoke, and when it was over.
fn spoken(app: &App) -> impl Iterator<Item = &Event> {
    let all = app.model.events.iter();
    all.filter(|event| event.kind.starts_with("alert"))
}

fn earlier(app: &mut App, buf: &mut Buffer, area: Rect) {
    let body = card(buf, area, "EARLIER");
    let past: Vec<Event> = spoken(app)
        .filter(|event| app.is_wanted(&[&event.subject, &event.message]))
        .cloned()
        .collect();
    if past.is_empty() {
        put(
            buf,
            body.x,
            body.y,
            body.width,
            "No rule spoke before.",
            TEXT,
        );
        return;
    }
    let text = format!("newest first, {} in all", past.len());
    right(buf, body.right(), area.y, &text, DIM);
    let mut month = String::new();
    let mut y = body.y;
    for event in past {
        // A long list has the months as steps, when there is room.
        let of = clock::text(event.time, "%B %Y");
        if area.height > 30 && of != month {
            if y + 1 >= body.bottom() {
                return;
            }
            bold(buf, body.x, y, 30, &of, TEXT);
            month = of;
            y += 1;
        }
        if y >= body.bottom() {
            return;
        }
        let when = format!("{:>10} {}", time::weekday(event.time), time::hm(event.time));
        let next = put(buf, body.x, y, 18, &when, DIM) + 2;
        let is_over = event.kind == "alertResolved";
        let color = color_of(event.trouble());
        let (sign, tone) = match color {
            _ if is_over => ("✓", DIM),
            Some(_) => ("●", TEXT),
            None => ("·", TEXT),
        };
        put(buf, next, y, 1, sign, color.unwrap_or(DIM));
        let room = body.right().saturating_sub(next + 2);
        put(buf, next + 2, y, room, &event.sentence(), tone);
        // Each of them leads to its time.
        app.hit(
            Rect {
                y,
                height: 1,
                ..area
            },
            Hit::Time(event.time),
        );
        y += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_and_hours() {
        let at = |year, month, day| clock::start_of(kit::Date::constant(year, month, day));
        let months = buckets(at(2025, 11, 22), at(2026, 2, 3));
        let names: Vec<&str> = months.iter().map(|one| one.1.as_str()).collect();
        assert_eq!(names, ["Nov", "Dec", "Jan", "Feb"]);
        let start = at(2026, 1, 10);
        assert_eq!(buckets(start, start + 2 * DAY - 1).len(), 48);
    }

    #[test]
    fn conditions_in_words() {
        for (when, words) in [
            (
                "disk.used_percent > 90 and disk.free_bytes < 10GB",
                "a drive is more than 90% full and less than 10GB is free on it",
            ),
            (
                "temperature.celsius > 97 and temperature.celsius < 120",
                "a sensor is hotter than 97°C",
            ),
            ("service[\"nginx\"] stopped", "nginx stops"),
            ("service failed", "a service fails"),
            ("container stopped", "a container stops"),
            ("network.up_rate > 50000000", "more than 48M/s goes up"),
            ("something else", "something else"),
        ] {
            assert_eq!(condition(when), words);
        }
    }
}
