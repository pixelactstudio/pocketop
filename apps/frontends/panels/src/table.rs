//! The list of all pages with rows: a name, then the processor and the memory, each as a graph with its
//! number, then disk and network as numbers. The last row says more about the one that is picked.

use kit::rows::Sort;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::grid::{Air, halves, pad, surface};
use crate::layers::{self, What};
use crate::model::{Gid, Use, add};
use crate::paint::*;
use crate::piles::{Stand, piles};
use crate::processes;
use crate::resource;
use crate::scene::Scene;
use crate::words::{apart, bytes, long, percent, width};

/// What the graphs of a row show.
#[derive(Debug, Clone, PartialEq)]
pub enum Lanes {
    Group(Gid),
    Processes(Vec<u32>),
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
            before: " ".into(),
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
    /// Rows of each line.
    pub each: u16,
    /// In high rows the note stands below the name. Otherwise all words of a row are on its floor.
    pub is_stacked: bool,
}

/// The rows of the two panels on top of a page, and those that are left for its list.
fn tops(body: Rect) -> (u16, u16) {
    let around = Air::new(body).around();
    let top = match body.height {
        0..18 => 0,
        18..26 => 4,
        26..54 => (body.height / 6).clamp(5, 8),
        _ => (body.height / 5).clamp(10, 16),
    };
    let above = if top > 0 { top + around } else { 0 };
    let room = body.height.saturating_sub(above + around / 2 * 2);
    (top, room)
}

/// The rows of a list: each line, the names of the columns above, and what is picked below.
fn wanted(lines: usize, each: u16) -> u16 {
    let lines = u16::try_from(lines).unwrap_or(u16::MAX).max(1);
    lines.saturating_mul(each).saturating_add(2)
}

/// How high the lines of a page can be, so that a short list does not leave a hole.
pub fn rows_of_each(body: Rect, lines: usize, most: u16) -> u16 {
    let (_, room) = tops(body);
    let mut all = (1..=most).rev();
    all.find(|each| wanted(lines, *each) <= room).unwrap_or(1)
}

/// The places of all columns.
#[derive(Clone, Copy)]
pub struct Places {
    x: u16,
    name: u16,
    cpu: Rect,
    memory: Rect,
    /// Cells of a number after its graph.
    number: u16,
    disk: u16,
    network: u16,
    rest: u16,
    end: u16,
}

impl Places {
    pub fn new(panel: Rect, least: u16) -> Self {
        let pad = pad(panel);
        let (name, number, flow) = match panel.width {
            0..100 => (21, 6, 6),
            100..125 => (26, 6, 7),
            125..160 => (28, 6, 8),
            _ => (34, 7, 9),
        };
        let inner = panel.width.saturating_sub(pad * 2);
        let gap = 1 + u16::from(panel.width >= 100);
        let fixed = name + (number + gap) * 2 + flow * 2 + least;
        let graph = (inner.saturating_sub(fixed) / 2).clamp(6, 64);
        let cpu = Rect {
            x: panel.x + pad + name,
            width: graph,
            ..panel
        };
        let memory = Rect {
            x: cpu.right() + number + gap,
            ..cpu
        };
        // Without more columns, the last number stands at the end of the panel.
        let disk = if least > 0 {
            memory.right() + number + flow
        } else {
            panel.right().saturating_sub(pad + flow)
        };
        Self {
            x: panel.x + pad,
            name,
            cpu,
            memory,
            number,
            disk,
            network: disk + flow,
            rest: disk + flow + 2,
            end: panel.right().saturating_sub(pad),
        }
    }

    pub fn graph(&self) -> u16 {
        self.cpu.width
    }

    /// The places of the last columns, as far as there is room.
    fn rest<'a>(&self, heads: &'a [Head]) -> impl Iterator<Item = (u16, u16, &'a Head)> + use<'a> {
        let (mut x, end) = (self.rest, self.end);
        heads.iter().map_while(move |head| {
            let left = end.saturating_sub(x);
            let width = if head.width == 0 { left } else { head.width };
            let from = x;
            x += width + 2;
            (width <= left && width >= 4).then_some((from, width, head))
        })
    }
}

/// A page with a list: two panels of the same width for the processor and the memory, and below them the
/// list on its own panel. `lines` is how many there are with nothing folded and nothing filtered, so that
/// the page does not jump. When there is more room, the graphs grow. Returns the row after all of it.
pub fn page(app: &mut App, buf: &mut Buffer, body: Rect, table: &Table, lines: usize) -> u16 {
    let around = Air::new(body).around();
    let (mut top, room) = tops(body);
    let list = wanted(lines, table.each).min(room);
    if top > 0 {
        top += (room - list).min(8);
    }
    let half = around / 2;
    let mut y = body.y + half;
    if top > 0 {
        for (panel, what) in halves(body).into_iter().zip([What::Cpu, What::Memory]) {
            let panel = Rect {
                y,
                height: top,
                ..panel
            };
            surface(buf, panel, half > 0);
            let grid = crate::grid::Grid::new(panel);
            let scene = Scene::live(&app.model, grid.width);
            resource::draw(app, buf, panel, grid, &scene, what, top > 5);
        }
        y += top + around;
    }
    let panel = Rect {
        y,
        height: list.min((body.bottom() - half).saturating_sub(y)),
        ..body
    };
    surface(buf, panel, half > 0);
    let scene = Scene::live(&app.model, Places::new(panel, table.least).graph());
    self::list(app, buf, panel, table, &scene);
    panel.bottom() + half
}

/// The rows on a panel that is already there, over the times of a scene with the width of
/// [`Places::graph`].
pub fn list(app: &mut App, buf: &mut Buffer, panel: Rect, table: &Table, scene: &Scene) {
    if panel.height < 2 {
        return;
    }
    let p = Places::new(panel, table.least);
    let has_more = panel.height >= 8;
    let rows = Rect {
        y: panel.y + 1,
        height: panel.height - 1 - u16::from(has_more),
        ..panel
    };
    let fits = usize::from(rows.height / table.each.max(1));
    if !scene.is_past {
        app.order = table.lines.iter().map(|line| line.pick.clone()).collect();
    }
    let at = table
        .lines
        .iter()
        .position(|line| app.picked.as_ref() == Some(&line.pick));
    app.keep(at, table.lines.len(), fits);
    heads(app, buf, panel.y, &p, table, scene);
    if table.lines.is_empty() {
        put(buf, p.x + 1, rows.y, 40, "Nothing to show here.", TEXT);
        return;
    }
    body(app, buf, rows, &p, table, scene, fits);
    if !has_more {
        return;
    }
    let line = Rect {
        y: panel.bottom() - 1,
        height: 1,
        ..panel
    };
    if let Some((name, color, text)) = processes::more(app) {
        fill(buf, line, HEAD);
        let x = bold(buf, p.x + 1, line.y, 40, &name, color) + 2;
        put(buf, x, line.y, p.end.saturating_sub(x), &text, TEXT);
    } else if table.lines.len() > fits {
        out_of_sight(app, buf, line, &p, table, fits);
    }
}

/// How much is in the rows that have no room.
fn out_of_sight(app: &App, buf: &mut Buffer, line: Rect, p: &Places, table: &Table, fits: usize) {
    let shown = app.top..app.top + fits;
    let hidden = table.lines.iter().enumerate();
    let hidden = hidden.filter(|(n, line)| line.is_head && !shown.contains(n));
    let hidden: Vec<&Line> = hidden.map(|one| one.1).collect();
    if hidden.is_empty() {
        return;
    }
    let mut sum = Use::default();
    for used in hidden.iter().filter_map(|line| line.used.as_ref()) {
        add(&mut sum, used, 1.0);
    }
    let text = format!("{} more", hidden.len());
    put(buf, p.x + 3, line.y, p.name - 3, &text, DIM);
    let is_time = hidden.iter().any(|line| line.cpu.is_some());
    let memory = bytes(What::Memory.of(&sum));
    right(buf, p.memory.right() + p.number, line.y, &memory, DIM);
    if !is_time {
        let cpu = percent(What::Cpu.of(&sum));
        right(buf, p.cpu.right() + p.number, line.y, &cpu, DIM);
    }
}

/// The words over the columns. A click sorts by them.
fn heads(app: &mut App, buf: &mut Buffer, y: u16, p: &Places, table: &Table, scene: &Scene) {
    let after = bold(buf, p.x, y, p.name - 1, table.title, HIGH);
    let all = table.lines.len();
    if all > app.fits {
        let text = format!("{}–{} of {all}", app.top + 1, app.top + app.fits);
        let room = (p.x + p.name).saturating_sub(after + 2);
        if width(&text) <= room {
            put(buf, after + 1, y, room, &text, DIM);
        }
    }
    let can_sort = !scene.is_past;
    if can_sort {
        app.hit(Rect::new(p.x, y, p.name, 1), Hit::Sort(Sort::Name));
    }
    let time = if scene.is_past {
        long((scene.axis.step * f64::from(scene.axis.width)) as i64)
    } else {
        "4 minutes".into()
    };
    // Amounts of a whole time are sums, and the others are of now.
    let is_sum = scene.is_past && scene.axis.cursor.is_none();
    for (well, what, sort) in [
        (p.cpu, What::Cpu, Sort::Cpu),
        (p.memory, What::Memory, Sort::Memory),
    ] {
        let is_on = can_sort && app.rows.sort == sort;
        let title = what.title();
        let next = if is_on {
            bold(buf, well.x, y, well.width, title, HIGH)
        } else {
            put(buf, well.x, y, well.width, title, TEXT)
        } + 1;
        let full = format!(
            "up to {}",
            what.amount(layers::row_full(&app.model, scene, what))
        );
        let room = (well.right() + 1).saturating_sub(next);
        let texts = [format!("{full} in {time}"), full];
        if let Some(text) = texts.iter().find(|text| width(text) <= room) {
            put(buf, next, y, room, text, DIM);
        }
        let end = well.right() + p.number;
        let word = match (is_sum, what) {
            (true, What::Cpu) => "time",
            (true, _) => "mean",
            _ if scene.is_past => "then",
            _ => "now",
        };
        right(buf, end, y, word, if is_on { HIGH } else { DIM });
        if can_sort {
            app.hit(Rect::new(well.x, y, end - well.x, 1), Hit::Sort(sort));
        }
    }
    let is_narrow = p.network - p.disk < 8;
    let network = if is_narrow { "net" } else { "network" };
    for (end, text, sort) in [
        (p.disk, "disk", Sort::Disk),
        (p.network, network, Sort::Network),
    ] {
        if can_sort && app.rows.sort == sort {
            right_bold(buf, end, y, text, HIGH);
        } else {
            right(buf, end, y, text, DIM);
        }
        if can_sort {
            let long = width(text);
            app.hit(Rect::new(end - long, y, long, 1), Hit::Sort(sort));
        }
    }
    for (x, width, head) in p.rest(table.heads) {
        if head.is_right {
            right(buf, x + width, y, head.text, DIM);
        } else {
            put(buf, x, y, width, head.text, DIM);
        }
    }
}

fn body(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    p: &Places,
    table: &Table,
    scene: &Scene,
    fits: usize,
) {
    let each = table.each.max(1);
    let full = [What::Cpu, What::Memory].map(|what| layers::row_full(&app.model, scene, what));
    let shown = table.lines.iter().skip(app.top).take(fits);
    let used = Rect {
        height: shown.len() as u16 * each,
        ..area
    };
    for well in [p.cpu, p.memory] {
        let Rect { x, width, .. } = well;
        scene.axis.lines(buf, Rect { x, width, ..used });
    }
    for (y, line) in (area.y..).step_by(each.into()).zip(shown) {
        let spot = Rect {
            y,
            height: each,
            ..area
        };
        row(app, buf, spot, p, table, line);
        graphs(app, buf, spot, p, scene, line, full);
    }
    for well in [p.cpu, p.memory] {
        let Rect { x, width, .. } = well;
        scene.axis.cursor(buf, Rect { x, width, ..used });
    }
}

fn row(app: &mut App, buf: &mut Buffer, spot: Rect, p: &Places, table: &Table, line: &Line) {
    let end = p.x + p.name - 1;
    // The numbers stand beside the note, or on the floor of the graphs.
    let (y, floor) = if table.is_stacked {
        (spot.y, spot.y + spot.height.min(2) - 1)
    } else {
        (spot.bottom() - 1, spot.bottom() - 1)
    };
    let is_on = app.picked.as_ref() == Some(&line.pick);
    if is_on {
        ground(buf, spot, LIT);
    } else if line.arrow == Some(false)
        && spot.height == 1
        && !matches!(line.lanes, Lanes::Processes(_))
    {
        // An open group stands out from what is in it. A tree has branches for that.
        ground(buf, spot, HEAD);
    }
    app.hit(spot, Hit::Pick(line.pick.clone()));
    let own = line.group.and_then(|id| app.model.groups[id].hue);
    if own.is_some() {
        for y in spot.top()..spot.bottom() {
            dot(buf, p.x, y, "▌", hue(own));
        }
    }
    let mut x = put(buf, p.x + 1, y, p.name / 2, &line.before, DIM);
    if let Some(is_folded) = line.arrow {
        let arrow = Rect::new(x.saturating_sub(1), y, 3, spot.height);
        app.hit(arrow, Hit::Fold(line.pick.clone()));
        dot(buf, x, y, if is_folded { "▸" } else { "▾" }, HIGH);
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
        bold(buf, x, y, end.saturating_sub(x), &text, tone)
    } else {
        put(buf, x, y, end.saturating_sub(x), &text, tone)
    };
    if floor > y {
        put(buf, from, floor, end.saturating_sub(from), &line.note, DIM);
    } else if x + 1 + width(&line.note).min(4) <= end {
        put(buf, x + 1, y, end - x - 1, &line.note, DIM);
    }
    let y = floor;
    if let Some(text) = &line.instead {
        put(buf, p.cpu.x, y, p.cpu.width, text, WARN);
    }
    if let Some(used) = &line.used {
        numbers(app, buf, y, p, line, used);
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

fn numbers(app: &App, buf: &mut Buffer, y: u16, p: &Places, line: &Line, used: &Use) {
    let amount = |value: f64| {
        if value >= 1.0 {
            bytes(value)
        } else {
            "·".into()
        }
    };
    let cpu = line.cpu.clone().unwrap_or_else(|| {
        let value = What::Cpu.of(used);
        if value >= 0.05 {
            percent(value)
        } else {
            "·".into()
        }
    });
    let network = if app.model.knows_network() || line.cpu.is_some() {
        amount(What::Network.of(used))
    } else {
        "-".into()
    };
    for (end, text, tone) in [
        (p.cpu.right() + p.number, cpu, HIGH),
        (
            p.memory.right() + p.number,
            amount(What::Memory.of(used)),
            HIGH,
        ),
        (p.disk, amount(What::Disk.of(used)), TEXT),
        (p.network, network, TEXT),
    ] {
        let is_nothing = matches!(text.as_str(), "·" | "-");
        right(buf, end, y, &text, if is_nothing { DIM } else { tone });
    }
}

/// Both graphs of a row.
fn graphs(
    app: &App,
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
        Lanes::None => return,
    };
    let paint = hue(line.group.and_then(|id| app.model.groups[id].hue));
    let is_back = app.lit().is_some() && app.lit() != line.group;
    let paint = if is_back {
        mix(paint, PANEL, 0.5)
    } else {
        paint
    };
    for (n, (what, well, paint)) in [
        (What::Cpu, p.cpu, paint),
        (What::Memory, p.memory, layers::deeper(paint)),
    ]
    .into_iter()
    .enumerate()
    {
        if n == 0 && line.instead.is_some() {
            continue;
        }
        let graph = Rect {
            y: spot.y,
            height: spot.height,
            ..well
        };
        let all = layers::lane(scene, what, &used, full[n], paint);
        let stand = Stand {
            fades: !scene.is_past,
            ..Stand::default()
        };
        piles(buf, graph, &all, stand);
    }
}
