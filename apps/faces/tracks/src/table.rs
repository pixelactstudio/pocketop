//! The table of all pages with rows: a name, then the processor and the memory, each as a number with
//! its graph, then disk and network as numbers. The first row is the whole machine, high enough to
//! show who is in it, and it stands in the same columns as all others.

use kit::rows::{Key, Sort};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick, Track};
use crate::facts;
use crate::model::{CPU, DOWN, Field, Gid, MEMORY, READ, UP, Use, WRITE, add};
use crate::paint::*;
use crate::piles::{Pile, Stand, piles};
use crate::scene::Scene;
use crate::track::{self, amount, said};
use crate::words::{apart, bytes, long, percent, width};

/// The rows of a short list are up to three high. With more of them there would be more ground than
/// graphs.
fn highest(rows: u16) -> u16 {
    if rows > 10 { 2 } else { 3 }
}

/// What the graphs of a row show.
#[derive(Debug, Clone, PartialEq)]
pub enum Lanes {
    Group(Gid),
    Processes(Vec<u32>),
    /// The row belongs to the program above it, and its graphs go on here.
    Above,
    None,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub pick: Pick,
    pub group: Option<Gid>,
    /// Branches of the tree, or the step of a group.
    pub before: String,
    /// Folded or not, for a row that has others inside.
    pub arrow: Option<bool>,
    pub name: String,
    pub note: String,
    pub used: Option<Use>,
    /// Another number than the use of the processor.
    pub cpu: Option<String>,
    pub lanes: Lanes,
    /// Words in place of the graphs, when there is trouble.
    pub instead: Option<String>,
    /// The words of the last columns.
    pub cells: Vec<String>,
    /// The name of a group, or one that stands alone.
    pub is_head: bool,
    pub is_faint: bool,
}

impl Line {
    pub fn new(pick: Pick, name: &str) -> Self {
        Self {
            pick,
            group: None,
            before: String::new(),
            arrow: None,
            name: name.into(),
            note: String::new(),
            used: None,
            cpu: None,
            lanes: Lanes::None,
            instead: None,
            cells: Vec::new(),
            is_head: true,
            is_faint: false,
        }
    }
}

/// A column after the numbers. The last one has no width: it takes the rest.
pub struct Head {
    pub text: &'static str,
    pub width: u16,
    pub is_right: bool,
}

pub struct Table<'a> {
    pub title: &'a str,
    pub heads: &'a [Head],
    pub lines: &'a [Line],
    /// Cells that the columns after the numbers need at least.
    pub least: u16,
}

/// The places of all columns.
#[derive(Clone, Copy)]
pub struct Places {
    x: u16,
    name: u16,
    cpu: Rect,
    memory: Rect,
    disk: u16,
    network: u16,
    rest: u16,
    end: u16,
}

impl Places {
    pub fn new(area: Rect, least: u16) -> Self {
        let (name, number, flow) = match area.width {
            0..96 => (22, 6, 6),
            96..125 => (27, 7, 7),
            125..160 => (30, 7, 8),
            _ => (34, 8, 10),
        };
        let fixed = name + number * 2 + 1 + flow * 2 + 1 + least;
        let graph = (area.width.saturating_sub(fixed) / 2).clamp(8, 46);
        let cpu = Rect {
            x: area.x + name + number,
            width: graph,
            ..area
        };
        let memory = Rect {
            x: cpu.right() + 1 + number,
            ..cpu
        };
        let disk = memory.right() + flow;
        Self {
            x: area.x,
            name,
            cpu,
            memory,
            disk,
            network: disk + flow,
            rest: disk + flow + 2,
            end: area.right(),
        }
    }

    pub fn graph(&self) -> u16 {
        self.cpu.width
    }

    /// The ground of some rows: words on the lighter surface, graphs in their wells.
    fn ground(&self, buf: &mut Buffer, y: u16, height: u16, color: Rgb) {
        fill(buf, Rect::new(self.x, y, self.end - self.x, height), color);
        for well in [self.cpu, self.memory] {
            fill(buf, Rect { y, height, ..well }, WELL);
        }
    }

    /// The places of the last columns, as far as there is room.
    fn rest<'a>(&self, heads: &'a [Head]) -> impl Iterator<Item = (u16, u16, &'a Head)> + use<'a> {
        let (mut x, end) = (self.rest, self.end);
        heads.iter().map_while(move |head| {
            let left = end.saturating_sub(x + 1);
            let width = if head.width == 0 { left } else { head.width };
            let from = x;
            x += width + 2;
            (width <= left && width >= 4).then_some((from, width, head))
        })
    }
}

/// How many rows the head and the row of the whole machine need at least.
pub fn top_rows(body: Rect) -> u16 {
    match body.height {
        0..26 => 1,
        26..58 => 8,
        _ => 11,
    }
}

/// The table with the whole machine as its first row.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, table: &Table) {
    let mut top = top_rows(area);
    if top == 1 {
        small(app, buf, area, table);
        return;
    }
    let p = Places::new(area, table.least);
    let scene = Scene::live(&app.model, None, p.graph());
    let count = table.lines.len().max(1) as u16;
    let each = ((area.height - top) / count).clamp(1, highest(count));
    // A short list also gives rows to the graphs of the machine.
    top += (area.height - top).saturating_sub(count * each + 1).min(10);
    heads(app, buf, area.y, &p, table, &scene, false);
    let machine_row = Rect {
        y: area.y + 1,
        height: top - 2,
        ..area
    };
    machine(app, buf, machine_row, &p, &scene);
    let list = Rect {
        y: area.y + top,
        height: area.height - top,
        ..area
    };
    let order = table.lines.iter().map(|line| line.pick.clone()).collect();
    app.scroll(order, usize::from(list.height / each));
    range(app, buf, area.y, &p, table);
    // The rows have another scale than the machine.
    for (n, well) in [p.cpu, p.memory].into_iter().enumerate() {
        let full = track::row_full(&app.model, &scene, n);
        let long = if well.width < 21 {
            "up to"
        } else {
            "a full row is"
        };
        let text = format!("{long} {}", amount(n, full));
        put(buf, well.x, list.y - 1, well.width, &text, DIM);
    }
    rows(app, buf, list, &p, table, &scene, each);
}

/// Which rows of a list that does not fit are in sight, after its title.
fn range(app: &App, buf: &mut Buffer, y: u16, p: &Places, table: &Table) {
    let all = table.lines.len();
    if all > app.fits {
        let from = p.x + width(table.title) + 2;
        let text = format!("{}–{} of {all}", app.top + 1, app.top + app.fits);
        put(
            buf,
            from,
            y,
            (p.x + p.name).saturating_sub(from),
            &text,
            DIM,
        );
    }
}

/// Only the rows with their words, for a page that shows the machine itself.
pub fn small(app: &mut App, buf: &mut Buffer, area: Rect, table: &Table) {
    let p = Places::new(area, table.least);
    let scene = Scene::live(&app.model, app.cursor, p.graph());
    let order = table.lines.iter().map(|line| line.pick.clone()).collect();
    app.scroll(order, usize::from(area.height.saturating_sub(1)));
    with(app, buf, area, table, &scene);
}

/// The same for the times of a scene, which has the width of [`Places::graph`]. The page has said what
/// can be picked.
pub fn with(app: &mut App, buf: &mut Buffer, area: Rect, table: &Table, scene: &Scene) {
    let p = Places::new(area, table.least);
    heads(app, buf, area.y, &p, table, scene, true);
    range(app, buf, area.y, &p, table);
    let list = Rect {
        y: area.y + 1,
        height: area.height.saturating_sub(1),
        ..area
    };
    rows(app, buf, list, &p, table, scene, 1);
}

/// The words over the columns. A click sorts by them.
fn heads(
    app: &mut App,
    buf: &mut Buffer,
    y: u16,
    p: &Places,
    table: &Table,
    scene: &Scene,
    has_scale: bool,
) {
    bold(buf, p.x + 1, y, p.name - 2, table.title, HIGH);
    let name = Rect::new(p.x, y, p.name, 1);
    app.hit(name, Hit::Sort(Sort::Name));
    let network = if p.network - p.disk < 10 {
        "net/s"
    } else {
        "network/s"
    };
    for (end, text, sort, wide) in [
        (p.cpu.x - 1, "CPU", Sort::Cpu, p.cpu.width),
        (p.memory.x - 1, "MEMORY", Sort::Memory, p.memory.width),
        (p.disk, "disk/s", Sort::Disk, 0),
        (p.network, network, Sort::Network, 0),
    ] {
        let text = match text {
            // Amounts of a whole time have no speed.
            _ if !scene.is_past || scene.axis.cursor.is_some() => text,
            "CPU" => "CPU time",
            _ => text.trim_end_matches("/s"),
        };
        if app.rows.sort == sort && !scene.is_past {
            right_bold(buf, end, y, text, HIGH);
        } else {
            right(buf, end, y, text, if scene.is_past { DIM } else { TEXT });
        }
        if !scene.is_past {
            let spot = Rect::new(end - width(text), y, width(text) + wide, 1);
            app.hit(spot, Hit::Sort(sort));
        }
    }
    let time = if scene.is_past {
        long((scene.axis.step * f64::from(scene.axis.width)) as i64)
    } else {
        "the last 4 minutes".into()
    };
    for (n, well) in [p.cpu, p.memory].into_iter().enumerate() {
        // In a narrow window every cell is needed for more important words.
        let has_now = scene.axis.is_now && well.width >= 24;
        let room = well.width.saturating_sub(if has_now { 5 } else { 1 });
        let scale = if has_scale {
            format!("up to {}", amount(n, track::row_full(&app.model, scene, n)))
        } else {
            String::new()
        };
        let short = time.trim_start_matches("the last ");
        let texts = if has_scale {
            [
                format!("{time}, {scale}"),
                format!("{short}, {scale}"),
                scale,
            ]
        } else {
            [time.clone(), short.into(), String::new()]
        };
        if let Some(text) = texts.iter().find(|text| width(text) <= room) {
            put(buf, well.x, y, room, text, DIM);
        }
        if has_now {
            right(buf, well.right(), y, "now", DIM);
        }
    }
    for (x, width, head) in p.rest(table.heads) {
        if head.is_right {
            right(buf, x + width, y, head.text, TEXT);
        } else {
            put(buf, x, y, width, head.text, TEXT);
        }
    }
}

/// The whole machine as the first row: high, with the programs in their colors. Beside it stands what
/// the picked row is.
fn machine(app: &mut App, buf: &mut Buffer, area: Rect, p: &Places, scene: &Scene) {
    half(buf, p.x, area.y, p.end - p.x, HEAD);
    for well in [p.cpu, p.memory] {
        half(buf, well.x, area.y, well.width, WELL);
    }
    let area = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    let (y, height) = (area.y, area.height);
    p.ground(buf, y, height, HEAD);
    let lit = app.lit();
    let here = scene.here.clone();
    for (field, well) in [(CPU, p.cpu), (MEMORY, p.memory)] {
        let graph = Rect { y, height, ..well };
        scene.axis.lines(buf, graph);
        let full = track::full(&app.model, field, 0.0);
        let mut all = track::layers(&app.model, field, scene, full, height, lit);
        own_part(app, field, scene, &mut all);
        let stand = Stand {
            fades: true,
            is_picked: lit.is_some(),
            ..Stand::default()
        };
        piles(buf, graph, &all, stand);
        let part = here.total[field] / full * 100.0;
        right_bold(buf, well.x - 1, y, &format!("{part:.0}%"), HIGH);
        let text = if field == CPU {
            "of all".into()
        } else {
            format!("of {}", bytes(full))
        };
        right(buf, well.x - 1, y + 1, &text, DIM);
    }
    flows(buf, y, p, &here.total, 2, true);
    who(app, buf, area, p, scene);
    let last = vitals(scene);
    // What is picked needs up to eight lines above.
    if usize::from(height) >= last.len() + 9 {
        let from = y + height - last.len() as u16;
        for (y, (word, value)) in (from..).zip(&last) {
            said(buf, p.x + 1, p.cpu.x - 1, y, word, value, HIGH);
        }
    }
    let room = Rect::new(p.x + 1, y, p.name - 2, height);
    facts::draw(app, buf, room);
}

fn vitals(scene: &Scene) -> Vec<(&'static str, String)> {
    let vitals = scene.here.vitals;
    let highest = |field: Field| scene.highest(|column| column.peak[field]);
    let all = [
        ("highest cpu", Some(percent(highest(CPU)))),
        ("load", vitals.load.map(|load| format!("{load:.1}"))),
        ("heat", vitals.heat.map(|heat| format!("{heat:.0}°C"))),
        ("power", vitals.watts.map(|watts| format!("{watts:.0}W"))),
        ("clock", vitals.ghz.map(|ghz| format!("{ghz:.1}GHz"))),
        ("highest memory", Some(bytes(highest(MEMORY)))),
        ("free memory", vitals.free.map(bytes)),
        ("file cache", vitals.cached.map(bytes)),
    ];
    let known = |(word, value): (_, Option<String>)| Some((word, value?));
    all.into_iter().filter_map(known).collect()
}

/// Who has the most, beside the graphs of the machine: by processor, then by memory, and on a high page
/// also by disk and network.
fn who(app: &App, buf: &mut Buffer, area: Rect, p: &Places, scene: &Scene) {
    let left = p.end.saturating_sub(p.rest + 1);
    if left < 18 {
        return;
    }
    let is_wide = left >= 50;
    let fields: &[Field] = if is_wide { &[CPU, MEMORY] } else { &[CPU] };
    let each = left / fields.len() as u16;
    let spot = |n: usize, y: u16| Rect {
        x: p.rest + n as u16 * each,
        y,
        width: each - 2,
        height: area.bottom().saturating_sub(y),
    };
    let mut deep = 0;
    for (n, field) in fields.iter().enumerate() {
        let list = track::who(&app.model, *field, &scene.here);
        deep = deep.max(list.len() as u16 + 1);
        track::names(buf, spot(n, area.y), &list, *field);
    }
    if !is_wide || area.height < deep + 4 {
        return;
    }
    for (n, track) in [Track::Disk, Track::Network].into_iter().enumerate() {
        let title = spot(n, area.y + deep);
        let text = ["DISK", "NETWORK"][n];
        bold(buf, title.x, title.y, title.width, text, HIGH);
        let spot = spot(n, title.y + 1);
        if track == Track::Network && !app.model.knows_network() {
            put(
                buf,
                spot.x,
                spot.y,
                spot.width,
                "not known without the agent",
                DIM,
            );
            continue;
        }
        for (list, spot) in track::who_each_way(&app.model, track, &scene.here)
            .iter()
            .zip(track::halves(spot))
        {
            track::names(buf, spot, list, READ);
        }
    }
}

/// Of a picked process the own part is bright, and the rest of its group is less so.
fn own_part(app: &App, field: Field, scene: &Scene, all: &mut [Pile]) {
    let (Some(Pick::Row(Key::Process(pid))), Some(id)) = (&app.picked, app.lit()) else {
        return;
    };
    for (pile, column) in all.iter_mut().zip(&scene.columns) {
        let whole = column.group(id)[field];
        if let Some((color, size)) = pile.first().copied()
            && color != ZERO
            && whole > 0.0
        {
            let part = (column.process(*pid)[field] / whole).clamp(0.0, 1.0);
            pile[0] = (mix(color, WELL, 0.45), size * (1.0 - part));
            pile.insert(0, (color, size * part));
        }
    }
}

fn rows(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    p: &Places,
    table: &Table,
    scene: &Scene,
    each: u16,
) {
    let lines = table.lines;
    if lines.is_empty() {
        p.ground(buf, area.y, 1.min(area.height), HEAD);
        let room = p.name + 20;
        put(buf, p.x + 2, area.y, room, "Nothing to show here.", TEXT);
        return;
    }
    let full = [CPU, MEMORY].map(|field| track::row_full(&app.model, scene, field));
    let fits = usize::from(area.height / each);
    let first = app.top.min(lines.len());
    let shown = first..(first + fits).min(lines.len());
    for (y, n) in (area.y..).step_by(each.into()).zip(shown.clone()) {
        let spot = Rect {
            y,
            height: each,
            ..area
        };
        row(app, buf, spot, p, table, n);
    }
    let used = Rect {
        height: shown.len() as u16 * each,
        ..area
    };
    for well in [p.cpu, p.memory] {
        let Rect { x, width, .. } = well;
        scene.axis.lines(buf, Rect { x, width, ..used });
    }
    // Graphs that go on over several rows are drawn once over all of them.
    let mut n = shown.start;
    while n < shown.end {
        let mut to = n + 1;
        while to < shown.end && lines[to].lanes == Lanes::Above {
            to += 1;
        }
        let spot = Rect {
            y: area.y + (n - shown.start) as u16 * each,
            height: (to - n) as u16 * each,
            ..area
        };
        let above = lines[..=n].iter().rev();
        if let Some(line) = above.clone().find(|line| line.lanes != Lanes::Above) {
            graphs(app, buf, spot, p, scene, line, full);
        }
        n = to;
    }
}

fn row(app: &mut App, buf: &mut Buffer, spot: Rect, p: &Places, table: &Table, n: usize) {
    let line = &table.lines[n];
    let (y, end) = (spot.y, p.x + p.name);
    let is_on = app.picked.as_ref() == Some(&line.pick);
    // Groups are a little lighter than what is in them.
    let color = match line.arrow {
        _ if is_on => LIT,
        Some(_) if line.is_head => mix(HEAD, LIT, 0.4),
        _ => HEAD,
    };
    p.ground(buf, y, spot.height, color);
    app.hit(spot, Hit::Pick(line.pick.clone()));
    let own = line.group.and_then(|id| app.model.groups[id].hue);
    if own.is_some() {
        for y in spot.top()..spot.bottom() {
            dot(buf, p.x, y, "▌", hue(own));
        }
    }
    let mut x = put(buf, p.x + 1, y, p.name / 2, &line.before, DIM);
    if let Some(is_folded) = line.arrow {
        let arrow = Rect::new(x.saturating_sub(1), y, 3, 1);
        app.hit(arrow, Hit::Fold(line.pick.clone()));
        dot(buf, x, y, if is_folded { "▶" } else { "▼" }, HIGH);
        x += 2;
    }
    let tone = match own {
        _ if is_on => HIGH,
        _ if line.instead.is_some() => WARN,
        _ if line.is_faint => DIM,
        // Below the name of their group they need no color of their own.
        _ if !line.is_head => TEXT,
        own => name(own),
    };
    let others = table.lines.iter().map(|line| line.name.as_str());
    let text = apart(&line.name, end.saturating_sub(x), others);
    let from = x;
    x = if line.is_head {
        bold(buf, x, y, end - x, &text, tone)
    } else {
        put(buf, x, y, end - x, &text, tone)
    };
    if spot.height > 1 {
        put(buf, from, y + 1, end - from, &line.note, DIM);
    } else if x + 3 < end {
        put(buf, x + 1, y, end - x - 1, &line.note, DIM);
    }
    if let Some(text) = &line.instead {
        put(buf, p.cpu.x + 1, y, p.cpu.width, text, WARN);
    }
    if let Some(used) = &line.used {
        let cpu = line.cpu.clone().unwrap_or_else(|| {
            let is_some = used[CPU] >= 0.05;
            if is_some {
                percent(used[CPU])
            } else {
                "·".into()
            }
        });
        let memory = if used[MEMORY] >= 1.0 {
            bytes(used[MEMORY])
        } else {
            "·".into()
        };
        for (end, text) in [(p.cpu.x - 1, cpu), (p.memory.x - 1, memory)] {
            let color = if text == "·" { DIM } else { HIGH };
            right(buf, end, y, &text, color);
        }
        flows(buf, y, p, used, spot.height, app.model.knows_network());
    }
    for ((x, width, head), text) in p.rest(table.heads).zip(&line.cells) {
        let color = match line.is_head {
            _ if is_on => HIGH,
            true => TEXT,
            false => DIM,
        };
        if head.is_right {
            right(buf, x + width, y, text, color);
        } else {
            put(buf, x, y, width, text, color);
        }
    }
}

/// Disk and network of a row. In a high one, both ways by themselves.
fn flows(buf: &mut Buffer, y: u16, p: &Places, used: &Use, rows: u16, knows_network: bool) {
    for (end, pair) in [(p.disk, [READ, WRITE]), (p.network, [UP, DOWN])] {
        if pair[0] == UP && !knows_network {
            right(buf, end, y, "-", DIM);
            continue;
        }
        let mut say = |y: u16, value: f64, sign: Option<&str>| {
            if value < 1.0 {
                right(buf, end, y, "·", DIM);
                return;
            }
            right(
                buf,
                end,
                y,
                &bytes(value),
                if rows > 1 { HIGH } else { TEXT },
            );
            if let Some(sign) = sign {
                dot(buf, end - 5, y, sign, DIM);
            }
        };
        let [a, b] = pair.map(|field| used[field]);
        if rows == 1 || a + b < 1.0 {
            say(y, a + b, None);
        } else {
            say(y, a, Some("↑"));
            say(y + 1, b, Some("↓"));
        }
    }
}

/// Both graphs of a row, or of several that belong together.
fn graphs(
    app: &mut App,
    buf: &mut Buffer,
    spot: Rect,
    p: &Places,
    scene: &Scene,
    line: &Line,
    full: [f64; 2],
) {
    let used: Vec<Use> = match &line.lanes {
        Lanes::Group(id) => {
            let columns = scene.columns.iter();
            columns.map(|column| column.group(*id)).collect()
        }
        Lanes::Processes(pids) => {
            let sum = |column: &std::rc::Rc<crate::model::Column>| {
                let mut sum = Use::default();
                for pid in pids {
                    add(&mut sum, &column.process(*pid), 1.0);
                }
                sum
            };
            scene.columns.iter().map(sum).collect()
        }
        Lanes::Above | Lanes::None => return,
    };
    let paint = hue(line.group.and_then(|id| app.model.groups[id].hue));
    let wells = [
        (CPU, p.cpu, paint),
        (MEMORY, p.memory, track::deeper(paint)),
    ];
    for (n, (field, well, paint)) in wells.into_iter().enumerate() {
        let graph = Rect {
            y: spot.y,
            height: spot.height,
            ..well
        };
        let all = track::lane(scene, field, &used, full[n], paint);
        let stand = Stand {
            fades: !scene.is_past,
            ..Stand::default()
        };
        piles(buf, graph, &all, stand);
    }
}
