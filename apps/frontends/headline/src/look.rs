//! A close look at one group or one process: small as the companions of every list, and as a page of
//! its own that is built like the overview.

mod about;

use kit::Trouble;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::cards::corner;
use crate::closer;
use crate::graph::{Pile, fading, mirror};
use crate::grid::{Stack, inside};
use crate::lead::{SCALE, headline, scale};
use crate::live::{Live, axis, height, lines, of_group};
use crate::model::{Gid, Use, What, add};
use crate::paint::{DIM, HIGH, IN, OUT, TEXT, bold, hue, name, put, right_bold, width};
use crate::processes::beside;
use crate::shell::{self, color_of};
use crate::table::{self, Line, OF_PROCESSES, Table, Time};
use crate::words::{ago, bytes, count, hm, long, percent, rate};

struct Subject {
    name: String,
    group: Gid,
    pids: Vec<u32>,
    /// Nothing for a whole group.
    pid: Option<u32>,
}

impl Subject {
    fn new(app: &App, pick: Pick) -> Option<Self> {
        let group = app.group_of(pick)?;
        if let Pick::Process(pid) = pick {
            return Some(Self {
                name: app.model.known(pid)?.name.clone(),
                group,
                pids: vec![pid],
                pid: Some(pid),
            });
        }
        Some(Self {
            name: app.model.groups[group].name.to_string(),
            group,
            pids: app.model.row(group)?.pids.clone(),
            pid: None,
        })
    }

    /// Who it is, in one sentence.
    fn kind(&self, app: &App) -> String {
        let model = &app.model;
        let group = &model.groups[self.group];
        if let Some(process) = self.pid.and_then(|pid| model.known(pid)) {
            let of = if *group.name == *process.name {
                String::new()
            } else {
                format!(" of {}", group.name)
            };
            let runs = if model.process(process.pid).is_some() {
                format!(
                    "runs for {}",
                    ago(model.now.time / 1000 - process.started as i64)
                )
            } else {
                "ended".into()
            };
            return format!("process {}{of}, as {}, {runs}", process.pid, process.user);
        }
        let kind = group.kind.word();
        match self.pids.len() {
            0 => format!("{kind}, ended"),
            n => format!("{kind}, {}", count(n, "process", "processes")),
        }
    }

    /// What to ask about it.
    fn closer(&self, app: &App) -> closer::Subject {
        let only = match self.pids[..] {
            [one] => Some(one),
            _ => None,
        };
        closer::Subject {
            pid: self.pid.or(only),
            service: app.service_of(self.group).map(str::to_owned),
            events: None,
        }
    }

    /// It runs, but its graphs would be empty. Uses the time of the whole graph, so that this does not
    /// change with every breath it takes.
    fn is_idle(&self, app: &App) -> bool {
        let mut used = Use::default();
        for pid in &self.pids {
            add(&mut used, &app.model.used_long(*pid), 1.0);
        }
        used[0] < 0.05 && What::Disk.of(&used) + What::Network.of(&used) < 2048.0
    }

    /// What it used, on the columns of a graph.
    fn used(&self, app: &App, live: &Live) -> Vec<Use> {
        match self.pid {
            Some(pid) => app.model.lane(&[pid], &live.columns),
            None => of_group(&live.columns, self.group),
        }
    }
}

/// Rows with their surface, for the cards below a list. A small window has none.
pub fn rows_of_companions(body: Rect) -> u16 {
    match body.height {
        0..40 => 0,
        40..60 => 9,
        _ => 14,
    }
}

/// Below a list: what the picked row is, and its processor and memory. Where there is much room, also
/// its disk and network, or its log when it hardly uses anything.
pub fn companions(app: &mut App, buf: &mut Buffer, stack: &mut Stack) {
    /// From here on, one row of cards would be too high.
    const TWO_ROWS: u16 = 28;
    /// Enough for one row of cards, when the log stands below it.
    const ABOVE_LOG: u16 = 11;
    let Some(subject) = app.picked.and_then(|pick| Subject::new(app, pick)) else {
        return about::idle(app, buf, stack);
    };
    let rows = stack.left();
    if rows > ABOVE_LOG + 2 {
        let closer = subject.closer(app);
        app.closer.need(&app.api, app.model.now.time, closer);
    }
    let trail = about::trail(app, &subject);
    let is_idle = subject.is_idle(app);
    if rows >= TWO_ROWS && !(is_idle && !trail.is_empty()) {
        let [words, wide] = stack.aside(buf, (rows - 2) * 55 / 100).map(inside);
        about::card(app, buf, words, &subject, &[]);
        // Long lines have room beside the words. The graph then is lower.
        let graph = if trail.is_empty() {
            wide.height
        } else {
            wide.height / 2
        };
        let (cpu, rest) = parted(wide, graph);
        own(app, buf, cpu, What::Cpu, &subject);
        if !trail.is_empty() {
            list_trail(app, buf, rest, &trail);
        }
        let cards = stack.cards(buf, stack.left(), 3).into_iter();
        for (card, what) in cards.zip([What::Memory, What::Disk, What::Network]) {
            own(app, buf, inside(card), what, &subject);
        }
        return;
    }
    let has_log = is_idle && !trail.is_empty() && rows >= ABOVE_LOG + 8;
    let high = if has_log { ABOVE_LOG } else { rows };
    let cards = stack.cards(buf, high, 3);
    let beside: &[Happened] = if has_log { &[] } else { &trail };
    about::card(app, buf, inside(cards[0]), &subject, beside);
    for (card, what) in cards[1..].iter().zip(What::ALL) {
        own(app, buf, inside(*card), what, &subject);
    }
    if has_log {
        let area = inside(stack.panel(buf, stack.left()));
        list_trail(app, buf, area, &trail);
    }
}

/// The upper rows, and the others with a free one between them.
fn parted(area: Rect, rows: u16) -> (Rect, Rect) {
    let rows = rows.min(area.height);
    let y = area.y + rows + 1;
    let rest = Rect {
        y: y.min(area.bottom()),
        height: area.bottom().saturating_sub(y),
        ..area
    };
    (
        Rect {
            height: rows,
            ..area
        },
        rest,
    )
}

fn say(what: What, value: f64) -> String {
    match what {
        What::Cpu => percent(value),
        What::Memory => bytes(value),
        _ => rate(value),
    }
}

/// The highest value, the average, and what it uses now.
struct Sums {
    highest: f64,
    mean: f64,
    now: Use,
}

impl Sums {
    fn new(app: &App, what: What, used: &[Use], live: &Live, subject: &Subject) -> Self {
        let known = used.iter().zip(live.columns.iter());
        let known: Vec<f64> = known
            .filter(|(_, column)| column.is_known)
            .map(|(used, _)| what.of(used))
            .collect();
        let mut now = Use::default();
        for pid in &subject.pids {
            add(&mut now, &app.model.used(*pid), 1.0);
        }
        Self {
            highest: known.iter().copied().fold(0.0, f64::max),
            mean: known.iter().sum::<f64>() / known.len().max(1) as f64,
            now,
        }
    }
}

/// The top of a scale of its own. A tiny amount must not look like a large one.
fn top(what: What, highest: f64) -> f64 {
    match what {
        What::Cpu => highest.max(0.5) * 1.06,
        What::Memory => highest.max(8.0 * 1024.0 * 1024.0) * 1.25,
        _ => highest.max(8.0 * 1024.0) * 1.25,
    }
}

/// One resource, only of this one, on a scale of its own.
fn own(app: &mut App, buf: &mut Buffer, area: Rect, what: What, subject: &Subject) {
    if area.height < 2 {
        return;
    }
    let live = Live::new(&app.model, area.width);
    let used = subject.used(app, &live);
    let Sums { highest, mean, now } = Sums::new(app, what, &used, &live, subject);
    let title = match what {
        What::Cpu => "CPU",
        What::Memory => "MEMORY",
        What::Disk => "DISK",
        What::Network => "NETWORK",
    };
    bold(buf, area.x, area.y, 10, title, HIGH);
    let is_known = what != What::Network || app.has_agent();
    if !is_known {
        put(
            buf,
            area.x,
            area.y + 1,
            area.width,
            "Only the agent knows.",
            TEXT,
        );
        return;
    }
    right_bold(buf, area.right(), area.y, &say(what, what.of(&now)), HIGH);
    // Where in and out stand in what it used.
    let both = match what {
        What::Disk => Some((2, ["read", "written"])),
        What::Network => Some((4, ["down", "up"])),
        _ => None,
    };
    let words = match both {
        Some((first, [up, down])) => [
            (Some(("▲", IN[1])), up, rate(now[first])),
            (Some(("▼", OUT[1])), down, rate(now[first + 1])),
        ],
        None => [
            (None, "highest", say(what, highest)),
            (None, "average", say(what, mean)),
        ],
    };
    let cells = |mark: bool, word: &str, value: &str| {
        let word = if word.is_empty() { 0 } else { width(word) + 1 };
        width(value) + word + if mark { 2 } else { 0 }
    };
    let wide = words.iter();
    let wide = wide.map(|(mark, word, value)| cells(mark.is_some(), word, value));
    let is_narrow = wide.sum::<u16>() >= area.width;
    for (n, (mark, word, value)) in words.into_iter().enumerate() {
        // Without room for both, the arrows say enough, and of two amounts the highest stays.
        if is_narrow && mark.is_none() && n > 0 {
            break;
        }
        let word = if is_narrow && mark.is_some() {
            ""
        } else {
            word
        };
        let long = cells(mark.is_some(), word, &value);
        let mut x = if n == 0 {
            area.x
        } else {
            area.right().saturating_sub(long)
        };
        if let Some((mark, color)) = mark {
            x = put(buf, x, area.y + 1, 1, mark, color) + 1;
        }
        if !word.is_empty() {
            x = put(buf, x, area.y + 1, 10, word, DIM) + 1;
        }
        put(buf, x, area.y + 1, 10, &value, HIGH);
    }
    let graph = Rect {
        y: area.y + 2,
        height: area.height - 2,
        ..area
    };
    if graph.height == 0 {
        return;
    }
    if highest <= 0.0 {
        let long = long(live.columns.len() as i64 * live.step);
        let text = format!("Nothing in the last {long}.");
        put(buf, graph.x, graph.y, graph.width, &text, DIM);
        return;
    }
    lines(buf, graph, &live);
    let full = if let Some((first, _)) = both {
        let highest = used.iter().map(|used| used[first].max(used[first + 1]));
        let full = top(what, highest.fold(0.0, f64::max));
        let part = |value| height(what, value, full);
        let all = used
            .iter()
            .map(|used| (part(used[first]), part(used[first + 1])));
        mirror(buf, graph, &all.collect::<Vec<_>>());
        full
    } else {
        let color = hue(app.model.groups[subject.group].hue);
        let full = top(what, highest);
        let all = used.iter().map(|used| vec![(color, what.of(used) / full)]);
        fading(buf, graph, &all.collect::<Vec<Pile>>());
        full
    };
    corner(buf, graph, &say(what, full));
    app.hit(graph, Hit::Live(live.from, live.step));
}

/// The page of one group or process.
pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool) {
    let Some(subject) = app.look.and_then(|pick| Subject::new(app, pick)) else {
        // It ended, and left the graphs.
        app.leave();
        app.said = Some("It has ended.".into());
        return;
    };
    let closer = subject.closer(app);
    app.closer.need(&app.api, app.model.now.time, closer);

    let is_wide = body.width >= 170;
    let others = beside(app, subject.group, subject.pid);
    let facts = about::facts(app, &subject);
    let trail = about::trail(app, &subject);
    // Nothing runs beside it: then the words have the whole place below.
    let is_alone = others.is_empty();
    let table = others.len().max(1) as u16 + 1;
    let panels = if is_wide || !airy {
        3
    } else {
        5 - u16::from(is_alone)
    };
    let rows = body.height - Stack::extra(panels, airy);
    let happened = (trail.len() as u16 + 1).clamp(2, 12);
    let (words, trails, below) = if is_wide {
        let words = about::rows(&facts, body.width / 3 - 4);
        let beside = if is_alone { 0 } else { table + 1 };
        let below = words.max(beside + happened);
        (0, 0, below.min(rows * 45 / 100).max(8))
    } else if airy {
        let words = about::rows(&facts, body.width - 4).min(10);
        if is_alone {
            (words, 0, happened)
        } else {
            (words, happened.min(5), table.min(rows * 34 / 100).max(4))
        }
    } else {
        (0, 0, table.min(rows / 3).max(3))
    };
    let graphs = rows.saturating_sub(words + trails + below);
    let cards = (graphs * if is_wide { 32 } else { 38 } / 100).max(4);
    let mut stack = Stack::new(body, airy);
    let area = stack.panel(buf, graphs.saturating_sub(cards));
    lead(app, buf, inside(area), &subject);
    let areas = stack.cards(buf, cards, 3).into_iter();
    for (card, what) in areas.zip([What::Memory, What::Disk, What::Network]) {
        own(app, buf, inside(card), what, &subject);
    }
    if is_alone {
        app.scroll(Vec::new(), 1);
    }
    let title = if subject.pid.is_some() {
        "BESIDE IT"
    } else {
        "PROCESSES"
    };
    if is_wide {
        let [left, right] = stack.aside(buf, stack.left());
        about::list(buf, inside(left), &facts);
        if is_alone {
            return list_trail(app, buf, inside(right), &trail);
        }
        // Long lines of a log have room below the table, but not beside it.
        let (upper, lower) = parted(right, table.min(right.height.saturating_sub(4)));
        list_others(app, buf, upper, title, &others);
        return list_trail(app, buf, inside(lower), &trail);
    }
    if airy {
        let area = stack.panel(buf, words);
        about::list(buf, inside(area), &facts);
        let rows = if is_alone { stack.left() } else { trails };
        let area = stack.panel(buf, rows);
        list_trail(app, buf, inside(area), &trail);
    }
    if !is_alone {
        let area = stack.panel(buf, stack.left());
        list_others(app, buf, area, title, &others);
    } else if !airy {
        let area = stack.panel(buf, stack.left());
        about::list(buf, inside(area), &facts);
    }
}

fn list_others(app: &mut App, buf: &mut Buffer, area: Rect, title: &str, lines: &[Line]) {
    let table = Table {
        names: 30,
        word: "",
        columns: &OF_PROCESSES,
        time: Time::Live,
        lines,
        empty: "",
    };
    table::draw(app, buf, area, table);
    bold(buf, inside(area).x, area.y, 20, title, HIGH);
}

fn lead(app: &mut App, buf: &mut Buffer, area: Rect, subject: &Subject) {
    if area.height == 0 {
        return;
    }
    let what = What::Cpu;
    let live = Live::new(&app.model, area.width - SCALE);
    let used = subject.used(app, &live);
    let Sums { highest, mean, now } = Sums::new(app, what, &used, &live, subject);
    let full = top(what, highest);
    let own = app.model.groups[subject.group].hue;

    let x = bold(buf, area.x, area.y, 50, &subject.name, name(own)) + 2;
    let mut end = area.right();
    let mut controls = Vec::new();
    if subject.pids.len() == 1 {
        controls.push(("x", "end it", Hit::End));
    }
    if app.service().is_some() {
        controls.push(("r", "restart it", Hit::Restart));
    }
    for (key, text, hit) in controls {
        end = end.saturating_sub(width(key) + width(text) + 3);
        shell::button(app, buf, end, area.y, key, text, hit);
        end = end.saturating_sub(1);
    }
    let room = end.saturating_sub(x + 1);
    let x = put(buf, x, area.y, room, &subject.kind(app), TEXT) + 2;
    let number = percent(now[0]);
    if area.height < 6 {
        // No room for large digits and a graph.
        let room = |x| end.saturating_sub(x + 1);
        let x = bold(buf, x, area.y, room(x), &number, HIGH) + 1;
        put(buf, x, area.y, room(x), "of the whole processor", DIM);
        return;
    }
    let (words, graph) = headline(buf, area, number.trim_end_matches('%'), "%");
    put(
        buf,
        words.x,
        words.y,
        words.width,
        "of the whole processor",
        TEXT,
    );
    let of_one = now[0] * app.model.cores as f64;
    let said = [
        ("highest", highest),
        ("average", mean),
        ("of one core", of_one),
    ];
    let mut x = words.x;
    for (word, value) in said {
        x = put(buf, x, words.y + 1, 12, word, DIM) + 1;
        x = bold(buf, x, words.y + 1, 8, &percent(value), HIGH) + 3;
    }
    axis(buf, graph.y - 1, graph, &live);
    scale(buf, graph, &percent(full), &percent(full / 4.0));
    let one = |used: &Use| vec![(hue(own), height(what, used[0], full))];
    fading(buf, graph, &used.iter().map(one).collect::<Vec<Pile>>());
    app.hit(graph, Hit::Live(live.from, live.step));
}

/// Something that was recorded about it, or that it wrote.
struct Happened {
    time: i64,
    text: String,
    trouble: Trouble,
    is_event: bool,
}

fn list_trail(app: &mut App, buf: &mut Buffer, area: Rect, trail: &[Happened]) {
    if area.height < 2 {
        return;
    }
    let x = bold(buf, area.x, area.y, 14, "WHAT HAPPENED", HIGH) + 2;
    let has_log = trail.iter().any(|one| !one.is_event);
    let text = match (has_log, app.has_agent()) {
        (true, _) => "and what it wrote to the log",
        (false, true) => "in the last 24 hours",
        (false, false) => "is recorded by the agent, which does not run",
    };
    put(buf, x, area.y, area.right().saturating_sub(x), text, DIM);
    if trail.is_empty() {
        let text = if app.closer.is_waiting() {
            "Reading the log"
        } else {
            "Nothing was recorded about it."
        };
        put(buf, area.x, area.y + 1, area.width, text, TEXT);
    }
    for (y, one) in (area.y + 1..area.bottom()).zip(trail) {
        put(buf, area.x, y, 5, &hm(one.time), DIM);
        let color = match one.trouble {
            Trouble::None if !one.is_event => DIM,
            trouble => color_of(trouble),
        };
        let room = area.width.saturating_sub(7);
        put(buf, area.x + 7, y, room, &one.text, color);
        app.hit(
            Rect {
                y,
                height: 1,
                ..area
            },
            Hit::Time(one.time),
        );
    }
}
