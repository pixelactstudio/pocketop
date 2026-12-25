//! The page of the past: the whole archive as a strip, the computer over the chosen range on one side,
//! and on the other what ran and what happened, or the calendar.

use kit::calendar::Press;
use kit::clock::{self, DAY, HOUR};
use kit::{RANGES, Trouble};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page};
use crate::calendar;
use crate::graph::{self, Look, Pile};
use crate::machine::{switcher, who_uses};
use crate::model::{Column, Gid, Row, Use, What, count};
use crate::paint::*;
use crate::parts::*;
use crate::shell;
use crate::span::{Slot, Span, whole};
use crate::table::{self, NONE, Places};
use crate::time::{self, ago};

/// The line where the cursor stands.
const CURSOR: Rgb = Rgb(96, 106, 138);
/// Highest values are a dotted line over the averages.
const PEAKS: Rgb = Rgb(150, 172, 196);

pub const KEYS: &[(&str, &str)] = &[
    ("c", "calendar"),
    ("+ -", "range"),
    ("[ ]", "earlier, later"),
    ("← →", "cursor"),
    ("p", "peak"),
    ("e E", "events"),
    ("d", "drive"),
    ("n", "adapter"),
    ("o", "problems"),
    ("w", "programs"),
    ("/", "find"),
];

/// What one can click on this page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    /// The strip of the whole archive.
    Strip,
    Graph,
    Range(usize),
    /// To what lies before the window, or after it.
    Shift(i32),
    Now,
    Calendar,
    Press(Press),
    /// Something that happened at this time.
    Entry(i64),
    Trail,
    Problems(bool),
}

pub fn color_of(trouble: Trouble) -> Option<Rgb> {
    match trouble {
        Trouble::None => None,
        Trouble::Warning => Some(WARN),
        Trouble::Critical => Some(BAD),
    }
}

impl App {
    pub fn history_key(&mut self, key: KeyEvent) {
        let before = (self.past.from, self.past.to);
        if !matches!(key.code, KeyCode::PageUp | KeyCode::PageDown) {
            self.scrolled = 0;
        }
        match key.code {
            _ if self.past.calendar.is_open => _ = self.past.key(key),
            KeyCode::Esc | KeyCode::Backspace => {
                if !self.past.leave() {
                    match self.second {
                        None | Some(What::Memory) => return self.go(Page::Overview),
                        _ => self.second = Some(What::Memory),
                    }
                }
            }
            KeyCode::Char('/') => self.is_typing = true,
            KeyCode::Char('o') => self.past.only_problems = !self.past.only_problems,
            // The newest line stands on top.
            KeyCode::Down | KeyCode::Char('j') => self.walk_trail(-1),
            KeyCode::Up | KeyCode::Char('k') => self.walk_trail(1),
            KeyCode::PageDown => self.scrolled += 8,
            KeyCode::PageUp => self.scrolled -= 8,
            // The other keys need records.
            _ if !self.has_agent() => {}
            KeyCode::Char('d') => self.past_switch(What::Disk, 1),
            KeyCode::Char('D') => self.past_switch(What::Disk, -1),
            KeyCode::Char('n') => self.past_switch(What::Network, 1),
            KeyCode::Char('N') => self.past_switch(What::Network, -1),
            KeyCode::Char('w') => self.light_next(),
            KeyCode::Char('p') => self.past.peak(&["cpu.used_percent"]),
            KeyCode::Enter => {
                if let Some(at) = self.past.cursor {
                    self.past.zoom(-1, Some(at));
                }
            }
            _ => _ = self.past.key(key),
        }
        self.is_loading |= before != (self.past.from, self.past.to);
    }

    /// A small window has room for one part below the processor, so that part comes first.
    fn past_switch(&mut self, what: What, by: isize) {
        if self.second.is_some_and(|second| second != what) {
            self.second = Some(what);
        } else {
            self.switch(what, by);
        }
    }

    /// To the next line of what happened, up or down.
    fn walk_trail(&mut self, by: i32) {
        let cursor = self.past.cursor;
        let mut times = self.past.trail().map(|entry| entry.time);
        let next = match cursor {
            None => times.next(),
            Some(at) if by < 0 => times.find(|time| *time < at),
            Some(at) => times.by_ref().take_while(|time| *time > at).last(),
        };
        drop(times);
        if let Some(next) = next {
            self.past.stand(next);
        }
    }

    fn light_next(&mut self) {
        let mut rows = self.past_rows.iter();
        self.past_lit = match self.past_lit {
            Some(id) => rows.skip_while(|row| **row != id).nth(1).copied(),
            None => rows.next().copied(),
        };
    }

    fn time_at(&self, area: Rect, column: u16) -> i64 {
        self.past.time(column.saturating_sub(area.x), area.width)
    }

    /// Moves the window to a place in the strip of the whole archive.
    fn slide(&mut self, area: Rect, column: u16) {
        let past = &mut self.past;
        if past.range.is_none() {
            // The picked dates end here, and a range that is about as long goes on.
            let long = past.width();
            let is_short = |range: &usize| RANGES[*range].1.is_some_and(|one| one <= long);
            let range = (0..RANGES.len()).rfind(is_short).unwrap_or(0);
            past.choose(range);
        }
        let part = (f64::from(column.saturating_sub(area.x)) + 0.5) / f64::from(area.width.max(1));
        let at = past.oldest + ((past.now - past.oldest) as f64 * part) as i64;
        let width = past.width();
        past.cursor = None;
        past.to = (at + width / 2).clamp((past.oldest + width).min(past.now), past.now);
        past.from = past.to - width;
    }

    pub fn history_press(&mut self, spot: Spot, area: Rect, column: u16) {
        self.scrolled = 0;
        let before = (self.past.from, self.past.to);
        match spot {
            Spot::Strip => self.slide(area, column),
            Spot::Graph => self.past.stand(self.time_at(area, column)),
            Spot::Range(range) => self.past.choose(range),
            Spot::Shift(by) => self.past.shift(by),
            Spot::Now => self.past.back(),
            Spot::Calendar if self.past.calendar.is_open => self.past.press_calendar(Press::Close),
            Spot::Calendar => self.past.open_calendar(),
            Spot::Press(press) => self.press_calendar(press),
            Spot::Entry(time) => self.past.stand(time),
            Spot::Problems(is_on) => self.past.only_problems = is_on,
            Spot::Trail => {}
        }
        self.is_loading |= before != (self.past.from, self.past.to);
    }

    /// A click shows its days at once and leaves the calendar open, so that one can compare.
    fn press_calendar(&mut self, press: Press) {
        let calendar = &mut self.past.calendar;
        match press {
            Press::Day(day) => {
                calendar.first.get_or_insert(day);
                calendar.at = day;
                self.past.press_calendar(Press::Show);
            }
            Press::Month(date) | Press::Year(date) => {
                calendar.at = date.clamp(calendar.ends.0, calendar.ends.1);
                self.past.press_calendar(press);
            }
            _ => self.past.press_calendar(press),
        }
        self.past.calendar.is_open = press != Press::Close;
    }

    pub fn history_drag(&mut self, spot: Spot, area: Rect, column: u16) {
        match spot {
            Spot::Press(Press::Day(_)) | Spot::Strip | Spot::Graph => {
                self.history_press(spot, area, column);
            }
            _ => {}
        }
    }

    /// The wheel goes closer and wider over the graphs, and moves what happened and the calendar.
    pub fn history_wheel(&mut self, spot: Spot, area: Rect, column: u16, by: isize) {
        let before = (self.past.from, self.past.to);
        let by = by as i32;
        match spot {
            Spot::Graph => {
                let at = self.time_at(area, column);
                self.past.zoom(by, Some(at));
            }
            Spot::Entry(_) | Spot::Trail => self.scrolled += by as isize * 3,
            Spot::Press(_) => self.past.press_calendar(Press::Turn(by)),
            _ => {}
        }
        self.is_loading |= before != (self.past.from, self.past.to);
    }
}

/// The line under the pages: the ranges, the exact time in words, and the calendar.
pub fn tools(app: &mut App, buf: &mut Buffer, row: Rect) {
    if !app.has_agent() {
        let text = "The log of the system, from the last 24 hours";
        bold(buf, row.x + pad(row), row.y, row.width, text, HIGH);
        return;
    }
    let mut x = row.x;
    for (range, (name, _)) in RANGES.iter().enumerate() {
        let spot = Rect::new(x, row.y, width(name) + 2, 1);
        let is_on = app.past.range == Some(range);
        if is_on || app.past.fits(range) {
            chip(buf, spot, name, is_on);
            app.hit(spot, Hit::History(Spot::Range(range)));
        } else {
            fill(buf, spot, PANEL);
            put(buf, x + 1, row.y, 4, name, mix(DIM, PANEL, 0.45));
        }
        x = spot.right();
    }
    x += pad(row);
    // Earlier and later, around the time itself.
    let text = app.past.title();
    let room = row.right().saturating_sub(x + 4);
    let long = width(&text).min(room);
    let spot = Rect::new(x, row.y, long + 4, 1);
    fill(buf, spot, PANEL);
    put(buf, x, row.y, 1, "◄", HIGH);
    bold(buf, x + 2, row.y, room, &text, HIGH);
    let is_last = app.past.now - app.past.to < 1000;
    let color = if is_last { mix(DIM, PANEL, 0.45) } else { HIGH };
    let last = spot.right() - 1;
    put(buf, last, row.y, 1, "►", color);
    app.hit(spot, Hit::History(Spot::Calendar));
    app.hit(Rect { width: 2, ..spot }, Hit::History(Spot::Shift(-1)));
    let after = Rect::new(last - 1, row.y, 2, 1);
    app.hit(after, Hit::History(Spot::Shift(1)));
    x = spot.right() + 1;
    let is_open = app.past.calendar.is_open;
    let word = if is_open { "close" } else { "calendar" };
    if x + button_width("c", word) <= row.right() {
        x = button(app, buf, x, row.y, "c", word, Hit::History(Spot::Calendar)) + 1;
    }
    if !app.past.follows() && x + button_width("0", "to now") <= row.right() {
        x = button(app, buf, x, row.y, "0", "to now", Hit::History(Spot::Now)) + 1;
    }
    let text = match app.past.cursor {
        _ if app.is_loading => "reading the records".into(),
        Some(at) => format!("cursor {} ago", ago((app.past.now - at) / 1000)),
        None => return,
    };
    if x + width(&text) < row.right() {
        right(buf, row.right() - 1, row.y, &text, TEXT);
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let is_split = is_wide(body.width);
    let charts = if is_split {
        sides(body)[0].width
    } else {
        body.width
    };
    let columns = columns_of(charts);
    app.past.need(usize::from(columns));
    if !app.has_agent() {
        let mut left = body;
        shell::no_agent(
            app,
            buf,
            &mut left,
            "NO HISTORY YET",
            "Then this page shows how busy the computer was, what ran and what happened, back to the first day.",
        );
        trail(app, buf, left);
        return;
    }
    app.background
        .need_loose(app.past.from, app.past.to, app.past.now);
    let view = View::new(app, columns);
    let has_cards = !view.span.cards.is_empty();
    let is_picking = app.past.calendar.is_open;
    let mut left = body;
    if is_split {
        let area = take(&mut left, 4);
        strip(app, buf, area);
        let [charts, mut other] = sides(left);
        view.machine(app, buf, charts, has_cards);
        if is_picking {
            let rows = calendar::rows_for(4).min(other.height * 3 / 4);
            let area = take(&mut other, rows);
            calendar::draw(app, buf, area);
        }
        // Few events need few rows, and the programs take the others.
        let events = app.past.trail().take(usize::from(other.height)).count() as u16;
        let events = within(events + 1, 3, other.height * 4 / 10);
        if other.height > events + 6 {
            let most = other.height - events - 1;
            let count = view.ran.len() as u16;
            // As high rows as there is room for.
            let tall = [4, 3, 2, 1].into_iter().find(|tall| count * tall < most);
            let area = take(&mut other, most);
            view.programs(app, buf, area, tall.unwrap_or(1));
        }
        trail(app, buf, other);
        return;
    }
    let is_tiny = body.height < 30;
    let area = take(&mut left, if is_tiny { 2 } else { 3 });
    strip(app, buf, area);
    if is_tiny {
        if is_picking {
            let area = take(&mut left, calendar::rows_for(1));
            calendar::draw(app, buf, area);
            trail(app, buf, left);
            return;
        }
        let area = take(&mut left, 9);
        view.machine(app, buf, area, false);
        trail(app, buf, left);
        return;
    }
    let is_high = body.height >= 60;
    let below = if is_high {
        left.height * 45 / 100
    } else {
        // The graphs matter more than the lists below them.
        left.height.saturating_sub(26).clamp(10, 15)
    };
    let above = left.height.saturating_sub(below + 1);
    let area = take(&mut left, above);
    view.machine(app, buf, area, has_cards && is_high);
    if is_picking {
        let months = (left.height.saturating_sub(4) / 9).clamp(1, 2);
        let rows = calendar::rows_for(months);
        // A row or two would be too few for what happened.
        let rows = if left.height < rows + 5 {
            left.height
        } else {
            rows
        };
        let area = take(&mut left, rows);
        calendar::draw(app, buf, area);
    } else {
        let rows = within(view.ran.len() as u16 + 1, 4, left.height * 55 / 100);
        let area = take(&mut left, rows);
        view.programs(app, buf, area, 1);
    }
    trail(app, buf, left);
}

/// The window, and what ran in it, heaviest first.
struct View {
    span: Span,
    ran: Vec<(Gid, Use)>,
}

impl View {
    fn new(app: &mut App, columns: u16) -> Self {
        let span = Span::new(app, columns);
        let mut ran = span.programs();
        ran.retain(|one| one.1[0] > 0.0005 || one.1[1] > 0.0);
        ran.sort_by(|a, b| b.1[0].total_cmp(&a.1[0]));
        if !app.is_loading && span.cursor.is_none() {
            let weight = |used: &Use| app.model.weight(used);
            let mut heavy: Vec<(Gid, f64)> =
                ran.iter().map(|one| (one.0, weight(&one.1))).collect();
            heavy.retain(|one| one.1 > 0.01);
            heavy.sort_by(|a, b| b.1.total_cmp(&a.1));
            let heavy: Vec<Gid> = heavy.iter().take(8).map(|one| one.0).collect();
            app.model.lend(&heavy);
        }
        Self { span, ran }
    }

    /// The computer over the range, all parts below each other.
    fn machine(&self, app: &mut App, buf: &mut Buffer, area: Rect, has_cards: bool) {
        let mut left = area;
        if area.height < 16 {
            let second = *app.second.get_or_insert(What::Memory);
            let cpu = take(&mut left, area.height.div_ceil(2));
            self.part(app, buf, cpu, What::Cpu, false);
            self.part(app, buf, left, second, false);
            return;
        }
        app.second = None;
        let cards = if has_cards { 4 } else { 0 };
        let rows = area.height - 3 - if has_cards { cards + 1 } else { 0 };
        let small = (rows * 19 / 100).max(4);
        let memory = (rows * 24 / 100).max(4);
        let sizes = [
            rows.saturating_sub(small * 2 + memory),
            memory,
            small,
            small,
        ];
        for (what, rows) in What::ALL.into_iter().zip(sizes) {
            let area = take(&mut left, rows);
            self.part(app, buf, area, what, what == What::Cpu);
        }
        if has_cards {
            self.graphics(app, buf, left);
        }
    }

    /// `has_events` adds a line of what happened below the graph.
    fn part(&self, app: &mut App, buf: &mut Buffer, area: Rect, what: What, has_events: bool) {
        let span = &self.span;
        let last = u16::from(has_events);
        let top = u16::from(what == What::Cpu);
        let (left, picture) = surface(buf, area, 0);
        let graph = graph_of(Rect {
            y: area.y + top,
            height: area.height.saturating_sub(top + last),
            ..picture
        });
        let with_line = Rect {
            height: graph.height + last,
            ..graph
        };
        self.times(app, buf, with_line, (top > 0).then_some(area.y));
        let [read, written, down, up] = &span.rates;
        let pair: [&[Slot]; 2] = match what {
            What::Cpu => [&span.cpu, &span.cpu],
            What::Memory => [&span.memory, &span.memory],
            What::Disk => [read, written],
            What::Network => [up, down],
        };
        // Memory moves slowly, so its highest values are close to its averages and need no line.
        let height_of = |slot: &(f64, f64)| if what == What::Memory { slot.0 } else { slot.1 };
        let all = pair.iter().flat_map(|slots| slots.iter().flatten());
        let highest = all.map(height_of).fold(0.0, f64::max);
        let full = full(&app.model, what, highest);
        let picture = Picture {
            columns: &span.columns,
            is_live: false,
            full,
            lit: app.past_lit,
        };
        let peaks = |slots: &[Slot], kind: usize| -> Vec<Option<f64>> {
            let one = |slot: &Slot| slot.map(|slot| height(kind, slot.1, full));
            slots.iter().map(one).collect()
        };
        let color = |at: usize| if span.cursor == Some(at) { HIGH } else { PEAKS };
        if matches!(what, What::Cpu | What::Memory) {
            picture.stacked(&app.model, buf, graph, what);
            if what == What::Cpu {
                graph::dotted(buf, graph, &peaks(pair[0], 0), color, Look::default());
            }
            scale(buf, graph, what, full);
        } else {
            let device = if what == What::Disk {
                app.drive
            } else {
                app.adapter
            };
            let one: Option<Vec<[f64; 2]>> = device.map(|_| {
                let ways = if what == What::Disk {
                    [read, written]
                } else {
                    [down, up]
                };
                let of = |slots: &[Slot], at: usize| slots[at].map_or(0.0, |slot| slot.0);
                (0..span.cpu.len())
                    .map(|at| ways.map(|slots| of(slots, at)))
                    .collect()
            });
            picture.mirrored(&app.model, buf, graph, what, one.as_deref());
            let kinds = directions(what);
            for (at, area) in parted(graph).into_iter().enumerate() {
                let look = Look {
                    hangs: at == 1,
                    ..Look::default()
                };
                graph::dotted(buf, area, &peaks(pair[at], kinds[at]), color, look);
            }
            scales(buf, graph, what, full);
        }
        self.holes(app, buf, graph, &span.cpu);
        let rows = Rect {
            height: area.height.saturating_sub(last),
            ..left
        };
        self.words(app, buf, rows, what, pair, full);
        app.hit(Rect { ..with_line }, Hit::History(Spot::Graph));
        if matches!(what, What::Disk | What::Network) {
            switcher(app, buf, left, what);
        }
        if has_events && area.height > 1 {
            let row = Rect {
                y: area.bottom() - 1,
                height: 1,
                ..graph
            };
            put(
                buf,
                aside(left).x,
                row.y,
                left.width - 3,
                "what happened",
                DIM,
            );
            self.events(app, buf, row);
        }
    }

    /// The readings beside a graph: at the cursor, or over the whole window.
    fn words(
        &self,
        app: &App,
        buf: &mut Buffer,
        area: Rect,
        what: What,
        pair: [&[Slot]; 2],
        full: f64,
    ) {
        let span = &self.span;
        let is_whole = span.cursor.is_none();
        let value = span.read(pair[0]);
        let mut list: Vec<Said> = Vec::new();
        let mut say = |word: &str, value: Option<String>| {
            list.extend(value.map(|value| said(word, value)));
        };
        let mut figure = None;
        // The highest value has the mark of the dotted line.
        let most = |word: &str, value: String| said(word, value).marked("⠒", PEAKS);
        match what {
            What::Cpu => {
                figure = Some(value.map_or("-".into(), |slot| format!("{:.0}", slot.0)));
                let heat = span.read(&span.heat);
                let heat = heat.map(|slot| if is_whole { slot.1 } else { slot.0 });
                let word = if is_whole { "hottest" } else { "heat" };
                say(word, heat.map(|heat| format!("{heat:.0}°C")));
                let load = span.read(&span.load);
                say("load", load.map(|slot| format!("{:.1}", slot.0)));
                if let Some(slot) = value {
                    list.insert(0, most("most", percent(slot.1)));
                }
            }
            What::Memory => {
                let whole = app.model.now.memory.as_ref();
                let whole = whole.map_or(full, |memory| memory.total as f64);
                let part = |amount: f64| amount / whole * 100.0;
                figure = Some(value.map_or("-".into(), |slot| format!("{:.0}", part(slot.0))));
                say("most", value.map(|slot| percent(part(slot.1))));
                say("used", value.map(|slot| bytes(slot.0)));
                say("of", Some(bytes(whole)));
                let swap = span.read(&span.swap);
                say("swap", swap.map(|slot| percent(slot.0)));
            }
            What::Disk | What::Network => {
                let other = span.read(pair[1]);
                let is_disk = what == What::Disk;
                let names = if is_disk {
                    ["read", "written"]
                } else {
                    ["up", "down"]
                };
                let ways = [(value, "▲", AQUA), (other, "▼", ICE)];
                for (name, (value, mark, color)) in names.into_iter().zip(ways) {
                    if let Some(slot) = value {
                        list.push(said(name, rate(slot.0)).marked(mark, color));
                    }
                }
                if let Some((a, b)) = value.zip(other) {
                    list.push(most("most at once", rate(a.1.max(b.1))));
                }
                if let Some((mount, slots)) = span.space.as_ref().filter(|_| is_disk)
                    && let Some(slot) = span.read(slots)
                {
                    let part = if is_whole { slot.1 } else { slot.0 };
                    let color = if part / 100.0 >= NEARLY { BAD } else { HIGH };
                    let text = format!("{} {part:.0}%", fit(mount, 12));
                    list.push(said("fullest", text).tone(color));
                }
                if is_whole {
                    for (name, slot) in names.into_iter().zip([value, other]) {
                        if let Some(slot) = slot {
                            let sum = bytes(slot.0 * span.seconds());
                            list.push(said(&format!("{name} in all"), sum));
                        }
                    }
                }
            }
        }
        let is_one = match what {
            What::Disk => app.drive.is_some(),
            What::Network => app.adapter.is_some(),
            _ => false,
        };
        let room = usize::from(area.height).saturating_sub(1 + list.len());
        if !is_one && (room > 2 || app.past_lit.is_some()) {
            list.extend(self.who_used(app, what, room));
        }
        let figure = figure.as_deref().map(|number| (number, "%"));
        words(buf, area, what.title(), false, figure, &list);
    }

    /// Who used it, on average over the window or at the cursor: the legend of the graph.
    fn who_used(&self, app: &App, what: What, room: usize) -> Vec<Said> {
        let span = &self.span;
        let totals: Vec<f64> = match span.cursor {
            Some(at) => vec![what.of(&span.columns[at].total)],
            None => {
                let known = span
                    .columns
                    .iter()
                    .filter(|one| one.is_known && one.count > 0);
                known.map(|column| what.of(&column.total)).collect()
            }
        };
        let total = totals.iter().sum::<f64>() / totals.len().max(1) as f64;
        let row = |(id, used): &(Gid, Use)| Row {
            id: *id,
            now: *used,
            long: *used,
            pids: Vec::new(),
            weight: 0.0,
        };
        let rows: Vec<Row> = self.ran.iter().map(row).collect();
        who_uses(app, &rows, what, total, room)
    }

    /// Times without records have no ground of their own.
    fn holes(&self, app: &App, buf: &mut Buffer, area: Rect, slots: &[Slot]) {
        if !app.is_loading {
            let now = ((app.past.now - self.span.from).max(0) / self.span.step) as usize;
            holes(buf, area, slots, now);
        }
    }

    /// Lines of time, the words over them, and the cursor.
    fn times(&self, app: &App, buf: &mut Buffer, graph: Rect, row: Option<u16>) {
        let span = &self.span;
        if graph.width < 12 {
            return;
        }
        // The flag of the cursor lies over the words of the axis.
        let flag = span.cursor.zip(app.past.cursor).map(|(column, time)| {
            let text = match span.to - span.from {
                long if long <= 6 * HOUR => time::hms(time),
                long if long <= DAY + HOUR => time::hm(time),
                _ => format!("{} {}", time::day(time), time::hm(time)),
            };
            let long = (width(&text) + 2).min(graph.width);
            let x = (graph.x + column as u16).saturating_sub(long / 2);
            let x = x.clamp(graph.x, graph.right() - long);
            (Rect::new(x, row.unwrap_or(0), long, 1), text)
        });
        let is_free = |x: u16, long: u16| {
            let flag = flag.as_ref();
            flag.is_none_or(|(spot, _)| x + long < spot.x || x > spot.right())
        };
        let last = if app.past.follows() { "now" } else { "" };
        for (time, text) in time::ticks(span.from, span.to, span.step * 12) {
            let Some(column) = span.place(time) else {
                continue;
            };
            let x = graph.x + column as u16;
            ground(
                buf,
                Rect {
                    x,
                    width: 1,
                    ..graph
                },
                PANEL,
            );
            let long = width(&text);
            if let Some(y) = row
                && x + long + width(last) + 1 < graph.right()
                && is_free(x, long)
            {
                put(buf, x, y, long, &text, DIM);
            }
        }
        if let Some(y) = row.filter(|_| is_free(graph.right() - 3, 3)) {
            right(buf, graph.right(), y, last, TEXT);
        }
        if let Some(column) = span.cursor {
            let x = graph.x + column as u16;
            ground(
                buf,
                Rect {
                    x,
                    width: 1,
                    ..graph
                },
                CURSOR,
            );
        }
        if let (Some(_), Some((spot, text))) = (row, flag) {
            chip(buf, spot, &text, true);
        }
    }

    /// One mark for each column in which something happened.
    fn events(&self, app: &App, buf: &mut Buffer, row: Rect) {
        let count = self.span.cpu.len();
        let mut worst: Vec<Option<Trouble>> = vec![None; count];
        let mut warnings = vec![0; count];
        for (at, event) in self.span.events(&app.past) {
            let trouble = event.trouble();
            worst[at] = worst[at].max(Some(trouble));
            warnings[at] += usize::from(trouble == Trouble::Warning);
        }
        // Over a long time there is a warning nearly everywhere. Then only more of them than usual count.
        let mut sorted = warnings.clone();
        sorted.sort_unstable();
        let usual = sorted.get(count * 2 / 3).copied().unwrap_or(0);
        for (at, trouble) in worst.into_iter().enumerate() {
            let (mark, color) = match trouble {
                None => continue,
                Some(Trouble::Critical) => ("●", BAD),
                Some(Trouble::Warning) if warnings[at] > usual => ("•", WARN),
                Some(_) => ("·", DIM),
            };
            put(buf, row.x + at as u16, row.y, 1, mark, color);
        }
    }

    fn graphics(&self, app: &App, buf: &mut Buffer, area: Rect) {
        let span = &self.span;
        let (left, picture) = surface(buf, area, 0);
        let graph = graph_of(picture);
        self.times(app, buf, graph, None);
        let read = |all: &[Vec<Slot>]| -> Vec<(f64, f64)> {
            all.iter().filter_map(|slots| span.read(slots)).collect()
        };
        let mean = |all: &[(f64, f64)]| {
            all.iter().map(|slot| slot.0).sum::<f64>() / all.len().max(1) as f64
        };
        let busy = read(&span.cards);
        let highest = busy.iter().map(|slot| slot.1).fold(0.0, f64::max);
        let list = [
            said("most", percent(highest)),
            said("memory", percent(mean(&read(&span.card_memory)))),
            said("cards", span.cards.len().to_string()),
        ];
        let figure = format!("{:.0}", mean(&busy));
        words(buf, left, "GRAPHICS", false, Some((&figure, "%")), &list);
        for (at, (y, slots)) in (area.y..area.bottom()).zip(&span.cards).enumerate() {
            let pile = |slot: &Slot| {
                slot.map_or(Pile::new(), |slot| {
                    let part = slot.0 / 100.0;
                    vec![(glow(part), part.powf(0.7) * 0.9)]
                })
            };
            let spot = Rect {
                y,
                height: 1,
                ..graph
            };
            let piles: Vec<Pile> = slots.iter().map(pile).collect();
            graph::layers(buf, spot, &piles, Look::default());
            right(buf, graph.x - 1, y, &(at + 1).to_string(), DIM);
            self.holes(app, buf, spot, slots);
        }
    }

    /// What ran in the window, or at the cursor.
    fn programs(&self, app: &mut App, buf: &mut Buffer, area: Rect, tall: u16) {
        let span = &self.span;
        fill(buf, area, PANEL);
        if area.height < 2 {
            return;
        }
        let places = Places::new(area, &[], true);
        let columns = squeeze(&span.columns, usize::from(places.graph));
        let is_then = span.cursor.is_some();
        let title = if is_then { "WHAT RAN THEN" } else { "WHAT RAN" };
        let next = bold(buf, places.x, area.y, places.name, title, HIGH) + 2;
        let heads = if is_then {
            ["then", "then"]
        } else {
            ["time", "usual"]
        };
        let body = Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        };
        places.wells(buf, body, WELL);
        for (at, (x, end)) in [places.cpu, places.memory].into_iter().enumerate() {
            bold(buf, x, area.y, places.graph, What::ALL[at].title(), HIGH);
            right(buf, end, area.y, heads[at], DIM);
        }
        for (what, end) in [(What::Disk, places.disk), (What::Network, places.network)] {
            if let Some(end) = end {
                right(buf, end, area.y, what.word(), DIM);
            }
        }
        let tops = table::tops(&app.model, &columns);
        let fits = usize::from(body.height / tall);
        app.past_rows = self.ran.iter().take(fits).map(|one| one.0).collect();
        let mark = span
            .cursor
            .map(|at| (at * usize::from(places.graph) / span.cpu.len().max(1)) as u16);
        for (n, (id, used)) in (0..).zip(self.ran.iter().take(fits)) {
            // The last of three rows stays empty.
            let spot = Rect {
                y: body.y + n * tall,
                height: if tall > 2 { tall - 1 } else { tall },
                ..area
            };
            let foot = spot.bottom() - 1;
            let group = &app.model.groups[*id];
            let is_on = app.past_lit == Some(*id);
            if is_on {
                ground(buf, spot, LIT);
                places.wells(buf, spot, mix(LIT, WELL, 0.6));
            }
            if let Some(mark) = mark {
                for (x, _) in [places.cpu, places.memory] {
                    let line = Rect {
                        x: x + mark,
                        width: 1,
                        ..spot
                    };
                    ground(buf, line, CURSOR);
                }
            }
            if group.hue.is_some() {
                for y in spot.top()..spot.bottom() {
                    put(buf, places.x, y, 1, "▌", hue(group.hue));
                }
            }
            let names = self
                .ran
                .iter()
                .map(|one| app.model.groups[one.0].name.as_str());
            let title = apart(&group.name, places.name - 2, names);
            let color = if is_on { HIGH } else { name_color(group.hue) };
            let write = if group.hue.is_some() { bold } else { put };
            write(buf, places.x + 2, spot.y, places.name - 2, &title, color);
            if spot.height > 1 {
                let kind = if group.kind.is_empty() {
                    "program"
                } else {
                    group.kind
                };
                put(buf, places.x + 2, spot.y + 1, places.name - 2, kind, DIM);
            }
            let used_then = lane_of(&columns, *id);
            for (kind, (x, _)) in [places.cpu, places.memory].into_iter().enumerate() {
                let area = Rect {
                    x,
                    width: places.graph,
                    ..spot
                };
                table::lane(
                    buf,
                    area,
                    kind,
                    &used_then,
                    tops[kind],
                    hue(group.hue),
                    false,
                );
            }
            let cpu = if is_then {
                table::number(What::Cpu, used[0])
            } else {
                worked(used[0] / 100.0 * app.model.cores() as f64 * span.seconds())
            };
            // Over a window the amounts are added up, and at a moment they are per second.
            let amount = |rate: f64| if is_then { rate } else { rate * span.seconds() };
            let texts = [
                (cpu, Some(places.cpu.1), HIGH),
                (
                    table::number(What::Memory, used[1]),
                    Some(places.memory.1),
                    HIGH,
                ),
                (
                    table::number(What::Disk, amount(used[2] + used[3])),
                    places.disk,
                    TEXT,
                ),
                (
                    table::number(What::Network, amount(used[4] + used[5])),
                    places.network,
                    TEXT,
                ),
            ];
            for (text, end, color) in texts {
                if let Some(end) = end {
                    table::say(buf, end, foot, &text, color);
                }
            }
            app.hit(spot, Hit::Light(*id));
        }
        let text = format!("{} in all", self.ran.len());
        if self.ran.len() > fits && next + width(&text) <= places.x + places.name {
            put(buf, next, area.y, places.name, &text, DIM);
        }
        if self.ran.is_empty() {
            let text = if app.is_loading {
                "Reading.".into()
            } else {
                app.past
                    .missing
                    .or(kit::Topic::Usage, "Nothing was recorded.")
            };
            put(buf, places.x, body.y, body.right() - places.x, &text, TEXT);
        }
    }
}

/// Time of a processor in few letters.
fn worked(seconds: f64) -> String {
    match seconds {
        s if s < 1.0 => NONE.into(),
        s if s < 99.5 => format!("{s:.0}s"),
        s if s < 5970.0 => format!("{:.0}m", s / 60.0),
        s if s < 35_820.0 => format!("{:.1}h", s / 3600.0),
        s if s < 3_596_400.0 => format!("{:.0}h", s / 3600.0),
        s => format!("{:.0}d", s / 86_400.0),
    }
}

/// Several columns as one, for the narrow graphs in rows.
fn squeeze(columns: &[Column], width: usize) -> Vec<Column> {
    let one = |at: usize| {
        let from = at * columns.len() / width;
        let to = ((at + 1) * columns.len() / width).max(from + 1);
        let part = columns.get(from..to.min(columns.len())).unwrap_or_default();
        let known = part.iter().filter(|column| column.is_known).count();
        let mut groups = Vec::new();
        for (id, used) in part.iter().flat_map(|column| &column.groups) {
            count(&mut groups, *id, used, 1.0 / known.max(1) as f64);
        }
        Column {
            count: part.iter().map(|column| column.count).sum(),
            is_known: known > 0,
            groups,
            ..Column::default()
        }
    };
    (0..width).map(one).collect()
}

/// Times without records have no ground of their own, and a wide hole says what it is. From column `now`
/// on, nothing can be known yet.
fn holes(buf: &mut Buffer, area: Rect, slots: &[Slot], now: usize) {
    for at in (0..slots.len()).filter(|at| slots[*at].is_none()) {
        let line = Rect {
            x: area.x + at as u16,
            width: 1,
            ..area
        };
        fill(buf, line.intersection(area), mix(BG, WELL, 0.25));
    }
    let mut from = 0;
    while from < slots.len() {
        let empty = slots[from..].iter().take_while(|slot| slot.is_none());
        let long = empty.count();
        if long >= 12 && area.height > 1 {
            let text = if from + 1 >= now {
                "not yet"
            } else {
                "no records"
            };
            let x = area.x + (from + long / 2) as u16 - 5;
            put(buf, x, area.y + (area.height - 1) / 2, 10, text, DIM);
        }
        from += long.max(1);
    }
}

/// The whole archive in one line, and the window in it.
fn strip(app: &mut App, buf: &mut Buffer, area: Rect) {
    let (left, picture) = surface(buf, area, 0);
    let mut graph = graph_of(picture);
    (graph.y, graph.height) = (area.y + 1, area.height.saturating_sub(1));
    if graph.is_empty() || graph.width < 12 {
        return;
    }
    let past = &app.past;
    let words = aside(left);
    bold(buf, words.x, area.y, words.width, "ALL RECORDS", HIGH);
    let days = (past.now - past.oldest) as f64 / DAY as f64;
    let long = match days {
        d if d < 2.5 => format!("{:.0} hours", d * 24.0),
        d if d < 100.0 => format!("{d:.0} days"),
        d => format!("{:.0} months", d / 30.44),
    };
    let mut since = format!("{long}, since {}", time::day(past.oldest));
    if width(&since) > words.width {
        since = long;
    }
    put(buf, words.x, area.y + 1, words.width, &since, TEXT);
    if area.height > 2 {
        put(
            buf,
            words.x,
            area.y + 2,
            words.width,
            "click to go there",
            DIM,
        );
    }
    let span = (past.now - past.oldest).max(1);
    let wide = f64::from(graph.width);
    let place = |time: i64| {
        let part = (time - past.oldest) as f64 / span as f64;
        (part * wide).clamp(0.0, wide)
    };
    for (time, text) in time::ticks(past.oldest, past.now, span * 12 / i64::from(graph.width)) {
        let x = graph.x + place(time) as u16;
        if x + width(&text) + 5 < graph.right() {
            put(buf, x, area.y, 9, &text, DIM);
            ground(
                buf,
                Rect {
                    x,
                    width: 1,
                    ..graph
                },
                PANEL,
            );
        }
    }
    right(buf, graph.right(), area.y, "now", TEXT);
    let from = (place(past.from) as u16).min(graph.width - 1);
    let to = (place(past.to).ceil() as u16).clamp(from + 1, graph.width);
    let window = Rect {
        x: graph.x + from,
        width: to - from,
        ..graph
    };
    ground(buf, window, LIT);
    let slots = whole(past, graph.width);
    let highest = slots.iter().flatten().map(|slot| slot.0);
    let highest = highest.fold(10.0, f64::max) * 1.1;
    let pile = |(at, slot): (usize, &Slot)| {
        let is_inside = (from..to).contains(&(at as u16));
        slot.map_or(Pile::new(), |slot| {
            let color = if is_inside { AQUA } else { SYSTEM };
            vec![(color, height(0, slot.0, highest))]
        })
    };
    let piles: Vec<Pile> = slots.iter().enumerate().map(pile).collect();
    graph::layers(buf, graph, &piles, Look::default());
    if slots.iter().any(Option::is_some) {
        holes(buf, graph, &slots, usize::MAX);
    }
    // A dot stands on top of the bars where something went wrong. When there are warnings nearly
    // everywhere, they lead nowhere, and only the serious trouble is marked.
    let mut troubles = vec![Trouble::None; usize::from(graph.width)];
    for event in &past.whole.events {
        let at = (place(event.time) as usize).min(troubles.len() - 1);
        troubles[at] = troubles[at].max(event.trouble());
    }
    let count = troubles.iter().filter(|one| **one != Trouble::None).count();
    let least = if count > troubles.len() / 4 {
        Trouble::Critical
    } else {
        Trouble::Warning
    };
    for (at, trouble) in troubles.into_iter().enumerate() {
        if let Some(color) = color_of(trouble).filter(|_| trouble >= least)
            && let Some(cell) = buf.cell_mut((graph.x + at as u16, graph.y))
        {
            let ground = if cell.symbol() == " " {
                cell.bg
            } else {
                cell.fg
            };
            cell.reset();
            cell.set_symbol("●").set_fg(color.into()).set_bg(ground);
        }
    }
    app.hit(graph, Hit::History(Spot::Strip));
}

/// Events and lines of the log, newest first, around the cursor or up to the end of the window.
fn trail(app: &mut App, buf: &mut Buffer, area: Rect) {
    if area.height < 2 {
        return;
    }
    let body = card(buf, area, "WHAT HAPPENED");
    let is_all = !app.past.only_problems;
    let list = vec![
        (
            "everything".into(),
            is_all,
            Hit::History(Spot::Problems(false)),
        ),
        (
            "only problems".into(),
            !is_all,
            Hit::History(Spot::Problems(true)),
        ),
    ];
    let next = choice(app, buf, body.x + 15, area.y, list) + 2;
    let below = Rect {
        y: body.y,
        height: body.height,
        ..area
    };
    app.hit(below, Hit::History(Spot::Trail));
    let past = &app.past;
    if !past.filter.is_empty() {
        let next = put(buf, next, area.y, 6, "with ", DIM);
        bold(buf, next, area.y, 30, &past.filter, HIGH);
    }
    let shown: Vec<_> = past.trail().collect();
    let count = match shown.len() {
        0 => String::new(),
        1 => "one line".into(),
        many if area.width >= 80 => format!("newest first, {many} lines"),
        many => format!("{many} lines"),
    };
    right(buf, body.right(), area.y, &count, DIM);
    if shown.is_empty() {
        let text = if app.is_loading {
            "Reading."
        } else if is_all && past.filter.is_empty() {
            "Nothing was recorded in this time."
        } else {
            "Nothing like that in this time."
        };
        put(buf, body.x, body.y, body.width, text, TEXT);
        let events = past.whole.events.iter().map(|event| event.time);
        let before = events.filter(|time| *time < past.from).max();
        if let Some(time) = before.filter(|_| is_all && past.filter.is_empty() && body.height > 1) {
            let text = format!(
                "The last event before it was on {} at {}.",
                time::weekday(time),
                time::hm(time)
            );
            let next = put(buf, body.x, body.y + 1, body.width, &text, DIM);
            let next = bold(buf, next + 1, body.y + 1, 2, "e", HIGH);
            put(buf, next + 1, body.y + 1, 12, "goes there.", DIM);
        }
        return;
    }
    // The entry at the cursor, or the last one before it.
    let at = past.cursor.map(|cursor| {
        let at = shown.partition_point(|entry| entry.time > cursor);
        at.min(shown.len() - 1)
    });
    let fits = usize::from(body.height);
    let last = shown.len().saturating_sub(fits) as isize;
    let first = at.map_or(0, |at| at as isize - fits as isize / 2) + app.scrolled;
    let first = first.clamp(0, last) as usize;
    let is_far = past.to - past.from > DAY || clock::date(past.from) != clock::date(past.to);
    let mut hits = Vec::new();
    for (n, entry) in shown.iter().enumerate().skip(first).take(fits) {
        let y = body.y + (n - first) as u16;
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        let is_on = at == Some(n);
        if is_on {
            ground(buf, line, LIT);
        }
        let when = if is_far {
            format!("{:>6} {}", time::day(entry.time), time::hm(entry.time))
        } else {
            time::hms(entry.time)
        };
        let next = put(buf, body.x, y, 16, &when, if is_on { HIGH } else { DIM }) + 2;
        let group = app
            .model
            .of_service(&entry.source)
            .filter(|_| !entry.is_event);
        let hue = group.and_then(|id| app.model.groups[id].hue);
        let color = match hue {
            Some(_) => name_color(hue),
            None if entry.is_event => TEXT,
            None => DIM,
        };
        put(buf, next, y, 13, &entry.source, color);
        let color = color_of(entry.trouble).unwrap_or(match entry.is_event {
            _ if is_on => HIGH,
            // What the computer did stands out from what programs wrote.
            true => TEXT,
            false => DIM,
        });
        let times = if entry.times > 1 {
            format!(" ×{}", entry.times)
        } else {
            String::new()
        };
        let room = body.right().saturating_sub(next + 15 + width(&times));
        let stop = put(buf, next + 15, y, room, &entry.text, color);
        put(buf, stop, y, 8, &times, TEXT);
        hits.push((line, Hit::History(Spot::Entry(entry.time))));
    }
    for (line, hit) in hits {
        app.hit(line, hit);
    }
}
