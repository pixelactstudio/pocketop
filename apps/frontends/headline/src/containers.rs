use kit::{Container, Process};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Pick};
use crate::model::{Gid, Kind};
use crate::paint::{DIM, HIGH, TEXT, WARN, bold, put};
use crate::processes;
use crate::running::{self, Listing};
use crate::table::{AGE, Column, Line, Look};

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect, airy: bool) {
    let all = app.model.now.containers.clone();
    let lines = lines(app, &all);
    let is_wanted = |one: &&Container| app.is_wanted(&[&one.name, &one.image, &one.status]);
    let stopped: Vec<&Container> = all
        .iter()
        .filter(|one| !one.running)
        .filter(is_wanted)
        .collect();
    let running = all.iter().filter(|one| one.running).count();
    let listing = Listing {
        title: "CONTAINERS",
        counts: vec![
            (running, "run", HIGH),
            (all.len() - running, "stopped", DIM),
        ],
        word: "container and its processes",
        columns: &[
            AGE,
            Column {
                head: "image and command",
                width: 0,
                is_right: false,
                from: 135,
            },
        ],
        lines,
        empty: "No container runs here, or you are not allowed to see them.",
        rest: match stopped.len() as u16 {
            0 => 0,
            n => n + 1,
        },
        kind: "container",
    };
    running::draw(app, buf, body, airy, &listing, |buf, area| {
        list_stopped(buf, area, &stopped);
    });
}

fn lines(app: &mut App, all: &[Container]) -> Vec<Line> {
    let own: Vec<Process> = app
        .model
        .now
        .processes
        .iter()
        .filter(|process| process.container.is_some())
        .cloned()
        .collect();
    let mut lines = processes::lines(app, &own);
    for line in &mut lines {
        // Its processes show their age and command.
        line.cells = match line.cells.split_off(line.cells.len().min(2)) {
            cells if cells.is_empty() => vec![String::new(); 2],
            cells => cells,
        };
        let is_head = line.look == Look::Head;
        let named = |id: Gid| &*app.model.groups[id].name;
        let name = line.group.filter(|_| is_head).map(named);
        let container = all.iter().find(|one| Some(one.name.as_str()) == name);
        if let Some(container) = container {
            describe(line, container);
        }
    }
    // Those whose processes we do not see have at least their own numbers.
    for (at, container) in all.iter().enumerate().filter(|(_, one)| one.running) {
        let is_there = own
            .iter()
            .any(|process| process.container.as_ref() == Some(&container.name));
        if is_there || !app.is_wanted(&[&container.name, &container.image, &container.status]) {
            continue;
        }
        let cpu = f64::from(container.cpu.unwrap_or(0.0)) / app.model.cores as f64;
        let memory = container.memory.unwrap_or(0) as f64;
        let mut line = Line {
            before: "  ".into(),
            look: Look::Head,
            now: Some([cpu, memory, 0.0, 0.0, 0.0, 0.0]),
            ..Line::new(Pick::Container(at), None, &container.name)
        };
        describe(&mut line, container);
        lines.push(line);
    }
    lines
}

fn describe(line: &mut Line, container: &Container) {
    let (time, health) = state(&container.status);
    line.cells = vec![time, container.image.clone()];
    match health {
        "" => {}
        "healthy" => line.note = "healthy".into(),
        _ => {
            line.note = health.into();
            line.look = Look::Trouble;
        }
    }
}

/// `Up 3 hours (healthy)` as a time and a state.
fn state(status: &str) -> (String, &str) {
    let (time, state) = status.split_once(" (").unwrap_or((status, ""));
    let time = time
        .trim_start_matches("Up ")
        .replace("About an", "1")
        .replace("About a", "1")
        .replace("Less than a second", "1 second");
    let short = match time.split_once(' ') {
        Some((count, unit)) => {
            let hours = count.parse::<u32>().ok().filter(|_| unit == "hours");
            match (hours, unit) {
                (Some(hours @ 24..), _) => format!("{}d {}h", hours / 24, hours % 24),
                (_, "second" | "seconds") => format!("{count}s"),
                (_, "minute" | "minutes") => format!("{count}min"),
                (_, "hour" | "hours") => format!("{count}h"),
                (_, "day" | "days") => format!("{count}d"),
                (_, "week" | "weeks") => format!("{count}w"),
                _ => time,
            }
        }
        None => time,
    };
    let state = state.trim_end_matches(')');
    (short, state.trim_start_matches("health: "))
}

fn list_stopped(buf: &mut Buffer, area: Rect, stopped: &[&Container]) {
    let title = format!("{} STOPPED", stopped.len());
    bold(buf, area.x, area.y, 30, &title, HIGH);
    let third = area.width / 3;
    let fits = usize::from(area.height).saturating_sub(1);
    for (n, (y, one)) in (area.y + 1..).zip(stopped).take(fits).enumerate() {
        if n + 1 == fits && stopped.len() > fits {
            let text = format!("and {} more", stopped.len() - n);
            put(buf, area.x, y, third, &text, TEXT);
            return;
        }
        put(buf, area.x, y, third - 2, &one.name, TEXT);
        let status = one.status.to_lowercase();
        put(buf, area.x + third, y, third - 2, &status, DIM);
        put(buf, area.x + third * 2, y, third, &one.image, DIM);
    }
}

/// The container that a group stands for.
pub fn of_group(app: &App, id: Gid) -> Option<&Container> {
    let group = &app.model.groups[id];
    let mut all = app.model.now.containers.iter();
    all.find(|one| group.kind == Kind::Container && *one.name == *group.name)
}

/// Words about one that has no processes to look at.
pub fn about(container: &Container) -> Vec<(String, crate::paint::Rgb)> {
    let (_, health) = state(&container.status);
    let color = if matches!(health, "" | "healthy") {
        TEXT
    } else {
        WARN
    };
    vec![
        (container.status.to_lowercase(), color),
        (container.image.clone(), DIM),
        ("Its processes cannot be seen from here.".into(), TEXT),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_short() {
        let of = |status| {
            let (time, health) = state(status);
            format!("{time}|{health}")
        };
        assert_eq!(of("Up 3 hours (healthy)"), "3h|healthy");
        assert_eq!(of("Up 25 hours"), "1d 1h|");
        assert_eq!(of("Up About an hour (unhealthy)"), "1h|unhealthy");
        assert_eq!(of("Up 2 minutes (health: starting)"), "2min|starting");
        assert_eq!(of("running"), "running|");
        assert_eq!(of(""), "|");
    }
}
