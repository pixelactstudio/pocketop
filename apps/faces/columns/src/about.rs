//! What the picked row is, in words, for the corner of the pages with lists.

use kit::rows::{Key, Sort};
use kit::{Container, Service};
use ratatui::buffer::Buffer;

use crate::app::{App, Lit, Page, Pick};
use crate::head::Corner;
use crate::lists;
use crate::model::{Gid, Kind};
use crate::paint::*;
use crate::words::{count, short};

pub fn draw(app: &App, buf: &mut Buffer, corner: &mut Corner) {
    let model = &app.model;
    let now = model.now.time / 1000;
    match &app.picked {
        Some(Pick::Row(Key::Process(pid))) => {
            let Some(process) = model.known(*pid) else {
                return;
            };
            let group = model.id_of(process).map(|id| &model.groups[id]);
            let color = group.map_or(HIGH, |group| name(group.hue));
            corner.say(buf, &process.name, color, true);
            let age = short(now - process.started as i64);
            let state = if model.process(*pid).is_none() {
                "ended".into()
            } else {
                format!("runs for {age}")
            };
            let of = group
                .filter(|group| *group.name != *process.name)
                .map_or(String::new(), |group| format!(" of {}", group.name));
            let text = format!("process {pid}{of}, as {}, {state}", process.user);
            corner.say(buf, &text, TEXT, false);
            corner.say(buf, &process.command, DIM, false);
        }
        Some(Pick::Row(Key::Group(_))) => {
            if let Some(id) = app.lit().and_then(Lit::group) {
                group(app, buf, corner, id);
            }
        }
        Some(Pick::Service(full)) => {
            let mut all = model.now.services.iter();
            let one = all.find(|one| one.name == *full);
            let hue = app.lit().and_then(Lit::group);
            let hue = hue.and_then(|id| model.groups[id].hue);
            if let Some(one) = one {
                let color = if hue.is_some() { name(hue) } else { HIGH };
                corner.say(buf, lists::unit(&one.name), color, true);
                service(buf, corner, one, now);
            }
        }
        Some(Pick::Container(name)) => {
            let mut all = model.now.containers.iter();
            if let Some(one) = all.find(|one| one.name == *name) {
                corner.say(buf, name, HIGH, true);
                container(buf, corner, one);
            }
        }
        Some(Pick::Port(port)) => {
            let text = format!("{} port {}", port.protocol, port.port);
            corner.say(buf, &text, HIGH, true);
            let process = port.pid.and_then(|pid| model.known(pid));
            if let Some(process) = process {
                let text = format!(
                    "{}, process {}, as {}",
                    process.name, process.pid, process.user
                );
                corner.say(buf, &text, TEXT, false);
                corner.say(buf, &process.command, DIM, false);
            } else {
                corner.say(
                    buf,
                    "Only an administrator can see whose it is.",
                    TEXT,
                    false,
                );
            }
        }
        _ => page(app, buf, corner),
    }
}

fn group(app: &App, buf: &mut Buffer, corner: &mut Corner, id: Gid) {
    let model = &app.model;
    let group = &model.groups[id];
    let program = model.program(id);
    let pids = program.map_or(0, |program| program.pids.len());
    corner.say(buf, &group.name, name(group.hue), true);
    let number = match pids {
        0 => "ended".into(),
        _ => count(pids, "process", "processes"),
    };
    let text = format!("{}, {number}", group.kind.word());
    corner.say(buf, &text, TEXT, false);
    if let Some(one) = app.service_of(id) {
        service(buf, corner, one, model.now.time / 1000);
    }
    let mut all = model.now.containers.iter();
    if group.kind == Kind::Container
        && let Some(one) = all.find(|one| *one.name == *group.name)
    {
        container(buf, corner, one);
    }
}

fn service(buf: &mut Buffer, corner: &mut Corner, one: &Service, now: i64) {
    corner.say(buf, &one.description, TEXT, false);
    let state = lists::state_since(one, now);
    let again = one.restarts.filter(|times| *times > 0);
    let again = again.map(|times| {
        let times = count(times as usize, "time", "times");
        format!("started again {times}")
    });
    let parts: Vec<String> = state.into_iter().chain(again).collect();
    if !parts.is_empty() {
        corner.say(buf, &parts.join(", "), DIM, false);
    }
}

fn container(buf: &mut Buffer, corner: &mut Corner, one: &Container) {
    corner.say(buf, &one.status.to_lowercase(), TEXT, false);
    corner.say(buf, &one.image, DIM, false);
}

/// Without a row that is picked: what this page has.
fn page(app: &App, buf: &mut Buffer, corner: &mut Corner) {
    if !app.rows.filter.is_empty() && !app.is_typing {
        let text = format!(
            "Only rows with “{}” in them. Esc shows all.",
            app.rows.filter
        );
        corner.say(buf, &text, HIGH, false);
        return;
    }
    let running = |kind: Kind| {
        let runs = app.model.programs.iter().filter(|one| !one.pids.is_empty());
        runs.filter(|one| app.model.groups[one.id].kind == kind)
            .count()
    };
    let text = match app.page {
        Page::Processes => {
            let order = match app.rows.sort {
                Sort::Cpu => "most processor time of the last minutes first",
                Sort::Memory => "most memory first",
                Sort::Disk => "most reading and writing first",
                Sort::Network => "most network use first",
                Sort::Name => "by name",
            };
            format!(
                "{}, {} and {}. Sorted: {order}.",
                count(running(Kind::Service), "service", "services"),
                count(running(Kind::Container), "container", "containers"),
                count(running(Kind::Program), "other program", "other programs"),
            )
        }
        Page::Services => {
            "What the system starts by itself. The color is that of the program on all \
                           pages. Press r to restart the one that is picked."
                .into()
        }
        Page::Containers => "Containers and the processes in them.".into(),
        Page::Ports => "Where programs wait for connections. What is open to the network can be \
                        reached by other computers."
            .into(),
        _ => return,
    };
    corner.say(buf, &text, TEXT, false);
}
