//! One program closely, on a page in its own color: what it uses, what it is, its processes, and what
//! it wrote or what happened to it.

use std::collections::HashSet;

use kit::clock::{self, DAY};
use kit::{Trouble, Usage};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::closer::Subject;
use crate::draft::digits;
use crate::graph::{self, Axis, Live, Pile, amount, large_icon, short};
use crate::model::{Gid, Use, What, add, unit};
use crate::paint::{HIGH, Rgb, bold, put, right, wrap};
use crate::shell::{Size, choice, color_of, tone};
use crate::table::{self, Column, Line, Table};
use crate::tile::{Tone, below, beside, down, facts, inner, section, surface};
use crate::words::{self, ago, bytes, percent, rate};

/// Who one looks at.
struct Who {
    id: Gid,
    name: String,
    /// All processes of it that run now.
    pids: Vec<u32>,
    /// Only when it is a single process.
    pid: Option<u32>,
}

fn who(app: &App) -> Option<Who> {
    let look = app.here.look?;
    let id = app.group_of(look)?;
    let model = &app.model;
    Some(match look {
        Pick::Process(pid) => Who {
            id,
            name: model.known(pid)?.name.clone(),
            pids: vec![pid],
            pid: Some(pid),
        },
        _ => Who {
            id,
            name: model.groups[id].name.to_string(),
            pids: model.row(id)?.pids.clone(),
            pid: None,
        },
    })
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, size: Size) {
    let tone = tone(app);
    let Some(who) = who(app) else {
        app.scroll(Vec::new(), 1);
        let text = "It has ended, and nothing of it is left in the graphs of the last minutes.";
        return crate::shell::missing(buf, body, tone, "It does not run any more", &[text]);
    };
    ask(app, &who);
    // Whoever has little to say leaves the room to the graphs.
    let lines = match written(app, &who).len() {
        0 => files(app).len() + 3,
        lines => lines.min(14),
    };
    let mut words = lines + 2;
    if who.pid.is_none() {
        // The list of its processes stands above it, as a surface of its own.
        words += who.pids.len().max(2) + 4;
    }
    let low = (words.max(known(app, &who).len() + 2) as u16 + 2).clamp(14, 35);
    let rows = match size {
        Size::Full => down(body, 1, &[69 - low, low]),
        Size::Small => down(body, 1, &[25, 20]),
        Size::Tiny => down(body, 0, &[12, 10]),
    };
    surface(buf, rows[0], tone);
    usage(app, buf, inner(rows[0], size), tone, &who, size);
    if size == Size::Tiny {
        surface(buf, rows[1], tone);
        about(app, buf, inner(rows[1], size), tone, &who);
        return;
    }
    let (left, side) = beside(rows[1], rows[1].width * 2 / 5, 2);
    surface(buf, left, tone);
    about(app, buf, inner(left, size), tone, &who);
    if who.pid.is_some() {
        app.scroll(Vec::new(), 1);
        surface(buf, side, tone);
        happened(app, buf, inner(side, size), tone, &who);
        return;
    }
    let wanted = (who.pids.len() as u16 + 3).clamp(5, side.height / 2);
    let parts = down(side, 1, &[wanted, side.height.saturating_sub(wanted + 1)]);
    surface(buf, parts[0], tone);
    processes(app, buf, inner(parts[0], size), tone, &who);
    surface(buf, parts[1], tone);
    happened(app, buf, inner(parts[1], size), tone, &who);
}

/// Asks for what is only known when one looks closely.
fn ask(app: &mut App, who: &Who) {
    let memory = |pid: &u32| app.model.process(*pid).map_or(0, |process| process.memory);
    let main = who.pids.iter().copied().max_by_key(memory);
    let service = if who.pid.is_none() {
        app.service_of(who.id).map(Into::into)
    } else {
        None
    };
    let subject = Subject {
        pid: main,
        service,
        lately: false,
    };
    app.closer.need(&app.api, app.model.now.time, subject);
}

/// The icon, the large number, and both graphs in the color of the program.
fn usage(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, who: &Who, size: Size) {
    let model = &app.model;
    let wide = if size == Size::Full { 34 } else { 24 };
    let (left, side) = beside(area, wide.min(area.width / 2), 2);
    large_icon(buf, left.x, left.y, model, who.id);
    let kind = model.groups[who.id].kind.word();
    let kind = match who.pid {
        Some(pid) if who.name != *model.groups[who.id].name => {
            format!("process {pid} of {}", model.groups[who.id].name)
        }
        Some(pid) => format!("process {pid}"),
        None => format!(
            "{kind}, {}",
            words::count(who.pids.len(), "process", "processes")
        ),
    };
    let room = left.width.saturating_sub(7);
    bold(buf, left.x + 7, left.y, room, &who.name, HIGH);
    put(buf, left.x + 7, left.y + 1, room, &kind, tone.light);

    let mut now = Use::default();
    who.pids
        .iter()
        .for_each(|pid| add(&mut now, &model.used(*pid), 1.0));
    let live = Live::new(model, graph::room(side).width);
    let lane = |what: What| match who.pid {
        Some(_) => graph::lane(model, &who.pids, &live.columns, what),
        None => graph::of_group(&live.columns, what, who.id),
    };
    let (cpu, memory) = (lane(What::Cpu), lane(What::Memory));
    let highest = |all: &[f64]| all.iter().copied().fold(0.0, f64::max);
    let number = percent(now[0]);
    let mut y = left.y + 3;
    if area.height >= 14 {
        let tall = if size == Size::Full { 6 } else { 4 };
        let end = digits(buf, left.x, y + 1, tall, number.trim_end_matches('%'), HIGH);
        bold(buf, end + 1, y + tall, 1, "%", HIGH);
        put(
            buf,
            left.x,
            y + tall + 1,
            left.width,
            "of the whole processor",
            tone.dim(),
        );
        y += tall + 3;
    }
    let cores = model.cores as f64;
    let mut all: Vec<(String, String, Rgb)> = Vec::new();
    let mut say = |word: &str, value: String| all.push((word.to_owned(), value, HIGH));
    if area.height < 14 {
        say("processor", number);
    }
    say("of one core", percent(now[0] * cores));
    say("memory", bytes(now[1]));
    say("disk", format!("{} read", rate(now[2])));
    say("", format!("{} written", rate(now[3])));
    if app.has_agent() {
        say("network", format!("{} in", rate(now[4])));
        say("", format!("{} out", rate(now[5])));
    } else {
        say("network", "not known".into());
    }
    say("highest processor", percent(highest(&cpu)));
    say("highest memory", bytes(highest(&memory)));
    let list = Rect {
        y,
        height: left.bottom().saturating_sub(y),
        ..left
    };
    let buttons = u16::from(list.height > 6);
    facts(
        buf,
        Rect {
            height: list.height - buttons,
            ..list
        },
        tone,
        &all,
    );

    let parts = down(side, 0, &[3, 2]);
    for (place, (what, values)) in parts
        .into_iter()
        .zip([(What::Cpu, cpu), (What::Memory, memory)])
    {
        let graph = graph::room(place);
        if graph.height == 0 {
            continue;
        }
        // Round, so that the scale does not move all the time.
        let full = match what {
            What::Cpu => graph::step(highest(&values)),
            _ => graph::full(&app.model, What::Disk, highest(&values) * 1.05),
        };
        let own = values.iter().map(|value| Some(value / full));
        let piles: Vec<Pile> = graph::hill(tone, graph.height, own);
        graph::draw(buf, graph, tone, &piles);
        let word = if what == What::Cpu { "cpu" } else { "mem" };
        let (top, middle) = (amount(what, full), amount(what, full / 2.0));
        Axis::live(tone, &live, short(&top), short(&middle)).draw(buf, graph);
        right(buf, graph.x.saturating_sub(1), place.y, word, tone.light);
        app.hit(graph, Hit::Live(live.from, live.step));
    }

    let y = left.bottom().saturating_sub(1);
    if buttons > 0 {
        let mut x = left.x;
        if who.pids.len() == 1 {
            x = choice(app, buf, x, y, tone, &[("x end it", false, Hit::End)]) + 1;
        }
        if app.service_of(who.id).is_some() {
            choice(
                app,
                buf,
                x,
                y,
                tone,
                &[("r restart it", false, Hit::Restart)],
            );
        }
    }
}

/// Everything in words.
fn about(app: &App, buf: &mut Buffer, area: Rect, tone: Tone, who: &Who) {
    section(buf, area, tone, "About it", "");
    const WORD: u16 = 15;
    let mut y = area.y + 1 + u16::from(area.height > 12);
    let room = area.width.saturating_sub(WORD);
    for (word, text) in known(app, who) {
        for (n, line) in wrap(&text, room).iter().take(3).enumerate() {
            if y >= area.bottom() {
                return;
            }
            if n == 0 {
                put(buf, area.x, y, WORD - 1, word, tone.dim());
            }
            put(buf, area.x + WORD, y, room, line, tone.light);
            y += 1;
        }
    }
}

fn known(app: &App, who: &Who) -> Vec<(&'static str, String)> {
    let model = &app.model;
    let mut all: Vec<(&'static str, String)> = Vec::new();
    if who.pid.is_none() {
        let service = app.service_of(who.id);
        let service =
            service.and_then(|name| model.now.services.iter().find(|one| one.name == name));
        if let Some(service) = service {
            all.push(("what it is", service.description.clone()));
            if let Some(more @ 1..) = service.restarts {
                all.push(("started again", words::times(more.into())));
            }
        }
        let name = &*model.groups[who.id].name;
        if let Some(container) = model.now.containers.iter().find(|one| one.name == name) {
            all.push(("image", container.image.clone()));
            all.push(("state", container.status.to_lowercase()));
        }
    }
    let memory = |pid: &u32| model.process(*pid).map_or(0, |process| process.memory);
    let main = who.pids.iter().copied().max_by_key(memory);
    if let Some(process) = main.and_then(|pid| model.known(pid)) {
        all.push(("command", process.command.clone()));
        all.push(("runs as", process.user.clone()));
        let long = ago(model.now.time / 1000 - process.started as i64);
        let started = clock::text(process.started as i64 * 1000, "%a %-d %b %H:%M");
        all.push(("runs for", format!("{long}, since {started}")));
        let mut chain = Vec::new();
        let mut next = process.parent;
        while let Some(parent) = next
            .and_then(|pid| model.known(pid))
            .filter(|_| chain.len() < 8)
        {
            chain.insert(0, parent.name.as_str());
            next = parent.parent;
        }
        if !chain.is_empty() {
            all.push(("started by", chain.join(" › ")));
        }
    }
    let is_own = |port: &&kit::Port| port.pid.is_some_and(|pid| who.pids.contains(&pid));
    let mut ports: Vec<u16> = model
        .now
        .ports
        .iter()
        .filter(is_own)
        .map(|port| port.port)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    if !ports.is_empty() {
        let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
        all.push(("listens on", format!("port {}", ports.join(", "))));
    }
    if let Some(details) = &app.closer.found.details {
        all.extend(details.directory.clone().map(|folder| ("works in", folder)));
        let mut parts = Vec::new();
        parts.extend(
            details
                .threads
                .map(|n| words::count(n as usize, "thread", "threads")),
        );
        let files = details.files.as_ref();
        parts.extend(files.map(|files| words::count(files.len(), "open file", "open files")));
        if !parts.is_empty() {
            all.push(("has", parts.join(", ")));
        }
        let mut others: Vec<&str> = details.connections.iter().map(|one| &*one.remote).collect();
        others.sort_unstable();
        others.dedup();
        if !others.is_empty() {
            all.push(("connected to", others.join(", ")));
        }
    }
    all.extend(last_hours(app, who).map(|text| ("in 24 hours", text)));
    all
}

/// What its programs used in the last 24 hours. The agent counts by the names of programs.
fn last_hours(app: &App, who: &Who) -> Option<String> {
    let known = who.pids.iter().filter_map(|pid| app.model.known(*pid));
    let names: HashSet<&str> = known.map(|process| process.name.as_str()).collect();
    let usage = app.model.extra.usage.iter();
    let own: Vec<&Usage> = usage.filter(|used| names.contains(&*used.name)).collect();
    if own.is_empty() {
        return None;
    }
    let sum = |of: fn(&Usage) -> u64| own.iter().map(|used| of(used)).sum::<u64>();
    let mut parts = vec![format!(
        "{} of cpu time",
        ago(sum(|used| used.cpu_ms) as i64 / 1000)
    )];
    for (word, amount) in [
        ("read", sum(|used| used.read_bytes)),
        ("written", sum(|used| used.written_bytes)),
        ("in", sum(|used| used.down_bytes)),
        ("out", sum(|used| used.up_bytes)),
    ] {
        if amount > 0 {
            parts.push(format!("{} {word}", bytes(amount as f64)));
        }
    }
    Some(parts.join(", "))
}

const COLUMNS: [Column; 3] = [
    Column {
        head: "pid",
        width: 7,
        is_right: true,
        from: 60,
    },
    Column {
        head: "runs for",
        width: 9,
        is_right: true,
        from: 100,
    },
    Column {
        head: "command",
        width: 0,
        is_right: false,
        from: 116,
    },
];

/// The processes of a group.
fn processes(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, who: &Who) {
    let model = &app.model;
    let mut own: Vec<(u32, Use)> = who
        .pids
        .iter()
        .map(|pid| (*pid, model.used(*pid)))
        .collect();
    own.sort_by(|a, b| {
        let long = |pid| model.used_long(pid)[0];
        long(b.0).total_cmp(&long(a.0)).then(a.0.cmp(&b.0))
    });
    let now = model.now.time / 1000;
    let line = |(pid, used): (u32, Use)| {
        let process = model.process(pid)?;
        let mut line = Line::new(Pick::Process(pid), Some(who.id), &process.name);
        line.pids = vec![pid];
        line.used = Some(used);
        line.cells = vec![
            (pid.to_string(), None),
            (ago(now - process.started as i64), None),
            (process.command.clone(), None),
        ];
        Some(line)
    };
    let lines: Vec<Line> = own.into_iter().filter_map(line).collect();
    let word = words::count(lines.len(), "process", "processes");
    let table = Table {
        word: &word,
        names: 22,
        lines,
        columns: &COLUMNS,
        more: Vec::new(),
        empty: "None of its processes runs any more.",
    };
    table::draw(app, buf, area, tone, table);
}

/// What it wrote to the log, and what was recorded about it, newest first.
fn written(app: &App, who: &Who) -> Vec<(i64, String, Trouble)> {
    let names = [&*app.model.groups[who.id].name, &*who.name];
    let is_named = |event: &&kit::Event| {
        names.iter().any(|name| {
            unit(&event.subject) == *name || event.message.split(' ').any(|word| word == *name)
        })
    };
    let events = app.model.extra.events.iter().filter(is_named);
    let mut all: Vec<(i64, String, Trouble)> = events
        .map(|event| (event.time, event.sentence(), event.trouble()))
        .collect();
    let log = app.closer.found.log.iter();
    all.extend(log.map(|line| {
        let trouble = match Trouble::of(&line.severity) {
            Trouble::Critical => Trouble::Critical,
            _ => Trouble::None,
        };
        (line.time, line.message.clone(), trouble)
    }));
    all.sort_by_key(|one| std::cmp::Reverse(one.0));
    all
}

/// The files that its largest process has open.
fn files(app: &App) -> &[String] {
    let details = app.closer.found.details.as_ref();
    let files = details.and_then(|details| details.files.as_deref());
    files.unwrap_or_default()
}

fn happened(app: &mut App, buf: &mut Buffer, area: Rect, tone: Tone, who: &Who) {
    let all = written(app, who);
    section(
        buf,
        area,
        tone,
        "What happened",
        "and what it wrote to the log",
    );
    let start = area.y + 1 + u16::from(area.height > 8);
    if all.is_empty() {
        let text = if app.closer.is_waiting() {
            "One moment."
        } else {
            "Nothing was written down."
        };
        put(buf, area.x, start, area.width, text, tone.light);
        // A process without a log still has files.
        let files = files(app);
        if start + 3 < area.bottom() && !files.is_empty() {
            let rest = below(area, start + 2 - area.y);
            section(buf, rest, tone, "Open files", "");
            for (y, file) in (rest.y + 1..rest.bottom()).zip(files) {
                put(buf, rest.x, y, rest.width, file, tone.light);
            }
        }
        return;
    }
    for (y, (time, text, trouble)) in (start..area.bottom()).zip(all) {
        let hour = if app.model.now.time - time > DAY {
            format!("{} {}", words::day(time), words::hm(time))
        } else {
            words::hms(time)
        };
        put(buf, area.x, y, 13, &hour, tone.dim());
        let ink = if trouble == Trouble::None {
            tone.light
        } else {
            color_of(trouble)
        };
        put(
            buf,
            area.x + 14,
            y,
            area.width.saturating_sub(14),
            &text,
            ink,
        );
        if app.has_agent() {
            app.hit(
                Rect {
                    y,
                    height: 1,
                    ..area
                },
                Hit::Time(time),
            );
        }
    }
}
