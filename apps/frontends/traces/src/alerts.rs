//! What needs a look now, the rules that watch the machine with the line that each of them looks at, and
//! when they spoke before.

use kit::clock::DAY;
use kit::{Alert, Event, Point, Rule, Trouble, condition};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::paint::*;
use crate::parts::{End, ends, rule, say};
use crate::plot::{self, Ink, Line, Trace};
use crate::records::slots;
use crate::scene::{Axis, Cols};
use crate::shell;
use crate::words::{bytes, count, date, moment, per_second, short, to_minutes, weekday, width};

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

/// The row under the head.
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
    let x = bold(buf, line.x, line.y, room(line.x), &text, color) + 3;
    let rules = app.extra().rules.iter().filter(|rule| rule.on).count();
    let text = format!(
        "{} this machine",
        count(rules, "rule watches", "rules watch")
    );
    let text = app.extra().missing.or_brief(kit::Topic::Rules, text);
    let x = put(buf, x, line.y, room(x), &text, TEXT) + 3;
    crate::processes::filter_words(app, buf, x, line);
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

/// Returns the row after it, as all parts of this page do.
fn now(app: &mut App, buf: &mut Buffer, body: Rect, cols: Cols) -> u16 {
    let firing = firing(app);
    let mut y = body.y;
    let next = rule(buf, cols, y, "NOW", None, false);
    if firing.is_empty() {
        put(buf, cols.x, y + 1, 40, "All is well.", TEXT);
        return y + 3;
    }
    say(
        buf,
        next,
        y,
        cols.end,
        "enter shows in History when it began",
        DIM,
    );
    y += 1;
    let room = cols.end - cols.x;
    for (n, alert) in firing.iter().enumerate() {
        let records = behind(app, alert);
        let high = match body.height {
            _ if records.is_none() => 0,
            0..34 => 0,
            34..56 => 4,
            _ => 7,
        };
        // The rules need some room too.
        if y + high + 8 >= body.bottom() && n > 0 {
            let text = format!("and {} more", firing.len() - n);
            put(buf, cols.x, y, room, &text, HIGH);
            return y + 2;
        }
        let pick = Pick::Alert(n);
        let head = Rect::new(body.x, y, body.width, 2);
        if app.picked.as_ref() == Some(&pick) {
            ground(buf, head, LIT);
        }
        let color = trouble(Trouble::of(&alert.severity));
        let x = bold(buf, cols.x, y, room, &format!("● {}", alert.message), color);
        let word = format!(
            "{}, for {}",
            alert.severity,
            short((app.model.now.time - alert.since) / 1000)
        );
        put(buf, x + 2, y, cols.end.saturating_sub(x + 2), &word, HIGH);
        let since = format!("{} {}", weekday(alert.since), to_minutes(alert.since));
        let text = format!("since {since}, by the rule “{}”", alert.rule);
        put(buf, cols.x + 2, y + 1, room - 2, &text, DIM);
        app.hit(
            Rect {
                height: 2 + high,
                ..head
            },
            Hit::Pick(pick.clone()),
        );
        app.order.push(pick);
        y += 2;
        if let Some((points, limit)) = records.filter(|_| high > 0) {
            trend(
                app,
                buf,
                cols,
                Rect {
                    y,
                    height: high,
                    ..body
                },
                &points,
                limit,
                color,
            );
            y += high;
        }
        y += 1;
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

/// How it came to this: a percentage over the whole archive, from its lowest value to all, and its limit.
fn trend(
    app: &App,
    buf: &mut Buffer,
    cols: Cols,
    area: Rect,
    points: &[Point],
    limit: f64,
    color: Rgb,
) {
    let (from, to) = (app.past.oldest, app.past.now);
    // The words of time stand over it.
    let graph = cols.chart(area.y + 1, area.height - 1);
    let step = (to - from) as f64 / f64::from(graph.width.max(1));
    let axis = Axis::new(from, step, graph.width);
    axis.plate(buf, graph);
    put(
        buf,
        cols.x + 2,
        area.y,
        24,
        &format!("since {}", date(from)),
        DIM,
    );
    axis.times(buf, graph.x, area.y, cols.x + 27, None);
    let slots = slots(points, from, to, graph.width * 2);
    let averages = slots.iter().flatten().map(|slot| slot.0);
    let low = (averages.fold(100.0, f64::min).min(limit - 5.0) - 3.0).max(0.0);
    let part = |value: f64| ((value - low) / (100.0 - low)).clamp(0.0, 1.0);
    let limits = Line {
        trace: vec![Some(part(limit)); slots.len()],
        ink: Ink::Plain(HIGH),
        is_dotted: true,
    };
    plot::line(buf, graph, &limits);
    let of = |is_over: bool| -> Trace {
        let value = |slot: &Option<(f64, f64)>| slot.map(|slot| slot.0);
        let fits = |value: &f64| (*value >= limit) == is_over;
        slots
            .iter()
            .map(|slot| value(slot).filter(fits).map(part))
            .collect()
    };
    plot::line(buf, graph, &Line::new(of(false), FULL));
    plot::line(buf, graph, &Line::new(of(true), color));
    right(buf, cols.chart - 1, graph.y, "100%", DIM);
    right(
        buf,
        cols.chart - 1,
        graph.bottom() - 1,
        &format!("{low:.0}%"),
        DIM,
    );
    let last = points.last().map_or(0.0, |point| point.average);
    let end = |value: f64, name: &str, color: Rgb, sign: f64| End {
        at: part(value) + sign,
        color: Some(color),
        number: format!("{value:.0}%"),
        name: name.into(),
        tone: color,
        note: String::new(),
    };
    let list = vec![
        end(last, "now", color, 1e-6),
        end(limit, "the limit", HIGH, 0.0),
    ];
    ends(buf, cols.ends(graph.y, graph.height), list, 4);
}

/// Where the parts of a rule stand.
struct RuleCols {
    name: u16,
    when: u16,
    line: Option<Rect>,
    number: u16,
    tells: u16,
}

impl RuleCols {
    /// `longest` is the width of the longest condition.
    fn new(cols: Cols, longest: u16) -> Self {
        let wide = cols.end - cols.x;
        let (name, when, number, tells) = match wide {
            0..96 => (26, wide.saturating_sub(26), 0, 0),
            96..125 => (24, 42, 11, 8),
            125..160 => (28, 48, 12, 14),
            _ => (32, 56, 14, 30),
        };
        let left = wide.saturating_sub(name + when + number + tells + 1);
        // A long condition gets what the lines can spare.
        let more = (longest + 2)
            .saturating_sub(when)
            .min(left.saturating_sub(18));
        let (when, left) = (when + more, left - more);
        Self {
            name,
            when,
            line: (left >= 12).then(|| Rect::new(cols.x + name + when, 0, left - 1, 1)),
            number: cols.x + name + when + left + number,
            tells,
        }
    }
}

fn rules(app: &mut App, buf: &mut Buffer, body: Rect, cols: Cols, y: u16) -> u16 {
    if y + 3 > body.bottom() {
        return y;
    }
    let longest = app.extra().rules.iter().map(|rule| {
        let settings = &rule.settings;
        let lasting = settings.lasting.as_ref().map_or(0, |time| width(time) + 6);
        width(&condition(&settings.when, bytes)) + lasting
    });
    let places = RuleCols::new(cols, longest.max().unwrap_or(0));
    let next = rule(buf, cols, y, "RULES", None, false);
    let from = cols.x + places.name;
    if next < from {
        sign(buf, from - 1, y, " ", DIM);
        say(buf, from, y, cols.end, "speaks when", DIM);
    }
    let now = app.model.now.time;
    if let Some(line) = places.line {
        sign(buf, line.x - 1, y, " ", DIM);
        let words = if line.width >= 30 {
            "its value in the last 24 hours"
        } else {
            "last 24 hours"
        };
        say(buf, line.x, y, cols.end, words, DIM);
        right(buf, places.number, y, " highest", DIM);
        sign(buf, places.number, y, " ", DIM);
        sign(buf, places.number + 1, y, " ", DIM);
        say(buf, places.number + 2, y, cols.end + 1, "tells", DIM);
    }
    let rules: Vec<Rule> = app.extra().rules.clone();
    let is_shown = |rule: &&Rule| app.fits_filter(&[&rule.settings.name, &rule.settings.when]);
    let rules: Vec<Rule> = rules.iter().filter(is_shown).cloned().collect();
    let left = body.bottom() - y - 1;
    // With room, each rule has two rows, and its line more height.
    let each = if left > rules.len() as u16 * 2 + 14 {
        2
    } else {
        1
    };
    let mut row = y + 1;
    for rule in rules.iter().take(usize::from(left / each)) {
        let settings = &rule.settings;
        let pick = Pick::Rule(settings.name.clone());
        let spot = Rect::new(body.x, row, body.width, each);
        if let Some(line) = places.line {
            fill(
                buf,
                Rect {
                    y: row,
                    height: each,
                    ..line
                },
                PLATE,
            );
        }
        if app.picked.as_ref() == Some(&pick) {
            ground(buf, spot, LIT);
        }
        app.hit(spot, Hit::Pick(pick.clone()));
        app.order.push(pick);
        // A click on the switch turns the rule on or off.
        app.hit(Rect { width: 4, ..spot }, Hit::Rule(settings.name.clone()));
        let mut alerts = app.extra().alerts.iter();
        let firing = alerts.find(|alert| alert.rule == settings.name);
        let firing = firing.map(|alert| Trouble::of(&alert.severity));
        let quiet = if rule.on { IN } else { DIM };
        sign(
            buf,
            cols.x,
            row,
            if rule.on { "●" } else { "○" },
            firing.map_or(quiet, trouble),
        );
        let tone = if rule.on { TEXT } else { DIM };
        let x = cols.x + 2;
        if firing.is_some() {
            bold(buf, x, row, places.name - 3, &settings.name, HIGH);
        } else {
            put(buf, x, row, places.name - 3, &settings.name, tone);
        }
        let mut words = condition(&settings.when, bytes);
        if let Some(lasting) = &settings.lasting {
            if each == 1 {
                words.push_str(&format!(", for {lasting}"));
            } else {
                put(
                    buf,
                    from,
                    row + 1,
                    places.when - 1,
                    &format!("and stays so for {lasting}"),
                    DIM,
                );
            }
        }
        if each > 1 {
            put(buf, x, row + 1, places.name - 3, &settings.severity, DIM);
        }
        if !rule.on {
            words = format!("switched off: {words}");
        }
        put(buf, from, row, places.when - 1, &words, tone);
        if let Some(line) = places.line {
            let area = Rect {
                y: row,
                height: each,
                ..line
            };
            let text = value(app, buf, area, rule, now);
            right(buf, places.number, row, &text, tone);
            let to = if rule.goes_to.is_empty() {
                "nobody".into()
            } else {
                rule.goes_to.join(", ")
            };
            put(
                buf,
                places.number + 2,
                row,
                places.tells.saturating_sub(2),
                &to,
                DIM,
            );
        }
        row += each;
    }
    if rules.is_empty() {
        let text = app
            .extra()
            .missing
            .or(kit::Topic::Rules, "There are no rules like that.");
        put(buf, cols.x, row, cols.end - cols.x, &text, DIM);
        row += 1;
    }
    row + 1
}

/// The line that a rule looks at, in its color where it was over the limit. Returns the highest value.
fn value(app: &App, buf: &mut Buffer, area: Rect, rule: &Rule, now: i64) -> String {
    let Some((metric, limit)) = limit_of(rule) else {
        return spoke(app, buf, area, rule, now);
    };
    // Of several drives or sensors, the one that is nearest to the limit.
    let mut all: Vec<Option<f64>> = vec![None; usize::from(area.width) * 2];
    for series in app
        .extra()
        .history
        .iter()
        .filter(|one| one.metric == metric)
    {
        let slots = slots(&series.points, now - DAY, now, area.width * 2);
        for (most, slot) in all.iter_mut().zip(slots) {
            let value = slot.map(|slot| slot.0);
            *most = most.zip(value).map(|(a, b)| a.max(b)).or(*most).or(value);
        }
    }
    let Some(highest) = all.iter().flatten().copied().reduce(f64::max) else {
        return String::new();
    };
    // The limit is at three quarters of the height.
    let part = |value: f64| (value / limit * 0.75).clamp(0.0, 1.0);
    let color = trouble(Trouble::of(&rule.settings.severity));
    let color = if color == TEXT { KEY } else { color };
    for (is_over, color) in [(false, if rule.on { FULL } else { RULE }), (true, color)] {
        let fits = |value: &f64| (*value >= limit) == is_over;
        let trace = all
            .iter()
            .map(|value| value.filter(fits).map(part))
            .collect();
        plot::line(buf, area, &Line::new(trace, color));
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
fn spoke(app: &App, buf: &mut Buffer, area: Rect, rule: &Rule, now: i64) -> String {
    let axis = Axis::new(
        now - DAY,
        DAY as f64 / f64::from(area.width.max(1)),
        area.width,
    );
    let is_own =
        |event: &&Event| event.kind == "alertFiring" && event.subject == rule.settings.name;
    let mut times = 0;
    for event in app.extra().events.iter().filter(is_own) {
        times += 1;
        if let Some(at) = axis.cell(event.time) {
            for y in area.top()..area.bottom() {
                sign(buf, area.x + at, y, "│", trouble(event.trouble()));
            }
        }
    }
    count(times, "time", "times")
}

fn earlier(app: &mut App, buf: &mut Buffer, body: Rect, cols: Cols, y: u16) {
    if y + 2 > body.bottom() {
        return;
    }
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
    let next = rule(buf, cols, y, "EARLIER", None, false);
    let words = format!(
        "{}, a click shows that time in History",
        count(past.len(), "time", "times")
    );
    say(buf, next, y, cols.end, &words, DIM);
    if past.is_empty() {
        let text = app
            .extra()
            .missing
            .or(kit::Topic::Events, "No rule spoke before.");
        put(buf, cols.x, y + 1, cols.end - cols.x, &text, TEXT);
    }
    // On a wide screen the list goes on in more columns.
    let wide = cols.end - cols.x;
    let across = (wide / if wide < 140 { 54 } else { 70 }).max(1);
    let each = wide / across;
    // A narrow column has no room for the weekday.
    let long = if each < 70 { 13 } else { 18 };
    let rows = body.bottom() - y - 1;
    for (n, event) in (0..rows * across).zip(&past) {
        let (x, row) = (cols.x + n / rows * each, y + 1 + n % rows);
        let time = if each < 70 {
            moment(event.time, 30 * DAY)
        } else {
            format!("{:<11} {}", weekday(event.time), to_minutes(event.time))
        };
        put(buf, x, row, long, &time, DIM);
        let color = match event.trouble() {
            Trouble::None => IN,
            how => trouble(how),
        };
        sign(buf, x + long, row, "●", color);
        put(
            buf,
            x + long + 2,
            row,
            each.saturating_sub(long + 4),
            &event.sentence(),
            TEXT,
        );
        // Each of them leads to its time.
        app.hit(Rect::new(x, row, each - 1, 1), Hit::Time(event.time));
    }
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
