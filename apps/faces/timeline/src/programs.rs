//! Programs as rows of the sheet, right below the graphs of the machine: the processor stands on the line
//! of each one, and its memory hangs from it.

use kit::Process;
use kit::rows::{Key, Load, Row, Rows, Sort, View};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{GRAPHS, Graphs, Hit, Pick};
use crate::model::{CPU, Column, DOWN, Gid, MEMORY, READ, UP, Use, WRITE, add};
use crate::paint::*;
use crate::parts::{Canvas, root};
use crate::records::Ran;
use crate::scene::Scene;
use crate::sheet::Sheet;
use crate::words::{self, bytes, count, percent, width, worked};

/// One program, or one process.
pub struct Line {
    pub row: Row,
    pub id: Option<Gid>,
    /// What it uses at the moment that the page is about.
    pub used: Use,
    /// Its numbers are sums of a longer time.
    pub is_sum: bool,
    pub has_ended: bool,
}

/// What a line does in one column.
fn used_in(line: &Line, column: &Column) -> Use {
    match (&line.row.key, line.id) {
        (Key::Group(_), Some(id)) => column.group(id),
        _ => {
            let mut sum = Use::default();
            for pid in &line.row.pids {
                add(&mut sum, &column.process(*pid), 1.0);
            }
            sum
        }
    }
}

fn load_of(used: &Use) -> Load {
    Load {
        cpu: used[CPU],
        memory: used[MEMORY],
        disk: used[READ] + used[WRITE],
        network: used[DOWN] + used[UP],
    }
}

impl Canvas<'_> {
    /// All processes, as the person wants to see them. Without a cursor, the order is that of the whole
    /// time in sight, so that nothing jumps.
    pub fn processes(&self, rows: &Rows) -> Vec<Line> {
        let model = &self.app.model;
        let mut all: Vec<Process> = model.now.processes.clone();
        all.extend(model.ended());
        let is_moment = self.scene.axis.cursor.is_some();
        let load = |process: &Process| {
            let used = if is_moment {
                self.scene.here.process(process.pid)
            } else {
                model.long_of(process.pid)
            };
            load_of(&used)
        };
        let rows = rows.list(&all, load);
        rows.into_iter()
            .map(|row| {
                let mut line = Line {
                    id: model.id(&row.group),
                    used: Use::default(),
                    is_sum: false,
                    has_ended: row.pids.iter().all(|pid| model.process(*pid).is_none()),
                    row,
                };
                line.used = used_in(&line, &self.scene.here);
                line
            })
            .collect()
    }

    /// The groups, closed until the person opens one.
    pub fn groups(&self) -> Vec<Line> {
        let mut rows = Rows::default();
        rows.sort = self.app.rows.sort;
        let mut lines = self.processes(&rows);
        lines.retain_mut(|line| {
            let is_open = self.app.opened.contains(&line.row.group);
            if let Some(is_folded) = &mut line.row.fold {
                *is_folded = !is_open;
            }
            line.row.depth == 0 || is_open
        });
        lines
    }

    /// What ran in a time of the archive.
    pub fn ran(&self, ran: &[Ran]) -> Vec<Line> {
        let model = &self.app.model;
        let is_sum = self.scene.axis.cursor.is_none();
        let mut lines: Vec<Line> = ran
            .iter()
            .map(|one| {
                let name = model.groups[one.id].name.to_string();
                Line {
                    row: Row {
                        key: Key::Group(name.clone()),
                        group: name.clone(),
                        name,
                        branch: String::new(),
                        depth: 0,
                        fold: None,
                        pids: Vec::new(),
                        load: load_of(&one.used),
                        fits: true,
                    },
                    id: Some(one.id),
                    used: one.used,
                    is_sum,
                    has_ended: false,
                }
            })
            .collect();
        let by = |line: &Line| match self.app.rows.sort {
            Sort::Memory => line.row.load.memory,
            Sort::Disk => line.row.load.disk,
            Sort::Network => line.row.load.network,
            _ => line.row.load.cpu,
        };
        if self.app.rows.sort == Sort::Name {
            lines.sort_by_cached_key(|line| line.row.name.to_lowercase());
        } else {
            lines.sort_by(|a, b| by(b).total_cmp(&by(a)));
        }
        lines
    }

    /// What the graphs of programs show in a place of this height.
    fn graphs(&self, rows: u16, lines: usize) -> Graphs {
        let is_low = rows < 11 && usize::from(rows) < lines * 2;
        let fitting = if is_low || self.sheet.nums_room() < 28 {
            Graphs::Cpu
        } else {
            Graphs::Both
        };
        self.app.graphs.unwrap_or(fitting)
    }

    /// The table of programs with its title, from this row to the end of the page.
    pub fn programs(&mut self, y: u16, end: u16, title: &str, lines: &[Line], has_rest: bool) {
        let rows = end.saturating_sub(y + 1);
        if rows == 0 {
            return;
        }
        let graphs = self.graphs(rows, lines.len());
        let height = if graphs == Graphs::Both { 2 } else { 1 };
        let rest = u16::from(has_rest && lines.len() > usize::from(rows / height));
        let fits = usize::from((rows - rest) / height);
        let order = lines.iter().map(|line| Pick::Row(line.row.key.clone()));
        self.app.scroll(order.collect(), fits);
        self.app.shown = lines.iter().map(|line| line.row.clone()).collect();
        let top = self.app.top;
        let last = (top + fits).min(lines.len());
        self.head_of_programs(y, title, graphs, (top, last, lines.len()));
        let scales = scales(&self.scene);
        for (line, y) in lines[top..last]
            .iter()
            .zip((y + 1..).step_by(height.into()))
        {
            self.line(y, line, graphs, scales);
        }
        if lines.is_empty() {
            let text = if self.app.rows.filter.is_empty() {
                let missing = &self.app.past.missing;
                missing.or(
                    kit::Topic::Usage,
                    "Nothing is known about programs at this time.",
                )
            } else {
                "No process has this name. Esc shows all of them again.".into()
            };
            put(
                self.buf,
                self.sheet.label,
                y + 2,
                self.sheet.end,
                &text,
                TEXT,
            );
        }
        if rest > 0 && last < lines.len() {
            self.rest(end - 1, &lines[last..]);
        }
    }

    fn head_of_programs(
        &mut self,
        y: u16,
        title: &str,
        graphs: Graphs,
        (top, last, all): (usize, usize, usize),
    ) {
        let x = self.sheet.band(self.buf, y, title);
        let Sheet {
            lane, nums, end, ..
        } = self.sheet;
        if last - top < all && last > top {
            let range = format!("{}–{last} of {all}", top + 1);
            let room = lane.saturating_sub(x + 2);
            if width(&range) <= room {
                put(self.buf, x + 1, y, room, &range, DIM);
            }
        }
        let mut x = lane.max(x + 2);
        for (one, name) in GRAPHS {
            let spot = button(self.buf, x, y, name, one == graphs);
            self.app.hit(spot, Hit::Graphs(one));
            x = spot.right() + 1;
        }
        bold(self.buf, x, y, 1, "m", KEY);
        let words = match graphs {
            Graphs::Both => "cpu stands, memory hangs",
            _ => "a click on the sheet is a moment",
        };
        let long = width(words);
        if x + 4 + long < self.sheet.lane_right() {
            put(self.buf, x + 3, y, long, words, DIM);
        }
        let sort = self.app.rows.sort;
        if graphs == Graphs::Both {
            let words = match sort {
                Sort::Cpu => "most cpu first",
                Sort::Memory => "most memory first",
                Sort::Disk => "most disk first",
                Sort::Network => "most network first",
                Sort::Name => "by name",
            };
            hint(self.buf, nums, y, end, "s", words);
            let spot = Rect::new(nums, y, width(words) + 2, 1);
            self.app.hit(spot, Hit::Key(KeyCode::Char('s')));
            return;
        }
        for (sort_of, name, right_end, long) in self.columns() {
            let is_on = sort == sort_of;
            let color = if is_on { HIGH } else { DIM };
            if is_on {
                right_bold(self.buf, right_end, y, name, color);
            } else {
                right(self.buf, right_end, y, name, color);
            }
            let spot = Rect::new(right_end.saturating_sub(long), y, long, 1);
            self.app.hit(spot, Hit::Sort(sort_of));
        }
    }

    /// The four numbers of a row that has only one line: what they are, where they end, and their width.
    fn columns(&self) -> [(Sort, &'static str, u16, u16); 4] {
        let nums = self.sheet.nums;
        let (names, long) = match self.sheet.nums_room() {
            0..28 => (["cpu", "mem", "disk", "net"], [5, 5, 6, 5]),
            28..40 => (["cpu", "memory", "disk/s", "net/s"], [5, 8, 8, 8]),
            _ => (["cpu", "memory", "disk/s", "network/s"], [6, 9, 9, 11]),
        };
        let mut end = nums;
        let sorts = [Sort::Cpu, Sort::Memory, Sort::Disk, Sort::Network];
        std::array::from_fn(|n| {
            end += long[n];
            (sorts[n], names[n], end, long[n])
        })
    }

    pub fn line(&mut self, y: u16, line: &Line, graphs: Graphs, scales: [f64; 2]) {
        let has_two = graphs == Graphs::Both;
        let height = if has_two { 2 } else { 1 };
        let sheet = self.sheet;
        let Sheet {
            area, label, lane, ..
        } = sheet;
        let is_picked = self.app.picked == Some(Pick::Row(line.row.key.clone()));
        let mut under = SHEET;
        if is_picked {
            ground(self.buf, Rect::new(area.x, y, area.width, height), LIT);
            under = mix(SHEET, LIT, 0.7);
            ground(self.buf, sheet.rows(y, height), under);
        }
        let place = line.id.and_then(|id| self.app.model.groups[id].hue);
        let color = if line.row.depth > 0 {
            mix(hue(place), SHEET, 0.22)
        } else {
            hue(place)
        };
        let peak = self.trace(y, line, graphs, scales, color, under);
        self.name(y, line, is_picked, name(place));
        if has_two {
            let x = label + 2 + branch(&line.row).chars().count() as u16;
            let text = self.about(line, peak, lane.saturating_sub(x + 1));
            put(self.buf, x, y + 1, lane.saturating_sub(x + 1), &text, DIM);
            self.numbers_of_two(y, line);
        } else {
            self.numbers_of_one(y, line);
        }
        let pick = Hit::Pick(Pick::Row(line.row.key.clone()));
        self.app
            .hit(Rect::new(area.x, y, lane - area.x, height), pick.clone());
        let nums = Rect::new(sheet.nums, y, area.right() - sheet.nums, height);
        self.app.hit(nums, pick);
        if line.row.fold.is_some() {
            let x = label + width(&branch(&line.row));
            self.app
                .hit(Rect::new(x, y, 2, 1), Hit::Fold(line.row.key.clone()));
        }
    }

    fn name(&mut self, y: u16, line: &Line, is_picked: bool, color: Rgb) {
        let Sheet { label, lane, .. } = self.sheet;
        let end = lane - 1;
        let row = &line.row;
        let branch = branch(row);
        let x = put(
            self.buf,
            label,
            y,
            end.saturating_sub(label),
            &branch,
            OTHER,
        );
        if let Some(is_folded) = row.fold {
            let sign = if is_folded { "▸" } else { "▾" };
            put(self.buf, x, y, 1, sign, if is_picked { HIGH } else { DIM });
        }
        let x = x + 2;
        let color = match () {
            () if line.has_ended || !row.fits => DIM,
            () if is_picked => HIGH,
            () => color,
        };
        let number = match row.pids.len() {
            _ if row.fold.is_none() || self.app.rows.view == View::Tree => String::new(),
            1 => String::new(),
            many => format!(" ×{many}"),
        };
        let room = end.saturating_sub(x);
        let room_of_name = room.saturating_sub(width(&number));
        let next = if row.depth == 0 {
            bold(self.buf, x, y, room_of_name, &row.name, color)
        } else {
            put(self.buf, x, y, room_of_name, &row.name, color)
        };
        put(self.buf, next, y, end.saturating_sub(next), &number, DIM);
    }

    /// The second line of a program: how many there are, and when it had the most to do.
    fn about(&self, line: &Line, peak: Option<(u16, f64)>, room: u16) -> String {
        let what = match (&line.row.key, line.id) {
            _ if line.has_ended => "ended".into(),
            (Key::Process(pid), _) if line.row.pids.len() < 2 => format!("pid {pid}"),
            (_, Some(id)) if line.row.pids.is_empty() => {
                self.app.model.groups[id].kind.word().into()
            }
            _ => count(line.row.pids.len(), "process", "processes"),
        };
        let when = match peak {
            Some((at, used)) if used >= 0.4 => {
                format!("peak {}", self.moment(self.scene.axis.time(at)))
            }
            _ => "quiet".into(),
        };
        let both = format!("{what}, {when}");
        if width(&both) <= room {
            both
        } else if matches!(line.row.key, Key::Process(_)) || peak.is_none() {
            what
        } else {
            when
        }
    }

    /// The graphs of one line. Returns the column with the most work in it.
    fn trace(
        &mut self,
        y: u16,
        line: &Line,
        graphs: Graphs,
        [cpu, memory]: [f64; 2],
        color: Rgb,
        under: Rgb,
    ) -> Option<(u16, f64)> {
        let soft = mix(color, SHEET, 0.5);
        let mut peak: Option<(u16, f64)> = None;
        let eighths = |value: f64, top: f64| match value {
            _ if value <= 0.0 => 0,
            value => (root(value / top) * 8.0).round().max(1.0) as usize,
        };
        for (at, column) in (0..).zip(&self.scene.columns) {
            if !column.is_known {
                continue;
            }
            let used = used_in(line, column);
            if used[MEMORY] <= 0.0 && used[CPU] <= 0.0 {
                continue;
            }
            if peak.is_none_or(|peak| peak.1 < used[CPU]) {
                peak = Some((at, used[CPU]));
            }
            let x = self.sheet.lane + at;
            let [work, size] = [eighths(used[CPU], cpu), eighths(used[MEMORY], memory)];
            match graphs {
                Graphs::Cpu => split(self.buf, x, y, work.max(1), color, under),
                Graphs::Memory => split(self.buf, x, y, size.max(1), soft, under),
                Graphs::Both => {
                    if work > 0 {
                        split(self.buf, x, y, work, color, under);
                    }
                    if size > 0 {
                        split(self.buf, x, y + 1, 8 - size, under, soft);
                    }
                }
            }
        }
        peak
    }

    fn numbers_of_two(&mut self, y: u16, line: &Line) {
        let Sheet { nums, end, .. } = self.sheet;
        let used = &line.used;
        let is_wide = self.is_wide();
        let mut say = |x: u16, y: u16, value: String, word: &str, color: Rgb| {
            // Nothing says it best when there is nothing.
            if value == "·" {
                return;
            }
            if color == HIGH {
                right_bold(self.buf, x + 5, y, &value, color);
            } else {
                right(self.buf, x + 5, y, &value, color);
            }
            put(self.buf, x + 6, y, end.saturating_sub(x + 6), word, DIM);
        };
        let word = if line.is_sum { "cpu time" } else { "cpu" };
        say(nums, y, work_of(line), word, HIGH);
        say(nums, y + 1, amount(used[MEMORY]), "memory", TEXT);
        if !is_wide {
            let x = nums + if line.is_sum { 16 } else { 14 };
            say(x, y, amount(used[READ] + used[WRITE]), "disk", TEXT);
            say(x, y + 1, amount(used[DOWN] + used[UP]), "network", TEXT);
            return;
        }
        say(nums + 17, y, amount(used[READ]), "read", TEXT);
        say(nums + 17, y + 1, amount(used[WRITE]), "written", TEXT);
        say(nums + 32, y, amount(used[DOWN]), "received", TEXT);
        say(nums + 32, y + 1, amount(used[UP]), "sent", TEXT);
        let process = match line.row.pids[..] {
            [pid] => self.app.model.known(pid),
            _ => None,
        };
        if let Some(process) = process {
            let x = nums + 48;
            put(self.buf, x, y, end.saturating_sub(x), &process.user, DIM);
            let age = self.app.model.now.time / 1000 - process.started as i64;
            let text = format!("runs {}", words::short(age));
            put(self.buf, x, y + 1, end.saturating_sub(x), &text, DIM);
        }
    }

    fn numbers_of_one(&mut self, y: u16, line: &Line) {
        let used = &line.used;
        let values = [
            work_of(line),
            amount(used[MEMORY]),
            amount(used[READ] + used[WRITE]),
            amount(used[DOWN] + used[UP]),
        ];
        let columns = self.columns();
        for ((sort, _, right_end, _), value) in columns.into_iter().zip(values) {
            let is_on = sort == self.app.rows.sort;
            if value == "·" {
                right(self.buf, right_end, y, &value, DIM);
            } else if is_on {
                right_bold(self.buf, right_end, y, &value, HIGH);
            } else {
                right(self.buf, right_end, y, &value, TEXT);
            }
        }
        if !self.is_wide() {
            return;
        }
        let x = columns[3].2 + 3;
        let end = self.sheet.end;
        let text = match line.row.pids[..] {
            _ if line.has_ended => "ended".into(),
            [pid] => {
                let user = self
                    .app
                    .model
                    .known(pid)
                    .map_or("", |one| one.user.as_str());
                format!("{user}, pid {pid}")
            }
            [] => String::new(),
            _ => count(line.row.pids.len(), "process", "processes"),
        };
        put(self.buf, x, y, end.saturating_sub(x), &text, DIM);
    }

    /// All programs that have no row of their own, in one.
    fn rest(&mut self, y: u16, lines: &[Line]) {
        let Sheet {
            area,
            label,
            nums,
            end,
            ..
        } = self.sheet;
        let mut sum = Use::default();
        for line in lines.iter().filter(|line| line.row.depth == 0) {
            add(&mut sum, &line.used, 1.0);
        }
        let number = lines.iter().filter(|line| line.row.depth == 0).count();
        ground(self.buf, Rect::new(area.x, y, area.width, 1), GROUND);
        let text = format!("+ {}", count(number, "program", "programs"));
        put(self.buf, label, y, self.sheet.label_room(), &text, TEXT);
        let cpu = if lines.iter().any(|line| line.is_sum) {
            worked(sum[CPU])
        } else {
            percent(sum[CPU])
        };
        right(self.buf, nums + 5, y, &cpu, TEXT);
        put(self.buf, nums + 6, y, 3, "cpu", DIM);
        let x = put(self.buf, nums + 11, y, 6, &bytes(sum[MEMORY]), TEXT) + 1;
        put(self.buf, x, y, end.saturating_sub(x), "memory", DIM);
        let x = self.sheet.lane + 1;
        let next = hint(self.buf, x, y, self.sheet.lane_right(), "↓", "goes on");
        self.app
            .hit(Rect::new(x, y, next - x, 1), Hit::Key(KeyCode::PageDown));
        if !self.scene.is_past {
            let x = next + 3;
            let next = hint(
                self.buf,
                x,
                y,
                self.sheet.lane_right(),
                "2",
                "all processes",
            );
            self.app
                .hit(Rect::new(x, y, next - x, 1), Hit::Key(KeyCode::Char('2')));
        }
    }
}

fn work_of(line: &Line) -> String {
    match line.used[CPU] {
        _ if line.is_sum => worked(line.used[CPU]),
        used if used < 0.05 => "·".into(),
        used => percent(used),
    }
}

/// Nothing is a small dot, so that the numbers that say something stand out.
fn amount(value: f64) -> String {
    if value < 1024.0 {
        "·".into()
    } else {
        bytes(value)
    }
}

/// The lines before a name in the tree, two cells for each level.
fn branch(row: &Row) -> String {
    if row.branch.is_empty() {
        return "  ".repeat(row.depth);
    }
    row.branch
        .replace("├─ ", "├ ")
        .replace("└─ ", "└ ")
        .replace("│  ", "│ ")
        .replace("   ", "  ")
}

/// What a full row means, for the processor in percent and for the memory in bytes. All programs share
/// them, so that their graphs can be compared.
pub fn scales(scene: &Scene) -> [f64; 2] {
    let highest = |field: usize| {
        scene.highest(|column| {
            let groups = column.groups.iter().map(|one| one.1[field]);
            groups.fold(0.0, f64::max)
        })
    };
    [
        highest(CPU).max(5.0),
        highest(MEMORY).max(64.0 * 1024.0 * 1024.0),
    ]
}
