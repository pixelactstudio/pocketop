//! What needs a look now, the rules that watch the machine, and when they spoke before.

use kit::{Alert, Event, Point, Rule, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph::{Pile, stream};
use crate::grid::{least, rule, tiles};
use crate::paint::*;
use crate::records::slots;
use crate::shell;
use crate::words::{bytes, count, date, long, short, to_minutes, weekday};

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

/// Where the columns of this page stand. The first two are the same in all of its parts.
struct Places {
    area: Rect,
    x: u16,
    names: u16,
    /// The column of the words.
    text: u16,
    right: u16,
    /// How long a rule waits, and whom it tells.
    after: u16,
    tells: u16,
    /// When a rule spoke. Only in a wide window.
    graph: Option<(u16, u16)>,
}

impl Places {
    fn new(area: Rect) -> Self {
        let (x, right) = (area.x + 1, area.right() - 1);
        let names = match area.width {
            0..100 => 24,
            100..160 => 28,
            _ => 36,
        };
        let text = x + names + 3;
        let left = right.saturating_sub(text);
        let is_wide = left > 130;
        let tells = right.saturating_sub(if is_wide { 24 } else { 15 });
        let wide = if is_wide { left / 3 } else { 0 };
        let graph = is_wide.then(|| (tells - 3 - wide, wide));
        let after = graph.map_or(tells, |graph| graph.0) - 11;
        Self {
            area,
            x,
            names,
            text,
            right,
            after,
            tells,
            graph,
        }
    }

    /// The title of a part, and what its columns are.
    fn head(&self, buf: &mut Buffer, y: u16, title: &str, color: Rgb) {
        fill(buf, Rect::new(self.area.x, y, self.area.width, 1), color);
        bold(buf, self.x, y, self.names, title, HIGH);
    }

    fn row(&self, y: u16, height: u16) -> Rect {
        Rect::new(self.area.x, y, self.area.width, height)
    }

    fn rules(&self, buf: &mut Buffer, top: u16, bottom: u16, is_whole: bool) {
        rule(buf, self.text - 2, top, bottom);
        if is_whole {
            let graph = self.graph.map(|graph| graph.0);
            for x in [Some(self.after), graph, Some(self.tells)]
                .into_iter()
                .flatten()
            {
                rule(buf, x - 2, top, bottom);
            }
        }
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.order.clear();
    if !app.has_agent() {
        shell::no_agent(app, buf, area, "There are no alerts without the agent.");
        app.scroll(Vec::new(), 1);
        return;
    }
    let places = Places::new(area);
    app.past.need(100);
    let y = now(app, buf, &places);
    let y = rules(app, buf, &places, y);
    earlier(app, buf, &places, y);
    // This page does not scroll as a whole, so everything in sight can be picked.
    let order = std::mem::take(&mut app.order);
    let fits = order.len();
    app.scroll(order, fits);
}

/// Returns the row after it, as all parts of this page do.
fn now(app: &mut App, buf: &mut Buffer, places: &Places) -> u16 {
    let firing = firing(app);
    let area = places.area;
    let mut y = area.y;
    let title = match firing.len() {
        0 => "ALL IS WELL".into(),
        number => count(number, "THING NEEDS A LOOK", "THINGS NEED A LOOK"),
    };
    places.head(buf, y, &title, TOP);
    let room = places.right - places.text;
    if firing.is_empty() {
        put(buf, places.text, y, room, "No rule speaks now.", TEXT);
        places.rules(buf, y, y + 1, false);
        return y + 1;
    }
    let text = "enter shows the time when it began";
    put(buf, places.text, y, room, text, TEXT);
    y += 1;
    let is_roomy = area.height >= 30;
    for (n, alert) in firing.iter().enumerate() {
        let records = behind(app, alert);
        let graph = if records.is_some() && is_roomy { 5 } else { 0 };
        let rows = 2 + graph + u16::from(is_roomy);
        // The rules need some room too.
        if y + rows + 6 >= area.bottom() {
            let text = format!("and {} more", firing.len() - n);
            put(buf, places.text, y, room, &text, HIGH);
            y += 1;
            break;
        }
        let pick = Pick::Alert(n);
        let row = places.row(y, rows - u16::from(is_roomy));
        if app.picked.as_ref() == Some(&pick) {
            fill(buf, row, PICKED);
        }
        let color = trouble(Trouble::of(&alert.severity));
        for y in row.top()..row.bottom() {
            dot(buf, area.x, y, "▌", color);
        }
        bold(buf, places.x, y, places.names, &alert.severity, color);
        let age = short((app.model.now.time - alert.since) / 1000);
        put(
            buf,
            places.x,
            y + 1,
            places.names,
            &format!("for {age}"),
            TEXT,
        );
        bold(buf, places.text, y, room, &alert.message, HIGH);
        let since = format!("{} {}", weekday(alert.since), to_minutes(alert.since));
        let rule = condition(app, &alert.rule);
        let text = format!("since {since}. The rule “{}”{rule}", alert.rule);
        put(buf, places.text, y + 1, room, &text, TEXT);
        if let (true, Some((points, limit))) = (graph > 0, records) {
            // How it came to this: the records of the whole archive, and the limit as a line.
            let spot = Rect::new(places.text, y + 3, room.saturating_sub(7), 4);
            trend(app, buf, spot, &points, limit, color);
        }
        app.hit(row, Hit::Pick(pick.clone()));
        app.order.push(pick);
        y += rows;
    }
    places.rules(buf, area.y, y, false);
    y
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

/// A percentage over the whole archive, from its lowest value to all, with the limit as a line.
fn trend(app: &App, buf: &mut Buffer, area: Rect, points: &[Point], limit: f64, color: Rgb) {
    let (from, to) = (app.past.oldest, app.past.now);
    let slots = slots(points, from, to, area.width);
    let averages = slots.iter().flatten().map(|slot| slot.0);
    let low = averages.fold(100.0, f64::min).min(limit - 5.0) - 3.0;
    let low = (low / 10.0).floor().max(0.0) * 10.0;
    let part = |value: f64| ((value - low) / (100.0 - low)).clamp(0.0, 1.0);
    let piles: Vec<Pile> = slots
        .iter()
        .map(|slot| {
            let up = slot.map(|(value, _)| {
                let color = if value >= limit { color } else { FLOWS[1] };
                vec![(color, part(value))]
            });
            Pile {
                up: up.unwrap_or_default(),
                down: Vec::new(),
            }
        })
        .collect();
    stream(buf, area, 0, &piles);
    let line = area.bottom() - 1 - (part(limit) * f64::from(area.height) - 0.01) as u16;
    for x in area.left()..area.right() {
        if let Some(cell) = buf.cell_mut((x, line))
            && cell.symbol() == " "
        {
            cell.set_symbol("─").set_fg(DIM.into());
        }
    }
    let words = format!("{} to now", date(from));
    put(buf, area.x, area.y - 1, area.width, &words, DIM);
    let end = area.right() + 7;
    right(buf, end, area.y - 1, "100%", DIM);
    right(buf, end, line, &format!("{limit:.0}%"), HIGH);
    right(buf, end, area.bottom() - 1, &format!("{low:.0}%"), DIM);
}

fn rules(app: &mut App, buf: &mut Buffer, places: &Places, y: u16) -> u16 {
    let rules: Vec<Rule> = app.extra().rules.clone();
    let on = rules.iter().filter(|rule| rule.on).count();
    if rules.is_empty() {
        places.head(buf, y, "RULES", HEAD);
        let text = app.extra().missing.or(kit::Topic::Rules, "There are none.");
        let room = places.right - places.text;
        put(buf, places.text, y, room, &text, TEXT);
        return y + 1;
    }
    let title = format!("{on} OF {} RULES ON", rules.len());
    places.head(buf, y, &title, HEAD);
    put(buf, places.text, y, 30, "speaks when", DIM);
    put(buf, places.after, y, 8, "after", DIM);
    if let Some((x, wide)) = places.graph {
        let whole = long(app.past.now - app.past.oldest);
        put(buf, x, y, wide, &format!("when it spoke, in {whole}"), DIM);
    }
    put(
        buf,
        places.tells,
        y,
        places.right - places.tells,
        "tells",
        DIM,
    );
    let left = places.area.bottom().saturating_sub(y + 5);
    let top = y;
    let mut y = y + 1;
    for one in rules.iter().take(usize::from(left.max(1))) {
        let settings = &one.settings;
        let pick = Pick::Rule(settings.name.clone());
        let row = places.row(y, 1);
        if app.picked.as_ref() == Some(&pick) {
            fill(buf, row, PICKED);
        }
        app.hit(row, Hit::Pick(pick.clone()));
        app.order.push(pick);
        // The switch: a click on it turns the rule on or off.
        let switch = Rect::new(places.area.x, y, 6, 1);
        app.hit(switch, Hit::Rule(settings.name.clone()));
        let mut firing = app.machine.extra.alerts.iter();
        let firing = firing.find(|alert| alert.rule == settings.name);
        let firing = firing.map(|alert| Trouble::of(&alert.severity));
        let tone = if one.on { TEXT } else { DIM };
        let (word, color) = if one.on { ("on", KEY) } else { ("off", DIM) };
        bold(buf, places.x, y, 3, word, color);
        let color = firing.map_or(tone, trouble);
        put(
            buf,
            places.x + 4,
            y,
            places.names - 4,
            &settings.name,
            color,
        );
        let when = kit::condition(&settings.when, bytes);
        let room = places.after.saturating_sub(places.text + 3);
        put(buf, places.text, y, room, &when, tone);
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
            places.right - places.tells,
            &whom,
            tone,
        );
        if let Some((x, wide)) = places.graph {
            spoken(app, buf, Rect::new(x, y, wide, 1), &settings.name);
        }
        y += 1;
    }
    places.rules(buf, top, y, true);
    y
}

/// When a rule spoke, over the whole archive.
fn spoken(app: &App, buf: &mut Buffer, area: Rect, rule: &str) {
    let (from, to) = (app.past.oldest, app.past.now);
    for x in area.left()..area.right() {
        dot(buf, x, area.y, "─", EMPTY);
    }
    for event in &app.past.whole.events {
        if event.kind != "alertFiring" || event.subject != rule {
            continue;
        }
        let part = (event.time - from) as f64 / (to - from).max(1) as f64;
        let at = (part.clamp(0.0, 0.999) * f64::from(area.width)) as u16;
        let color = match Trouble::of(&event.severity) {
            Trouble::None => FULL,
            how => trouble(how),
        };
        dot(buf, area.x + at, area.y, "●", color);
    }
}

fn earlier(app: &mut App, buf: &mut Buffer, places: &Places, y: u16) {
    let bottom = places.area.bottom();
    if y + 2 > bottom {
        return;
    }
    places.head(buf, y, "EARLIER", HEAD);
    put(buf, places.text, y, 40, "a click shows that time", DIM);
    let past = events(app, |kind| kind.starts_with("alert"));
    let room = places.right - places.text;
    if past.is_empty() {
        let text = app
            .extra()
            .missing
            .or(kit::Topic::Events, "No rule spoke before.");
        put(buf, places.text, y + 1, room, &text, TEXT);
    }
    let area = places.row(y + 1, bottom - y - 1);
    let sentences: Vec<String> = past.iter().map(Event::sentence).collect();
    let wide = least(sentences.iter().map(String::as_str), 34);
    let spots = tiles(buf, area, past.len(), wide);
    // Alone, the list stands on the columns of the page.
    let is_alone = spots
        .first()
        .is_none_or(|spot| spot.width + 1 == area.width);
    let (names, text) = if is_alone {
        (places.names, places.text - places.x)
    } else {
        (27, 30)
    };
    for (event, spot) in past.iter().zip(spots) {
        let (x, y) = (spot.x + 1, spot.y);
        let ago = short((app.past.now - event.time) / 1000);
        let time = format!("{} {}", weekday(event.time), to_minutes(event.time));
        put(buf, x, y, 17, &time, TEXT);
        right(buf, x + names, y, &ago, DIM);
        let color = match event.trouble() {
            Trouble::None => RULE,
            how => trouble(how),
        };
        dot(buf, x + text, y, "●", color);
        let x = x + text + 2;
        put(buf, x, y, spot.right() - x, &event.sentence(), TEXT);
        app.hit(spot, Hit::Time(event.time));
    }
    places.rules(buf, y, if is_alone { bottom } else { y + 1 }, false);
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
    fn the_columns_have_room_in_every_window() {
        for width in crate::shell::LEAST.0..320 {
            let places = Places::new(Rect::new(0, 0, width, 40));
            assert!(places.text + 10 < places.after, "{width}");
            assert!(places.after + 8 < places.tells, "{width}");
            assert!(places.tells + 10 < places.right, "{width}");
        }
    }
}
