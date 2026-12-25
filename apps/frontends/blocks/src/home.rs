//! The first page: the map, what is picked on it, and the computer around it.

use kit::rows::Key;
use kit::{Trouble, rows::group_of};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::app::{App, Hit, Pick};
use crate::graph;
use crate::map::{self, MEASURES, Measure, Town, traffic};
use crate::model::{CPU, DOWN, Gid, MEMORY, READ, UP, WRITE, Who};
use crate::paint::*;
use crate::parts::{self, Part};
use crate::words::{bytes, count, per_second, percent, short, width};

/// From here on, the computer stands beside the map and not below it.
pub const WIDE: u16 = 160;

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    app.scroll(Vec::new(), 1);
    if area.width >= WIDE {
        let side = (area.width * 33 / 100).clamp(56, 86);
        let left = Rect {
            width: area.width - side - 1,
            ..area
        };
        let right = Rect {
            x: left.right() + 1,
            width: side,
            ..area
        };
        let parts = parts::all(app);
        parts::stack(app, buf, right, &parts);
        let lens = (area.height / 6).clamp(4, 13);
        main(app, buf, left, lens);
    } else if area.height >= 38 {
        let state = (area.height * 43 / 100).clamp(17, 34);
        let upper = Rect {
            height: area.height - state - 1,
            ..area
        };
        let lens = if area.height >= 44 { 6 } else { 4 };
        main(app, buf, upper, lens);
        let lower = Rect {
            y: upper.bottom() + 1,
            height: state,
            ..area
        };
        computer(app, buf, lower);
    } else {
        // Only the numbers of the computer have room. `c` shows the rest.
        let state = if area.height >= 26 { 5 } else { 3 };
        let upper = Rect {
            height: area.height - state - 1,
            ..area
        };
        main(app, buf, upper, 2);
        let vitals = Rect {
            y: upper.bottom(),
            height: state,
            ..area
        };
        parts::vitals(app, buf, vitals);
        let y = vitals.bottom();
        let text = count(app.model.cores, "core", "cores");
        let x = put(buf, area.x + 1, y, 12, &text, DIM) + 1;
        let strip = Rect::new(x, y, area.right() - x, 1);
        parts::core_strip(buf, strip, &app.model.here.cores);
        app.hit(
            Rect::new(area.x, y, area.width, 1),
            Hit::Key(KeyCode::Char('c')),
        );
    }
}

/// The computer below the map: wide graphs first, then parts beside each other.
fn computer(app: &mut App, buf: &mut Buffer, area: Rect) {
    let all = parts::all(app);
    let has = |part: Part| all.contains(&part);
    let cores = parts::wants(app, Part::Cores, area.width).0;
    let cores = if has(Part::Cores) {
        cores.clamp(3, area.height / 3)
    } else {
        0
    };
    let last: Vec<Part> = [Part::Graphics, Part::Heat, Part::Battery]
        .into_iter()
        .filter(|part| has(*part))
        .collect();
    let half = area.width / 2;
    let foot = last.iter().map(|part| parts::wants(app, *part, half).0);
    let foot = foot.max().unwrap_or(0).clamp(0, 3);
    let mut rows = crate::land::share(
        area.height,
        &[
            (5, 14, 10),
            (cores, cores * 2, 7),
            (6, 12, 11),
            (foot, foot + 1, 1),
        ],
    );
    if has(Part::Cores) {
        // Rows that the tiles cannot use go to the first graph.
        let taken = parts::taken(app, Part::Cores, area.width, rows[1]);
        rows[0] += rows[1] - taken;
        rows[1] = taken;
    }
    let mut y = area.y;
    let mut next = |rows: u16| {
        let place = Rect {
            y,
            height: rows,
            ..area
        };
        y += rows;
        place
    };
    let places: Vec<Rect> = rows.into_iter().map(&mut next).collect();
    parts::draw(app, buf, places[0], Part::Cpu);
    if has(Part::Cores) {
        parts::draw(app, buf, places[1], Part::Cores);
    }
    let flows: Vec<Part> = [Part::Disk, Part::Network]
        .into_iter()
        .filter(|part| has(*part))
        .collect();
    beside(app, buf, places[2], &flows);
    beside(app, buf, places[3], &last);
}

/// Parts beside each other, equally wide.
fn beside(app: &mut App, buf: &mut Buffer, area: Rect, parts: &[Part]) {
    let number = parts.len() as u16;
    for (n, part) in (0..).zip(parts) {
        let edge = |n: u16| area.x + (area.width + 1) * n / number;
        let place = Rect {
            x: edge(n),
            width: edge(n + 1) - edge(n) - 1,
            ..area
        };
        parts::draw(app, buf, place, *part);
    }
}

/// The map with its title, and below it what is picked.
fn main(app: &mut App, buf: &mut Buffer, area: Rect, lens: u16) {
    let town = if app.is_small_open {
        Town::Small(app.measure)
    } else {
        Town::All(app.measure)
    };
    head(app, buf, Rect { height: 1, ..area }, None);
    let strip = Rect {
        y: area.y + 1,
        height: 1,
        ..area
    };
    let has_strip = area.height >= 14;
    if has_strip {
        ruler(app, buf, strip);
    }
    let top = area.y + 1 + u16::from(has_strip);
    let place = Rect {
        y: top,
        height: (area.bottom() - lens).saturating_sub(top),
        ..area
    };
    map::draw(app, buf, place, town, None);
    let lens = Rect {
        y: area.bottom() - lens,
        height: lens,
        ..area
    };
    closer(app, buf, lens);
}

/// What the area and the color of the blocks mean, and how to change the area. `name` is the program that
/// one has gone into.
pub fn head(app: &mut App, buf: &mut Buffer, area: Rect, name: Option<&str>) {
    fill(buf, area, HEAD);
    let y = area.y;
    let is_wide = area.width >= 100;
    let mut x = area.x + 1;
    if let Some(name) = name.or(app.is_small_open.then_some("small programs")) {
        let spot = button(buf, x, y, "esc  all", false);
        app.hit(spot, Hit::Key(KeyCode::Esc));
        let room = area.width / 5;
        x = bold(buf, spot.right() + 1, y, room, name, HIGH) + 2;
    } else if is_wide {
        x = bold(buf, x, y, 10, "MAP", TEXT) + 2;
    }
    let buttons: u16 = MEASURES.iter().map(|one| width(one.1) + 2).sum();
    let is_wide = x + buttons + 9 + scale_width(true) <= area.right();
    let legend = scale_width(is_wide);
    x = put(buf, x, y, 5, "area", DIM) + 1;
    for (measure, name) in MEASURES {
        let is_on = app.measure == measure;
        // Without room the other ones are one key away.
        if !is_on && x + width(name) + 4 + legend > area.right() {
            continue;
        }
        let spot = button(buf, x, y, name, is_on);
        app.hit(spot, Hit::Measure(measure));
        x = spot.right();
    }
    if x + 4 + legend <= area.right() {
        x = put(buf, x + 1, y, 1, "s", KEY);
    }
    if x + 1 + legend <= area.right() {
        scale(buf, area.right() - legend, y, is_wide);
    }
}

pub fn scale_width(is_wide: bool) -> u16 {
    if is_wide { 52 } else { 35 }
}

/// The scale of the colors. The same on every page.
pub fn scale(buf: &mut Buffer, x: u16, y: u16, is_wide: bool) {
    let mut x = put(
        buf,
        x,
        y,
        20,
        if is_wide { "color = cpu, from" } else { "cpu" },
        DIM,
    ) + 1;
    for (n, color) in WORK.iter().enumerate() {
        let text = match n {
            0 => "rest".into(),
            _ => STEPS[n - 1].to_string().trim_start_matches('0').to_owned(),
        };
        let text = if n + 1 == WORK.len() {
            format!("{text}%")
        } else {
            text
        };
        let air = if is_wide { 2 } else { 1 };
        let spot = Rect::new(x, y, width(&text) + air, 1);
        fill(buf, spot, *color);
        put(
            buf,
            x + u16::from(is_wide),
            y,
            width(&text),
            &text,
            on(*color),
        );
        x = spot.right();
    }
}

/// All that there is, in one row: the map below is the used part of it.
fn ruler(app: &App, buf: &mut Buffer, area: Rect) {
    fill(buf, area, GROUND);
    let model = &app.model;
    let here = &model.here;
    let total = model.memory_total();
    let (part, used, free) = match app.measure {
        Measure::Memory => {
            let used = here.total[MEMORY];
            let left = (total - used).max(0.0);
            (
                used / total,
                format!(
                    "{} of {} in use, the map shows it",
                    bytes(used),
                    bytes(total)
                ),
                format!("{} free", bytes(left)),
            )
        }
        Measure::Cpu => (
            here.total[CPU] / 100.0,
            format!(
                "{} busy, the map shows the last minute",
                percent(here.total[CPU])
            ),
            format!("{} idle", percent(100.0 - here.total[CPU])),
        ),
        Measure::Disk | Measure::Network => {
            let (fields, words) = if app.measure == Measure::Disk {
                ([READ, WRITE], ["read", "written"])
            } else {
                ([DOWN, UP], ["down", "up"])
            };
            let now = fields.map(|field| here.total[field]);
            let text = |n: usize| format!("{} {}", per_second(now[n]), words[n]);
            (now[0] / (now[0] + now[1]).max(1.0), text(0), text(1))
        }
    };
    let colors = match app.measure {
        Measure::Cpu => (work(here.total[CPU]), LAND),
        Measure::Memory => (FULL, LAND),
        _ => (FULL, Rgb(120, 62, 102)),
    };
    level(buf, Spot::of(area), part, colors.0, colors.1);
    let cut = area.x + (part * f64::from(area.width)).round() as u16;
    // Words stand on their own part when it is long enough, and otherwise after the other ones.
    let free_x = area.right() - 1 - width(&free);
    if area.x + 1 + width(&used) <= cut {
        bold(buf, area.x + 1, area.y, area.width, &used, on(colors.0));
    } else {
        put(
            buf,
            cut + 1,
            area.y,
            free_x.saturating_sub(cut + 2),
            &used,
            on(colors.1),
        );
    }
    if free_x > cut {
        bold(buf, free_x, area.y, width(&free), &free, on(colors.1));
    } else {
        right_bold(buf, area.right() - 1, area.y, &free, on(colors.0));
    }
}

/// What the words below the map are about: what is picked, or who works the most.
fn subject(app: &App) -> Option<Who> {
    match &app.picked {
        Some(Pick::Row(key @ Key::Group(_))) => app.group_of(key).map(Who::Group),
        Some(Pick::Row(Key::Process(pid))) => Some(Who::Process(*pid)),
        Some(_) => None,
        None => {
            let busy = app.model.programs.iter().filter(|one| !one.pids.is_empty());
            let most = busy.max_by(|a, b| a.now[CPU].total_cmp(&b.now[CPU]))?;
            Some(Who::Group(most.id))
        }
    }
}

/// What a program is: its kind, and what its service says of itself.
pub fn kind(app: &App, id: Gid) -> String {
    let word = app.model.groups[id].kind.word();
    match app.service_of(id) {
        Some(service) if !service.description.is_empty() => service.description.clone(),
        _ => word.into(),
    }
}

/// What a program is, in a few words: its kind, what its service says of itself, how many processes.
pub fn about(app: &App, id: Gid) -> String {
    let group = &app.model.groups[id];
    let number = app.model.program(id).map_or(0, |one| one.pids.len());
    let mut words = vec![group.kind.word().to_owned()];
    if let Some(service) = app.service_of(id).filter(|one| !one.description.is_empty()) {
        words.push(service.description.clone());
    }
    let mut containers = app.model.now.containers.iter();
    if let Some(container) = containers.find(|one| *one.name == *group.name) {
        words.push(container.image.clone());
    }
    words.push(count(number, "process", "processes"));
    words.join(", ")
}

/// What is picked, closely, in a place that never moves.
pub fn closer(app: &mut App, buf: &mut Buffer, area: Rect) {
    fill(buf, area, LAND);
    fill(buf, Rect { height: 1, ..area }, HEAD);
    let (y, end) = (area.y, area.right() - 1);
    let who = subject(app);
    let Some(who) = who else {
        let (name, text) = match app.picked {
            Some(Pick::Small) => (
                "small programs",
                "Too small for a block of their own. enter shows them.",
            ),
            _ => (
                "the system itself",
                "What is in use, but belongs to no single program. It is not a fault.",
            ),
        };
        let x = bold(buf, area.x + 1, y, area.width - 2, name, HIGH);
        let (x, y) = if area.height > 1 {
            (area.x + 1, y + 1)
        } else {
            (x + 2, y)
        };
        put(buf, x, y, end - x, text, TEXT);
        return;
    };
    let model = &app.model;
    let (name, about, used, started) = match who {
        Who::Group(id) => {
            let pids = model.program(id).map_or(&[][..], |one| &one.pids);
            let known = pids.iter().filter_map(|pid| model.process(*pid));
            let started = known.map(|process| process.started).min();
            let group = &model.groups[id];
            (
                group.name.to_string(),
                about(app, id),
                model.here.group(id),
                started,
            )
        }
        Who::Process(pid) => {
            let Some(process) = model.known(pid) else {
                return;
            };
            let about = format!(
                "process {pid} of {}, as {}",
                group_of(process),
                process.user
            );
            (
                process.name.clone(),
                about,
                model.here.process(pid),
                Some(process.started),
            )
        }
    };
    let color = work(used[CPU]);
    let spot = Rect::new(area.x, y, (width(&name) + 4).min(area.width / 2), 1);
    fill(buf, spot, color);
    let x = bold(buf, area.x + 2, y, spot.width - 3, &name, on(color));
    let mut x = x.max(spot.right()) + 1;
    let is_wide = area.width >= 100;
    let mut keys = end;
    if is_wide {
        for (text, key) in [
            ("x  end", KeyCode::Char('x')),
            ("enter  go in", KeyCode::Enter),
        ] {
            let spot = button(buf, keys - width(text) - 2, y, text, false);
            keys = spot.x - 1;
            app.hit(spot, Hit::Key(key));
        }
    }
    if app.picked.is_none() {
        x = put(
            buf,
            x,
            y,
            keys.saturating_sub(x),
            "works the most now",
            TEXT,
        ) + 2;
    }
    put(buf, x, y, keys.saturating_sub(x + 1), &about, DIM);
    let of = 100.0 * used[MEMORY] / app.model.memory_total();
    let age = started.map(|started| short(app.model.now.time / 1000 - started as i64));
    let cores = used[CPU] * app.model.cores as f64 / 100.0;
    let work = if cores >= 1.05 {
        format!("{} cpu, {cores:.1} cores", percent(used[CPU]))
    } else {
        format!("{} cpu", percent(used[CPU]))
    };
    if area.height < 4 {
        let flows = traffic(&used).join("  ");
        let runs = age.map_or(String::new(), |age| format!("runs {age}"));
        let memory = format!("{} memory, {of:.0}% of all", bytes(used[MEMORY]));
        let texts = [
            (memory.as_str(), HIGH),
            (&work, HIGH),
            (&flows, TEXT),
            (&runs, DIM),
        ];
        say(buf, area.x + 2, y + 1, end, &texts);
        let command = match who {
            Who::Process(pid) => app.model.known(pid).map(|process| process.command.clone()),
            Who::Group(_) => None,
        };
        if area.height >= 3 {
            let text = command.unwrap_or_else(|| "enter shows its processes".into());
            put(buf, area.x + 2, y + 2, end - area.x - 2, &text, DIM);
        }
        return;
    }
    let mut facts = vec![
        (
            "memory",
            format!("{}, {of:.1}% of all", bytes(used[MEMORY])),
        ),
        ("work", work),
    ];
    let flow = |amounts: [f64; 2]| {
        let part = |amount: f64| {
            if amount < 1024.0 {
                "·".into()
            } else {
                bytes(amount)
            }
        };
        format!("{} and {}", part(amounts[0]), part(amounts[1]))
    };
    facts.push(("read, written", flow([used[READ], used[WRITE]])));
    if app.model.knows_network() {
        facts.push(("down, up", flow([used[DOWN], used[UP]])));
    }
    let trace = |field| graph::highest(&app.model.trace_of(who, 60, field));
    let most = format!("{} cpu, {}", percent(trace(CPU)), bytes(trace(MEMORY)));
    facts.push(("in 4 min up to", most));
    facts.extend(age.map(|age| ("runs for", age)));
    let wide = if is_wide { 36 } else { 30 };
    for ((word, text), y) in facts.iter().zip(y + 1..area.bottom()) {
        put(buf, area.x + 2, y, 15, word, DIM);
        put(buf, area.x + 17, y, wide - 16, text, HIGH);
    }
    let left = area.x + wide + 2;
    let each = (area.right() - left - 1) / 2;
    for (n, field) in (0..).zip([CPU, MEMORY]) {
        let place = Rect::new(left + n * (each + 1), y + 1, each, area.height - 1);
        own_graph(app, buf, place, who, field);
    }
}

/// The last minutes of a program or a process, with a scale. The colors are those of the map.
pub fn own_graph(app: &mut App, buf: &mut Buffer, area: Rect, who: Who, field: usize) {
    let wide = area.width.saturating_sub(7);
    let trace = app.model.trace_of(who, wide, field);
    let most = graph::highest(&trace);
    let (top, text, middle) = if field == CPU {
        let top = graph::top_percent(most);
        (top, format!("{top:.0}%"), "cpu")
    } else {
        let top = graph::top_amount(most);
        (top, bytes(top), "mem")
    };
    let has_times = area.height >= 7;
    let inner = parts::plot(app, buf, area, [&text, middle, "0"], has_times);
    if (3..5).contains(&inner.height) {
        right(buf, inner.x - 1, inner.y + 1, middle, DIM);
    }
    if field == CPU {
        graph::bars(buf, inner, &trace, top, |value, _| work(value));
    } else {
        graph::bars(buf, inner, &trace, top, |_, _| AMOUNT);
    }
}

/// What needs a look now, for the second row of every page.
pub fn alarms(app: &App) -> Vec<(String, Trouble)> {
    crate::alerts::firing(app)
        .iter()
        .map(|alert| (crate::alerts::plain(alert), Trouble::of(&alert.severity)))
        .collect()
}
