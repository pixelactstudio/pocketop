//! Lists of programs, on every page the same: each row begins with a block in the color of its work, as if
//! the map had been put in a line. After it come its last minutes and its numbers.

use kit::rows::Sort;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph;
use crate::model::{CPU, DOWN, Field, Gid, MEMORY, READ, Trace, UP, Use, WRITE, Who};
use crate::paint::*;
use crate::records::Scene;
use crate::words::{bytes, percent, width};

/// Where the graphs of a row come from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Live(Who),
    /// A branch of the tree that is folded, with all processes in it.
    Several(Vec<u32>),
    Past(Gid),
    None,
}

pub struct Line {
    pub pick: Option<Pick>,
    pub name: String,
    /// Beside the name when there is room, such as how many processes it has.
    pub note: String,
    /// In a second row, when rows are three high.
    pub below: String,
    /// How deep it is inside of others, and the lines that show it.
    pub depth: u16,
    pub branch: String,
    /// Nothing when there is nothing to fold. True when it is folded.
    pub fold: Option<bool>,
    /// The heading of the rows below it.
    pub is_title: bool,
    /// Its share of the processor, for the color.
    pub work: f64,
    /// Processor, memory, disk and network.
    pub numbers: [String; 4],
    pub source: Source,
    /// Its color in the graphs of the past.
    pub hue: Option<Rgb>,
    /// The other columns.
    pub cells: Vec<String>,
    /// Words in the place of the graphs, for what does not run. With a ground when it is trouble.
    pub says: Option<(String, Option<Rgb>)>,
}

impl Line {
    pub fn new(pick: Option<Pick>, name: &str) -> Self {
        Self {
            pick,
            name: name.into(),
            note: String::new(),
            below: String::new(),
            depth: 0,
            branch: String::new(),
            fold: None,
            is_title: false,
            work: 0.0,
            numbers: Default::default(),
            source: Source::None,
            hue: None,
            cells: Vec::new(),
            says: None,
        }
    }

    pub fn title(pick: Pick, name: &str, note: String, is_folded: bool) -> Self {
        Self {
            note,
            fold: Some(is_folded),
            is_title: true,
            ..Self::new(Some(pick), name)
        }
    }

    fn is_low(&self) -> bool {
        self.is_title || matches!(self.says, Some((_, None)))
    }

    /// The numbers of something that runs now.
    pub fn using(mut self, used: &Use) -> Self {
        let few = |amount: f64| {
            if amount < 1024.0 {
                "·".into()
            } else {
                bytes(amount)
            }
        };
        self.work = used[CPU];
        self.numbers = [
            if used[CPU] < 0.05 {
                "·".into()
            } else {
                percent(used[CPU])
            },
            bytes(used[MEMORY]),
            few(used[READ] + used[WRITE]),
            few(used[DOWN] + used[UP]),
        ];
        self
    }
}

/// One of the other columns. The last one takes all that is left.
pub struct Head {
    pub text: &'static str,
    pub width: u16,
    pub is_right: bool,
}

/// The columns, as they fit into the page.
pub struct Table<'a> {
    area: Rect,
    names: u16,
    cpu: u16,
    lane: u16,
    memory: u16,
    disk: u16,
    network: u16,
    others: u16,
    heads: &'a [Head],
    scene: Option<&'a Scene>,
    /// The end of the scale of all graphs of memory.
    top: f64,
}

const NUMBER: u16 = 6;
/// Cells of the smallest graph, and of the largest one.
const LANE: (u16, u16) = (12, 64);

impl<'a> Table<'a> {
    pub fn new(area: Rect, lines: &[Line], heads: &'a [Head], scene: Option<&'a Scene>) -> Self {
        let wish = lines.iter().map(|line| {
            let note = if line.note.is_empty() {
                0
            } else {
                width(&line.note) + 1
            };
            line.depth * 2 + width(&line.branch) + width(&line.name) + note + 5
        });
        let names = wish
            .max()
            .unwrap_or(0)
            .clamp(20, (area.width / 4).clamp(22, 44));
        let numbers = names + 1 + (NUMBER + 1) * 4 + 2;
        let left = area.width.saturating_sub(numbers + 2);
        // The other columns come when the graphs have enough, the first of them first.
        let mut shown = heads;
        let cells = |heads: &[Head]| heads.iter().map(|head| head.width.max(24) + 1).sum::<u16>();
        while cells(shown) + LANE.0 * 2 + 8 > left && !shown.is_empty() {
            shown = &shown[..shown.len() - 1];
        }
        let has_text = shown.last().is_some_and(|head| head.width == 0);
        let other = shown.iter().map(|head| head.width + 1).sum::<u16>();
        let text = if has_text { (left / 3).max(24) } else { 0 };
        let lane = (left.saturating_sub(other + text) / 2).clamp(1, LANE.1);
        let cpu = area.x + 1 + names + 1;
        let memory = cpu + NUMBER + lane + 2;
        let disk = memory + NUMBER + lane + 2;
        let network = disk + NUMBER + 1;
        Self {
            area,
            names,
            cpu,
            lane,
            memory,
            disk,
            network,
            others: network + NUMBER + 2,
            heads: shown,
            scene,
            top: 1.0,
        }
    }

    /// The titles. A click on one sorts by it.
    pub fn head(&self, app: &mut App, buf: &mut Buffer, y: u16, title: &str) {
        fill(
            buf,
            Rect {
                y,
                height: 1,
                ..self.area
            },
            HEAD,
        );
        let sort = app.rows.sort;
        let mut say = |x: u16, room: u16, is_right: bool, text: &str, by: Sort| {
            let is_on = sort == by;
            let text = if is_on {
                format!("▼ {text}")
            } else {
                text.into()
            };
            let color = if is_on { HIGH } else { DIM };
            if is_right {
                right_bold(buf, x + room, y, &text, color);
            } else {
                bold(buf, x, y, room, &text, color);
            }
            app.hit(Rect::new(x, y, room, 1), Hit::Sort(by));
        };
        let x = self.area.x + 1;
        say(x, self.names, false, title, Sort::Name);
        say(self.cpu, NUMBER, true, "cpu", Sort::Cpu);
        say(self.memory, NUMBER, true, "mem", Sort::Memory);
        say(self.disk, NUMBER, true, "disk", Sort::Disk);
        say(self.network, NUMBER, true, "net", Sort::Network);
        let time = if self.scene.is_some() {
            "in this time"
        } else {
            "last 4 minutes"
        };
        let short = if self.scene.is_some() { "" } else { "4 min" };
        let time = if self.lane >= 16 { time } else { short };
        put(buf, self.cpu + NUMBER + 1, y, self.lane, time, DIM);
        let scale = format!("up to {}", bytes(self.top));
        put(buf, self.memory + NUMBER + 1, y, self.lane, &scale, DIM);
        let mut x = self.others;
        for head in self.heads {
            let wide = self.wide(head, x);
            if head.is_right {
                right(buf, x + wide, y, head.text, DIM);
            } else {
                put(buf, x, y, wide, head.text, DIM);
            }
            x += wide + 1;
        }
    }

    fn wide(&self, head: &Head, x: u16) -> u16 {
        if head.width > 0 {
            head.width
        } else {
            self.area.right().saturating_sub(x + 1)
        }
    }

    fn trace(&self, app: &App, source: &Source, field: Field) -> Option<Trace> {
        match (source, self.scene) {
            (Source::Live(who), _) => Some(app.model.trace_of(*who, self.lane, field)),
            (Source::Several(pids), _) => Some(app.model.trace(self.lane, |column| {
                let sum = || pids.iter().map(|pid| column.process(*pid)[field]).sum();
                column.is_known.then(sum)
            })),
            (Source::Past(id), Some(scene)) => Some(scene.trace_of(*id, self.lane, field)),
            _ => None,
        }
    }

    /// The rows with their titles above them. They are at most `most` rows high. Returns where the last
    /// one ends.
    pub fn draw(
        &mut self,
        app: &mut App,
        buf: &mut Buffer,
        title: &str,
        lines: &[Line],
        most: u16,
    ) -> u16 {
        let order: Vec<Pick> = lines.iter().filter_map(|line| line.pick.clone()).collect();
        let room = self.area.height.saturating_sub(1);
        // Titles, and what does not run, need no more than one row.
        let low = lines.iter().filter(|line| line.is_low()).count();
        let low = low.min(usize::from(room)) as u16;
        let others = lines.len() as u16 - low;
        let high = height(others.into(), room - low, most);
        // What is left over goes to the first ones, which are the largest.
        let mut left = (room - low).saturating_sub(others * high);
        // Rows are only higher than one when all of them fit.
        app.scroll(order, if high > 1 { lines.len() } else { room.into() });
        // Rows without a pick are not in the order, but no list has them in between.
        let shown = &lines[app.top.min(lines.len())..];
        let shown = &shown[..shown.len().min(room.into())];
        let traces: Vec<_> = shown
            .iter()
            .map(|line| {
                let of = |field| self.trace(app, &line.source, field);
                (of(CPU), of(MEMORY))
            })
            .collect();
        let memory = traces.iter().filter_map(|one| one.1.as_ref());
        self.top = memory.map(graph::highest).fold(1024.0 * 1024.0, f64::max);
        self.head(app, buf, self.area.y, title);
        let mut y = self.area.y + 1;
        for (line, (cpu, memory)) in shown.iter().zip(traces) {
            let more = u16::from(left > 0 && high < most && !line.is_low());
            left -= more;
            let own = if line.is_low() { 1 } else { high + more };
            let rows = own.min(self.area.bottom().saturating_sub(y));
            if rows == 0 {
                break;
            }
            let row = Rect {
                y,
                height: rows,
                ..self.area
            };
            self.row(app, buf, row, line);
            let lane = |x: u16| Rect::new(x + NUMBER + 1, y, self.lane, rows);
            if let Some(trace) = cpu {
                let ranks = trace.iter().map(|value| value.map(rank)).collect();
                let color = |rank: f64, _: f64| work_at(rank);
                graph::bars(buf, lane(self.cpu), &ranks, 1.0, color);
            }
            if let Some(trace) = memory {
                graph::bars(buf, lane(self.memory), &trace, self.top, |_, _| AMOUNT);
            }
            y += rows;
        }
        y
    }

    fn row(&self, app: &mut App, buf: &mut Buffer, row: Rect, line: &Line) {
        let is_picked = line.pick.is_some() && app.picked == line.pick;
        let (y, x) = (row.y, row.x + 1);
        fill(buf, row, if is_picked { PICKED } else { LAND });
        if let Some(pick) = &line.pick {
            app.hit(row, Hit::Pick(pick.clone()));
        }
        if line.is_title {
            fill(buf, row, if is_picked { PICKED } else { EMPTY });
            let arrow = if line.fold == Some(true) {
                "▸"
            } else {
                "▾"
            };
            put(buf, x, y, 1, arrow, KEY);
            let next = bold(buf, x + 2, y, row.width - 3, &line.name, HIGH);
            put(buf, next + 2, y, 40, &line.note, DIM);
            self.fold(app, Rect { width: 4, ..row }, line);
            return;
        }
        // Lines of the tree stand on the ground, and the block begins after them.
        let branch = width(&line.branch).min(self.names / 2);
        put(buf, x, y, branch, &line.branch, BUTTON);
        let inset = branch.max((line.depth * 2).min(self.names / 2));
        let color = work(line.work);
        let mut spot = Spot::of(Rect::new(x + inset, y, self.names - inset, row.height));
        if row.height > 1 {
            // A street between the blocks.
            spot.bottom -= 1;
        }
        block(buf, spot, color);
        let ink = on(color);
        let mut at = spot.left + 1;
        if let Some(is_folded) = line.fold {
            put(buf, at, y, 1, if is_folded { "▸" } else { "▾" }, ink);
            self.fold(app, Rect::new(at - 1, y, 3, 1), line);
        }
        at += 2;
        if let Some(hue) = line.hue {
            fill(buf, Rect::new(at, y, 1, 1), hue);
            at += 2;
        }
        let end = spot.right - 1;
        let note = width(&line.note);
        let next = bold(buf, at, y, end.saturating_sub(at), &line.name, ink);
        if note > 0 && next + note < end {
            put(buf, next + 1, y, note, &line.note, ink);
        }
        if spot.inside().height > 1 {
            put(buf, at, y + 1, end.saturating_sub(at), &line.below, ink);
        }
        for (x, text) in [self.cpu, self.memory, self.disk, self.network]
            .into_iter()
            .zip(&line.numbers)
        {
            let color = if text == "·" { DIM } else { HIGH };
            right(buf, x + NUMBER, y, text, color);
        }
        if let Some((words, ground)) = &line.says {
            // It has no graphs, so the words have their place.
            let has_others = !line.cells.is_empty() && !self.heads.is_empty();
            let end = if has_others { self.others } else { row.right() };
            let room = end.saturating_sub(self.cpu + 1);
            let color = ground.map_or(DIM, on);
            if let Some(ground) = ground {
                fill(
                    buf,
                    Rect::new(self.cpu, y, (width(words) + 2).min(room), 1),
                    *ground,
                );
                bold(buf, self.cpu + 1, y, room.saturating_sub(2), words, color);
            } else {
                put(buf, self.cpu + 1, y, room.saturating_sub(1), words, color);
            }
        }
        let mut x = self.others;
        for (head, text) in self.heads.iter().zip(&line.cells) {
            let wide = self.wide(head, x);
            let color = if head.width == 0 { DIM } else { TEXT };
            if head.is_right {
                right(buf, x + wide, y, text, color);
            } else {
                put(buf, x, y, wide, text, color);
            }
            x += wide + 1;
        }
    }

    fn fold(&self, app: &mut App, spot: Rect, line: &Line) {
        if let Some(pick) = &line.pick {
            app.hit(spot, Hit::Fold(pick.clone()));
        }
    }
}

/// How high a value stands when the scale of the colors is the scale of a graph. So a quiet program has a
/// shape too, and all rows can be compared.
fn rank(value: f64) -> f64 {
    let at = step(value);
    let from = if at == 0 { 0.0 } else { STEPS[at - 1] };
    let to = STEPS.get(at).copied().unwrap_or(100.0);
    let part = ((value - from) / (to - from)).clamp(0.0, 1.0);
    (at as f64 + part) / WORK.len() as f64
}

fn work_at(rank: f64) -> Rgb {
    let at = (rank * WORK.len() as f64) as usize;
    WORK[at.min(WORK.len() - 1)]
}

/// How high the rows of a list can be, so that a short one fills its page.
pub fn height(lines: usize, room: u16, most: u16) -> u16 {
    (room / (lines.max(1) as u16)).clamp(1, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_heights_have_the_same_scale() {
        for value in [0.0, 0.05, 0.1, 0.7, 2.0, 9.0, 24.0, 60.0, 99.0] {
            assert_eq!(work_at(rank(value)), work(value), "{value}");
        }
        assert!(rank(0.5) < rank(0.6) && rank(100.0) <= 1.0 && rank(300.0) <= 1.0);
    }

    #[test]
    fn all_columns_have_a_place_in_every_window() {
        let lines = [Line::new(
            None,
            "a long name of a program that nobody can cut",
        )];
        const HEADS: [Head; 2] = [
            Head {
                text: "pid",
                width: 7,
                is_right: true,
            },
            Head {
                text: "command",
                width: 0,
                is_right: false,
            },
        ];
        for wide in crate::shell::LEAST.0..=300 {
            let table = Table::new(Rect::new(0, 0, wide, 20), &lines, &HEADS, None);
            assert!(table.network + NUMBER <= wide, "{wide}");
            assert!(
                table.lane >= if wide < 80 { 8 } else { 12 },
                "{wide}: {}",
                table.lane
            );
            assert!(wide < 200 || table.heads.len() == 2, "{wide}");
        }
    }
}
