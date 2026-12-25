//! The live page: the machine as tracks over one time, and its programs as tracks below them.

use kit::rows::{Key, Sort};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Page, Pick, Size, Track};
use crate::facts::kind_of;
use crate::machine::{self, Cores};
use crate::model::{CPU, DOWN, Gid, Kind, MEMORY, Program, READ, UP, Use, WRITE, add};
use crate::paint::*;
use crate::piles::{Stand, piles};
use crate::processes::order_words;
use crate::scene::{Cols, Scene};
use crate::table::{self, Lanes, Line, Table};
use crate::track::{self, amount};
use crate::words::{apart, bytes, count, per_second, percent, to_seconds, width};

/// A track with its place on a page.
#[derive(Clone, Copy)]
pub struct Place {
    pub track: Track,
    /// Rows of its graph, and of the drives or adapters below it.
    pub rows: u16,
    pub shelf: u16,
    /// Half a row of air above it.
    pub has_air: bool,
}

impl Place {
    pub fn height(&self) -> u16 {
        self.rows + self.shelf + u16::from(self.has_air)
    }
}

/// Folded tracks stand together, without air.
pub fn air(app: &App, places: &mut [Place]) {
    let mut is_line = false;
    for (n, place) in places.iter_mut().enumerate() {
        let was_line = std::mem::replace(&mut is_line, app.size(place.track) == Size::Line);
        place.has_air = n == 0 || !(was_line && is_line);
    }
}

pub fn height(places: &[Place]) -> u16 {
    places.iter().map(Place::height).sum()
}

/// Draws the tracks of the machine, from top to bottom. Returns where they end.
pub fn tracks(
    app: &mut App,
    buf: &mut Buffer,
    body: Rect,
    cols: Cols,
    scene: &Scene,
    places: &[Place],
) -> u16 {
    let mut y = body.y;
    for place in places {
        let Place { track, rows, .. } = *place;
        let area = Rect {
            y,
            height: place.height(),
            ..body
        };
        if area.bottom() > body.bottom() {
            break;
        }
        y = area.bottom();
        let is_on = app.picked == Some(Pick::Track(track));
        let area = track::surface(buf, area, cols, scene, is_on, place.has_air);
        let spot = Rect {
            height: rows,
            ..area
        };
        let head = Rect {
            width: cols.head,
            ..spot
        };
        app.hit(head, Hit::Pick(Pick::Track(track)));
        if scene.is_past {
            app.hit(cols.chart(spot), Hit::Chart);
        } else if !matches!(track, Track::Cores | Track::Cards) {
            app.live_graph(cols.chart(spot), &scene.axis);
        }
        match track {
            Track::Cpu | Track::Memory => machine::stacked(app, buf, spot, cols, scene, track),
            Track::Disk | Track::Network => machine::flow(app, buf, spot, cols, scene, track),
            Track::Cards => machine::cards(app, buf, spot, cols, scene),
            Track::Cores => {
                let kind = cores(app, cols, body.height);
                machine::cores(app, buf, spot, cols, scene, kind);
            }
            Track::Events => {}
        }
        if place.shelf > 0 {
            let shelf = Rect {
                y: spot.bottom(),
                height: place.shelf,
                ..area
            };
            machine::shelf(app, buf, shelf, scene, track);
        }
    }
    y
}

fn cores(app: &App, cols: Cols, room: u16) -> Cores {
    let is_tall = app.size(Track::Cores) == Size::Tall;
    let width = machine::cores_width(cols);
    Cores::new(app.model.cores, width, room >= 57, is_tall)
}

/// The places of all tracks, and how many rows each program gets.
fn plan(app: &App, cols: Cols, room: u16, wants: u16) -> (Vec<Place>, u16) {
    let is_small = room < 30;
    let share = |part: f64, least: u16, most: u16| {
        ((f64::from(room) * part).round() as u16).clamp(least, most)
    };
    let memory = share(0.095, 2, 9);
    let across = cols.end - cols.x;
    let mut places: Vec<Place> = Vec::new();
    for track in app.tracks() {
        let size = app.size(track);
        let mut rows = match track {
            Track::Cpu => share(0.14, 3, 12),
            Track::Memory => memory,
            Track::Cards if room < 58 && size != Size::Tall => 1,
            Track::Cards => app.model.now.gpus.len() as u16,
            Track::Cores => cores(app, cols, room).rows(app.model.cores),
            _ => (memory / 2 * 2).max(2),
        };
        let mut shelf = machine::shelf_rows(app, across, track);
        if is_small && size != Size::Tall {
            shelf = 0;
            rows = if track == Track::Cores {
                1
            } else {
                rows.min(4)
            };
        }
        match size {
            Size::Line => (rows, shelf) = (1, 0),
            Size::Tall if !matches!(track, Track::Cores | Track::Cards) => rows = rows * 2 + 2,
            _ => {}
        }
        places.push(Place {
            track,
            rows,
            shelf,
            has_air: true,
        });
    }
    air(app, &mut places);
    if is_small {
        // In the smallest window the cores belong to the processor, and the network to the disk.
        for place in &mut places {
            place.has_air &= !matches!(place.track, Track::Cores | Track::Network);
        }
    }
    // One row stays free between the tracks and the programs.
    let room = room.saturating_sub(u16::from(is_small));
    let is_free = |place: &Place| {
        app.size(place.track) == Size::Normal && !matches!(place.track, Track::Cores | Track::Cards)
    };
    let step = |place: &Place| match place.track {
        Track::Disk | Track::Network => 2,
        _ => 1,
    };
    // The programs need a few rows, and the graphs give them.
    let least = if is_small { 6 } else { wants.min(12) };
    while height(&places) + least > room {
        let free = places.iter_mut();
        let free = free.filter(|place| is_free(place) && place.rows > 2);
        let Some(place) = free.max_by_key(|place| place.rows) else {
            break;
        };
        place.rows -= step(place);
    }
    // Rows that the programs do not need go back, the first ones to make each of them higher.
    let programs = wants.saturating_sub(3) / 2;
    let mut spare = room.saturating_sub(height(&places) + wants);
    let mut each = 2;
    if programs > 0 && spare >= programs {
        each = 3;
        spare -= programs;
    }
    while spare > 1 {
        let before = spare;
        for place in places.iter_mut().filter(|place| is_free(place)) {
            let more = step(place);
            if spare >= more && place.rows < 20 {
                place.rows += more;
                spare -= more;
            }
        }
        if spare == before {
            break;
        }
    }
    if !is_small {
        // What is left over when the programs have their rows.
        let left = room.saturating_sub(height(&places) + 3) % each;
        let first = places.iter_mut().find(|place| is_free(place));
        first.into_iter().for_each(|place| place.rows += left);
    }
    (places, each)
}

/// The programs in the order of the page: those with something to show, and all others.
fn programs(app: &App) -> [Vec<Program>; 2] {
    let model = &app.model;
    let mut all = model.programs.clone();
    let by =
        |of: fn(&Use) -> f64| move |a: &Program, b: &Program| of(&b.long).total_cmp(&of(&a.long));
    match app.rows.sort {
        Sort::Cpu => all.sort_by(by(|used| used[CPU])),
        Sort::Memory => all.sort_by(by(|used| used[MEMORY])),
        Sort::Disk => all.sort_by(by(|used| used[READ] + used[WRITE])),
        Sort::Network => all.sort_by(by(|used| used[DOWN] + used[UP])),
        Sort::Name => all.sort_by_key(|one| model.groups[one.id].name.to_lowercase()),
    }
    let is_busy = |one: &Program| model.groups[one.id].hue.is_some() || one.long[CPU] >= 0.1;
    let (busy, quiet) = all.into_iter().partition(is_busy);
    [busy, quiet]
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let cols = Cols::new(body);
    let scene = Scene::live(&app.model, app.cursor, cols.width);
    app.column = scene.axis.step as i64;
    let all = programs(app);
    // One time over all tracks.
    let when = app.cursor.map(to_seconds);
    let x = cols.words().0;
    put(buf, x, body.y, cols.head - 2, "the last 4 minutes", DIM);
    scene.axis.times(buf, cols.chart, body.y, when.as_deref());
    if cols.who > 0 {
        let text = when.map_or("used by".into(), |when| format!("used by, at {when}"));
        put(buf, cols.right() + 1, body.y, cols.who - 2, &text, DIM);
    }
    let rest = Rect {
        y: body.y + 1,
        height: body.height - 1,
        ..body
    };
    let wants = all[0].len().min(16) as u16 * 2 + 3;
    let (places, each) = plan(app, cols, rest.height, wants);
    let y = tracks(app, buf, rest, cols, &scene, &places);
    if !scene.columns.first().is_some_and(|column| column.is_there) {
        beginning(app, buf, cols, rest.y + 1, &scene);
    }
    let y = (y + u16::from(rest.height < 30)).min(rest.bottom());
    let area = Rect {
        y,
        height: rest.bottom() - y,
        ..rest
    };
    if rest.height < 30 {
        small_list(app, buf, area, all.concat());
    } else {
        list(app, buf, area, cols, &scene, all, each);
    }
}

/// Why the left side of the graphs is empty.
fn beginning(app: &App, buf: &mut Buffer, cols: Cols, y: u16, scene: &Scene) {
    let empty = scene.columns.iter().take_while(|column| !column.is_there);
    let room = (empty.count() as u16).saturating_sub(4);
    let text = if app.has_agent() {
        "Nothing was recorded here."
    } else {
        "Without the agent, the graphs start now."
    };
    if width(text) <= room {
        put(buf, cols.chart + 2, y, room, text, DIM);
    }
}

/// In a low window: one row for each program, with both graphs beside each other.
fn small_list(app: &mut App, buf: &mut Buffer, area: Rect, all: Vec<Program>) {
    if area.height < 2 {
        return;
    }
    let lines: Vec<Line> = all.iter().map(|program| line(app, program)).collect();
    let table = Table {
        title: "PROGRAMS",
        heads: &[],
        lines: &lines,
        least: 0,
    };
    table::small(app, buf, area, &table);
    pick_tracks_too(app);
}

/// The tracks are always in sight, so only the programs scroll.
pub fn pick_tracks_too(app: &mut App) {
    let programs = std::mem::take(&mut app.order);
    let tracks = app.tracks().into_iter().map(Pick::Track);
    app.order = tracks.chain(programs).collect();
}

fn pick_of(app: &App, id: Gid) -> Pick {
    Pick::Row(Key::Group(app.model.groups[id].name.to_string()))
}

/// A program as a row of a table.
pub fn line(app: &App, program: &Program) -> Line {
    let group = &app.model.groups[program.id];
    let mut line = Line::new(pick_of(app, program.id), &group.name);
    line.before = " ".into();
    line.group = Some(program.id);
    line.used = Some(program.now);
    line.lanes = Lanes::Group(program.id);
    line
}

fn list(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    cols: Cols,
    scene: &Scene,
    [mut shown, quiet]: [Vec<Program>; 2],
    each: u16,
) {
    if area.height < 4 {
        return;
    }
    let (x, end) = cols.words();
    let y = area.y + 1;
    let after = bold(buf, x, y, end - x, "PROGRAMS", HIGH);
    let order = order_words(app.rows.sort);
    if after + 1 + width(order) <= end {
        right(buf, end, y, order, DIM);
    }
    let title = Rect::new(cols.x, y, cols.head, 1);
    app.hit(title, Hit::Key(KeyCode::Char('s')));
    scene.axis.times(buf, cols.chart, y, None);
    flow_heads(buf, cols, y);
    let fits = usize::from((area.height - 3) / each);
    // Free room shows some of the quiet ones too.
    let more = fits.saturating_sub(shown.len()).min(quiet.len());
    shown.extend_from_slice(&quiet[..more]);
    let picks: Vec<Pick> = shown.iter().map(|one| pick_of(app, one.id)).collect();
    app.scroll(picks, fits);
    pick_tracks_too(app);
    let first = app.top;
    let full = [CPU, MEMORY].map(|field| track::row_full(&app.model, scene, field));
    right(buf, cols.chart - 1, y, &amount(CPU, full[0]), DIM);
    let mut spot = Rect {
        y: y + 1,
        height: each,
        ..area
    };
    for program in shown.iter().skip(first).take(fits) {
        let used = match scene.axis.cursor {
            Some(_) => scene.here.group(program.id),
            None => program.now,
        };
        let words = Words {
            cpu: percent(used[CPU]),
            kind: second_line(app, cols, program, &used),
            used,
            is_rate: true,
        };
        program_track(app, buf, spot, cols, scene, program.id, full);
        words_of(app, buf, spot, cols, program.id, &words);
        spot.y += each;
    }
    // What is not in sight, in one line.
    let below = shown.iter().skip(first + fits).chain(&quiet[more..]);
    let hidden: Vec<&Program> = shown.iter().take(first).chain(below).collect();
    let line = Rect { height: 1, ..spot };
    if hidden.is_empty() || line.y >= area.bottom() {
        return;
    }
    fill(buf, line, HEAD);
    let text = count(hidden.len(), "more program", "more programs");
    put(buf, x + 1, line.y, end - x, &text, TEXT);
    let mut sum = Use::default();
    hidden.iter().for_each(|one| add(&mut sum, &one.now, 1.0));
    let mut at = cols.chart;
    for (word, field) in [("cpu", CPU), ("memory", MEMORY)] {
        at = put(buf, at, line.y, 8, word, DIM) + 1;
        at = put(buf, at, line.y, 6, &amount(field, sum[field]), HIGH) + 3;
    }
    let text = "2  see all processes";
    let from = cols.right().saturating_sub(width(text) + 1);
    if from > at {
        put(buf, from, line.y, width(text), text, TEXT);
        bold(buf, from, line.y, 1, "2", KEY);
    }
    app.hit(line, Hit::Page(Page::Processes));
}

/// The heads of the numbers at the end of the programs, on a full screen.
pub fn flow_heads(buf: &mut Buffer, cols: Cols, y: u16) {
    if cols.who > 0 {
        put(buf, cols.right() + 1, y, 10, "disk", DIM);
        right(buf, cols.end - 1, y, "network", DIM);
    }
}

/// What it is. In a window without names at the end, much traffic is said instead.
fn second_line(app: &App, cols: Cols, program: &Program, used: &Use) -> String {
    let disk = used[READ] + used[WRITE];
    let network = used[DOWN] + used[UP];
    match program.pids.len() {
        0 => "ended".into(),
        _ if cols.who == 0 && disk >= 1e6 => format!("disk {}", per_second(disk)),
        _ if cols.who == 0 && network >= 1e5 => format!("network {}", per_second(network)),
        1 if app.model.groups[program.id].kind == Kind::Container => "container".into(),
        _ => kind_of(app, program.id),
    }
}

/// The ground of a program and its two graphs: the processor, and below it the memory.
pub fn program_track(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    cols: Cols,
    scene: &Scene,
    id: Gid,
    full: [f64; 2],
) {
    let pick = pick_of(app, id);
    let is_on = app.picked.as_ref() == Some(&pick);
    track::surface(buf, area, cols, scene, is_on, false);
    let color = hue(app.model.groups[id].hue);
    for y in area.top()..area.bottom() {
        dot(buf, cols.x, y, "▌", color);
    }
    let used: Vec<Use> = scene.columns.iter().map(|one| one.group(id)).collect();
    let graph = cols.chart(area);
    let upper = Rect {
        height: area.height - 1,
        ..graph
    };
    let lower = Rect {
        y: upper.bottom(),
        height: 1,
        ..graph
    };
    let stand = Stand {
        fades: !scene.is_past,
        ..Stand::default()
    };
    let deep = track::deeper(color);
    for (spot, field, color, word) in [(upper, CPU, color, "cpu"), (lower, MEMORY, deep, "mem")] {
        piles(
            buf,
            spot,
            &track::lane(scene, field, &used, full[field], color),
            stand,
        );
        right(buf, cols.chart - 1, spot.bottom() - 1, word, DIM);
    }
    scene.axis.cursor(buf, graph);
    app.hit(area, Hit::Pick(pick));
}

/// What the head of a program says, live or in the past.
pub struct Words {
    pub cpu: String,
    pub kind: String,
    pub used: Use,
    /// Disk and network are per second, and not sums of a whole time.
    pub is_rate: bool,
}

pub fn words_of(app: &App, buf: &mut Buffer, area: Rect, cols: Cols, id: Gid, words: &Words) {
    let (x, end) = cols.words();
    let group = &app.model.groups[id];
    let is_on = app.picked == Some(pick_of(app, id));
    let tone = if is_on { HIGH } else { name(group.hue) };
    let others = app.model.groups.iter().map(|group| &*group.name);
    let text = apart(&group.name, end - x - 8, others);
    bold(buf, x + 1, area.y, end - x - 7, &text, tone);
    right_bold(buf, end, area.y, &words.cpu, HIGH);
    let last = area.bottom() - 1;
    let memory = bytes(words.used[MEMORY]);
    let room = (end - x).saturating_sub(width(&memory) + 2);
    put(buf, x + 1, last, room, &words.kind, DIM);
    right(buf, end, last, &memory, HIGH);
    if cols.who == 0 {
        return;
    }
    let (from, to) = (cols.right() + 1, cols.end - 1);
    let knows_network = !words.is_rate || app.model.knows_network();
    for (pair, left) in [([READ, WRITE], from), ([UP, DOWN], to - 8)] {
        let pair = pair.map(|field| words.used[field]);
        if left != from && !knows_network {
            right(buf, left + 8, area.y, "not known", DIM);
        } else if pair[0] + pair[1] < 1.0 {
            right(buf, left + 8, area.y, "quiet", DIM);
        } else {
            for ((value, sign), y) in pair.into_iter().zip(["↑", "↓"]).zip([area.y, last]) {
                if value >= 1.0 {
                    let text = if words.is_rate {
                        per_second(value)
                    } else {
                        bytes(value)
                    };
                    dot(buf, left, y, sign, TEXT);
                    right(buf, left + 8, y, &text, HIGH);
                }
            }
        }
    }
}
