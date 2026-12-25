//! The machine on the sheet of time: processor, cores, memory, drives, network and graphics cards. The
//! same for the last minutes and for any time of the archive.

use std::rc::Rc;

use kit::Extra;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Device, Hit, Pick};
use crate::model::{CPU, Column, DOWN, Field, Gid, MEMORY, READ, UP, WRITE, is_of_processor};
use crate::paint::*;
use crate::scene::{Lead, Scene};
use crate::sheet::{Bar, Look, Sheet, graph, names, write_in};
use crate::shell::INSTALL;
use crate::words::{self, bytes, fit, per_second, percent, to_seconds, width};

/// What everything on a page is drawn with.
pub struct Canvas<'a> {
    pub app: &'a mut App,
    pub buf: &'a mut Buffer,
    pub sheet: Sheet,
    pub scene: Rc<Scene>,
    /// Every part starts with a row of its own. In a low window its name stands beside the graph.
    pub has_bands: bool,
}

/// A number, and what it says.
struct Fact {
    value: String,
    color: Rgb,
    words: String,
    /// Two more numbers under the heads at the right end, where there is room for them.
    more: [String; 2],
}

fn fact(value: String, words: impl Into<String>) -> Fact {
    Fact {
        value,
        color: HIGH,
        words: words.into(),
        more: Default::default(),
    }
}

/// How to read the average and the highest value of something from a column.
type Flow = Box<dyn Fn(&Column) -> [f64; 2]>;

/// The places of the two numbers at the right end.
const MORE: u16 = 13;
/// From here on, the numbers have room for them.
const WIDE: u16 = 50;

pub fn root(part: f64) -> f64 {
    part.clamp(0.0, 1.0).sqrt()
}

/// The end of a scale: a round number above the highest one. Steps of four, so that it seldom changes,
/// and so that half of the height is the step before.
fn top_of(highest: f64, least: f64) -> f64 {
    let mut top = least;
    while top < highest {
        top *= 4.0;
    }
    top
}

/// The middle and the highest value of the last 24 hours.
fn usual(extra: &Extra, metric: &str, label: &str) -> Option<(f64, f64)> {
    let mut all = extra.history.iter();
    let series = all.find(|one| one.metric == metric && one.label == label)?;
    let mut values: Vec<f64> = series.points.iter().map(|point| point.average).collect();
    values.sort_by(f64::total_cmp);
    let highest = series.points.iter().map(|point| point.peak);
    Some((*values.get(values.len() / 2)?, highest.fold(0.0, f64::max)))
}

/// Words of a legend.
type Word<'a> = (&'a str, Rgb);

impl Canvas<'_> {
    pub fn is_wide(&self) -> bool {
        self.sheet.nums_room() >= WIDE
    }

    /// The numbers are averages of a longer time.
    fn is_average(&self) -> bool {
        self.scene.is_past && self.scene.axis.cursor.is_none()
    }

    /// The time of something on the sheet, as exact as it needs to be.
    pub fn moment(&self, time: i64) -> String {
        if self.scene.is_past {
            words::moment(time, self.scene.axis.span())
        } else {
            words::to_seconds(time)
        }
    }

    /// The first row of a part. Returns the row below, and where the title ends.
    fn begin(&mut self, y: u16, title: &str) -> (u16, u16) {
        if self.has_bands {
            let x = self.sheet.band(self.buf, y, title);
            (y + 1, x)
        } else {
            let x = bold(
                self.buf,
                self.sheet.label,
                y,
                self.sheet.label_room(),
                title,
                HIGH,
            );
            (y, x)
        }
    }

    /// Words in the middle of a band, when all of them fit.
    fn legend(&mut self, y: u16, from: u16, words: &[Word]) {
        if !self.has_bands {
            return;
        }
        let long: u16 = words.iter().map(|word| width(word.0)).sum();
        let x = self.sheet.lane.max(from + 2);
        if x + long < self.sheet.lane_right() {
            words.iter().fold(x, |x, (word, color)| {
                put(self.buf, x, y, long, word, *color)
            });
        }
    }

    /// What the two colors of a graph mean.
    fn legend_of_leads(&mut self, y: u16, from: u16) {
        let (who, color) = match self.app.lit() {
            Some(id) => {
                let group = &self.app.model.groups[id];
                (fit(&group.name, 30).into_owned(), hue(group.hue))
            }
            None => ("who worked the most".into(), HUES[0]),
        };
        let text = format!(" {who}   ");
        let mut words = vec![
            ("█", color),
            (&*text, TEXT),
            ("█", ramp(0.5)),
            (" everything else", TEXT),
        ];
        let is_whole = self.scene.is_past && self.sheet.width > 70;
        if is_whole {
            words.extend([("   █", mix(ramp(0.4), SHEET, 0.6)), (" highest", TEXT)]);
        }
        self.legend(y, from, &words);
    }

    /// The names of the two numbers at the right end.
    fn heads(&mut self, y: u16) {
        if !self.is_wide() || !self.has_bands {
            return;
        }
        let heads = if self.is_average() {
            ["highest", "at"]
        } else if self.scene.is_past || !self.app.has_agent() {
            return;
        } else {
            ["24 h: usual", "highest"]
        };
        right(self.buf, self.sheet.end - MORE, y, heads[0], DIM);
        right(self.buf, self.sheet.end, y, heads[1], DIM);
    }

    fn facts(&mut self, y: u16, rows: u16, facts: Vec<Fact>) {
        let Sheet { nums, end, .. } = self.sheet;
        let is_wide = self.is_wide();
        for (y, fact) in (y..y + rows).zip(facts) {
            right_bold(self.buf, nums + 5, y, &fact.value, fact.color);
            let mut room = end - (nums + 6).min(end);
            if is_wide {
                right(self.buf, end - MORE, y, &fact.more[0], TEXT);
                right(self.buf, end, y, &fact.more[1], TEXT);
                if !fact.more[0].is_empty() {
                    room = room.saturating_sub(MORE + 7);
                }
            }
            put(self.buf, nums + 6, y, room, &fact.words, DIM);
        }
    }

    /// The two numbers for something: how it usually is, or when it was highest.
    fn more(
        &self,
        metric: &str,
        label: &str,
        of: impl Fn(&Column) -> f64,
        say: impl Fn(f64) -> String,
    ) -> [String; 2] {
        if self.is_average() {
            return self
                .scene
                .peak(of)
                .map_or_else(Default::default, |peak| [say(peak.1), self.moment(peak.0)]);
        }
        if self.scene.is_past {
            return Default::default();
        }
        usual(self.app.extra(), metric, label)
            .map_or_else(Default::default, |usual| [say(usual.0), say(usual.1)])
    }

    /// The bars of something that all programs share, with the part of the one that did the most.
    fn bars(
        &self,
        field: Field,
        leads: &[Option<Lead>],
        level: impl Fn(f64) -> f64,
    ) -> Vec<Option<Bar>> {
        let columns = self.scene.columns.iter().zip(leads);
        let bar = |(column, lead): (&Rc<Column>, &Option<Lead>)| {
            let all = level(column.total[field]);
            let peak = if self.scene.is_past {
                level(column.peak[field])
            } else {
                0.0
            };
            column.is_there.then_some(Bar {
                own: lead.map_or(0.0, |lead| lead.part * all),
                who: lead.map(|lead| lead.id),
                all,
                behind: peak,
            })
        };
        columns.map(bar).collect()
    }

    fn draw_bars(
        &mut self,
        area: Rect,
        bars: &[Option<Bar>],
        hangs: bool,
        rest: &dyn Fn(f64) -> Rgb,
    ) {
        let groups = &self.app.model.groups;
        let look = Look {
            ground: SHEET,
            own: &|id| hue(groups[id].hue),
            rest,
            behind: mix(rest(0.4), SHEET, 0.6),
            hangs,
        };
        graph(self.buf, area, bars, look);
    }

    /// Writes into a graph who it was, next to its line of zero. Not when the same name stands above it.
    fn name_bars(&mut self, area: Rect, bars: &[Option<Bar>], above: &[Option<Bar>], hangs: bool) {
        let groups = &self.app.model.groups;
        let who = |bar: Option<&Option<Bar>>| bar.and_then(|bar| bar.as_ref()?.who);
        let bars: Vec<Option<Bar>> = (0..)
            .zip(bars)
            .map(|(at, bar)| bar.filter(|bar| bar.who != who(above.get(at))))
            .collect();
        let y = if hangs {
            area.y
        } else {
            area.bottom().saturating_sub(1)
        };
        let row = Rect::new(area.x, y, area.width, 1);
        names(self.buf, row, area.height, &bars, |id| &groups[id].name);
    }

    /// The processor, with a row under it that names who was at work. Returns the row below.
    pub fn processor(&mut self, y: u16, rows: u16) -> u16 {
        let top = y;
        let (y, x) = self.begin(y, "PROCESSOR");
        let model = self.app.model.processor();
        if self.has_bands {
            self.legend_of_leads(top, x);
            self.heads(top);
            let room = self.sheet.lane.saturating_sub(x + 2);
            if width(&model) <= room {
                put(self.buf, x + 1, top, room, &model, DIM);
            }
        }
        let area = self.sheet.rows(y, rows);
        let is_level = self.has_bands || rows > 2;
        if is_level {
            let first = if self.has_bands { "100%" } else { "" };
            self.sheet.scale(self.buf, area, first, "25%");
        }
        let leads = self.scene.leads(CPU, self.app.lit());
        let bars = self.bars(CPU, &leads, |value| root(value / 100.0));
        self.draw_bars(area, &bars, false, &ramp);
        self.beginning(area);
        let facts = self.facts_of_processor(rows);
        self.facts(y, rows, facts);
        self.leaders(y + rows, &leads);
        y + rows + 1
    }

    /// Without the agent, nobody knows what was before this program began.
    fn beginning(&mut self, area: Rect) {
        if self.app.has_agent() || self.scene.is_past {
            return;
        }
        let lines = [
            "Without the agent, the graphs begin only now.".into(),
            format!("It keeps a history: {INSTALL}"),
        ];
        let first = self.scene.columns.iter().position(|column| column.is_there);
        let room = first.unwrap_or(0).saturating_sub(2);
        for (line, y) in lines.iter().zip(area.top()..area.bottom()) {
            if usize::from(width(line)) <= room {
                put(self.buf, area.x + 1, y, width(line), line, TEXT);
            }
        }
    }

    fn facts_of_processor(&self, rows: u16) -> Vec<Fact> {
        let scene = &self.scene;
        let (here, now) = (&scene.here, &self.app.model.now);
        let cores = now.cpu.as_ref().map_or(0, |cpu| cpu.cores.len());
        let is_average = self.is_average();
        let is_now = !scene.is_past && scene.axis.cursor.is_none();
        let used = |column: &Column| column.total[CPU];
        let mut facts = vec![Fact {
            more: self.more("cpu.used_percent", "", |column| column.peak[CPU], percent),
            ..fact(
                percent(here.total[CPU]),
                if is_average {
                    "busy on average".into()
                } else {
                    format!("busy, {}", words::count(cores, "core", "cores"))
                },
            )
        }];
        let vital = here.vitals;
        if let Some(peak) = scene.peak(if scene.is_past {
            |column: &Column| column.peak[CPU]
        } else {
            used
        }) && !(is_average && self.is_wide())
        {
            facts.push(fact(
                percent(peak.1),
                format!("highest {}", self.moment(peak.0)),
            ));
        }
        if let Some(heat) = vital.heat {
            let watts = vital.watts.filter(|_| rows < 6);
            let watts = watts.map_or(String::new(), |watts| format!(", {watts:.0} watts"));
            let sensor = now
                .temperatures
                .iter()
                .find(|one| is_of_processor(&one.label));
            let sensor = sensor.map_or("", |one| one.label.as_str());
            facts.push(Fact {
                more: self.more(
                    "temperature.celsius",
                    sensor,
                    |column| column.vitals.heat.unwrap_or(0.0),
                    |value| format!("{value:.0}°"),
                ),
                ..fact(format!("{heat:.0}°"), format!("celsius{watts}"))
            });
        }
        if let Some(load) = vital.load {
            let later = now.cpu.as_ref().and_then(|cpu| cpu.load).filter(|_| is_now);
            facts.push(Fact {
                more: self.more(
                    "cpu.load",
                    "",
                    |column| column.vitals.load.unwrap_or(0.0),
                    |value| format!("{value:.1}"),
                ),
                ..fact(
                    format!("{load:.1}"),
                    later.map_or("load".into(), |later| {
                        format!("load, {:.1} in 5 min", later[1])
                    }),
                )
            });
        }
        if let Some(ghz) = vital.ghz {
            facts.push(fact(format!("{ghz:.1}"), "GHz"));
        }
        if let Some(watts) = vital.watts.filter(|_| rows >= 6) {
            facts.push(fact(format!("{watts:.0}"), "watts"));
        }
        if is_now {
            let others = now.temperatures.iter();
            for sensor in others.filter(|one| !is_of_processor(&one.label)) {
                let label = sensor.label.to_lowercase();
                facts.push(Fact {
                    more: self.more(
                        "temperature.celsius",
                        &sensor.label,
                        |_| 0.0,
                        |value| format!("{value:.0}°"),
                    ),
                    ..fact(
                        format!("{:.0}°", sensor.celsius),
                        format!("celsius, {label}"),
                    )
                });
            }
        }
        facts
    }

    /// One row that says who was at work in each moment: the foot of the graph above.
    fn leaders(&mut self, y: u16, leads: &[Option<Lead>]) {
        let model = &self.app.model;
        let id = |lead: &Option<Lead>| lead.map(|lead| lead.id);
        let mut x = self.sheet.lane;
        let words = if self.app.lit().is_some() {
            "of it"
        } else {
            "most by"
        };
        right(self.buf, self.sheet.lane - 1, y, words, DIM);
        for run in leads.chunk_by(|a, b| id(a) == id(b)) {
            let spot = Rect::new(x, y, run.len() as u16, 1);
            x += spot.width;
            let Some(id) = id(&run[0]) else { continue };
            let color = hue(model.groups[id].hue);
            for x in spot.left()..spot.right() {
                split(self.buf, x, y, 8, color, color);
            }
            write_in(self.buf, spot, &model.groups[id].name);
        }
        // The same in numbers, for the moment that the page is about.
        let here = &self.scene.here;
        let mut top: Vec<(Gid, f64)> = here.groups.iter().map(|one| (one.0, one.1[CPU])).collect();
        top.sort_by(|a, b| b.1.total_cmp(&a.1));
        if let Some(lit) = self.app.lit() {
            top.retain(|one| one.0 == lit);
        }
        let end = self.sheet.end;
        let mut x = self.sheet.nums;
        for (id, used) in top.into_iter().take(4).filter(|one| one.1 >= 0.05) {
            let group = &model.groups[id];
            let value = percent(used);
            let long = width(&group.name) + 1 + width(&value);
            if x + long > end {
                break;
            }
            x = put(self.buf, x, y, end - x, &group.name, name(group.hue)) + 1;
            x = put(self.buf, x, y, end - x, &value, TEXT) + 2;
        }
    }

    /// Each core by itself: over time as a line of color, and as a number on the same color.
    pub fn cores(&mut self, y: u16, most: u16) -> u16 {
        let count = self
            .app
            .model
            .now
            .cpu
            .as_ref()
            .map_or(0, |cpu| cpu.cores.len());
        if count == 0 || most == 0 {
            return y;
        }
        let top = y;
        let y = if self.has_bands {
            let title = words::count(count, "CORE", "CORES");
            let x = self.sheet.band(self.buf, y, &title);
            self.legend_of_ramp(y, x);
            let x = self.sheet.nums;
            hint(self.buf, x, y, self.sheet.end, "c", "a graph of each one");
            let spot = Rect::new(x, y, self.sheet.nums_room(), 1);
            self.app.hit(spot, Hit::Key(KeyCode::Char('c')));
            y + 1
        } else {
            y
        };
        // An even number in each row, because a row shows two lines of color.
        let each = count.div_ceil(usize::from(most)).max(1);
        let each = if each > 1 {
            each.next_multiple_of(2)
        } else {
            1
        };
        let rows = count.div_ceil(each) as u16;
        for (row, y) in (0..usize::from(rows)).zip(y..) {
            let cores = row * each..(row * each + each).min(count);
            let label = if each == 1 {
                format!("core {}", cores.start + 1)
            } else {
                format!("cores {}–{}", cores.start + 1, cores.end)
            };
            put(
                self.buf,
                self.sheet.label,
                y,
                self.sheet.label_room(),
                &label,
                TEXT,
            );
            if each == 1 {
                self.one_core(y, 1, cores.start);
            } else {
                self.core_lines(y, cores.clone());
            }
            self.core_tiles(y, cores, each);
        }
        if !self.has_bands {
            let spot = Rect::new(self.sheet.label, top, self.sheet.label_room(), rows);
            self.app.hit(spot, Hit::Key(KeyCode::Char('c')));
        }
        y + rows
    }

    fn legend_of_ramp(&mut self, y: u16, from: u16) {
        let shades: Vec<Word> = (0..8).map(|n| ("█", ramp(f64::from(n) / 7.0))).collect();
        let mut words = vec![("at rest ", TEXT)];
        words.extend(shades);
        words.push((" at full work", TEXT));
        self.legend(y, from, &words);
    }

    /// The first half of these cores above, the other one below.
    fn core_lines(&mut self, y: u16, cores: std::ops::Range<usize>) {
        let half = cores.start + cores.len().div_ceil(2);
        for (x, column) in (self.sheet.lane..).zip(&self.scene.columns) {
            let of = |from: usize, to: usize| {
                let own = column.cores.get(from..to).filter(|own| !own.is_empty())?;
                let sum: f32 = own.iter().sum();
                Some(ramp(f64::from(sum) / own.len() as f64 / 100.0))
            };
            if let Some(above) = of(cores.start, half) {
                let below = of(half, cores.end).unwrap_or(SHEET);
                split(self.buf, x, y, 4, below, above);
            }
        }
    }

    /// Height and color both say how busy it was.
    fn one_core(&mut self, y: u16, high: u16, core: usize) {
        for (x, column) in (self.sheet.lane..).zip(&self.scene.columns) {
            if let Some(used) = column.cores.get(core) {
                let used = f64::from(*used) / 100.0;
                // One eighth stays free, so that two busy cores do not run into each other.
                let most = f64::from(high * 8 - 1);
                let eighths = (root(used) * most).round().max(1.0) as usize;
                for row in 0..high {
                    let rest = eighths.saturating_sub(usize::from(row) * 8);
                    if rest > 0 {
                        split(self.buf, x, y + high - 1 - row, rest, ramp(used), SHEET);
                    }
                }
            }
        }
    }

    fn core_tiles(&mut self, y: u16, cores: std::ops::Range<usize>, each: usize) {
        let room = self.sheet.nums_room();
        let cell = (room / each as u16).min(if each == 1 { 8 } else { 15 });
        let gap = u16::from(cell > 4);
        let used = |core: usize| {
            let core = self.scene.here.cores.get(core);
            core.map_or(0.0, |used| f64::from(*used))
        };
        for (x, core) in (self.sheet.nums..)
            .step_by(cell.max(1).into())
            .zip(cores.clone())
        {
            let used = used(core);
            let color = ramp(used / 100.0);
            if (1..3).contains(&cell) {
                // Without room for a number, height and color have to do.
                // They never touch those above them.
                let eighths = (used / 100.0 * 7.0).round().max(1.0) as usize;
                split(self.buf, x, y, eighths, color, EMPTY);
                continue;
            }
            let spot = Rect::new(x, y, (cell - gap.min(cell)).max(1), 1);
            fill(self.buf, spot, color);
            let ink = on(color);
            let (number, value) = ((core + 1).to_string(), format!("{used:.0}%"));
            match spot.width {
                11.. => {
                    put(self.buf, x + 1, y, 9, &format!("core {number}"), ink);
                    right_bold(self.buf, spot.right() - 1, y, &value, ink);
                }
                7.. if each == 1 => right_bold(self.buf, spot.right() - 1, y, &value, ink),
                7.. => {
                    put(self.buf, x, y, 3, &number, ink);
                    right_bold(self.buf, spot.right(), y, &value, ink);
                }
                2.. => {
                    let value = format!("{:.0}", used.min(99.0));
                    right(self.buf, spot.right(), y, &value, ink);
                }
                _ => {}
            }
        }
        // Without room for all numbers, at least the highest one.
        let end = self.sheet.nums + cell.max(1) * each as u16;
        if cell < 2 && end + 5 <= self.sheet.end {
            let highest = cores.map(used).fold(0.0, f64::max);
            right_bold(self.buf, self.sheet.end, y, &format!("{highest:.0}%"), HIGH);
        }
    }

    /// Every core with a graph of its own, as many as there is room for.
    pub fn all_cores(&mut self, y: u16, end: u16) {
        let count = self
            .app
            .model
            .now
            .cpu
            .as_ref()
            .map_or(0, |cpu| cpu.cores.len());
        let rows = usize::from(end.saturating_sub(y + 1));
        let high = (rows / count.max(1)).clamp(1, 12);
        let fits = rows / high;
        self.app.scroll((0..count).map(Pick::Core).collect(), fits);
        let top = self.app.top;
        let last = (top + fits).min(count);
        let title = if count > fits {
            format!("CORES {}–{last} OF {count}", top + 1)
        } else {
            words::count(count, "CORE", "CORES")
        };
        let x = self.sheet.band(self.buf, y, &title);
        let words = if count > fits {
            "height and color say how busy it was, ↓ goes on"
        } else {
            "height and color say how busy it was"
        };
        self.legend(y, x, &[(words, TEXT)]);
        let x = self.sheet.nums;
        hint(self.buf, x, y, self.sheet.end, "c", "back to all together");
        let spot = Rect::new(x, y, self.sheet.nums_room(), 1);
        self.app.hit(spot, Hit::Key(KeyCode::Char('c')));
        let mhz = self
            .app
            .model
            .now
            .cpu
            .as_ref()
            .and_then(|cpu| cpu.mhz.clone());
        let is_now = self.scene.axis.cursor.is_none();
        for (core, y) in (top..last).zip((y + 1..).step_by(high)) {
            let Sheet { label, nums, .. } = self.sheet;
            let is_picked = self.app.picked == Some(Pick::Core(core));
            let color = if is_picked { HIGH } else { TEXT };
            put(self.buf, label, y, 16, &format!("core {}", core + 1), color);
            self.one_core(y, high as u16, core);
            self.core_tiles(y, core..core + 1, 1);
            let place = match high {
                3.. => Some((nums + 1, y + 1)),
                _ if self.is_wide() => Some((nums + if mhz.is_some() { 20 } else { 9 }, y)),
                _ => None,
            };
            if high > 2 {
                self.sheet.mark(self.buf, y, "100%");
            }
            let used = |column: &Column| column.cores.get(core).map_or(0.0, |used| (*used).into());
            if let (Some((x, y)), Some((time, value, _))) = (place, self.scene.peak(used)) {
                let text = format!("highest {} at {}", percent(value), to_seconds(time));
                put(self.buf, x, y, self.sheet.end - x, &text, DIM);
            }
            if let Some(mhz) = mhz
                .as_ref()
                .and_then(|all| all.get(core))
                .filter(|_| is_now)
            {
                let text = format!("{:.1} GHz", f64::from(*mhz) / 1000.0);
                put(self.buf, nums + 9, y, 9, &text, DIM);
            }
        }
    }

    pub fn memory(&mut self, y: u16, rows: u16) -> u16 {
        let Some(memory) = self.app.model.now.memory.clone() else {
            return y;
        };
        let top = y;
        let (y, x) = self.begin(y, "MEMORY");
        let lit = self.app.lit();
        if lit.is_some() {
            self.legend_of_leads(top, x);
        } else {
            let mut words = vec![("█", ramp(0.4)), (" in use", TEXT)];
            let behind = mix(ramp(0.4), SHEET, 0.6);
            if self.scene.is_past {
                words.extend([("   █", behind), (" highest", TEXT)]);
            } else if memory.cached.is_some() {
                words.extend([
                    ("   █", behind),
                    (" cache of files, free when needed", TEXT),
                ]);
            }
            self.legend(top, x, &words);
        }
        self.heads(top);
        let area = self.sheet.rows(y, rows);
        let total = memory.total.max(1) as f64;
        if self.has_bands {
            self.sheet.mark(self.buf, y, &bytes(total));
            if rows > 2 {
                self.sheet
                    .mark(self.buf, area.bottom() - rows / 2, &bytes(total / 2.0));
            }
        }
        let leads = match lit {
            Some(_) => self.scene.leads(MEMORY, lit),
            None => vec![None; self.scene.columns.len()],
        };
        let mut bars = self.bars(MEMORY, &leads, |value| value / total);
        // The cache lies above what programs have, and is given back when they need it.
        for (bar, column) in bars.iter_mut().zip(&self.scene.columns) {
            if let (Some(bar), Some(cached)) = (bar, column.vitals.cached) {
                bar.behind = bar.behind.max(bar.all + cached / total);
            }
        }
        self.draw_bars(area, &bars, false, &|height| ramp(0.12 + height * 0.55));
        let here = self.scene.here.clone();
        let used = here.total[MEMORY];
        let mut facts = vec![Fact {
            more: self.more(
                "memory.used_percent",
                "",
                |column| column.peak[MEMORY] / total * 100.0,
                percent,
            ),
            ..fact(
                percent(used / total * 100.0),
                if self.sheet.nums_room() < 26 {
                    format!("full, {}", bytes(used))
                } else {
                    format!("full, {} of {}", bytes(used), bytes(total))
                },
            )
        }];
        if let Some(swap) = here.vitals.swap {
            let all = memory.swap_total.max(1) as f64;
            facts.push(Fact {
                more: self.more(
                    "swap.used_percent",
                    "",
                    |column| column.vitals.swap.unwrap_or(0.0) / all * 100.0,
                    percent,
                ),
                ..fact(bytes(swap), format!("swap, of {}", bytes(all)))
            });
        }
        if let Some(free) = here.vitals.free {
            facts.push(fact(bytes(free), "free for programs"));
        }
        if let Some(cached) = here.vitals.cached {
            facts.push(fact(bytes(cached), "cache of files"));
        }
        self.facts(y, rows, facts);
        y + rows
    }

    /// What one side of a graph with two sides shows: all programs, or a chosen drive or adapter.
    fn side(&self, device: Device, side: usize) -> (Field, Flow) {
        let field = match device {
            Device::Disk => [READ, WRITE][side],
            Device::Network => [DOWN, UP][side],
        };
        let chosen = self.app.chosen(device);
        let of = move |column: &Column| match chosen {
            None => [column.total[field], column.peak[field]],
            Some(at) => {
                let part = match device {
                    Device::Disk => column.drives.get(at),
                    // An adapter has what it sent first.
                    Device::Network => column.adapters.get(at),
                };
                let side = if device == Device::Disk {
                    side
                } else {
                    1 - side
                };
                part.map_or([0.0; 2], |part| [part.flow[side], part.peak[side]])
            }
        };
        (field, Box::new(of))
    }

    /// Drives or adapters: what came in stands on the line, what went out hangs from it.
    pub fn device(&mut self, device: Device, y: u16, rows: u16) -> u16 {
        let top = y;
        let (title, verbs, least) = match device {
            Device::Disk => ("DISK", ["read", "written"], 1024.0 * 1024.0),
            Device::Network => ("NETWORK", ["received", "sent"], 256.0 * 1024.0),
        };
        let (y, x) = self.begin(y, title);
        let sides = [self.side(device, 0), self.side(device, 1)];
        let highest = |of: &dyn Fn(&Column) -> [f64; 2]| {
            let place = usize::from(self.scene.is_past);
            self.scene.highest(|column| of(column)[place])
        };
        let limit = top_of(highest(&sides[0].1).max(highest(&sides[1].1)), least);
        let half = rows / 2;
        let area = self.sheet.rows(y, half * 2);
        let halves = [
            Rect {
                height: half,
                ..area
            },
            Rect {
                y: y + half,
                height: half,
                ..area
            }
            .intersection(area),
        ];
        if self.has_bands {
            let end = self.chooser(device, x + 1, top, 30);
            let text = format!("{} above, {} below", verbs[0], verbs[1]);
            self.legend(top, end, &[(&text, TEXT)]);
            if device == Device::Network {
                let end = self.sheet.lane.max(end + 2) + width(&text);
                self.virtuals(end + 3, top);
            }
            self.sheet.mark(self.buf, y, &format!("{}/s", bytes(limit)));
            if half > 1 {
                self.sheet.mark(self.buf, y + half, "0");
                self.sheet
                    .mark(self.buf, area.bottom() - 1, &format!("{}/s", bytes(limit)));
            }
        } else if rows > 1 {
            self.chooser(device, self.sheet.label, y + 1, self.sheet.label_room());
        }
        let is_all = self.app.chosen(device).is_none();
        let mut above = Vec::new();
        for (n, (field, of)) in sides.iter().enumerate() {
            let leads = if is_all {
                self.scene.leads(*field, self.app.lit())
            } else {
                vec![None; self.scene.columns.len()]
            };
            let bars = self.scene.columns.iter().zip(&leads).map(|(column, lead)| {
                let [flow, peak] = of(column).map(|value| root(value / limit));
                column.is_there.then_some(Bar {
                    own: lead.map_or(0.0, |lead| lead.part * flow),
                    who: lead.map(|lead| lead.id),
                    all: flow,
                    behind: if self.scene.is_past { peak } else { 0.0 },
                })
            });
            let bars: Vec<Option<Bar>> = bars.collect();
            let color = [INTO, OUT][n];
            self.draw_bars(halves[n], &bars, n == 1, &|height| {
                mix(color, SHEET, 0.42 - height * 0.42)
            });
            self.name_bars(halves[n], &bars, &above, n == 1);
            above = bars;
        }
        let here = self.scene.here.clone();
        let flows = [sides[0].1(&here)[0], sides[1].1(&here)[0]];
        self.flows(device, top, y, flows, verbs);
        if self.has_bands {
            match device {
                Device::Disk => self.drives(y, half * 2),
                Device::Network => self.adapters(y, half * 2),
            }
        }
        y + half * 2
    }

    /// The two numbers of now, in the band or beside a low graph.
    fn flows(&mut self, device: Device, top: u16, y: u16, flows: [f64; 2], verbs: [&str; 2]) {
        let Sheet { nums, end, .. } = self.sheet;
        let colors = [mix(INTO, HIGH, 0.35), mix(OUT, HIGH, 0.35)];
        if self.has_bands {
            let step = if self.is_wide() { 20 } else { 16 };
            for n in 0..2 {
                let x = nums + step * n as u16;
                let value = if self.is_wide() {
                    per_second(flows[n])
                } else {
                    bytes(flows[n])
                };
                let next = bold(self.buf, x, top, 8, &value, colors[n]) + 1;
                put(
                    self.buf,
                    next,
                    top,
                    end.saturating_sub(next),
                    verbs[n],
                    TEXT,
                );
            }
            return;
        }
        for (n, y) in (0..2).zip([y, y + 1]) {
            right_bold(self.buf, nums + 5, y, &bytes(flows[n]), colors[n]);
            put(self.buf, nums + 6, y, 8, verbs[n], DIM);
        }
        if device == Device::Disk {
            // The one with the least room left, or the chosen one.
            let here = &self.scene.here;
            let full = |at: usize| here.drives.get(at).and_then(|drive| drive.full);
            let fullest = (0..here.drives.len())
                .filter_map(|at| Some((at, full(at)?)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            let shown = match self.app.chosen(Device::Disk) {
                Some(at) => full(at).map(|full| (at, full)),
                None => fullest,
            };
            if let Some((at, full)) = shown {
                let color = if full >= 0.8 { fullness(full) } else { TEXT };
                let name = fit(&self.app.model.drives[at], end.saturating_sub(nums + 11));
                right(self.buf, end, y, &name, DIM);
                let text = format!("{:.0}%", full * 100.0);
                right(self.buf, end, y + 1, &text, color);
            }
        }
    }

    /// The name of what the graph shows, with arrows to the next one. Returns where it ends.
    fn chooser(&mut self, device: Device, x: u16, y: u16, room: u16) -> u16 {
        let key = match device {
            Device::Disk => 'd',
            Device::Network => 'n',
        };
        let name = self.app.chosen_name(device);
        // A narrow place has no room for `all adapters`.
        let name = match self.app.chosen(device) {
            None if width(name) + 4 > room => "all",
            _ => name,
        };
        let text = fit(name, room.saturating_sub(4)).into_owned();
        let spot = button(self.buf, x, y, &format!("‹ {text} ›"), false);
        if spot.width < 4 {
            return x;
        }
        let half = spot.width / 2;
        self.app.hit(
            Rect {
                width: half,
                ..spot
            },
            Hit::Turn(device, -1),
        );
        let right = Rect::new(x + half, y, spot.width - half, 1);
        self.app.hit(right, Hit::Turn(device, 1));
        if self.has_bands {
            return bold(self.buf, spot.right() + 1, y, 1, &key.to_string(), KEY);
        }
        spot.right()
    }

    /// How full each drive is. A click shows one alone.
    fn drives(&mut self, y: u16, rows: u16) {
        let here = self.scene.here.clone();
        let full = |at: usize| here.drives.get(at).and_then(|drive| drive.full);
        let known: Vec<usize> = (0..self.app.model.drives.len())
            .filter(|at| full(*at).is_some())
            .collect();
        let chosen = self.app.chosen(Device::Disk);
        let room = self.sheet.nums_room();
        let mut places = usize::from(rows) * usize::from(room / 11).max(1);
        // The chosen one says more about itself in the first row.
        let mut y = y;
        let mut rows = rows;
        if let Some(at) = chosen.filter(|_| rows > 2) {
            let now = self.app.model.now.disks.iter();
            let disk = now
                .clone()
                .find(|disk| disk.mount == self.app.model.drives[at]);
            if let Some(disk) = disk {
                let free = bytes(disk.total.saturating_sub(disk.used) as f64);
                let busy = disk
                    .busy
                    .filter(|_| self.scene.axis.cursor.is_none() && !self.scene.is_past);
                let busy = busy.map_or(String::new(), |busy| format!(", {busy:.0}% at work"));
                let text = format!("{free} free of {}{busy}", bytes(disk.total as f64));
                put(self.buf, self.sheet.nums, y, room, &text, TEXT);
                (y, rows) = (y + 1, rows - 1);
                places -= usize::from(room / 11);
            }
        }
        let mut shown = known.clone();
        if shown.len() > places {
            // The fullest ones are those that one has to know about.
            shown.sort_by(|a, b| full(*b).unwrap_or(0.0).total_cmp(&full(*a).unwrap_or(0.0)));
            shown.truncate(places.saturating_sub(1));
            shown.sort_unstable();
        }
        let count = shown.len() + usize::from(shown.len() < known.len());
        let columns = (count as u16).div_ceil(rows.max(1)).max(1);
        let cell = room / columns;
        for (n, at) in shown.iter().enumerate() {
            let spot = Rect::new(
                self.sheet.nums + (n as u16 / rows) * cell,
                y + n as u16 % rows,
                cell.saturating_sub(2),
                1,
            );
            let Some(full) = full(*at) else { continue };
            let is_chosen = chosen == Some(*at);
            if is_chosen {
                ground(self.buf, spot, LIT);
            }
            let ink = if is_chosen { HIGH } else { TEXT };
            let value = format!("{:.0}%", full * 100.0);
            let color = if full >= 0.8 { fullness(full) } else { ink };
            right_bold(self.buf, spot.right(), spot.y, &value, color);
            let has_bar = spot.width >= 18;
            let name_room = if has_bar {
                spot.width / 2 - 2
            } else {
                spot.width.saturating_sub(4)
            };
            let name = short_mount(&self.app.model.drives[*at], name_room);
            put(self.buf, spot.x, spot.y, name_room, &name, ink);
            if has_bar {
                let x = spot.x + name_room + 1;
                let long = spot.right().saturating_sub(x + 5);
                bar(self.buf, x, spot.y, long, full, fullness(full));
            }
            self.app.hit(spot, Hit::Choose(Device::Disk, *at));
        }
        if shown.len() < known.len() {
            let n = shown.len() as u16;
            let (x, y) = (self.sheet.nums + (n / rows) * cell, y + n % rows);
            let text = format!("+{} more", known.len() - shown.len());
            put(self.buf, x, y, cell, &text, DIM);
            self.app
                .hit(Rect::new(x, y, cell, 1), Hit::Turn(Device::Disk, 1));
        }
    }

    /// Shows or hides the adapters that are only made of software.
    fn virtuals(&mut self, x: u16, y: u16) {
        let count = self.app.model.adapters.iter().filter(|one| !one.1).count();
        if count == 0 {
            return;
        }
        let text = if self.app.has_virtuals {
            "hide virtual ones".into()
        } else {
            format!("{count} virtual ones")
        };
        let next = hint(self.buf, x, y, self.sheet.lane_right(), "v", &text);
        self.app
            .hit(Rect::new(x, y, next - x, 1), Hit::Key(KeyCode::Char('v')));
    }

    fn adapters(&mut self, y: u16, rows: u16) {
        let mut shown = self.app.adapters();
        let chosen = self.app.chosen(Device::Network);
        let room = self.sheet.nums_room();
        let columns = (shown.len() as u16)
            .div_ceil(rows.max(1))
            .clamp(1, (room / 28).max(1));
        let cell = room / columns;
        let here = self.scene.here.clone();
        let flow = |at: usize| here.adapters.get(at).map_or([0.0; 2], |one| one.flow);
        if shown.len() > usize::from(rows * columns) {
            // The chosen one is there in any case, and then those with the most traffic.
            let weight = |at: &usize| {
                let sum = flow(*at)[0] + flow(*at)[1];
                if chosen == Some(*at) { f64::MAX } else { sum }
            };
            shown.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
            shown.truncate(usize::from(rows * columns));
            shown.sort_unstable();
        }
        for (n, at) in (0..).zip(shown) {
            let x = self.sheet.nums + (n / rows) * cell;
            let spot = Rect::new(x, y + n % rows, cell.saturating_sub(2), 1);
            let is_chosen = chosen == Some(at);
            if is_chosen {
                ground(self.buf, spot, LIT);
            }
            let ink = if is_chosen { HIGH } else { TEXT };
            let long = spot.width.saturating_sub(20);
            let name = &self.app.model.adapters[at].0;
            put(self.buf, spot.x, spot.y, long, name, ink);
            let end = spot.right();
            for (end, value, word) in [(end - 10, flow(at)[1], "in"), (end, flow(at)[0], "out")] {
                right(self.buf, end, spot.y, word, DIM);
                let end = end - width(word) - 1;
                right(self.buf, end, spot.y, &bytes(value), ink);
            }
            self.app.hit(spot, Hit::Choose(Device::Network, at));
        }
    }

    /// The graphics cards, each with a graph of its own. The busiest ones when there are too many.
    pub fn cards(&mut self, y: u16, most: u16) -> u16 {
        let cards = self.app.model.now.gpus.clone();
        if cards.is_empty() || most == 0 {
            return y;
        }
        let of = |at: usize| {
            self.scene
                .highest(|column| column.cards.get(at).map_or(0.0, |one| one[0]))
        };
        let mut shown: Vec<usize> = (0..cards.len()).collect();
        if shown.len() > usize::from(most) {
            shown.sort_by(|a, b| of(*b).total_cmp(&of(*a)));
            shown.truncate(most.into());
            shown.sort_unstable();
        }
        let y = if self.has_bands {
            let x = self.sheet.band(self.buf, y, "GRAPHICS");
            let text = if shown.len() < cards.len() {
                format!("how busy, the {} busiest of {}", shown.len(), cards.len())
            } else {
                "how busy each card is".into()
            };
            self.legend(y, x, &[(&text, TEXT)]);
            let place = self.sheet.nums + 6;
            put(
                self.buf,
                place,
                y,
                self.sheet.end - place,
                "memory of the card",
                TEXT,
            );
            y + 1
        } else {
            y
        };
        let here = self.scene.here.clone();
        for (at, y) in shown.iter().zip(y..) {
            let card = &cards[*at];
            let Sheet {
                label, nums, end, ..
            } = self.sheet;
            let room = self.sheet.label_room();
            let name = card
                .name
                .trim_start_matches("NVIDIA ")
                .trim_start_matches("AMD ");
            let name = name
                .trim_start_matches("GeForce ")
                .trim_start_matches("Radeon ");
            put(self.buf, label, y, room, name, TEXT);
            for (x, column) in (self.sheet.lane..).zip(&self.scene.columns) {
                if let Some(one) = column.cards.get(*at).filter(|_| column.is_there) {
                    let used = one[0] / 100.0;
                    let eighths = (root(used) * 8.0).round().max(1.0) as usize;
                    split(self.buf, x, y, eighths, ramp(used), SHEET);
                }
            }
            if card.asleep {
                put(self.buf, nums + 6, y, 12, "asleep", DIM);
                continue;
            }
            let Some([used, memory]) = here.cards.get(*at).copied() else {
                continue;
            };
            right_bold(self.buf, nums + 5, y, &percent(used), HIGH);
            let mut x = nums + 6;
            if let Some(total) = card.memory_total {
                let total = total as f64;
                if self.is_wide() {
                    bar(self.buf, x, y, 10, memory / 100.0, INTO);
                    x += 11;
                }
                let text = format!("{} of {}", bytes(total * memory / 100.0), bytes(total));
                x = put(self.buf, x, y, end - x, &text, TEXT) + 2;
            }
            let is_now = self.scene.axis.cursor.is_none() && !self.scene.is_past;
            if is_now {
                let watts = card
                    .watts
                    .map_or(String::new(), |watts| format!("{watts:.0}W"));
                let heat = card
                    .celsius
                    .map_or(String::new(), |heat| format!("{heat:.0}°"));
                right(self.buf, end, y, &watts, TEXT);
                if self.is_wide() {
                    right(self.buf, end - 7, y, &heat, TEXT);
                } else if x + 4 < end - 5 {
                    right(self.buf, end - 5, y, &heat, TEXT);
                }
            }
        }
        y + shown.len() as u16
    }
}

/// The last part of a path says which drive it is, where the first ones are often all the same.
fn short_mount(mount: &str, room: u16) -> String {
    match mount.rsplit_once('/') {
        Some((before, last)) if width(mount) > room && !before.is_empty() => format!("…/{last}"),
        _ => mount.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drives_in_one_folder_keep_apart() {
        assert_eq!(short_mount("/data/1", 5), "…/1");
        assert_eq!(short_mount("/data/1", 7), "/data/1");
        assert_eq!(short_mount("/backup", 5), "/backup");
    }

    #[test]
    fn scales_end_above_the_highest_value() {
        assert_eq!(top_of(0.0, 1.0), 1.0);
        assert_eq!(top_of(4.0, 1.0), 4.0);
        assert_eq!(top_of(4.1, 1.0), 16.0);
    }
}
