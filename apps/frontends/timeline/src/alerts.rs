//! Alerts on an axis of 24 hours: since when something is wrong, what every rule watches, and when it
//! spoke up.

use std::collections::{BTreeMap, BTreeSet};

use kit::clock::DAY;
use kit::{Alert, Event, Rule, Trouble, condition};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::overview::{BANDS, widths};
use crate::paint::*;
use crate::parts::Canvas;
use crate::records::slots;
use crate::scene::{Axis, Scene};
use crate::sheet::{Bar, Look, Sheet, graph, write_in};
use crate::shell::without_agent;
use crate::words::{bytes, count, moment, percent, short, width, wrap};

/// The alerts that are firing, the worst and newest first.
pub fn firing(app: &App) -> Vec<Alert> {
    let mut all = app.extra().alerts.clone();
    all.sort_by_key(|alert| std::cmp::Reverse((severity(alert), alert.since)));
    all
}

pub fn severity(alert: &Alert) -> Trouble {
    // What fires is trouble, also when the rule only wants to inform.
    Trouble::of(&alert.severity).max(Trouble::Warning)
}

pub fn sentence(alert: &Alert) -> String {
    alert.message.replace(".service", "")
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let (label, nums) = widths(area);
    let label = label + label / 3 + 2;
    let nums = if area.width >= 180 { 84 } else { nums + 6 };
    let sheet = Sheet::new(area, label, nums);
    if !app.has_agent() {
        let spot = Rect::new(area.x + 1, area.y + 1, area.width - 2, area.height - 1);
        let what = "Only the agent watches this machine. It tells you, also on your phone, when a \
                    drive gets full, a service fails or the processor is busy for long.";
        without_agent(app, buf, spot, what);
        return;
    }
    let to = app.model.now.time;
    let from = to - DAY;
    let step = DAY as f64 / f64::from(sheet.width.max(1));
    let axis = Axis::new(from, step, sheet.width);
    let scene = Scene {
        axis,
        columns: Vec::new(),
        here: Default::default(),
        is_past: true,
    };
    let mut page = Canvas {
        app,
        buf,
        sheet,
        scene: scene.into(),
        has_bands: area.height >= BANDS,
    };
    page.app
        .hit(sheet.rows(area.y, u16::MAX), Hit::Open(from, step));
    let top = page.axis(area.y, "last 24 hours");
    let words = "a click opens that time in History";
    put(page.buf, sheet.nums, area.y, sheet.nums_room(), words, DIM);
    let y = page.firing(top);
    let y = page.rules(y);
    page.warnings(y);
    page.end(top);
}

/// What a rule watches, from the records of the last 24 hours: for each column how near it was to its
/// limit, which is 1.
fn watched(app: &App, rule: &Rule, width: u16) -> Option<Vec<Option<f64>>> {
    let mut words = rule.settings.when.split_whitespace();
    let (metric, sign, limit) = (words.next()?, words.next()?, words.next()?);
    let limit: f64 = limit
        .trim_end_matches('%')
        .parse()
        .ok()
        .filter(|limit| *limit > 0.0)?;
    if !sign.starts_with('>') {
        return None;
    }
    let to = app.model.now.time;
    let mut all: Option<Vec<Option<f64>>> = None;
    // Of several drives or sensors, the one that is nearest to the limit.
    for series in app
        .extra()
        .history
        .iter()
        .filter(|one| one.metric == metric)
    {
        let own = slots(&series.points, to - DAY, to, width);
        let all = all.get_or_insert_with(|| vec![None; own.len()]);
        for (most, one) in all.iter_mut().zip(own) {
            if let Some((average, _)) = one {
                *most = Some(most.unwrap_or(0.0).max(average / limit));
            }
        }
    }
    all
}

/// The kinds of events that a rule is about, when it does not watch a number.
fn kind_of(rule: &Rule) -> Option<&'static str> {
    let when = &rule.settings.when;
    ["service", "container", "port"]
        .into_iter()
        .find(|kind| when.starts_with(kind))
}

/// The whole rule as a sentence.
fn in_words(rule: &Rule) -> String {
    let settings = &rule.settings;
    let lasting = settings.lasting.as_ref();
    let lasting = lasting.map_or(String::new(), |long| format!(", for {long}"));
    let goes = if rule.goes_to.is_empty() {
        String::new()
    } else {
        format!(", tells {}", rule.goes_to.join(", "))
    };
    let when = condition(&settings.when, bytes);
    format!("{}: {when}{lasting}{goes}", settings.severity)
}

impl Canvas<'_> {
    fn firing(&mut self, y: u16) -> u16 {
        let all = firing(self.app);
        let title = match all.len() {
            0 => "ALL IS WELL".to_owned(),
            1 => "1 THING IS WRONG".to_owned(),
            many => format!("{many} THINGS ARE WRONG"),
        };
        let x = self.sheet.band(self.buf, y, &title);
        let text = if all.is_empty() {
            "no rule fires now"
        } else {
            "since when"
        };
        let x = self.sheet.lane.max(x + 2);
        put(
            self.buf,
            x,
            y,
            self.sheet.lane_right().saturating_sub(x),
            text,
            TEXT,
        );
        let mut y = y + 1;
        let now = self.app.model.now.time;
        let rules = self.app.extra().rules.clone();
        for (n, alert) in all.iter().enumerate() {
            if y + 2 >= self.sheet.bottom {
                break;
            }
            let Sheet {
                area,
                label,
                lane,
                nums,
                end,
                ..
            } = self.sheet;
            let color = trouble(severity(alert));
            let is_picked = self.app.picked == Some(Pick::Alert(n));
            if is_picked {
                ground(self.buf, Rect::new(area.x, y, area.width, 2), LIT);
                ground(self.buf, self.sheet.rows(y, 2), mix(SHEET, LIT, 0.7));
            }
            let name = alert.subject.trim_end_matches(".service");
            put(self.buf, label, y, 1, "●", color);
            bold(
                self.buf,
                label + 2,
                y,
                self.sheet.label_room() - 2,
                name,
                color,
            );
            put(
                self.buf,
                label + 2,
                y + 1,
                self.sheet.label_room() - 2,
                &alert.rule,
                DIM,
            );
            // A bar from its beginning until now, with the words in it.
            let axis = &self.scene.axis;
            let first = axis.column(alert.since).unwrap_or(0);
            for x in lane + first..lane + self.sheet.width {
                split(self.buf, x, y, 8, color, color);
            }
            let spot = Rect::new(lane + first, y, self.sheet.width - first, 1);
            let words = sentence(alert);
            if width(&words) < spot.width {
                let once = Rect {
                    width: width(&words) + 1,
                    ..spot
                };
                write_in(self.buf, once, &words);
            } else if first > width(&words) {
                right(self.buf, lane + first - 1, y, &words, color);
            }
            let since = format!("since {}", moment(alert.since, 30 * DAY));
            let x = (lane + first + 1).min(self.sheet.lane_right().saturating_sub(width(&since)));
            put(self.buf, x, y + 1, width(&since), &since, DIM);
            let long = short((now - alert.since) / 1000);
            bold(self.buf, nums, y, 12, &long, color);
            put(
                self.buf,
                nums + width(&long) + 1,
                y,
                20,
                &alert.severity,
                TEXT,
            );
            let rule = rules.iter().find(|rule| rule.settings.name == alert.rule);
            let told = rule.filter(|rule| !rule.goes_to.is_empty());
            let told = told.map_or("told nobody else".into(), |rule| {
                format!("told {}", rule.goes_to.join(", "))
            });
            put(self.buf, nums, y + 1, end - nums, &told, DIM);
            self.app.hit(
                Rect::new(area.x, y, area.width, 2),
                Hit::Pick(Pick::Alert(n)),
            );
            y += 2;
        }
        y
    }

    fn rules(&mut self, y: u16) -> u16 {
        let rules = self.app.extra().rules.clone();
        let count_of = firing(self.app).len();
        if rules.is_empty() || y + 2 >= self.sheet.bottom {
            self.app.order = (0..count_of).map(Pick::Alert).collect();
            let text = self.app.extra().missing.say(kit::Topic::Rules);
            let Some(text) = text.filter(|_| y + 2 < self.sheet.bottom) else {
                return y;
            };
            self.sheet.band(self.buf, y, "RULES");
            let x = self.sheet.lane;
            put(self.buf, x, y, self.sheet.area.right() - x, &text, TEXT);
            return y + 1;
        }
        let title = count(rules.len(), "RULE", "RULES");
        let x = self.sheet.band(self.buf, y, &title);
        let x = self.sheet.lane.max(x + 2);
        let room = self.sheet.bottom - y - 1;
        let number = rules.len() as u16;
        // At least some of the warnings below should have a place.
        let high = match room.saturating_sub(4) / number {
            0 => 1,
            high => high.min(3),
        };
        // What is still left goes to the rules that have a graph.
        let has_graph = |rule: &Rule| watched(self.app, rule, self.sheet.width).is_some();
        let has_graph: Vec<bool> = rules.iter().map(has_graph).collect();
        let graphs = has_graph.iter().filter(|has_graph| **has_graph).count() as u16;
        let left = room.saturating_sub(high * number + self.different_warnings() + 2);
        let more = if high == 3 {
            (left / graphs.max(1)).min(6)
        } else {
            0
        };
        let fits = usize::from(room / high);
        let order = (0..count_of).map(Pick::Alert);
        let picks = rules
            .iter()
            .map(|rule| Pick::Rule(rule.settings.name.clone()));
        self.app.order = order.chain(picks).collect();
        let place = rules
            .iter()
            .position(|rule| self.app.picked == Some(Pick::Rule(rule.settings.name.clone())));
        let top = place.map_or(0, |at| (at + 1).saturating_sub(fits));
        let Sheet { nums, end, .. } = self.sheet;
        if let Some(at) = place.filter(|_| high == 1) {
            // The rows have no room for the sentence, but the picked one says it here.
            put(self.buf, x, y, end - x, &in_words(&rules[at]), TEXT);
        } else {
            let words = "what each one watches, and its limit";
            put(self.buf, x, y, nums.saturating_sub(x + 1), words, TEXT);
            hint(self.buf, nums, y, end, "space", "switches a rule off or on");
        }
        let mut y = y + 1;
        for (rule, has_graph) in rules.iter().zip(has_graph).skip(top).take(fits) {
            let high = if has_graph { high + more } else { high };
            self.rule(y, high, rule);
            y += high;
        }
        y
    }

    /// How many rows the list of warnings would like to have.
    fn different_warnings(&self) -> u16 {
        let events = self.app.extra().events.iter();
        let troubles = events.filter(|one| one.trouble() != Trouble::None);
        let all: BTreeSet<String> = troubles.map(Event::sentence).collect();
        all.len().min(12) as u16
    }

    fn rule(&mut self, y: u16, high: u16, rule: &Rule) {
        let Sheet {
            area,
            label,
            nums,
            end,
            ..
        } = self.sheet;
        let name = &rule.settings.name;
        let pick = Pick::Rule(name.clone());
        let is_picked = self.app.picked.as_ref() == Some(&pick);
        let rows = if high > 1 { high - 1 } else { 1 };
        if is_picked {
            ground(self.buf, Rect::new(area.x, y, area.width, rows), LIT);
        }
        let room = self.sheet.label_room();
        let (sign, ink) = if rule.on { ("●", KEY) } else { ("○", DIM) };
        put(self.buf, label, y, 1, sign, ink);
        let ink = match () {
            () if is_picked => HIGH,
            () if rule.on => TEXT,
            () => DIM,
        };
        bold(self.buf, label + 2, y, room - 2, name, ink);
        let highest = self.watched(y, rows, rule);
        let mut now = self.app.extra().alerts.iter();
        let since = now
            .find(|alert| alert.rule == *name)
            .map(|alert| alert.since);
        let state = if rule.on { "on" } else { "switched off" };
        let (text, color) = match highest.filter(|_| rule.on) {
            Some(_) if since.is_some() => (format!("{state}, over its limit"), WARN),
            // Too short to fire, or the other half of its condition did not hold.
            Some(part) if part > 1.0 => (format!("{state}, was over its limit"), DIM),
            Some(part) => (
                format!("{state}, {} of its limit", percent(part * 100.0)),
                DIM,
            ),
            None => (state.to_owned(), DIM),
        };
        self.app
            .hit(Rect::new(area.x, y, area.width, rows), Hit::Pick(pick));
        self.app
            .hit(Rect::new(area.x, y, 3, 1), Hit::Switch(name.clone()));
        if rows == 1 {
            put(self.buf, nums, y, end - nums, &text, color);
            return;
        }
        put(self.buf, label + 2, y + 1, room - 2, &text, color);

        let ink = if rule.on { TEXT } else { DIM };
        let mut lines = wrap(&in_words(rule), end - nums);
        // The last row says that there is more of a long one.
        let rest = lines.split_off(lines.len().min(usize::from(rows) - 1));
        if !rest.is_empty() {
            lines.push(rest.join(" "));
        }
        let fired = self.app.extra().events.iter();
        let fired: Vec<i64> = fired
            .filter(|event| event.kind == "alertFiring" && event.subject == *name)
            .map(|event| event.time)
            .collect();
        lines.push(match fired[..] {
            _ if since.is_some() => {
                format!("fires since {}", moment(since.unwrap_or(0), 30 * DAY))
            }
            [] => "quiet for 24 hours".into(),
            [last] => format!("fired at {}", moment(last, DAY)),
            [last, ..] => format!("fired {} times, last at {}", fired.len(), moment(last, DAY)),
        });
        for (n, (line, y)) in lines.iter().zip(y..y + rows).enumerate() {
            let ink = if n + 1 == lines.len() { DIM } else { ink };
            put(self.buf, nums, y, end - nums, line, ink);
        }
    }

    /// The graph of the number that a rule watches, or marks for the events that it waits for. Returns
    /// how near it came to its limit, which is 1.
    fn watched(&mut self, y: u16, rows: u16, rule: &Rule) -> Option<f64> {
        let area = self.sheet.rows(y, rows);
        let Some(levels) = watched(self.app, rule, self.sheet.width) else {
            let Some(kind) = kind_of(rule) else {
                let when = &rule.settings.when;
                let now = &self.app.model.now;
                let is_missing = when.starts_with("battery") && now.batteries.is_empty()
                    || when.starts_with("gpu") && now.gpus.is_empty();
                let words = match () {
                    () if is_missing => "this machine has none",
                    () if when.starts_with("process") => "it looks at every process",
                    () => "there is no graph for it",
                };
                put(self.buf, area.x + 1, y, area.width - 1, words, DIM);
                return None;
            };
            let events = self.app.extra().events.clone();
            let events = events.iter().filter(|one| one.kind == kind);
            let events: Vec<&Event> = if kind == "port" {
                events.collect()
            } else {
                events
                    .filter(|one| one.trouble() != Trouble::None || one.severity != "info")
                    .collect()
            };
            let words = match events.len() {
                0 => "not in 24 hours".into(),
                many => count(many, "time in 24 hours", "times in 24 hours"),
            };
            // In one row, the marks need the place.
            if rows > 1 || events.is_empty() {
                put(self.buf, area.x + 1, y, area.width - 1, &words, DIM);
            }
            for event in events {
                if let Some(at) = self.scene.axis.column(event.time) {
                    let color = match event.trouble() {
                        Trouble::None => INTO,
                        trouble_of => trouble(trouble_of),
                    };
                    dot(self.buf, area.x + at, y + rows - 1, "■", color);
                }
            }
            return None;
        };
        // The limit stands at four fifths of the height, so that one sees what is above it.
        const LIMIT: f64 = 0.8;
        let mark = area.bottom() - 1 - (LIMIT * f64::from(rows)) as u16;
        if rows > 1 {
            for x in area.left()..area.right() {
                dot(self.buf, x, mark.max(y), "┄", mix(DIM, SHEET, 0.35));
            }
        }
        // Up to the limit all is well. What stands above it is trouble.
        let bars = levels.iter().map(|level| {
            level.map(|level| Bar {
                own: if level > 1.0 && rows == 1 {
                    0.0
                } else {
                    level.min(1.0) * LIMIT
                },
                who: Some(0),
                // Also when it is only a little over it, one should see that.
                all: if level > 1.0 {
                    LIMIT + (level - 1.0).clamp(0.12, 1.0 - LIMIT)
                } else {
                    level * LIMIT
                },
                behind: 0.0,
            })
        });
        let bars: Vec<Option<Bar>> = bars.collect();
        let color = if rule.on { INTO } else { OTHER };
        let look = Look {
            ground: SHEET,
            own: &|_| color,
            rest: &|_| WARN,
            behind: SHEET,
            hangs: false,
        };
        graph(self.buf, area, &bars, look);
        let highest = levels.iter().flatten();
        Some(highest.fold(0.0, |most, one| one.max(most)))
    }

    /// What went wrong in the last 24 hours, newest first.
    fn warnings(&mut self, y: u16) {
        let end = self.sheet.bottom;
        if y + 2 > end {
            return;
        }
        let events = self.app.extra().events.clone();
        let events: Vec<&Event> = events
            .iter()
            .filter(|one| one.trouble() != Trouble::None)
            .collect();
        let title = "WENT WRONG IN 24 HOURS";
        let x = self.sheet.band(self.buf, y, title);
        let x = self.sheet.lane.max(x + 2);
        let text = if events.is_empty() {
            self.app.extra().missing.or(kit::Topic::Events, "nothing")
        } else {
            "a click opens that time in History".into()
        };
        put(
            self.buf,
            x,
            y,
            self.sheet.area.right().saturating_sub(x),
            &text,
            TEXT,
        );
        // The same thing again and again is one row.
        let mut rows: BTreeMap<String, Vec<&Event>> = BTreeMap::new();
        for event in events {
            rows.entry(event.sentence()).or_default().push(event);
        }
        let mut rows: Vec<(String, Vec<&Event>)> = rows.into_iter().collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.1[0].time));
        for ((sentence, events), y) in rows.iter().zip(y + 1..end) {
            let Sheet {
                area,
                label,
                lane,
                nums,
                ..
            } = self.sheet;
            let color = trouble(events[0].trouble());
            put(self.buf, label, y, 1, "●", color);
            let name = events[0].subject.trim_end_matches(".service");
            put(
                self.buf,
                label + 2,
                y,
                self.sheet.label_room() - 2,
                name,
                TEXT,
            );
            for event in events {
                if let Some(at) = self.scene.axis.column(event.time) {
                    dot(self.buf, lane + at, y, "■", trouble(event.trouble()));
                }
            }
            let time = moment(events[0].time, DAY);
            let x = put(self.buf, nums, y, 8, &time, DIM) + 2;
            let many = if events.len() > 1 {
                format!("{}× ", events.len())
            } else {
                String::new()
            };
            let text = format!("{many}{sentence}");
            put(
                self.buf,
                x,
                y,
                self.sheet.end.saturating_sub(x),
                &text,
                TEXT,
            );
            self.app.hit(
                Rect::new(area.x, y, area.width, 1),
                Hit::Time(events[0].time),
            );
        }
    }
}
