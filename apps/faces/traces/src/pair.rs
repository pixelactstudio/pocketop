//! Processor and memory beside each other over a list: the programs of the page as lines, or only the
//! picked one with its processes.

use kit::rows::{Key, Sort};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Pick};
use crate::model::{CPU, Column, Field, Gid, MEMORY, Model};
use crate::paint::*;
use crate::parts::{self, End, amount, ends, full, rule, say};
use crate::plot::{self, Line, height};
use crate::scene::{Cols, Scene};
use crate::words::{count, percent, width};

/// Whose lines the graphs have.
pub enum Whose {
    /// These programs, and the whole machine.
    Programs(Vec<Gid>),
    /// One program with its processes.
    Program(Gid, Vec<u32>),
    Process(u32),
}

/// The rows for the graphs over a list, when the list needs the rest of the page.
pub fn least(body: Rect) -> u16 {
    match body.height {
        0..30 => 0,
        30..52 => 9,
        _ => 14,
    }
}

/// The picked row, or else all programs of the page.
pub fn whose(app: &App, all: Vec<Gid>) -> Whose {
    let one = |id: Gid| {
        let pids = app
            .model
            .program(id)
            .map_or(Vec::new(), |one| one.pids.clone());
        Whose::Program(id, pids)
    };
    match &app.picked {
        Some(Pick::Row(Key::Process(pid))) if app.model.known(*pid).is_some() => {
            Whose::Process(*pid)
        }
        Some(Pick::Section(_)) | None => Whose::Programs(all),
        Some(_) => match app.lit().filter(|id| app.model.program(*id).is_some()) {
            Some(id) => one(id),
            None => Whose::Programs(all),
        },
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, whose: &Whose) {
    if area.height < 4 {
        return;
    }
    // Two graphs beside each other would be too narrow here, so they stand below each other. With few
    // rows, the one that the list is sorted by has all of them.
    if area.width < 150 && area.height >= 22 {
        let half = area.height / 2;
        for (y, field, times) in [(0, CPU, Some(None)), (half, MEMORY, None)] {
            let spot = Rect {
                y: area.y + y,
                height: half,
                ..area
            };
            graph(app, buf, spot, whose, field, times);
        }
        return;
    }
    if area.width < 150 {
        let field = if app.rows.sort == Sort::Memory {
            MEMORY
        } else {
            CPU
        };
        graph(app, buf, area, whose, field, Some(None));
        return;
    }
    let gap = 1;
    let half = (area.width - gap) / 2;
    for (n, field) in (0..).zip([CPU, MEMORY]) {
        let spot = Rect {
            x: area.x + n * (half + gap),
            width: half,
            ..area
        };
        graph(app, buf, spot, whose, field, Some(None));
    }
}

/// One of them. On its ruled line stand the times, and the one of the cursor.
pub fn graph(
    app: &mut App,
    buf: &mut Buffer,
    area: Rect,
    whose: &Whose,
    field: Field,
    times: Option<Option<&str>>,
) {
    let cols = Cols::new(area);
    let y = area.y;
    let scene = Scene::live(&app.model, app.cursor, cols.width);
    let graph = cols.chart(y + 1, area.height - 1);
    let side = cols.ends(y + 1, area.height - 1);
    let model = &app.model;
    let mut x = rule(
        buf,
        cols,
        y,
        if field == CPU { "CPU" } else { "MEMORY" },
        Some(&scene.axis),
        false,
    );
    let (title, color) = match whose {
        // It stands over the first graph already.
        _ if times.is_none() => (String::new(), DIM),
        Whose::Programs(_) => ("the whole machine".into(), DIM),
        Whose::Program(id, pids) => {
            let group = &model.groups[*id];
            let number = if pids.len() > 1 {
                format!(", {}", count(pids.len(), "process", "processes"))
            } else {
                String::new()
            };
            (format!("{}{number}", group.name), name(group.hue))
        }
        Whose::Process(pid) => {
            let process = model.known(*pid);
            let hue = process
                .and_then(|one| model.id_of(one))
                .and_then(|id| model.groups[id].hue);
            (
                process.map_or(String::new(), |one| format!("{}, process {pid}", one.name)),
                name(hue),
            )
        }
    };
    let title = crate::words::fit(&title, area.width / 2).into_owned();
    x = say(buf, x, y, cols.end, &title, color);
    scene.axis.plate(buf, graph);
    if let Some(cursor) = times {
        scene.axis.times(buf, cols.chart, y, x + 1, cursor);
    }

    let of_group = |id: Gid| move |column: &Column| column.group(id)[field];
    let of_process = |pid: u32| move |column: &Column| column.process(pid)[field];
    // The lines from the least important to the most important one.
    type One<'a> = (Box<dyn Fn(&Column) -> f64 + 'a>, Rgb, String, Rgb);
    let mut lines: Vec<One> = Vec::new();
    let most = usize::from(side.height).saturating_sub(2);
    let mut rest = 0;
    let top = match whose {
        Whose::Programs(all) => {
            let mut all = all.clone();
            let size = |id: &Gid| {
                model
                    .program(*id)
                    .map_or(0.0, |one| one.long[field] + one.now[field])
            };
            let number = all.len();
            all.retain(|id| size(id) > if field == CPU { 0.08 } else { 1024.0 });
            all.sort_by(|a, b| size(b).total_cmp(&size(a)));
            all.truncate(most);
            rest = number - all.len();
            for id in all.into_iter().rev() {
                let group = &model.groups[id];
                lines.push((
                    Box::new(of_group(id)),
                    hue(group.hue),
                    group.name.to_string(),
                    name(group.hue),
                ));
            }
            lines.push((
                Box::new(move |column| column.total[field]),
                HIGH,
                "all together".into(),
                HIGH,
            ));
            full(model, field, 0.0)
        }
        Whose::Program(id, pids) => {
            let group = &model.groups[*id];
            let color = hue(group.hue);
            if pids.len() > 1 {
                let mut pids = pids.clone();
                let size = |pid: &u32| model.long_of(*pid)[field];
                pids.sort_by(|a, b| size(b).total_cmp(&size(a)));
                rest = pids.len().saturating_sub(most);
                pids.truncate(most);
                let number = pids.len().max(2) as f64;
                for (n, pid) in pids.into_iter().enumerate().rev() {
                    let process = model.known(pid).map_or("", |one| one.name.as_str());
                    let color = mix(color, HIGH, 0.55 - 0.9 * n as f64 / number);
                    let color = if n as f64 / number > 0.6 {
                        mix(color, PLATE, 0.3)
                    } else {
                        color
                    };
                    lines.push((
                        Box::new(of_process(pid)),
                        color,
                        format!("{process} {pid}"),
                        TEXT,
                    ));
                }
            }
            lines.push((
                Box::new(of_group(*id)),
                color,
                "all of it".into(),
                name(group.hue),
            ));
            if lines.len() == 1 {
                lines[0].2 = group.name.to_string();
            }
            own_full(field, scene.highest(of_group(*id)))
        }
        Whose::Process(pid) => {
            let process = model.known(*pid);
            let hued = process
                .and_then(|one| model.id_of(one))
                .and_then(|id| model.groups[id].hue);
            let text = process.map_or(String::new(), |one| one.name.clone());
            lines.push((Box::new(of_process(*pid)), hue(hued), text, name(hued)));
            own_full(field, scene.highest(of_process(*pid)))
        }
    };
    let mut list = Vec::new();
    for (of, color, text, tone) in &lines {
        let is_total = *color == HIGH;
        let part =
            |column: &Column| (is_total || column.is_known).then(|| height(of(column) / top));
        plot::line(buf, graph, &Line::new(scene.trace(part), *color));
        let here = of(&scene.here);
        list.push(End {
            // The sum of a program stands above its processes, also when only one of them works.
            at: height(here / top) + 1e-6 * list.len() as f64,
            color: Some(*color),
            number: amount(field, here),
            name: text.clone(),
            tone: *tone,
            note: String::new(),
        });
    }
    if rest > 0 {
        list.push(End {
            at: 0.0,
            color: None,
            number: String::new(),
            name: format!("and {}", count(rest, "other", "others")),
            tone: DIM,
            note: String::new(),
        });
    }
    let wide = list
        .iter()
        .map(|end| width(&end.number))
        .max()
        .unwrap_or(0)
        .max(4);
    parts::scale(buf, cols, graph, field, top);
    scene.axis.light(buf, graph);
    // What is left below the names tells more about the most important line.
    let free = side.height.saturating_sub(list.len() as u16 + 1);
    let facts = lines
        .last()
        .map_or(Vec::new(), |(of, ..)| facts(model, &scene, field, of));
    if free > 0 && !matches!(whose, Whose::Programs(_)) {
        let from = side.bottom() - free.min(facts.len() as u16);
        for (y, text) in (from..side.bottom()).zip(&facts) {
            put(
                buf,
                side.x + 2 + wide + 1,
                y,
                side.width.saturating_sub(wide + 3),
                text,
                DIM,
            );
        }
    }
    let above = Rect {
        height: side.height - free.min(facts.len() as u16),
        ..side
    };
    let spot = if matches!(whose, Whose::Programs(_)) {
        side
    } else {
        above
    };
    ends(buf, spot, list, wide);
    app.live_graph(graph, &scene.axis);
}

/// Highest and average, and how much of the machine it is.
fn facts(model: &Model, scene: &Scene, field: Field, of: &dyn Fn(&Column) -> f64) -> Vec<String> {
    let known = scene.columns.iter().filter(|column| column.is_known);
    let number = known.clone().count().max(1) as f64;
    let mean = known.map(|column| of(column)).sum::<f64>() / number;
    let here = of(&scene.here);
    let part = if field == CPU {
        format!(
            "{:.2} of {}",
            here * model.cores as f64 / 100.0,
            count(model.cores, "core", "cores")
        )
    } else {
        format!(
            "{} of the memory",
            percent(here / full(model, MEMORY, 0.0) * 100.0)
        )
    };
    vec![
        part,
        format!("highest {}", amount(field, scene.highest(of))),
        format!("average {}", amount(field, mean)),
    ]
}

/// A scale of its own for one program. A tiny amount must still not look like a large one.
pub fn own_full(field: Field, highest: f64) -> f64 {
    if field == CPU {
        let steps = [1.0, 2.0, 5.0, 10.0, 25.0, 50.0];
        steps
            .into_iter()
            .find(|full| *full >= highest)
            .unwrap_or(100.0)
    } else {
        parts::round_up(highest.max(16.0 * 1024.0 * 1024.0) * 1.05)
    }
}
