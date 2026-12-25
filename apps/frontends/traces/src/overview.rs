//! The first page: the last minutes of the whole machine, and its programs.

use kit::rows::Key;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Part, Pick};
use crate::cores;
use crate::devices;
use crate::model::Program;
use crate::parts::{self, Place};
use crate::processes::about;
use crate::scene::{Cols, Scene};
use crate::table::{self, Item, Of, Table};
use crate::words::to_seconds;

/// Rows of the parts, from generous to tight. The first one that leaves enough room for the programs is
/// taken.
#[derive(Clone, Copy)]
struct Plan {
    cpu: u16,
    cores: u16,
    memory: u16,
    flow: u16,
    shelf: u16,
    cards: u16,
    heat: u16,
}

#[rustfmt::skip]
const PLANS: [Plan; 7] = [
    Plan { cpu: 12, cores: 16, memory: 8, flow: 6, shelf: 3, cards: 4, heat: 4 },
    Plan { cpu: 11, cores: 8,  memory: 7, flow: 6, shelf: 2, cards: 4, heat: 3 },
    Plan { cpu: 9,  cores: 8,  memory: 6, flow: 4, shelf: 2, cards: 4, heat: 3 },
    Plan { cpu: 8,  cores: 8,  memory: 4, flow: 4, shelf: 2, cards: 4, heat: 0 },
    Plan { cpu: 7,  cores: 8,  memory: 3, flow: 4, shelf: 2, cards: 1, heat: 0 },
    Plan { cpu: 6,  cores: 4,  memory: 3, flow: 2, shelf: 1, cards: 1, heat: 0 },
    Plan { cpu: 5,  cores: 2,  memory: 1, flow: 2, shelf: 0, cards: 0, heat: 0 },
];

fn places(app: &App, cols: Cols, plan: &Plan) -> Vec<Place> {
    let wide = cols.end - cols.x;
    let many = |most: u16, number: usize| (number as u16).min(most);
    let one = |part| {
        let (rows, shelf) = match part {
            Part::Cpu => (plan.cpu, 0),
            Part::Cores => (cores::rows(app.model.cores, wide, plan.cores), 0),
            Part::Memory => (plan.memory, 0),
            Part::Disk | Part::Network => {
                (plan.flow, devices::shelf_rows(app, wide, part, plan.shelf))
            }
            Part::Cards => (many(plan.cards, app.model.now.gpus.len()), 0),
            Part::Heat => (many(plan.heat, app.model.sensors.len()), 0),
        };
        Place { part, rows, shelf }
    };
    let all = app.parts().into_iter().map(one);
    all.filter(|place| place.rows > 0).collect()
}

fn height(places: &[Place]) -> u16 {
    places.iter().map(Place::height).sum()
}

/// The rooms of all parts, so that `least` rows are left.
fn plan(app: &App, cols: Cols, room: u16, least: u16) -> Vec<Place> {
    let mut all = PLANS.iter().map(|plan| places(app, cols, plan));
    let tight = places(app, cols, &PLANS[PLANS.len() - 1]);
    let mut places = all
        .find(|places| height(places) + least <= room)
        .unwrap_or(tight);
    // What is left over makes the graphs higher, one after the other.
    let mut left = room.saturating_sub(height(&places) + least);
    let grows = |place: &Place| {
        let most = match place.part {
            Part::Cpu => 18,
            Part::Memory => 10,
            Part::Disk | Part::Network => 8,
            _ => 0,
        };
        place.rows < most
    };
    // Disk and network have two halves.
    let step = |place: &Place| 1 + u16::from(matches!(place.part, Part::Disk | Part::Network));
    while left > 0 {
        let before = left;
        for place in places.iter_mut().filter(|place| grows(place)) {
            if left >= step(place) {
                place.rows += step(place);
                left -= step(place);
            }
        }
        if left == before {
            break;
        }
    }
    places
}

pub fn draw(app: &mut App, buf: &mut Buffer, body: Rect) {
    let cols = Cols::new(body);
    let scene = Scene::live(&app.model, app.cursor, cols.width);
    app.column = scene.axis.step as i64;
    let programs: Vec<Item> = app
        .model
        .programs
        .iter()
        .map(|program| item(app, program))
        .collect();
    let batteries = app.model.now.batteries.len() as u16;
    let battery = if batteries > 0 && body.height >= 30 {
        batteries + 1
    } else {
        0
    };
    let rest = body.height - battery;
    let places = match app.open {
        Some(part) => vec![opened(app, cols, part, rest)],
        None => {
            // The head of the list, and a third of the page for what is in it.
            let least = (programs.len() as u16 + 1).min((rest * 2 / 9).max(5));
            plan(app, cols, rest, least)
        }
    };
    let flag = app.cursor.map(to_seconds);
    let mut y = body.y;
    for (n, place) in places.iter().enumerate() {
        let times = (n == 0).then_some(flag.as_deref());
        parts::draw(app, buf, cols, y, *place, &scene, times);
        y += place.height();
    }
    if battery > 0 {
        devices::battery(app, buf, cols, y);
        y += battery;
    }
    let area = Rect {
        y,
        height: body.bottom().saturating_sub(y),
        ..body
    };
    let table = Table {
        title: "PROGRAMS",
        heads: &[table::Head {
            text: "what it is",
            width: 0,
            is_right: false,
        }],
        items: &programs,
        least: if body.width >= 160 { 38 } else { 0 },
    };
    table::live(app, buf, area, &table, 1);
    // The parts come before the programs in the order of the page.
    let mut order: Vec<Pick> = places.iter().map(|place| Pick::Part(place.part)).collect();
    order.append(&mut app.order);
    app.order = order;
}

/// One part with the page for itself, except for a few programs.
fn opened(app: &App, cols: Cols, part: Part, room: u16) -> Place {
    let rows = room - (room / 4).max(4) - 1;
    let wide = cols.end - cols.x;
    let (rows, shelf) = match part {
        Part::Cores => (cores::rows(app.model.cores, wide, rows), 0),
        Part::Cards => {
            let cards = app.model.now.gpus.len().max(1) as u16;
            (rows / cards * cards, 0)
        }
        Part::Heat => {
            let sensors = app.model.sensors.len().max(1) as u16;
            ((rows / sensors).min(4) * sensors, 0)
        }
        Part::Disk | Part::Network => {
            let number = if part == Part::Disk {
                app.model.drives.len()
            } else {
                app.adapters().count()
            } as u16;
            // As high rows as fit, below their title. What is left makes the graphs higher.
            let each = (rows / 2 / number.max(1)).clamp(1, 3);
            let shelf = (number * each + 1).min(rows / 2);
            ((rows - shelf) / 2 * 2, shelf)
        }
        Part::Cpu | Part::Memory => (rows, 0),
    };
    Place {
        part,
        rows: rows.max(1),
        shelf,
    }
}

fn item(app: &App, program: &Program) -> Item {
    let group = &app.model.groups[program.id];
    let mut item = Item::new(Pick::Row(Key::Group(group.name.to_string())), &group.name);
    item.group = Some(program.id);
    item.of = Of::Group(program.id);
    item.is_head = group.hue.is_some();
    let number = program.pids.len();
    if number == 0 {
        (item.note, item.is_faint) = ("ended".into(), true);
    } else {
        item.used = Some(program.now);
    }
    if number > 1 {
        item.note = format!("×{number}");
    }
    item.cells = vec![about(app, program.id, number)];
    item
}
