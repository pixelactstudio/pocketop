//! What needs a look now, the rules that watch the computer, and when they spoke before.

use kit::{Alert, Event, Point, Rule, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph;
use crate::paint::*;
use crate::records::slots;
use crate::words::{bytes, count, fit, long, short, to_minutes, weekday, width, wrap};
use crate::{lists, parts, shell};

/// What fires now, the worst first.
pub fn firing(app: &App) -> Vec<Alert> {
    let mut all = app.extra().alerts.clone();
    all.sort_by_key(|alert| {
        let trouble = Trouble::of(&alert.severity);
        std::cmp::Reverse((trouble, alert.since))
    });
    all
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.order.clear();
    if !app.has_agent() {
        let y = shell::no_agent(app, buf, area, "There are no alerts without the agent.");
        let rest = Rect {
            y,
            height: area.bottom().saturating_sub(y),
            ..area
        };
        fill(buf, rest, GROUND);
        app.scroll(Vec::new(), 1);
        return;
    }
    app.past.need(100);
    let y = now(app, buf, area) + 1;
    let y = rules(app, buf, area, y) + 1;
    earlier(app, buf, area, y);
    // This page does not scroll as a whole, so everything in sight can be picked.
    let order = std::mem::take(&mut app.order);
    let fits = order.len();
    app.scroll(order, fits);
}

/// One block for each alert, beside each other as far as there is room. Returns the row after them.
fn now(app: &mut App, buf: &mut Buffer, area: Rect) -> u16 {
    let firing = firing(app);
    let title = Rect { height: 1, ..area };
    if firing.is_empty() {
        parts::title(buf, title, "alerts", "all is well");
        let row = Rect {
            y: area.y + 1,
            height: 1,
            ..area
        };
        fill(buf, row, LAND);
        put(
            buf,
            area.x + 1,
            row.y,
            area.width - 2,
            "No rule speaks now.",
            TEXT,
        );
        return row.bottom();
    }
    let next = parts::title(
        buf,
        title,
        "alerts",
        &count(firing.len(), "thing needs a look", "things need a look"),
    );
    let text = "enter shows the time when it began";
    put(
        buf,
        next + 2,
        area.y,
        area.right().saturating_sub(next + 3),
        text,
        DIM,
    );
    let high = match area.height {
        0..30 => 3,
        30..60 => 10,
        _ => 15,
    };
    let across = (area.width / 52).clamp(1, 3).min(firing.len() as u16);
    let down = if area.height >= 40 { 2 } else { 1 };
    let shown = firing.len().min(usize::from(across * down));
    let edge = |n: u16| area.x + (area.width + 1) * n / across;
    for (n, alert) in firing.iter().take(shown).enumerate() {
        let (column, row) = (n as u16 % across, n as u16 / across);
        let place = Rect {
            x: edge(column),
            y: area.y + 1 + row * (high + 1),
            width: edge(column + 1) - edge(column) - 1,
            height: high,
        };
        one(app, buf, place, n, alert);
    }
    let end = area.y + 1 + (shown as u16).div_ceil(across) * (high + 1) - 1;
    if firing.len() > shown {
        let text = format!("and {} more", firing.len() - shown);
        put(buf, area.x + 1, end, 40, &text, WARN);
        return end + 1;
    }
    end
}

fn one(app: &mut App, buf: &mut Buffer, area: Rect, n: usize, alert: &Alert) {
    let pick = Pick::Alert(n);
    let color = trouble(Trouble::of(&alert.severity));
    fill(buf, area, LAND);
    let head = Rect { height: 1, ..area };
    fill(buf, head, color);
    let ink = on(color);
    let age = short((app.model.now.time - alert.since) / 1000);
    let age = format!("for {age}");
    let end = area.right() - 1;
    bold(
        buf,
        area.x + 1,
        area.y,
        area.width.saturating_sub(width(&age) + 3),
        &alert.message,
        ink,
    );
    right(buf, end, area.y, &age, ink);
    let room = area.width - 2;
    let since = format!("{} {}", weekday(alert.since), to_minutes(alert.since));
    let rule = condition(app, &alert.rule);
    let text = format!("since {since}. The rule “{}”{rule}.", alert.rule);
    let mut y = area.y + 1;
    for line in wrap(&text, room).into_iter().take(2) {
        put(buf, area.x + 1, y, room, &line, TEXT);
        y += 1;
    }
    let place = Rect {
        y: y + 1,
        height: area.bottom().saturating_sub(y + 1),
        ..area
    };
    if place.height >= 5 {
        if let Some((points, limit)) = behind(app, alert) {
            // How it came to this: the records of the whole archive, and the limit as a line.
            trend(app, buf, place, &points, limit, color);
        } else {
            before(app, buf, place, alert);
        }
    }
    if app.picked.as_ref() == Some(&pick) {
        frame(buf, Spot::of(area).shrink_sides(), HIGH);
    }
    app.hit(area, Hit::Pick(pick.clone()));
    app.order.push(pick);
}

/// What happened to the same thing before, when there are no numbers about it.
fn before(app: &App, buf: &mut Buffer, area: Rect, alert: &Alert) {
    let name = lists::unit(&alert.subject);
    let all = events(app, |_| true);
    let own = all.iter().filter(|event| {
        lists::unit(&event.subject) == name
            || event
                .message
                .split(' ')
                .any(|word| lists::unit(word) == name)
    });
    put(
        buf,
        area.x + 1,
        area.y,
        area.width - 2,
        &format!("what happened to {name} before"),
        DIM,
    );
    for (event, y) in own.zip(area.y + 1..area.bottom()) {
        let time = format!("{} {}", weekday(event.time), to_minutes(event.time));
        put(buf, area.x + 1, y, 17, &time, DIM);
        let color = trouble(event.trouble());
        put(
            buf,
            area.x + 19,
            y,
            area.width - 20,
            &event.sentence(),
            color,
        );
    }
}

/// `: a drive is more than 90% full`, for a rule by its name.
fn condition(app: &App, name: &str) -> String {
    let mut all = app.extra().rules.iter();
    let rule = all.find(|rule| rule.settings.name == name);
    let when = rule.map(|rule| kit::condition(&rule.settings.when, bytes));
    when.filter(|when| !when.is_empty())
        .map_or(String::new(), |when| format!(": {when}"))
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

/// A percentage over the whole archive, with the limit as a line.
fn trend(app: &App, buf: &mut Buffer, area: Rect, points: &[Point], limit: f64, color: Rgb) {
    let (from, to) = (app.past.oldest, app.past.now);
    let inner = Rect {
        x: area.x + 6,
        width: area.width - 7,
        height: area.height - 1,
        ..area
    };
    let marks = graph::marks(from, to, inner.width, 12);
    graph::ground(buf, inner, &marks);
    let trace = slots(points, from, to, inner.width);
    let trace = trace.into_iter().map(|slot| slot.map(|slot| slot.0));
    let trace: Vec<Option<f64>> = trace.collect();
    graph::bars(buf, inner, &trace, 100.0, |value, _| {
        if value >= limit { color } else { FULL }
    });
    let high = (limit / 100.0 * f64::from(inner.height)).ceil() as u16;
    let line = inner.bottom() - high.clamp(1, inner.height);
    for x in inner.left()..inner.right() {
        if let Some(cell) = buf.cell_mut((x, line)) {
            // Where the graph ends in this row, the line stands on what fills more of it.
            if matches!(cell.symbol(), "▄" | "▅" | "▆" | "▇") {
                cell.set_bg(cell.fg);
            }
            cell.set_symbol("─").set_fg(HIGH.into());
        }
    }
    let end = inner.x - 1;
    if line > inner.y {
        right(buf, end, inner.y, "100%", DIM);
    }
    right(buf, end, inner.bottom() - 1, "0", DIM);
    right(buf, end, line, &format!("{limit:.0}%"), HIGH);
    graph::times(buf, inner, inner.bottom(), &marks, "now");
}

/// Where the columns of the rules stand.
struct Places {
    names: u16,
    when: u16,
    after: u16,
    tells: u16,
    /// How often a rule spoke, and when. Only in a wide window.
    spoken: Option<Rect>,
}

impl Places {
    fn new(area: Rect) -> Self {
        let is_wide = area.width >= 160;
        let names = area.x + 8;
        let when = names + if area.width < 100 { 21 } else { 27 };
        let tells = match area.width {
            // What a rule is about matters more than whom it tells.
            ..100 => area.right(),
            100..160 => area.right() - 13,
            _ => area.right() - 20,
        };
        let wide = if is_wide { area.width / 3 } else { 0 };
        let spoken = is_wide.then(|| Rect::new(tells - wide - 2, 0, wide, 1));
        let after = spoken.map_or(tells, |spoken| spoken.x) - 10;
        Self {
            names,
            when,
            after,
            tells,
            spoken,
        }
    }
}

fn rules(app: &mut App, buf: &mut Buffer, area: Rect, y: u16) -> u16 {
    let rules: Vec<Rule> = app.extra().rules.clone();
    if y + 3 > area.bottom() {
        return y;
    }
    if rules.is_empty() {
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        let x = parts::title(buf, line, "rules", "") + 2;
        let text = app.extra().missing.or(kit::Topic::Rules, "There are none.");
        put(buf, x, y, line.right().saturating_sub(x), &text, TEXT);
        return y + 2;
    }
    let left = area.bottom() - y;
    // Earlier alerts have a part of a high page.
    let room = if left > 24 {
        left * 3 / 5
    } else {
        left.min(rules.len() as u16 + 1)
    };
    let high = if (rules.len() as u16) * 2 < room {
        2
    } else {
        1
    };
    let shown = usize::from((room - 1) / high).min(rules.len());
    let height = shown as u16 * high + 1;
    let area = Rect { y, height, ..area };
    fill(buf, area, LAND);
    let places = Places::new(area);
    let on = rules.iter().filter(|rule| rule.on).count();
    parts::title(buf, area, "rules", "");
    put(
        buf,
        places.names,
        y,
        20,
        &format!("{on} of {} rules on", rules.len()),
        HIGH,
    );
    put(buf, places.when, y, 30, "speaks when", DIM);
    put(buf, places.after, y, 8, "after", DIM);
    if places.tells < area.right() {
        put(buf, places.tells, y, 14, "tells", DIM);
    }
    if let Some(spot) = places.spoken {
        let whole = long(app.past.now - app.past.oldest);
        put(
            buf,
            spot.x,
            y,
            spot.width,
            &format!("when it spoke, in {whole}"),
            DIM,
        );
    }
    for (n, one) in rules.iter().take(shown).enumerate() {
        let y = y + 1 + n as u16 * high;
        rule(
            app,
            buf,
            Rect {
                y,
                height: high,
                ..area
            },
            &places,
            one,
        );
    }
    area.bottom()
}

fn rule(app: &mut App, buf: &mut Buffer, row: Rect, places: &Places, one: &Rule) {
    let settings = &one.settings;
    let y = row.y;
    let pick = Pick::Rule(settings.name.clone());
    if app.picked.as_ref() == Some(&pick) {
        fill(buf, row, PICKED);
    }
    app.hit(row, Hit::Pick(pick.clone()));
    app.order.push(pick);
    // The switch: a click on it turns the rule on or off.
    let switch = Rect::new(row.x + 1, y, 5, 1);
    let (word, ground) = if one.on {
        (" on  ", AMOUNT)
    } else {
        (" off ", EMPTY)
    };
    fill(buf, switch, ground);
    bold(buf, switch.x, y, 5, word, on(ground));
    app.hit(
        Rect {
            width: 7,
            x: row.x,
            ..switch
        },
        Hit::Rule(settings.name.clone()),
    );
    let mut firing = app.machine.extra.alerts.iter();
    let firing = firing.find(|alert| alert.rule == settings.name);
    let tone = if one.on { TEXT } else { DIM };
    let color = firing.map_or(tone, |alert| trouble(Trouble::of(&alert.severity)));
    let room = places.when - places.names - 1;
    bold(buf, places.names, y, room, &settings.name, color);
    let when = kit::condition(&settings.when, bytes);
    let room = places.after.saturating_sub(places.when + 1);
    put(buf, places.when, y, room, &when, tone);
    let lasting = settings.lasting.as_deref().unwrap_or("at once");
    put(buf, places.after, y, 8, lasting, tone);
    let whom = match (one.on, one.goes_to.is_empty()) {
        (false, _) => "switched off".into(),
        (_, true) => "only this page".into(),
        _ => one.goes_to.join(", "),
    };
    put(
        buf,
        places.tells,
        y,
        row.right().saturating_sub(places.tells + 1),
        &whom,
        tone,
    );
    if let Some(spot) = places.spoken {
        spoken(app, buf, Rect { y, ..spot }, &settings.name);
    }
}

/// When a rule spoke, over the whole archive, and how often.
fn spoken(app: &App, buf: &mut Buffer, area: Rect, rule: &str) {
    let (from, to) = (app.past.oldest, app.past.now);
    let line = Rect {
        width: area.width - 10,
        ..area
    };
    fill(buf, line, EMPTY);
    let events = app.past.whole.events.iter();
    let events = events.filter(|event| event.kind == "alertFiring" && event.subject == rule);
    let mut times: Vec<(i64, &str)> = events
        .map(|event| (event.time, event.severity.as_str()))
        .collect();
    // The record of an alert that fires now can be missing, or a moment later.
    for alert in app.extra().alerts.iter().filter(|alert| alert.rule == rule) {
        if !times
            .iter()
            .any(|one| (one.0 - alert.since).abs() < kit::clock::MINUTE)
        {
            times.push((alert.since, &alert.severity));
        }
    }
    let number = times.len();
    for (time, severity) in times {
        let part = (time - from) as f64 / (to - from).max(1) as f64;
        let at = (part.clamp(0.0, 0.999) * f64::from(line.width)) as u16;
        let color = match Trouble::of(severity) {
            Trouble::None => AMOUNT,
            how => trouble(how),
        };
        fill(buf, Rect::new(line.x + at, area.y, 1, 1), color);
    }
    let text = if number == 0 {
        "never".into()
    } else {
        count(number, "time", "times")
    };
    put(buf, line.right() + 1, area.y, 9, &text, DIM);
}

fn earlier(app: &mut App, buf: &mut Buffer, area: Rect, y: u16) {
    if y + 2 > area.bottom() {
        return;
    }
    let area = Rect {
        y,
        height: area.bottom() - y,
        ..area
    };
    fill(buf, area, LAND);
    let next = parts::title(buf, area, "earlier", "");
    put(buf, next + 2, y, 40, "a click shows that time", DIM);
    let past = events(app, |kind| kind.starts_with("alert"));
    if past.is_empty() {
        let text = app
            .extra()
            .missing
            .or(kit::Topic::Events, "No rule spoke before.");
        put(buf, area.x + 1, y + 1, area.width - 2, &text, TEXT);
    }
    let rows = area.height - 1;
    // Few of them have the whole width.
    let needed = past.len().div_ceil(rows.into()).max(1);
    let across = usize::from(area.width / 72).clamp(1, needed) as u16;
    let each = area.width / across;
    for (n, event) in past.iter().take(usize::from(rows * across)).enumerate() {
        let (column, row) = (n as u16 / rows, n as u16 % rows);
        let spot = Rect::new(area.x + column * each, y + 1 + row, each - 1, 1);
        let time = format!("{} {}", weekday(event.time), to_minutes(event.time));
        put(buf, spot.x + 1, spot.y, 17, &time, DIM);
        let ago = short((app.past.now - event.time) / 1000);
        right(buf, spot.x + 27, spot.y, &ago, DIM);
        let color = trouble(event.trouble());
        put(
            buf,
            spot.x + 30,
            spot.y,
            spot.width - 31,
            &event.sentence(),
            color,
        );
        app.hit(spot, Hit::Time(event.time));
    }
}

/// All events of a kind that are known, the newest first.
pub fn events(app: &App, is_wanted: impl Fn(&str) -> bool) -> Vec<Event> {
    let whole = &app.past.whole.events;
    // Those of the last hours are there from the start.
    let all = if whole.is_empty() {
        &app.extra().events
    } else {
        whole
    };
    let own = all.iter().filter(|event| is_wanted(&event.kind));
    let mut own: Vec<Event> = own.cloned().collect();
    own.sort_by_key(|event| std::cmp::Reverse(event.time));
    own
}

/// An alert in few words: the unit first, without its long endings.
pub fn plain(alert: &Alert) -> String {
    let name = lists::unit(&alert.subject);
    let name = name.split('@').next().unwrap_or(name);
    let text = if alert.message.ends_with(" failed") && !name.is_empty() {
        format!("{name} failed")
    } else {
        alert.message.clone()
    };
    fit(&text, 48).into_owned()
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
    fn the_columns_have_room_in_every_window() {
        for width in shell::LEAST.0..320 {
            let places = Places::new(Rect::new(0, 0, width, 40));
            assert!(places.when + 10 < places.after, "{width}");
            assert!(places.after + 8 < places.tells, "{width}");
            // In a small window nothing says whom a rule tells.
            assert!(
                places.tells == width || places.tells + 12 < width,
                "{width}"
            );
        }
    }
}
