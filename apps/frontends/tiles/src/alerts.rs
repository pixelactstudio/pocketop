//! What needs a person now, and the rules that watch the machine, each with its switch.

use kit::clock;
use kit::{Alert, Event, Rule, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick};
use crate::closer::Subject;
use crate::paint::{DIM, GOOD, HIGH, bold, fit, ground, put, right, width, wrap};
use crate::shell::{Size, color_of, missing, no_agent};
use crate::tile::{Tone, across, below, beside, down, inner, section, surface};
use crate::words::{ago, bytes, count, date_and_time};

/// From this width on, a rule has a gauge beside its switch, which is 9 columns wide.
const GAUGE: u16 = 84;
const WIDE: u16 = GAUGE + 9;

fn watching(app: &App) -> String {
    let rules = app.model.extra.rules.iter().filter(|rule| rule.on).count();
    let text = count(rules, "rule watches", "rules watch");
    app.model.extra.missing.or_brief(kit::Topic::Rules, text)
}

fn watching_here(app: &App) -> String {
    let text = format!("{} this machine", watching(app));
    app.model.extra.missing.or_brief(kit::Topic::Rules, text)
}

pub fn tile(app: &mut App, buf: &mut Buffer, area: Rect) {
    let firing = app.alerts();
    let tone = if firing.is_empty() {
        Tone::NEUTRAL
    } else {
        Tone::TROUBLE
    };
    if area.height < 3 {
        let (text, ink) = match firing.len() {
            0 if !app.has_agent() => ("no agent".into(), tone.dim()),
            0 => ("all is well".into(), tone.light),
            n => (format!("{n} now"), HIGH),
        };
        put(buf, area.x, area.y + 1, area.width, &text, ink);
        return;
    }
    let rows = Rect {
        height: area.height - 1,
        ..below(area, 1)
    };
    if !app.has_agent() {
        let text = "Nobody watches this machine: the agent does not run.";
        for (y, line) in (rows.y..rows.bottom()).zip(wrap(text, area.width)) {
            put(buf, area.x, y, area.width, &line, tone.light);
        }
        return;
    }
    if firing.is_empty() {
        bold(buf, area.x, rows.y, area.width, "All is well.", HIGH);
        put(
            buf,
            area.x,
            rows.y + 1,
            area.width,
            &watching(app),
            tone.light,
        );
        return;
    }
    let mut y = rows.y + u16::from(area.height >= 7);
    for alert in &firing {
        let wide = area.width.saturating_sub(2);
        let room = if area.height >= 7 { 2 } else { 1 };
        // One row says that it is cut.
        let lines = if room == 1 {
            vec![alert.message.clone()]
        } else {
            wrap(&alert.message, wide)
        };
        if y >= rows.bottom() {
            break;
        }
        put(
            buf,
            area.x,
            y,
            1,
            "●",
            color_of(Trouble::of(&alert.severity)),
        );
        for line in lines.iter().take(room) {
            if y < rows.bottom() {
                bold(buf, area.x + 2, y, area.width - 2, line, HIGH);
            }
            y += 1;
        }
    }
    if y + 1 < rows.bottom() {
        put(
            buf,
            area.x,
            rows.bottom() - 1,
            area.width,
            &watching(app),
            tone.dim(),
        );
    }
}

pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = Tone::of(Page::Alerts);
    if !app.has_agent() {
        app.scroll(Vec::new(), 1);
        let more = "It follows rules such as “disk almost full” all the time, also when nobody \
                    looks, and can send what it finds to your phone.";
        let why = no_agent(app, "there are no alerts");
        return missing(
            buf,
            body,
            tone,
            "Nobody watches this machine",
            &[&why, more],
        );
    }
    let firing = app.alerts();
    let rules: Vec<(usize, Rule)> = app
        .model
        .extra
        .rules
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, rule)| app.is_wanted(&[&rule.settings.name, &rule.settings.when]))
        .collect();
    let alerts = (0..firing.len()).map(Pick::Alert);
    let all = alerts.chain(rules.iter().map(|rule| Pick::Rule(rule.0)));
    app.scroll(all.collect(), usize::from(body.height));

    let gap = size.gap().1;
    let is_tiny = size == Size::Tiny;
    let each = if is_tiny { 2 } else { 4 };
    let shown = (firing.len() as u16).min(body.height / 3 / each).max(1);
    let mut y = body.y;
    if firing.is_empty() {
        let place = Rect {
            height: each,
            ..body
        };
        surface(buf, place, tone);
        let row = middle(inner(place, size));
        put(buf, row.x, row.y, 2, "● ", GOOD);
        let x = bold(buf, row.x + 2, row.y, 30, "All is well.", HIGH) + 1;
        put(
            buf,
            x,
            row.y,
            60,
            &format!("{}.", watching_here(app)),
            tone.light,
        );
    }
    for (at, alert) in firing.iter().take(usize::from(shown)).enumerate() {
        let place = Rect {
            y: y + at as u16 * (each + gap),
            height: each,
            ..body
        };
        one(app, buf, place, size, at, alert);
    }
    y += shown * (each + gap);
    let left = body.bottom().saturating_sub(y);
    let is_roomy = left >= rules.len() as u16 * 2 + 20;
    let each = if is_roomy { 2 } else { 1 };
    let wanted = rules.len() as u16 * each + if is_tiny { 2 } else { 4 };
    let rest = Rect {
        y,
        height: left,
        ..body
    };
    let rows = wanted.min(left);
    let parts = if left > rows + gap + 4 {
        down(rest, gap, &[rows, left - rows - gap])
    } else {
        vec![rest]
    };
    surface(buf, parts[0], tone);
    list_rules(app, buf, inner(parts[0], size), tone, &rules);
    if let Some(place) = parts.get(1) {
        surface(buf, *place, tone);
        earlier(app, buf, inner(*place, size), tone);
    }
}

fn middle(area: Rect) -> Rect {
    Rect {
        y: area.y + area.height.saturating_sub(1) / 2,
        height: 1,
        ..area
    }
}

/// A tile for something that needs a person.
fn one(app: &mut App, buf: &mut Buffer, place: Rect, size: Size, at: usize, alert: &Alert) {
    let tone = Tone::TROUBLE;
    surface(buf, place, tone);
    let pick = Pick::Alert(at);
    let area = inner(place, size);
    let y = area.y;
    if app.here.picked == Some(pick) {
        ground(
            buf,
            Rect {
                y,
                height: 1,
                ..place
            },
            tone.raised(),
        );
    }
    let color = color_of(Trouble::of(&alert.severity));
    let since = clock::text(alert.since, "since %a %-d %b %H:%M");
    put(buf, area.x, y, 2, "●", color);
    let room = area.width.saturating_sub(width(&since) + 5);
    bold(buf, area.x + 2, y, room, &alert.message, HIGH);
    right(buf, area.right(), y, &since, tone.light);
    let long = ago((app.model.now.time - alert.since) / 1000);
    let text = format!(
        "{} for {long}, from the rule “{}”",
        alert.severity, alert.rule
    );
    let end = put(buf, area.x + 2, y + 1, area.width - 2, &text, tone.dim());
    let hint = "enter shows that time";
    if end + width(hint) + 2 < area.right() {
        right(buf, area.right(), y + 1, hint, tone.dim());
    }
    app.hit(place, Hit::Pick(pick));
}

fn list_rules(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, rules: &[(usize, Rule)]) {
    let is_known = !app.model.extra.rules.is_empty();
    let mut note = String::new();
    if is_known {
        note = format!("{}.", watching_here(app));
    }
    if area.width >= WIDE && is_known {
        note.push_str(" A click on a switch turns one on or off, ┃ is the limit");
    }
    section(buf, area, tone, "Rules", &note);
    let list = below(area, 1 + u16::from(area.height > 6));
    if app.model.extra.rules.is_empty() {
        let text = app
            .model
            .extra
            .missing
            .or(kit::Topic::Rules, "There are none.");
        put(buf, list.x, list.y, list.width, &text, tone.light);
    }
    // Free rows between them when there is room.
    let each = (list.height / (rules.len() as u16).max(1)).clamp(1, 2);
    let fits = usize::from(list.height / each).max(1);
    // The picked one stays in sight.
    let mut own = rules.iter();
    let own = own.position(|rule| app.here.picked == Some(Pick::Rule(rule.0)));
    let first = (own.unwrap_or(0) + 1).saturating_sub(fits);
    let shown = rules.iter().skip(first).take(fits);
    for (n, (at, rule)) in shown.enumerate() {
        let row = Rect {
            y: list.y + n as u16 * each,
            height: 1,
            ..list
        };
        if app.here.picked == Some(Pick::Rule(*at)) {
            ground(buf, row, tone.raised());
        }
        app.hit(row, Hit::Pick(Pick::Rule(*at)));
        app.hit(Rect { width: 7, ..row }, Hit::Rule(*at));
        one_rule(app, buf, row, tone, rule);
    }
}

/// Its switch and its name, what it looks for, how far that is from its limit, and where it goes to.
fn one_rule(app: &App, buf: &mut Buffer, row: Rect, tone: Tone, rule: &Rule) {
    let (switch, ink) = if rule.on {
        ("━● on ", GOOD)
    } else {
        ("●━ off", DIM)
    };
    put(buf, row.x, row.y, 7, switch, ink);
    let row = Rect {
        x: row.x + 9,
        width: row.width.saturating_sub(9),
        ..row
    };
    let settings = &rule.settings;
    let (high, light) = if rule.on {
        (HIGH, tone.light)
    } else {
        (tone.dim(), tone.dim())
    };
    let mut text = kit::condition(&settings.when, bytes);
    if let Some(lasting) = &settings.lasting {
        text = format!("{text}, for {lasting}");
    }
    let goal = if rule.goes_to.is_empty() {
        settings.severity.clone()
    } else {
        format!("{}, to {}", settings.severity, rule.goes_to.join(" and "))
    };
    // Name, condition, gauge and goal, or as many of them as there is room for.
    let ratio: &[u16] = match row.width {
        150.. => &[24, 46, 70, 26],
        GAUGE.. => &[22, 42, 32],
        _ => &[22, 42],
    };
    let parts = across(row, 2, ratio);
    bold(buf, parts[0].x, row.y, parts[0].width, &settings.name, high);
    put(buf, parts[1].x, row.y, parts[1].width, &text, light);
    if let Some(place) = parts.get(2) {
        crate::gauge::draw(app, buf, *place, tone, &settings.when);
    }
    if let Some(place) = parts.get(3) {
        let goal = fit(&goal, place.width);
        right(buf, place.right(), row.y, &goal, tone.dim());
    }
}

/// What the rules said in the last month, and what else happened.
fn earlier(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone) {
    let subject = Subject {
        lately: true,
        ..Subject::default()
    };
    app.closer.need(&app.api, app.model.now.time, subject);
    // Until the answer is there, those that the agent sent at the start.
    let all = match &app.closer.found.events[..] {
        [] => &app.model.extra.events[..],
        all => all,
    };
    let start = u16::from(area.height > 6) + 1;
    let columns = (area.width / 100).max(1);
    let rows = usize::from(area.height.saturating_sub(start)).max(1);
    let events: Vec<Event> = all
        .iter()
        .take(rows * usize::from(columns))
        .cloned()
        .collect();
    let note = if area.width >= WIDE {
        "in the last 30 days, newest first. A click shows that time in History"
    } else {
        "in the last 30 days, newest first"
    };
    section(buf, area, tone, "What happened", note);
    if events.is_empty() {
        let text = app.model.extra.missing.or(kit::Topic::Events, "Nothing.");
        put(buf, area.x, area.y + start, area.width, &text, tone.light);
    }
    let places = across(below(area, start), 4, &vec![1; usize::from(columns)]);
    for (n, event) in events.iter().enumerate() {
        let y = area.y + start + (n % rows) as u16;
        let row = Rect {
            y,
            height: 1,
            ..places[n / rows]
        };
        let (time, rest) = beside(row, 24, 1);
        put(buf, time.x, y, 24, &date_and_time(event.time), tone.dim());
        let trouble = event.trouble();
        let ink = if trouble == Trouble::None {
            tone.light
        } else {
            color_of(trouble)
        };
        put(buf, rest.x, y, rest.width, &event.sentence(), ink);
        app.hit(row, Hit::Time(event.time));
    }
}
