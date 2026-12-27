//! Services, containers and ports. Every row has the graph of its programs, on the same time as the
//! processor above.

use kit::rows::{Rows, Sort, View};
use kit::{Container, Port, Service, ServiceState};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, GRAPHS, Graphs, Hit, Page, Pick};
use crate::model::{CPU, DOWN, Gid, MEMORY, READ, UP, Use, WRITE, unit_name};
use crate::overview::widths;
use crate::paint::*;
use crate::parts::{Canvas, root};
use crate::programs::scales;
use crate::sheet::{Bar, Look, Sheet, graph};
use crate::words::{bytes, count, fit, percent, short, width};

/// A port stays the same when its process starts again with another number.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PortKey {
    pub protocol: String,
    pub port: u16,
    pub pid: Option<u32>,
    /// Others in the network can reach it.
    pub is_open: bool,
}

/// One row of a list.
struct Item {
    pick: Option<Pick>,
    name: String,
    color: Rgb,
    /// Whose graph it has.
    id: Option<Gid>,
    /// Stands in the place of the graph when there is none.
    words: String,
    cells: Vec<(String, Rgb)>,
    /// The last words, as many as fit.
    tail: String,
}

/// A name over a column of numbers, and how wide it is.
type Head = (&'static str, u16);

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let (label, nums) = widths(area);
    let label = label + label / 3 + 2;
    let nums = if area.width >= 180 { 84 } else { nums };
    let mut page = Canvas::live(app, buf, area, label, nums);
    let y = page.moment_in_words(area.y);
    let top = page.live_axis(y);
    let now = &page.app.model.now;
    let rows = match page.app.page {
        Page::Containers => {
            let rows = now
                .containers
                .iter()
                .map(|one| if one.running { 5 } else { 1 });
            let programs = now.containers.iter().filter_map(|one| {
                let model = &page.app.model;
                model.program(model.id(&one.name)?)
            });
            rows.sum::<usize>() + programs.map(|one| one.pids.len() * 2).sum::<usize>()
        }
        Page::Ports => now.ports.len() * 4,
        _ => {
            let runs = |one: &&Service| one.state == ServiceState::Running;
            now.services.len() + now.services.iter().filter(runs).count()
        }
    };
    let y = page.short_processor(top, rows);
    let y = page.tools(y);
    match page.app.page {
        Page::Containers => page.containers(y),
        Page::Ports => page.ports(y),
        _ => page.services(y),
    }
    page.end(top);
}

/// The name of a unit without the ending that all of them have.
pub fn unit(name: &str) -> &str {
    name.strip_suffix(".service").unwrap_or(name)
}

fn state_of(state: ServiceState) -> (&'static str, Rgb, u8) {
    match state {
        ServiceState::Failed => ("failed", BAD, 0),
        ServiceState::Changing => ("changing", WARN, 1),
        ServiceState::Running => ("running", KEY, 2),
        ServiceState::Stopped => ("stopped", DIM, 3),
    }
}

impl Canvas<'_> {
    /// What one can do on this page.
    fn tools(&mut self, y: u16) -> u16 {
        let Sheet {
            area, label, end, ..
        } = self.sheet;
        fill(self.buf, Rect::new(area.x, y, area.width, 1), GROUND);
        let mut hints = vec![
            ("↑ ↓", "pick", KeyCode::Down),
            ("enter", "closely", KeyCode::Enter),
        ];
        if self.app.page == Page::Services {
            hints.push(("r", "restart", KeyCode::Char('r')));
        }
        let mut x = label;
        for (key, what, code) in hints {
            let next = hint(self.buf, x, y, end, key, what);
            if next > x {
                self.app.hit(Rect::new(x, y, next - x, 1), Hit::Key(code));
                x = next + 3;
            }
        }
        self.finder(x, y);
        y + 1
    }

    fn used_now(&self, id: Option<Gid>) -> Use {
        id.map_or_else(Use::default, |id| self.scene.here.group(id))
    }

    fn number(&self, value: f64, is_known: bool, say: fn(f64) -> String) -> (String, Rgb) {
        match value {
            _ if !is_known => (String::new(), DIM),
            value if value < 0.05 => ("·".into(), DIM),
            value => (say(value), TEXT),
        }
    }

    fn weight(&self, id: Option<Gid>) -> f64 {
        let used = if self.scene.axis.cursor.is_some() {
            self.used_now(id)
        } else {
            let program = id.and_then(|id| self.app.model.program(id));
            program.map_or_else(Use::default, |one| one.long)
        };
        match self.app.rows.sort {
            Sort::Memory => used[MEMORY],
            Sort::Disk => used[READ] + used[WRITE],
            Sort::Network => used[DOWN] + used[UP],
            _ => used[CPU],
        }
    }

    fn color_of(&self, id: Option<Gid>) -> Rgb {
        name(id.and_then(|id| self.app.model.groups[id].hue))
    }

    fn services(&mut self, y: u16) {
        let now = self.app.model.now.time;
        let all: Vec<Service> = self.app.model.now.services.clone();
        let id_of = |app: &App, one: &Service| app.model.id(&unit_name(&one.name)?);
        let mut shown: Vec<(&Service, Option<Gid>)> = all
            .iter()
            .filter(|one| self.app.fits_filter(&[&one.name, &one.description]))
            .map(|one| (one, id_of(self.app, one)))
            .collect();
        let is_by_name = self.app.rows.sort == Sort::Name;
        shown.sort_by(|a, b| {
            let rank = |one: &Service| state_of(one.state).2;
            let by_work = if is_by_name {
                std::cmp::Ordering::Equal
            } else {
                self.weight(b.1).total_cmp(&self.weight(a.1))
            };
            rank(a.0)
                .cmp(&rank(b.0))
                .then(by_work)
                .then_with(|| a.0.name.cmp(&b.0.name))
        });
        let items = shown.iter().map(|(one, id)| {
            let (state, color, _) = state_of(one.state);
            let runs = one.state == ServiceState::Running;
            let since = one
                .since
                .map_or(String::new(), |time| short((now - time) / 1000));
            let used = self.used_now(*id);
            let memory = one.memory.map_or(used[MEMORY], |memory| memory as f64);
            let restarts = one.restarts.unwrap_or(0);
            let restarts = if restarts > 0 {
                (format!("{restarts}×"), TEXT)
            } else {
                (String::new(), DIM)
            };
            Item {
                pick: Some(Pick::Service(one.name.clone())),
                name: unit(&one.name).into(),
                color: match one.state {
                    ServiceState::Running => self.color_of(*id),
                    ServiceState::Stopped => DIM,
                    _ => color,
                },
                id: id.filter(|_| runs),
                words: one.description.clone(),
                cells: vec![
                    (state.into(), color),
                    (since, DIM),
                    self.number(used[CPU], runs, percent),
                    self.number(memory, runs, bytes),
                    restarts,
                ],
                tail: one.description.clone(),
            }
        });
        let items: Vec<Item> = items.collect();
        let running = all
            .iter()
            .filter(|one| one.state == ServiceState::Running)
            .count();
        let failed = all
            .iter()
            .filter(|one| one.state == ServiceState::Failed)
            .count();
        let title = match failed {
            0 => format!("{running} SERVICES RUN"),
            _ => format!("{running} SERVICES RUN, {failed} FAILED"),
        };
        let heads = [
            ("state", 8),
            ("for", 8),
            ("cpu", 6),
            ("memory", 8),
            ("restarts", 10),
        ];
        self.table(y, self.sheet.area.bottom(), &title, &heads, &items);
    }

    fn containers(&mut self, y: u16) {
        let all = self.app.model.now.containers.clone();
        let mut shown: Vec<_> = all
            .iter()
            .filter(|one| self.app.fits_filter(&[&one.name, &one.image]))
            .map(|one| (one, self.app.model.id(&one.name)))
            .collect();
        shown.sort_by(|a, b| {
            let by_work = self.weight(b.1).total_cmp(&self.weight(a.1));
            b.0.running
                .cmp(&a.0.running)
                .then(by_work)
                .then_with(|| a.0.name.cmp(&b.0.name))
        });
        let running = all.iter().filter(|one| one.running).count();
        let title = format!("{running} OF {} CONTAINERS RUN", all.len());
        let end = self.sheet.area.bottom();
        let x = self.sheet.band(self.buf, y, &title);
        let words = "cpu stands above, memory hangs below";
        let x = self.sheet.lane.max(x + 2);
        put(
            self.buf,
            x,
            y,
            self.sheet.lane_right().saturating_sub(x),
            words,
            TEXT,
        );
        if shown.is_empty() {
            let text = if all.is_empty() {
                "There are no containers on this machine."
            } else {
                "No container has this name. Esc shows all of them again."
            };
            put(
                self.buf,
                self.sheet.label,
                y + 2,
                self.sheet.end,
                text,
                TEXT,
            );
            return;
        }
        // Two rows for the graphs, one for words, and one that keeps them apart. With enough room, the
        // processes in them come too.
        let mut rows = Rows::default();
        (rows.view, rows.sort) = (View::List, self.app.rows.sort);
        let mut inside = self.processes(&rows);
        inside.retain(|line| shown.iter().any(|one| one.1.is_some() && one.1 == line.id));
        // What does not run needs one row only.
        let room = usize::from(end.saturating_sub(y + 1));
        let run = shown.iter().filter(|one| one.0.running).count();
        let stopped = shown.len() - run;
        let gap = usize::from(run * 4 + stopped <= room);
        let least = run * (3 + gap) + stopped;
        if least + inside.len() * 2 > room {
            inside.clear();
        }
        // What is still left makes the graphs higher.
        let left = room.saturating_sub(least + inside.len() * 2);
        let more = (left / run.max(1)).min(6) as u16;
        let high = |one: &Container| if one.running { 3 + gap } else { 1 };
        let mut order = Vec::new();
        for (one, id) in &shown {
            order.push(Pick::Container(one.name.clone()));
            let own = inside.iter().filter(|line| line.id == *id);
            order.extend(own.map(|line| Pick::Row(line.row.key.clone())));
        }
        let fits = if inside.is_empty() {
            let mut used = 0;
            let below = shown.iter().skip(self.app.top).take_while(|one| {
                used += high(one.0);
                used <= room
            });
            below.count()
        } else {
            order.len()
        };
        self.app.scroll(order, fits);
        let top = if inside.is_empty() { self.app.top } else { 0 };
        self.how_far(y - 1, top, fits, shown.len());
        let limits = scales(&self.scene);
        let mut y = y + 1;
        for (one, id) in shown.iter().skip(top) {
            if y + high(one).min(3) as u16 > end {
                break;
            }
            if !one.running {
                self.stopped_container(y, one);
                y += 1;
                continue;
            }
            let graphs = 2 + more;
            self.container(y, graphs, one, *id, limits);
            y += graphs + 1;
            for line in inside.iter_mut().filter(|line| line.id == *id) {
                line.row.depth = 1;
                self.line(y, line, Graphs::Both, limits);
                y += 2;
            }
            y += gap as u16;
        }
    }

    fn container(
        &mut self,
        y: u16,
        graphs: u16,
        one: &Container,
        id: Option<Gid>,
        limits: [f64; 2],
    ) {
        let high = graphs + 1;
        let Sheet {
            area,
            label,
            lane,
            nums,
            ..
        } = self.sheet;
        let pick = Pick::Container(one.name.clone());
        if self.app.picked.as_ref() == Some(&pick) {
            ground(self.buf, Rect::new(area.x, y, area.width, high), LIT);
            ground(self.buf, self.sheet.rows(y, high), mix(SHEET, LIT, 0.7));
        }
        let room = self.sheet.label_room();
        bold(self.buf, label, y, room, &one.name, self.color_of(id));
        let is_ill = one.status.contains("unhealthy");
        let ink = if is_ill { BAD } else { DIM };
        put(self.buf, label, y + 1, room, &one.status, ink);
        let from = format!("made from {}", one.image);
        let program = id.and_then(|id| self.app.model.program(id));
        let number = program.map_or(0, |one| one.pids.len());
        if number > 0 {
            let text = count(number, "process", "processes");
            put(self.buf, label, y + 2, room, &text, DIM);
        }
        if let Some(id) = id {
            let below = graphs / 2;
            self.trace_of(y, graphs - below, id, CPU, limits[0]);
            self.trace_of(y + graphs - below, below, id, MEMORY, limits[1]);
        }
        let long = self.sheet.width.saturating_sub(2);
        put(self.buf, lane + 1, y + graphs, long, &from, DIM);
        let used = self.used_now(id);
        let cpu = one.cpu.filter(|_| id.is_none()).map_or(used[CPU], |cpu| {
            f64::from(cpu) / self.app.model.cores as f64
        });
        let memory = one.memory.map_or(used[MEMORY], |memory| memory as f64);
        self.pair(nums, y, percent(cpu), "cpu");
        self.pair(nums, y + 1, bytes(memory), "memory");
        let [disk, network] = [used[READ] + used[WRITE], used[DOWN] + used[UP]];
        if disk >= 1024.0 {
            self.pair(nums + 14, y, bytes(disk), "disk");
        }
        if network >= 1024.0 {
            self.pair(nums + 14, y + 1, bytes(network), "network");
        }
        let spots = [
            Rect::new(area.x, y, lane - area.x, high),
            Rect::new(nums, y, area.right() - nums, high),
        ];
        for spot in spots {
            self.app.hit(spot, Hit::Pick(pick.clone()));
        }
    }

    fn stopped_container(&mut self, y: u16, one: &Container) {
        let sheet = self.sheet;
        let row = Rect::new(sheet.area.x, y, sheet.area.width, 1);
        let pick = Pick::Container(one.name.clone());
        let is_picked = self.app.picked.as_ref() == Some(&pick);
        if is_picked {
            ground(self.buf, row, LIT);
        }
        let ink = if is_picked { HIGH } else { DIM };
        put(self.buf, sheet.label, y, sheet.label_room(), &one.name, ink);
        let text = format!("does not run, made from {}", one.image);
        let long = sheet.width.saturating_sub(2);
        put(self.buf, sheet.lane + 1, y, long, &text, DIM);
        put(self.buf, sheet.nums, y, sheet.nums_room(), &one.status, DIM);
        self.app.hit(row, Hit::Pick(pick));
    }

    /// Which rows of a long list are in sight.
    fn how_far(&mut self, y: u16, top: usize, fits: usize, all: usize) {
        if all > fits {
            let text = format!("{}–{} of {all}", top + 1, (top + fits).min(all));
            right(self.buf, self.sheet.end, y, &text, DIM);
        }
    }

    /// A number with its word.
    fn pair(&mut self, x: u16, y: u16, value: String, word: &str) {
        if x + 6 + width(word) > self.sheet.end {
            return;
        }
        right_bold(self.buf, x + 5, y, &value, HIGH);
        put(
            self.buf,
            x + 6,
            y,
            self.sheet.end.saturating_sub(x + 6),
            word,
            DIM,
        );
    }

    fn ports(&mut self, y: u16) {
        let mut all: Vec<(PortKey, Port)> = Vec::new();
        for port in &self.app.model.now.ports {
            let is_open = !port.address.starts_with("127.") && port.address != "::1";
            let key = PortKey {
                protocol: port.protocol.clone(),
                port: port.port,
                pid: port.pid,
                is_open,
            };
            // The same port on several addresses is one.
            if all.iter().all(|one| one.0 != key) {
                all.push((key, port.clone()));
            }
        }
        all.sort_by_key(|(key, _)| (key.port, key.protocol.clone()));
        let item = |(key, port): &(PortKey, Port)| {
            let process = key.pid.and_then(|pid| self.app.model.known(pid));
            let id = process.and_then(|process| self.app.model.id_of(process));
            let program = process
                .map(|process| process.name.clone())
                .or(port.process.clone());
            let used = self.used_now(id);
            let is_known = id.is_some();
            Item {
                pick: Some(Pick::Port(key.clone())),
                name: format!(
                    "{:>5}  {}",
                    key.port,
                    program.as_deref().unwrap_or("not known")
                ),
                color: if is_known { self.color_of(id) } else { DIM },
                id,
                words: if program.is_some() {
                    "Its process is not known.".into()
                } else {
                    "Only an administrator can see whose it is.".into()
                },
                cells: vec![
                    (key.protocol.clone(), TEXT),
                    (key.pid.map_or(String::new(), |pid| pid.to_string()), DIM),
                    self.number(used[CPU], is_known, percent),
                    self.number(used[MEMORY], is_known, bytes),
                ],
                tail: process.map_or(String::new(), |process| process.command.clone()),
            }
        };
        let fits = |one: &&(PortKey, Port)| {
            let process = one.0.pid.and_then(|pid| self.app.model.known(pid));
            let name = process.map_or("", |process| process.name.as_str());
            self.app
                .fits_filter(&[&one.0.port.to_string(), name, &one.0.protocol])
        };
        let of = |is_open: bool| -> Vec<Item> {
            all.iter()
                .filter(|one| one.0.is_open == is_open)
                .filter(fits)
                .map(item)
                .collect()
        };
        let (open, own) = (of(true), of(false));
        let numbers = [open.len(), own.len()];
        let mut items = open;
        items.push(Item {
            pick: None,
            name: format!("{} ONLY FOR THIS MACHINE", numbers[1]),
            color: HIGH,
            id: None,
            words: String::new(),
            cells: Vec::new(),
            tail: String::new(),
        });
        items.extend(own);
        let title = format!("{} OPEN TO THE NETWORK", numbers[0]);
        let heads = [("kind", 6), ("pid", 9), ("cpu", 6), ("memory", 8)];
        self.table(y, self.sheet.area.bottom(), &title, &heads, &items);
    }

    /// Which numbers the graphs show.
    fn chips(&mut self, x: u16, y: u16, now: Graphs) {
        let mut x = self.sheet.lane.max(x + 2);
        for (one, name) in GRAPHS {
            let spot = button(self.buf, x, y, name, one == now);
            self.app.hit(spot, Hit::Graphs(one));
            x = spot.right() + 1;
        }
        bold(self.buf, x, y, 1, "m", KEY);
        let words = match now {
            Graphs::Both => "cpu stands, memory hangs",
            _ => "of its programs",
        };
        if x + 3 + width(words) < self.sheet.lane_right() {
            put(self.buf, x + 3, y, width(words), words, DIM);
        }
    }

    /// The graph of a program over some rows: its CPU stands, or its memory hangs.
    fn trace_of(&mut self, y: u16, high: u16, id: Gid, field: usize, limit: f64) {
        let color = hue(self.app.model.groups[id].hue);
        let hangs = field == MEMORY;
        let color = if hangs { mix(color, SHEET, 0.5) } else { color };
        let bars = self.scene.columns.iter().map(|column| {
            let used = column.group(id);
            let is_there = column.is_known && (used[MEMORY] > 0.0 || used[CPU] > 0.0);
            // At least a line, as long as it runs.
            let level = root(used[field] / limit).max(0.1 / f64::from(high));
            is_there.then_some(Bar {
                own: level,
                who: Some(id),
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
            hangs,
        };
        graph(self.buf, self.sheet.rows(y, high), &bars, look);
    }

    fn table(&mut self, y: u16, end: u16, title: &str, heads: &[Head], items: &[Item]) {
        let Sheet {
            area,
            label,
            lane,
            nums,
            ..
        } = self.sheet;
        let x = self.sheet.band(self.buf, y, title);
        // Two rows for each graph, as long as nothing has to go for it.
        let rows = usize::from(end.saturating_sub(y + 1));
        let with_graph = items.iter().filter(|item| item.id.is_some()).count();
        let has_room = items.len() + with_graph <= rows;
        // What is still left makes them higher.
        let spare = rows.saturating_sub(items.len() + with_graph) / with_graph.max(1);
        let high_one = 2 + spare.min(4) as u16;
        let fitting = if has_room { Graphs::Both } else { Graphs::Cpu };
        let graphs = self.app.graphs.unwrap_or(fitting);
        self.chips(x, y, graphs);
        // Without room for all numbers, those that one can do without give way.
        let mut spare = ["restarts", "for", "pid"].into_iter();
        let mut left: Vec<&Head> = heads.iter().collect();
        while left.iter().map(|head| head.1).sum::<u16>() > self.sheet.nums_room() {
            let Some(name) = spare.next() else { break };
            left.retain(|head| head.0 != name);
        }
        let mut ends = vec![None; heads.len()];
        let mut at = nums;
        for (n, (name, long)) in heads.iter().enumerate() {
            if at + long > self.sheet.end || !left.iter().any(|head| head.0 == *name) {
                continue;
            }
            at += long;
            ends[n] = Some(at);
            let sort = match *name {
                "cpu" => Some(Sort::Cpu),
                "memory" => Some(Sort::Memory),
                _ => None,
            };
            let is_on = sort == Some(self.app.rows.sort);
            right(self.buf, at, y, name, if is_on { HIGH } else { DIM });
            if let Some(sort) = sort {
                self.app
                    .hit(Rect::new(at - long, y, *long, 1), Hit::Sort(sort));
            }
        }
        if items.iter().all(|item| item.pick.is_none()) {
            let text = if self.app.rows.filter.is_empty() {
                "There is nothing to show here."
            } else {
                "Nothing has this name. Esc shows everything again."
            };
            put(self.buf, label, y + 2, self.sheet.end, text, TEXT);
            return;
        }
        let picks = items
            .iter()
            .map(|item| item.pick.clone().unwrap_or(Pick::Title));
        let is_double = graphs == Graphs::Both && !has_room;
        let fits = if is_double { rows / 2 } else { rows };
        self.app.scroll(picks.collect(), fits);
        let top = self.app.top;
        self.how_far(y - 1, top, fits, items.len());
        let limits = scales(&self.scene);
        let room = self.sheet.label_room();
        let mut next = y + 1;
        for item in items.iter().skip(top) {
            let y = next;
            let high = match graphs {
                _ if item.id.is_none() => 1,
                Graphs::Both => high_one,
                _ => 1,
            };
            next += high;
            if next > end {
                break;
            }
            let Some(pick) = &item.pick else {
                self.sheet.band(self.buf, y, &item.name);
                continue;
            };
            let is_picked = self.app.picked.as_ref() == Some(pick);
            if is_picked {
                ground(self.buf, Rect::new(area.x, y, area.width, high), LIT);
            }
            let ink = if is_picked { HIGH } else { item.color };
            put(self.buf, label, y, room, &item.name, ink);
            if high > 1 {
                put(self.buf, label, y + 1, room, &item.tail, DIM);
            }
            match item.id {
                Some(id) if high > 1 => {
                    let below = high / 2;
                    self.trace_of(y, high - below, id, CPU, limits[0]);
                    self.trace_of(y + high - below, below, id, MEMORY, limits[1]);
                }
                Some(id) if graphs == Graphs::Memory => {
                    self.trace_of(y, 1, id, MEMORY, limits[1]);
                }
                Some(id) => self.trace_of(y, 1, id, CPU, limits[0]),
                None => {
                    let long = self.sheet.width.saturating_sub(2);
                    put(self.buf, lane + 1, y, long, &item.words, DIM);
                }
            }
            for ((text, color), end) in item.cells.iter().zip(&ends) {
                if let Some(end) = end {
                    right(self.buf, *end, y, text, *color);
                }
            }
            if self.is_wide() && item.id.is_some() && (high == 1 || width(&item.tail) > room) {
                let x = at + 3;
                let text = fit(&item.tail, self.sheet.end.saturating_sub(x));
                put(self.buf, x, y, width(&text), &text, DIM);
            }
            self.app.hit(
                Rect::new(area.x, y, lane - area.x, high),
                Hit::Pick(pick.clone()),
            );
            let spot = Rect::new(nums, y, area.right() - nums, high);
            self.app.hit(spot, Hit::Pick(pick.clone()));
        }
    }
}
