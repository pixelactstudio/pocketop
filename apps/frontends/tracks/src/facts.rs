//! What the picked row is, in words.

use kit::rows::Key;
use kit::{Container, Service};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Page, Pick};
use crate::lists;
use crate::model::{CPU, Gid, Kind, MEMORY};
use crate::paint::*;
use crate::words::{bytes, count, percent, short, wrap};

/// Lines of text that end with their place.
struct Text<'a> {
    buf: &'a mut Buffer,
    area: Rect,
}

impl Text<'_> {
    fn title(&mut self, text: &str, color: Rgb) {
        for line in wrap(text, self.area.width).iter().take(2) {
            if self.area.height > 0 {
                let Rect { x, y, width, .. } = self.area;
                bold(self.buf, x, y, width, line, color);
                self.next();
            }
        }
    }

    fn say(&mut self, text: &str, color: Rgb) {
        for line in wrap(text, self.area.width) {
            if self.area.height > 0 && !line.is_empty() {
                let Rect { x, y, width, .. } = self.area;
                put(self.buf, x, y, width, &line, color);
                self.next();
            }
        }
    }

    fn next(&mut self) {
        self.area.y += 1;
        self.area.height -= 1;
    }
}

/// Such as `service, 3 processes`.
pub fn kind_of(app: &App, id: Gid) -> String {
    let kind = app.model.groups[id].kind.word();
    let pids = app
        .model
        .program(id)
        .map_or(0, |program| program.pids.len());
    if pids == 0 {
        format!("{kind}, ended")
    } else {
        format!("{kind}, {}", count(pids, "process", "processes"))
    }
}

pub fn draw(app: &App, buf: &mut Buffer, area: Rect) {
    let mut text = Text { buf, area };
    let model = &app.model;
    let now = model.now.time / 1000;
    match &app.picked {
        Some(Pick::Row(Key::Process(pid))) => {
            let Some(process) = model.known(*pid) else {
                return;
            };
            let group = model.id_of(process).map(|id| &model.groups[id]);
            let color = group.map_or(HIGH, |group| name(group.hue));
            text.title(&process.name, color);
            text.say(&format!("process {pid}, {}", process.user), TEXT);
            let age = short(now - process.started as i64);
            let has_ended = model.process(*pid).is_none();
            let runs = format!("runs for {age}");
            text.say(if has_ended { "ended" } else { &runs }, TEXT);
            if let Some(group) = group.filter(|group| *group.name != *process.name) {
                text.say(&format!("part of {}", group.name), TEXT);
            }
            text.say(&process.command, DIM);
        }
        Some(Pick::Row(Key::Group(_))) => {
            if let Some(id) = app.lit() {
                about_group(app, &mut text, id);
            }
        }
        Some(Pick::Service(full)) => {
            let service = model.now.services.iter().find(|one| one.name == *full);
            match (app.lit(), service) {
                (Some(id), _) if model.program(id).is_some() => about_group(app, &mut text, id),
                (_, Some(service)) => {
                    text.title(lists::unit(&service.name), HIGH);
                    about_service(&mut text, service, now);
                }
                _ => {}
            }
        }
        Some(Pick::Container(name)) => {
            let mut all = model.now.containers.iter();
            if let Some(container) = all.find(|one| one.name == *name) {
                text.title(name, HIGH);
                about_container(&mut text, container);
            }
        }
        Some(Pick::Port(port)) => {
            let title = format!("{} port {}", port.protocol, port.port);
            text.title(&title, HIGH);
            let process = port.pid.and_then(|pid| model.known(pid));
            let group = app.lit().map(|id| &model.groups[id]);
            if let Some(process) = process {
                let color = group.map_or(HIGH, |group| name(group.hue));
                text.title(&process.name, color);
                if let Some(group) = group.filter(|group| *group.name != *process.name) {
                    text.say(&format!("part of {}", group.name), TEXT);
                }
                text.say(&format!("process {}, {}", process.pid, process.user), TEXT);
                text.say(&process.command, DIM);
            } else {
                text.say("Only an administrator can see whose it is.", DIM);
            }
        }
        _ => about_machine(app, &mut text),
    }
}

fn about_group(app: &App, text: &mut Text, id: Gid) {
    let model = &app.model;
    let group = &model.groups[id];
    text.title(&group.name, name(group.hue));
    text.say(&kind_of(app, id), TEXT);
    if let Some(program) = model.program(id) {
        let cpu = percent(program.long[CPU]);
        text.say(&format!("{cpu} cpu on average"), TEXT);
        text.say(&format!("{} memory", bytes(program.now[MEMORY])), TEXT);
    }
    if let Some(service) = app.service_of(id) {
        about_service(text, service, model.now.time / 1000);
    }
    let mut all = model.now.containers.iter();
    if group.kind == Kind::Container
        && let Some(container) = all.find(|one| *one.name == *group.name)
    {
        about_container(text, container);
    }
}

fn about_service(text: &mut Text, service: &Service, now: i64) {
    text.say(&service.description, DIM);
    if let Some(state) = lists::state_since(service, now) {
        text.say(&state, TEXT);
    }
    if let Some(times) = service.restarts.filter(|times| *times > 0) {
        let times = count(times as usize, "time", "times");
        text.say(&format!("started again {times}"), TEXT);
    }
}

fn about_container(text: &mut Text, container: &Container) {
    text.say(&container.status.to_lowercase(), TEXT);
    text.say(&container.image, DIM);
}

fn about_machine(app: &App, text: &mut Text) {
    text.title("the whole machine", HIGH);
    let system = &app.extra().status.system;
    text.say(system, DIM);
    let running = |kind: Kind| {
        let runs = app.model.programs.iter().filter(|one| !one.pids.is_empty());
        runs.filter(|one| app.model.groups[one.id].kind == kind)
            .count()
    };
    text.say(&count(running(Kind::Service), "service", "services"), TEXT);
    let containers = running(Kind::Container);
    if containers > 0 || app.page == Page::Containers {
        text.say(&count(containers, "container", "containers"), TEXT);
    }
    let programs = running(Kind::Program);
    text.say(&count(programs, "other program", "other programs"), TEXT);
}
