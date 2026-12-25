//! One program or one process, closely: what it is, its own graphs under those of the machine, the
//! processes that belong to it, and what it wrote into the log.

use kit::rows::{Key, Rows, View};
use kit::{LogLine, ProcessDetails, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::model::{CPU, Column, Gid, Kind, MEMORY, Use, add};
use crate::overview::{BANDS, widths};
use crate::paint::*;
use crate::parts::Canvas;
use crate::sheet::{Bar, Look, graph};
use crate::words::{bytes, count, percent, short, to_seconds, width, wrap};

/// What is looked at.
pub struct Close {
    pub key: Key,
    pub group: Gid,
    /// What only the system knows about this process, by its PID.
    pub details: Option<(u32, ProcessDetails)>,
    /// What its service wrote, newest first.
    pub log: Vec<LogLine>,
}

impl Close {
    pub fn new(key: Key, group: Gid) -> Self {
        Self {
            key,
            group,
            details: None,
            log: Vec::new(),
        }
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let Some(close) = &app.close else { return };
    let (key, group) = (close.key.clone(), close.group);
    let log = close.log.clone();
    let pids = match &key {
        Key::Process(pid) => vec![*pid],
        Key::Group(_) => app
            .model
            .program(group)
            .map_or(Vec::new(), |one| one.pids.clone()),
    };
    let about = about(app, &pids, group);
    let (label, nums) = widths(area);
    let mut page = Canvas::live(app, buf, area, label, nums);
    let end = area.bottom();
    let y = page.moment_in_words(area.y);
    let y = page.title(y, &key, group);
    let most = match area.height {
        0..14 => 0,
        14..BANDS => 2,
        BANDS..60 => 8,
        _ => 12,
    };
    let y = page.words(y, most, &about);

    // The log has no place on the sheet, because most of it is older.
    let lines = (log.len() as u16).min(area.height / 5);
    let has_log = lines > 0 && area.height >= BANDS;
    page.sheet.bottom = if has_log { end - lines - 1 } else { end };
    let bottom = page.sheet.bottom;
    let top = page.live_axis(y);
    let mut rows = Rows::default();
    (rows.view, rows.sort) = (View::List, page.app.rows.sort);
    let mut others = page.processes(&rows);
    others.retain(|line| line.id == Some(group) && line.row.key != key);

    // The graphs take all the room that the other processes leave, within reason.
    let left = bottom.saturating_sub(top);
    let below = match others.len() as u16 {
        0 => 0,
        many => (many * 2 + 1).min(left / 3),
    };
    let room = left.saturating_sub(below + 4);
    let rows = |part: u16, least: u16| (room * part / 100).max(least);
    let memory = rows(24, 1);
    let y = if left < 12 {
        top
    } else {
        page.processor(top, rows(32, 2))
    };
    let used = |column: &Column| used_by(column, &key, group);
    let rest = bottom.saturating_sub(y + memory + below + 2);
    let y = page.own(y, rest.max(2), CPU, group, &used);
    let y = page.own(y, memory, MEMORY, group, &used);
    if !others.is_empty() && bottom > y + 2 {
        let title = match &key {
            Key::Group(_) => count(others.len(), "PROCESS", "PROCESSES"),
            Key::Process(_) => format!("{} BESIDE IT", others.len()),
        };
        page.programs(y, bottom, &title, &others, false);
    } else if page.app.picked.is_some() {
        page.app.picked = None;
    }
    page.end(top);
    if has_log {
        write_log(
            page.buf,
            Rect::new(area.x, bottom, area.width, lines + 1),
            &log,
        );
    }
}

fn used_by(column: &Column, key: &Key, group: Gid) -> Use {
    match key {
        Key::Group(_) => column.group(group),
        Key::Process(pid) => column.process(*pid),
    }
}

/// Everything there is to say about it, with a word for each.
fn about(app: &App, pids: &[u32], group: Gid) -> Vec<(&'static str, String)> {
    let model = &app.model;
    let mut all = Vec::new();
    let mut say = |what, text: String| {
        if !text.is_empty() {
            all.push((what, text));
        }
    };
    if let Some(service) = app.service_of(group) {
        say("service", service.description.clone());
        if let Some(times) = service.restarts.filter(|times| *times > 0) {
            say("started again", count(times as usize, "time", "times"));
        }
    }
    let containers = &model.now.containers;
    let name = &*model.groups[group].name;
    if let Some(container) = containers.iter().find(|one| one.name == name) {
        say(
            "container",
            format!("{}, {}", container.image, container.status),
        );
    }
    let [pid] = pids else {
        let users: Vec<&str> = pids
            .iter()
            .filter_map(|pid| Some(model.known(*pid)?.user.as_str()))
            .fold(Vec::new(), |mut all, user| {
                if !all.contains(&user) {
                    all.push(user);
                }
                all
            });
        say("runs as", users.join(", "));
        say("processes", count(pids.len(), "process", "processes"));
        say("ports", ports(app, pids));
        return all;
    };
    let Some(process) = model.known(*pid) else {
        return all;
    };
    say("command", process.command.clone());
    let age = short(model.now.time / 1000 - process.started as i64);
    say("runs as", format!("{}, for {age}", process.user));
    let details = app.close.as_ref().and_then(|close| close.details.as_ref());
    let details = details.filter(|one| one.0 == *pid).map(|one| &one.1);
    if let Some(details) = details {
        let parents: Vec<&str> = details
            .parents
            .iter()
            .rev()
            .map(|one| one.1.as_str())
            .collect();
        say("started by", parents.join(" › "));
        say("program", details.program.clone().unwrap_or_default());
        say("works in", details.directory.clone().unwrap_or_default());
        let mut has = Vec::new();
        if let Some(threads) = details.threads {
            has.push(count(threads as usize, "thread", "threads"));
        }
        if let Some(files) = &details.files {
            has.push(count(files.len(), "open file", "open files"));
        }
        if !details.connections.is_empty() {
            let number = details.connections.len();
            has.push(count(number, "connection", "connections"));
        }
        say("has", has.join(", "));
        let far: Vec<&str> = details
            .connections
            .iter()
            .map(|one| one.remote.as_str())
            .filter(|far| !far.is_empty())
            .collect();
        say("talks to", far.join("  "));
    }
    say("ports", ports(app, pids));
    all
}

fn ports(app: &App, pids: &[u32]) -> String {
    let all = app.model.now.ports.iter();
    let own = all.filter(|port| port.pid.is_some_and(|pid| pids.contains(&pid)));
    let mut names: Vec<String> = own
        .map(|port| format!("{} {}", port.protocol, port.port))
        .collect();
    names.dedup();
    names.join("  ")
}

impl Canvas<'_> {
    /// Its name, and what one can do with it.
    fn title(&mut self, y: u16, key: &Key, group: Gid) -> u16 {
        let area = self.sheet.area;
        fill(self.buf, Rect::new(area.x, y, area.width, 1), BAND);
        let model = &self.app.model;
        let one = &model.groups[group];
        let (title, what) = match key {
            Key::Group(name) => (name.clone(), one.kind.word().to_owned()),
            Key::Process(pid) => {
                let process = model.known(*pid);
                let title = process
                    .map_or("process", |one| one.name.as_str())
                    .to_owned();
                let is_part = *title != *one.name;
                let part = if is_part {
                    format!(", part of {}", one.name)
                } else {
                    String::new()
                };
                let state = if model.process(*pid).is_none() {
                    ", has ended"
                } else {
                    ""
                };
                (title, format!("process {pid}{part}{state}"))
            }
        };
        let is_service = one.kind == Kind::Service;
        let color = name(one.hue);
        let mut hints = vec![("esc", "back", KeyCode::Esc)];
        if is_service {
            hints.push(("r", "restart", KeyCode::Char('r')));
        }
        if matches!(key, Key::Process(_)) {
            hints.push(("x", "end", KeyCode::Char('x')));
        }
        let mut end = self.sheet.end;
        for (key, what, code) in hints {
            let long = width(key) + 1 + width(what);
            hint(self.buf, end - long, y, end, key, what);
            self.app
                .hit(Rect::new(end - long, y, long, 1), Hit::Key(code));
            end = end.saturating_sub(long + 3);
        }
        let x = bold(
            self.buf,
            area.x + 1,
            y,
            end.saturating_sub(area.x + 1),
            &title,
            color,
        );
        put(self.buf, x + 2, y, end.saturating_sub(x + 2), &what, TEXT);
        y + 1
    }

    /// Lines with a word in front of each. Short ones stand beside each other.
    fn words(&mut self, y: u16, most: u16, about: &[(&'static str, String)]) -> u16 {
        const WORD: u16 = 14;
        let area = self.sheet.area;
        let room = area.width - 2;
        let mut places = vec![(area.x + 1, room)];
        if area.width >= 160 {
            let half = room / 2;
            places = vec![(area.x + 1, half - 2), (area.x + 1 + half, half)];
        }
        let columns = places.len();
        let mut rows = vec![0_u16; columns];
        for (what, text) in about {
            let shortest = rows.iter().min().copied().unwrap_or(0);
            let at = rows.iter().position(|rows| *rows == shortest).unwrap_or(0);
            let (x, room) = places[at];
            let lines = wrap(text, room.saturating_sub(WORD));
            for (n, line) in lines.iter().take(3).enumerate() {
                if rows[at] >= most {
                    break;
                }
                let y = y + rows[at];
                if n == 0 {
                    put(self.buf, x, y, WORD, what, DIM);
                }
                put(self.buf, x + WORD, y, room - WORD, line, TEXT);
                rows[at] += 1;
            }
        }
        y + rows.into_iter().max().unwrap_or(0)
    }

    /// A graph of this one alone, on a scale of its own.
    fn own(
        &mut self,
        y: u16,
        rows: u16,
        field: usize,
        group: Gid,
        used: &dyn Fn(&Column) -> Use,
    ) -> u16 {
        let bottom = self.sheet.bottom;
        let rows = rows.min(bottom.saturating_sub(y + 1));
        if rows == 0 {
            return y;
        }
        let highest = self.scene.highest(|column| used(column)[field]);
        let peak = self.scene.peak(|column| used(column)[field]);
        let limit = if field == CPU {
            round_up(highest, 1.0)
        } else {
            memory_up(highest)
        };
        let say = |value: f64| {
            if field == CPU {
                percent(value)
            } else {
                bytes(value)
            }
        };
        let title = if field == CPU {
            "ITS CPU"
        } else {
            "ITS MEMORY"
        };
        let x = self.sheet.band(self.buf, y, title);
        let words = if field == CPU {
            "of the whole processor"
        } else {
            "in use"
        };
        let start = self.sheet.lane.max(x + 2);
        put(
            self.buf,
            start,
            y,
            self.sheet.lane_right() - start,
            words,
            TEXT,
        );
        let y = y + 1;
        let area = self.sheet.rows(y, rows);
        self.sheet.mark(self.buf, y, &say(limit));
        if rows > 3 {
            let half = area.bottom() - rows / 2;
            self.sheet.mark(self.buf, half, &say(limit / 2.0));
        }
        let color = hue(self.app.model.groups[group].hue);
        let color = if field == CPU {
            color
        } else {
            mix(color, SHEET, 0.42)
        };
        let bars = self.scene.columns.iter().map(|column| {
            let level = used(column)[field] / limit;
            (column.is_known && used(column)[MEMORY] > 0.0).then_some(Bar {
                own: level,
                who: Some(group),
                all: level,
                behind: 0.0,
            })
        });
        let bars: Vec<Option<Bar>> = bars.collect();
        let look = Look {
            ground: SHEET,
            own: &|_| color,
            rest: &|_| color,
            behind: SHEET,
            hangs: false,
        };
        graph(self.buf, area, &bars, look);

        let mut sum = Use::default();
        let there = self.scene.columns.iter().filter(|column| column.is_known);
        let number = there.clone().count().max(1) as f64;
        there.for_each(|column| add(&mut sum, &used(column), 1.0 / number));
        let here = used(&self.scene.here)[field];
        let total = self
            .app
            .model
            .now
            .memory
            .as_ref()
            .map_or(1, |one| one.total);
        let cores = self.app.model.cores as f64;
        let mut facts = vec![if field == CPU {
            (
                say(here),
                format!("{:.1} of {cores} cores", here * cores / 100.0),
            )
        } else {
            (
                say(here),
                format!("{} of all", percent(here / total.max(1) as f64 * 100.0)),
            )
        }];
        if let Some(peak) = peak {
            facts.push((say(peak.1), format!("highest {}", to_seconds(peak.0))));
        }
        facts.push((say(sum[field]), "on average".into()));
        for (n, (value, words)) in (0..rows).zip(&facts) {
            let nums = self.sheet.nums;
            let color = if n == 0 { HIGH } else { TEXT };
            right_bold(self.buf, nums + 5, y + n, value, color);
            let room = self.sheet.end.saturating_sub(nums + 6);
            put(self.buf, nums + 6, y + n, room, words, DIM);
        }
        y + rows
    }
}

/// The next round number: 1, 2 or 5 and as many zeros as it takes.
fn round_up(value: f64, least: f64) -> f64 {
    let mut unit = least;
    loop {
        for times in [1.0, 2.0, 5.0] {
            if unit * times >= value {
                return unit * times;
            }
        }
        unit *= 10.0;
    }
}

fn memory_up(value: f64) -> f64 {
    let mut limit = 8.0 * 1024.0 * 1024.0;
    // With some room above it, because a full field looks like a full memory.
    while limit < value * 1.1 {
        limit *= 2.0;
    }
    limit
}

fn write_log(buf: &mut Buffer, area: Rect, log: &[LogLine]) {
    fill(buf, Rect { height: 1, ..area }, BAND);
    bold(buf, area.x + 1, area.y, area.width, "ITS LOG", HIGH);
    put(
        buf,
        area.x + 10,
        area.y,
        area.width - 11,
        "newest first",
        DIM,
    );
    for (line, y) in log.iter().zip(area.y + 1..area.bottom()) {
        let time = kit::clock::text(line.time, "%-d %b %H:%M:%S");
        let x = put(buf, area.x + 1, y, 16, &time, DIM);
        let color = trouble(match Trouble::of(&line.severity) {
            Trouble::Critical => Trouble::Critical,
            _ => Trouble::None,
        });
        let room = area.right().saturating_sub(x + 3);
        put(buf, x + 2, y, room, &line.message, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_are_round() {
        assert_eq!(round_up(0.0, 1.0), 1.0);
        assert_eq!(round_up(3.2, 1.0), 5.0);
        assert_eq!(round_up(51.0, 1.0), 100.0);
        assert_eq!(memory_up(9e6), 16.0 * 1024.0 * 1024.0);
    }
}
