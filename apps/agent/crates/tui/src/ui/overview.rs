use std::cmp::Reverse;

use pocketop_core::{Battery, BatteryState, Cpu, Disk, Gpu, GpuProgram};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;

use super::graph::{draw_bar, draw_dots, draw_dotted};
use super::table::{Look, draw_in, filter, mark};
use super::{
    Targets, border_of, celsius, counted, draw_choices, draw_paces, draw_panel, draw_split, meter,
    percent, section,
};
use crate::app::{Action, App, Panel, Reading, Screen, processor_heat};
use crate::format::part;
use crate::programs::KINDS;
use crate::{format, theme};

/// Width that a core likes: its number, a graph and its percent.
const CORE: u16 = 27;
/// With less than this there is no room for the graph.
const SMALLEST_CORE: u16 = 12;
/// Width that the meters of the processor and the cards like.
const NUMBERS: u16 = 55;
/// Width of the graphs behind those meters.
const SMALL_GRAPH: u16 = 5;
/// From this height on there is only room for the numbers.
const SMALL: u16 = 16;
/// From this size on, the boxes of the row are below each other, next to the list.
const LARGE: (u16, u16) = (170, 38);
/// Smallest width of a box in the row.
const CARD: u16 = 20;
/// Width of a part of the computer in a wide box for the hardware.
const PART: u16 = 30;
const NO_LIMIT: u16 = u16::MAX;

/// Smallest height, the one it likes, and the largest it can use.
type Heights = (u16, u16, u16);

pub fn draw(frame: &mut Frame, app: &mut App, targets: &mut Targets, mut area: Rect) {
    let layout = &app.layout;
    if !app.alerts.firing.is_empty() && area.height > SMALL {
        let line = Rect { height: 1, ..area };
        draw_alerts(frame, app, line);
        targets.push((line, Action::Show(Screen::Alerts)));
        area.y += 1;
        area.height -= 1;
    }
    let sized = |panels: &[(Panel, Option<u16>)]| -> Vec<(Panel, Heights)> {
        let sized = panels.iter().filter_map(|&(panel, fixed)| {
            let heights = heights(app, panel, area)?;
            Some((panel, fixed.map_or(heights, |fixed| (fixed, fixed, fixed))))
        });
        sized.collect()
    };
    let top = sized(&layout.top);
    let left = sized(&layout.left);
    let right = sized(&layout.right);
    let bottom = sized(&layout.bottom);
    let row = sized(&layout.row);
    let split = layout.split;
    let has_sides = !left.is_empty() || !right.is_empty();
    let is_large = area.width >= LARGE.0 && area.height >= LARGE.1;

    let mut places = Vec::new();
    if area.width < 80 && has_sides {
        places.extend(stack(area, &[top, row, left, right, bottom].concat()));
    } else {
        // The upper panels get what they like, and the ones below share the rest.
        let liked: Vec<_> = top
            .iter()
            .map(|&(panel, (smallest, liked, _))| (panel, (smallest, liked, liked)))
            .collect();
        places.extend(stack(area, &liked));
        let used = places.iter().map(|(_, place)| place.height).sum();
        let below = without_top(area, used);
        if is_large && !has_sides && !row.is_empty() && !bottom.is_empty() {
            // Boxes over the whole width would be mostly empty. Below each other there is room for
            // their graphs, and the list has the full height.
            let halves = [Constraint::Percentage(62), Constraint::Fill(1)];
            let [on_left, on_right] = Layout::horizontal(halves).areas(below);
            // The memory gets what is left, and the network never becomes the largest thing here.
            let row: Vec<_> = row
                .into_iter()
                .map(|(panel, heights)| match (panel, heights) {
                    (Panel::Memory, (least, liked, _)) => (panel, (least, liked, NO_LIMIT)),
                    (Panel::Network, (least, liked, NO_LIMIT)) => (panel, (least, liked, 14)),
                    (Panel::Hardware, (least, liked, most)) if liked == most => {
                        let height = hardware(app, on_right.width.saturating_sub(4));
                        (panel, (height.min(least), height, height))
                    }
                    _ => (panel, heights),
                })
                .collect();
            places.extend(stack(on_left, &bottom));
            places.extend(stack(on_right, &row));
            for (panel, area) in places {
                draw_one(frame, app, targets, panel, area);
            }
            return;
        }
        let below = draw_row(frame, app, targets, below, area.height);
        let lowest = match has_sides {
            true => bottom.iter().map(|(_, heights)| heights.0).sum(),
            false => below.height,
        };
        let parts = [Constraint::Min(0), Constraint::Length(lowest)];
        let [sides, lowest] = Layout::vertical(parts).areas(below);
        let split = match (left.is_empty(), right.is_empty()) {
            (true, _) => 0,
            (_, true) => 100,
            _ => split,
        };
        let halves = [Constraint::Percentage(split), Constraint::Fill(1)];
        let [on_left, on_right] = Layout::horizontal(halves).areas(sides);
        places.extend(stack(on_left, &left));
        places.extend(stack(on_right, &right));
        places.extend(stack(lowest, &bottom));
    }
    for (panel, area) in places {
        draw_one(frame, app, targets, panel, area);
    }
}

fn draw_one(frame: &mut Frame, app: &mut App, targets: &mut Targets, panel: Panel, area: Rect) {
    match panel {
        Panel::Cpu => draw_cpu(frame, app, targets, area),
        Panel::Memory => draw_memory(frame, app, targets, area),
        Panel::Battery => draw_batteries(frame, app, area),
        Panel::Network => draw_network(frame, app, targets, area),
        Panel::Disks => draw_disks(frame, app, area),
        Panel::Gpus => draw_gpus(frame, app, area),
        Panel::Temperatures => draw_temperatures(frame, app, area),
        Panel::Hardware => draw_hardware(frame, app, area),
        Panel::Processes => draw_programs(frame, app, targets, area),
    }
}

fn without_top(area: Rect, lines: u16) -> Rect {
    let lines = lines.min(area.height);
    Rect {
        y: area.y + lines,
        height: area.height - lines,
        ..area
    }
}

/// Boxes of the same size next to each other, with a few numbers each. Returns what is left below.
fn draw_row(
    frame: &mut Frame,
    app: &mut App,
    targets: &mut Targets,
    area: Rect,
    whole: u16,
) -> Rect {
    let row = app.layout.row.iter().copied();
    let row: Vec<_> = row
        .filter(|(panel, _)| heights(app, *panel, area).is_some())
        .collect();
    if row.is_empty() {
        return area;
    }
    let fixed = row.iter().filter_map(|(_, fixed)| *fixed).max();
    let height = fixed.unwrap_or_else(|| {
        // Two lines for each disk, where there is room.
        let wanted = (app.snapshot.disks.len() as u16 * 2).max(5) + 2;
        wanted.min(match whole {
            0..=25 => 5,
            26..=33 => 6,
            _ => 8,
        })
    });
    let columns = usize::from(area.width / CARD).clamp(1, row.len());
    // Two rows of two in a narrow window, and never three with one below.
    let columns = if columns < row.len() {
        columns.min(2)
    } else {
        columns
    };
    let mut below = area;
    for panels in row.chunks(columns) {
        if below.height < height {
            break;
        }
        let line = Rect { height, ..below };
        let places = Layout::horizontal(vec![Constraint::Fill(1); columns]).split(line);
        for ((panel, _), place) in panels.iter().zip(places.iter()) {
            match panel {
                Panel::Memory => draw_memory_card(frame, app, *place),
                Panel::Disks => draw_disks_card(frame, app, *place),
                Panel::Network => draw_network_card(frame, app, *place),
                panel => draw_one(frame, app, targets, *panel, *place),
            }
        }
        below = without_top(below, height);
    }
    below
}

/// A bar over the whole line.
fn bar(color: Color, percent: f64, width: u16) -> Line<'static> {
    let mut line = meter(color, "", percent, "", width + 1);
    line.spans.truncate(3);
    line
}

fn draw_memory_card(frame: &mut Frame, app: &App, area: Rect) {
    let Some(memory) = &app.snapshot.memory else {
        draw_panel(frame, area, section("Memory", theme::MEMORY));
        return;
    };
    let used = percent(memory.used, memory.total);
    let inner = draw_panel(frame, area, panel_with("Memory", theme::MEMORY, Some(used)));
    let of = |used, total| format!("{} of {}", format::bytes(used), format::bytes(total));
    let mut rows = inner.rows();
    if let Some(line) = rows.next() {
        frame.render_widget(bar(theme::MEMORY, used, line.width), line);
    }
    let mut lines = vec![("Used", of(memory.used, memory.total))];
    if memory.swap_total > 0 {
        let whole = of(memory.swap_used, memory.swap_total);
        let fits = whole.len() + 5 <= inner.width.into();
        let swap = if fits {
            whole
        } else {
            format::bytes(memory.swap_used)
        };
        lines.push(("Swap", swap));
    }
    lines.extend(memory.cache.map(|cache| ("Cache", format::bytes(cache))));
    lines.extend(memory.free.map(|free| ("Free", format::bytes(free))));
    for (line, (name, value)) in rows.zip(lines) {
        // In a narrow box, a number with `of` says what it is.
        let name = match name.len() + value.len() < line.width.into() {
            true => name.fg(theme::DIM),
            false => "".into(),
        };
        draw_split(frame, line, name.into(), value.fg(theme::TEXT).into());
    }
}

/// How full each disk is, and what is left where there is room. The fullest ones if not all fit.
fn draw_disks_card(frame: &mut Frame, app: &App, area: Rect) {
    let mut disks: Vec<&Disk> = app.snapshot.disks.iter().collect();
    let height = usize::from(area.height) - 2;
    if disks.len() > height {
        let full = |disk: &Disk| percent(disk.used, disk.total);
        disks.sort_by(|a, b| full(b).total_cmp(&full(a)));
    }
    let title = counted("Disks", disks.len().min(height), disks.len());
    let inner = draw_panel(frame, area, section(title, theme::DISK));
    let has_two = height >= disks.len() * 2;
    let has_health = height >= disks.len() * 3;
    let mut rows = inner.rows();
    for disk in disks {
        let Some(line) = rows.next() else { break };
        let percent = percent(disk.used, disk.total);
        let color = theme::level(percent / 100.0);
        let name = Line::from(disk.mount.clone()).fg(theme::TEXT);
        // That the drive says it fails matters more than what is left on it.
        let more = match is_failing(disk) {
            true => "failing ".fg(theme::BAD).bold(),
            false => {
                let free = format::bytes(disk.total.saturating_sub(disk.used));
                format!("{free} free ").fg(theme::DIM)
            }
        };
        let mut right = Line::from(format!("{percent:>3.0}%").fg(color).bold());
        if is_failing(disk) || name.width() + more.width() + 6 <= line.width.into() {
            right.spans.insert(0, more);
        }
        draw_split(frame, line, name, right);
        if has_two && let Some(line) = rows.next() {
            frame.render_widget(bar(theme::DISK, percent, line.width), line);
        }
        if has_health && let Some(line) = rows.next() {
            frame.render_widget(health(disk, line.width.into()), line);
        }
    }
}

fn draw_network_card(frame: &mut Frame, app: &App, area: Rect) {
    let inner = draw_panel(frame, area, section("Network", theme::DOWN));
    let mut rows = inner.rows();
    for (name, rate, color) in [
        ("↓ Down", app.down_rate, theme::DOWN),
        ("↑ Up", app.up_rate, theme::UP),
    ] {
        let Some(line) = rows.next() else { return };
        let rate = Line::from(format::rate(rate).fg(theme::TEXT).bold());
        draw_split(frame, line, name.fg(color).into(), rate);
    }
    // Where others reach this computer, with a real interface first. The bridges of containers and
    // virtual machines only lead to those.
    let inside = ["docker", "br-", "veth", "virbr"];
    let networks = app.snapshot.networks.iter();
    let mut networks: Vec<_> = networks
        .filter(|network| !inside.iter().any(|start| network.name.starts_with(start)))
        .collect();
    networks.sort_by_key(|network| !network.physical);
    for network in networks {
        let Some(address) = network.addresses.first() else {
            continue;
        };
        if address.starts_with("127.") || address == "::1" {
            continue;
        }
        let Some(line) = rows.next() else { return };
        let address = Line::from(address.clone()).fg(theme::TEXT);
        let name = Line::from(network.name.clone()).fg(theme::DIM);
        if name.width() + 1 + address.width() <= line.width.into() {
            draw_split(frame, line, name, address);
        } else {
            frame.render_widget(address, line);
        }
    }
}

/// How many parts are next to each other in a box for the hardware.
fn parts_in(width: u16) -> u16 {
    (width / PART).max(1)
}

/// Height of the box for the hardware, when it is so wide inside.
fn hardware(app: &App, width: u16) -> u16 {
    let snapshot = &app.snapshot;
    let parts = snapshot.temperatures.len() + snapshot.gpus.len() + snapshot.fans.len();
    let worn = snapshot
        .batteries
        .iter()
        .flat_map(|one| battery(one, width).1);
    let batteries = snapshot.batteries.len() + worn.count();
    let lines = (parts + batteries).div_ceil(parts_in(width).into());
    (lines as u16 + 2).clamp(4, 10)
}

/// How full a battery is, and lines for what is known of its wear. That matters less than the graphics
/// cards, which would push it out of a small box. So it is beside the charge where there is room.
/// `width` is that of the box inside, or 0 when it is not known yet.
fn battery(battery: &Battery, width: u16) -> (Line<'static>, Vec<(String, Line<'static>)>) {
    let state = match battery.state {
        BatteryState::Charging => " charging",
        _ => "",
    };
    let color = theme::level(1.0 - f64::from(battery.percent) / 100.0);
    let mut charge = Line::from(format!("{:.0}%{state}", battery.percent).fg(color));
    let mut lines = Vec::new();
    if let Some(health) = battery.health {
        let holds = format!("holds {health:.0}%  ");
        // Several columns can be that narrow, with their spacing.
        let room = if width == 0 { PART } else { width }.min(PART - 4);
        if "Battery ".len() + holds.len() + charge.width() <= room.into() {
            charge.spans.insert(0, holds.fg(theme::DIM));
        } else {
            let health = format!("{health:.0}%").fg(theme::TEXT);
            lines.push(("Battery health".into(), health.into()));
        }
    }
    if let Some(cycles) = battery.cycles {
        let cycles = cycles.to_string().fg(theme::TEXT);
        lines.push(("Battery cycles".into(), cycles.into()));
    }
    (charge, lines)
}

/// One line for each part of the computer: the hottest sensor of it, and how busy a card is.
fn draw_hardware(frame: &mut Frame, app: &App, area: Rect) {
    let inner = draw_panel(frame, area, section("Hardware", theme::ACCENT));
    let snapshot = &app.snapshot;
    let mut heat: Vec<(String, Span)> = Vec::new();
    let mut hottest: Vec<_> = snapshot.temperatures.iter().collect();
    hottest.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
    let knows_card = snapshot.gpus.iter().any(|gpu| gpu.celsius.is_some());
    for sensor in hottest {
        let name = part(&sensor.label).unwrap_or(&sensor.label);
        if !heat.iter().any(|(other, _)| other == name) && !(name == "GPU" && knows_card) {
            heat.push((name.to_owned(), celsius(sensor.celsius, sensor.critical)));
        }
    }
    // The processor is what people look for first.
    heat.sort_by_key(|(name, _)| name != "CPU");
    let mut heat = heat
        .into_iter()
        .map(|(name, value)| (name, Line::from(value)));
    let mut lines: Vec<(String, Line)> = heat.next().into_iter().collect();
    let mut worn = Vec::new();
    for one in &snapshot.batteries {
        let (charge, wear) = battery(one, inner.width);
        lines.push(("Battery".into(), charge));
        worn.extend(wear);
    }
    for (index, gpu) in snapshot.gpus.iter().enumerate() {
        let name = card_name(index, snapshot.gpus.len());
        let mut value = Line::default();
        if gpu.asleep {
            value.push_span("asleep".fg(theme::DIM));
        }
        if let Some(usage) = gpu.usage {
            let color = theme::level(f64::from(usage) / 100.0);
            value.push_span(format!("{usage:.0}%").fg(color));
        }
        if let Some(degrees) = gpu.celsius {
            value.push_span("  ");
            value.push_span(celsius(degrees, None));
        }
        lines.push((name, value));
    }
    lines.extend(worn);
    lines.extend(heat);
    for fan in &snapshot.fans {
        let value = format!("{} rpm", fan.rpm).fg(theme::TEXT);
        // The name of the chip in front says nothing.
        let name = fan
            .label
            .split_once(' ')
            .map_or(&*fan.label, |(_, name)| name);
        lines.push((name.to_owned(), value.into()));
    }
    if lines.is_empty() && app.ready {
        let text = Line::from("No sensors").fg(theme::DIM);
        frame.render_widget(text, inner);
    }
    // In a wide box a value would be far away from its name.
    let needed = lines.len().div_ceil(inner.height.max(1).into()) as u16;
    let columns = parts_in(inner.width).min(needed.max(1));
    let places = Layout::horizontal(vec![Constraint::Fill(1); columns.into()]).spacing(4);
    let places = places.split(inner);
    let rows = places.iter().flat_map(|place| place.rows());
    for (line, (name, value)) in rows.zip(lines) {
        draw_split(frame, line, Line::from(name).fg(theme::DIM), value);
    }
}

/// What is wrong, in words, the worst first. What does not fit is only counted.
fn draw_alerts(frame: &mut Frame, app: &App, area: Rect) {
    let mut alerts: Vec<_> = app.alerts.firing.iter().collect();
    alerts.sort_by_key(|alert| Reverse(alert.severity));
    let mut line = Line::default();
    for (index, alert) in alerts.iter().enumerate() {
        let (mark, color) = mark(alert.severity);
        let text = format!(" {mark} {} ", alert.message).fg(color).bold();
        let rest = alerts.len() - index;
        // The others still have to be counted behind it.
        let reserve = if rest > 1 { 12 } else { 0 };
        if index > 0 && line.width() + text.width() + reserve > area.width.into() {
            line.push_span(format!(" and {rest} more").fg(theme::DIM));
            break;
        }
        line.push_span(text);
    }
    frame.render_widget(line, area);
}

/// Nothing for hardware that is not there.
fn heights(app: &App, panel: Panel, area: Rect) -> Option<Heights> {
    let snapshot = &app.snapshot;
    let lines = |lines: usize| lines as u16 + 2;
    Some(match panel {
        Panel::Cpu => {
            let height = match area.height {
                ..16 => 5,
                height @ ..40 => (height * 3 / 10).max(8),
                height => {
                    let most = if area.width >= LARGE.0 { 22 } else { 16 };
                    // A bit more where all cores then fit into two columns, with the cards below.
                    let cores = snapshot.cpu.as_ref().map_or(0, |cpu| cpu.cores.len());
                    let numbers = cores.div_ceil(2) + snapshot.gpus.len() + 6;
                    let numbers = numbers.min(usize::from(height) * 7 / 20) as u16;
                    (height * 3 / 10).max(numbers).min(most)
                }
            };
            (5, height, height)
        }
        // The graph is left out first, then what is cache and what is free.
        Panel::Memory => {
            let height = match area.height {
                ..30 => 5,
                height => (height / 5).clamp(9, 13),
            };
            (4, height, height)
        }
        Panel::Battery if snapshot.batteries.is_empty() => return None,
        Panel::Battery => {
            let height = lines(snapshot.batteries.len());
            (3, height, height)
        }
        Panel::Network => (6, 10, NO_LIMIT),
        Panel::Disks => {
            let count = snapshot.disks.len();
            // In a small window the other panels need the second line of each disk more. The third
            // one is only for what is left over.
            let (liked, most) = match area.height {
                ..30 => (count.max(1), count * 2),
                _ => (count * 2, count * 3),
            };
            let most = lines(most).max(3);
            (lines(count.clamp(1, 3)), lines(liked).max(3), most)
        }
        Panel::Gpus if snapshot.gpus.is_empty() => return None,
        // It likes to show all cards, and can use a line for each of their programs.
        Panel::Gpus => {
            let cards = lines(snapshot.gpus.len() * 2);
            let programs = snapshot.gpus.iter().map(|gpu| programs(gpu).len() as u16);
            (lines(2), cards, cards + programs.sum::<u16>())
        }
        Panel::Temperatures => {
            let sensors = lines(snapshot.temperatures.len() + snapshot.fans.len()).max(3);
            (3, sensors.min(9), sensors)
        }
        Panel::Hardware => {
            let height = hardware(app, 0).max(5);
            (5, height, height)
        }
        Panel::Processes => (4, 12, NO_LIMIT),
    })
}

/// Places panels from top to bottom. Panels that do not fit are left out. Spare lines first go to
/// what each panel likes, then to those that have more to say, and the rest to a graph or a list.
fn stack(area: Rect, panels: &[(Panel, Heights)]) -> Vec<(Panel, Rect)> {
    let mut spare = area.height;
    let mut placed = Vec::new();
    for &(panel, heights) in panels {
        if heights.0 <= spare {
            spare -= heights.0;
            placed.push((panel, heights.0, heights));
        }
    }
    let limits: [fn(Heights) -> u16; 3] = [
        |(_, liked, _)| liked,
        |(_, liked, largest)| if largest == NO_LIMIT { liked } else { largest },
        |(_, _, largest)| largest,
    ];
    for limit in limits {
        for (panel, height, heights) in &mut placed {
            let wanted = limit(*heights) - *height;
            // Another line for each disk, or for none.
            if *panel != Panel::Disks || wanted <= spare {
                let extra = wanted.min(spare);
                *height += extra;
                spare -= extra;
            }
        }
    }
    let mut y = area.y;
    let places = placed.into_iter().map(|(panel, height, _)| {
        let place = Rect::new(area.x, y, area.width, height);
        y += height;
        (panel, place)
    });
    places.collect()
}

/// A panel with a number right behind its name.
fn panel_with(title: &'static str, color: Color, value: Option<f64>) -> Block<'static> {
    let mut line = Line::from(format!(" {title} ").fg(color).bold());
    if let Some(percent) = value {
        let color = theme::level(percent / 100.0);
        line.push_span(format!(" {percent:.0}% ").fg(color).bold());
    }
    section("", color).title(line)
}

/// The last minutes of the processor, and all numbers in a box of their own on the right.
fn draw_cpu(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    let Some(cpu) = &app.snapshot.cpu else {
        draw_panel(frame, area, panel_with("CPU", theme::CPU, None));
        return;
    };
    let inside = Block::bordered().inner(area);
    let numbers = Numbers::fit(inside, cpu.cores.len(), app.snapshot.gpus.len());
    let has_box = numbers.as_ref().is_some_and(|numbers| numbers.has_box);
    let mut block = panel_with("CPU", theme::CPU, Some(cpu.usage.into()));
    let model = Line::from(format!(" {} ", cpu.model)).fg(theme::DIM);
    // The number on the left is more important.
    if !has_box && model.width() + 14 <= area.width.into() {
        block = block.title(model.right_aligned());
    }
    // For those who know what they mean, out of the way of all others. Under 1% there is nothing to
    // see. The most telling is on the right, and what does not fit is left out.
    let high = |name: &str, percent: Option<f32>| {
        let percent = percent.filter(|percent| *percent >= 1.0)?;
        Some(format!(" {name} {percent:.0}% "))
    };
    let has_load = numbers.as_ref().is_some_and(|numbers| numbers.has_load);
    let load = cpu.load.filter(|_| !has_load);
    let load = load.map(|[one, five, fifteen]| {
        format!(" load {one:.2} {five:.2} {fifteen:.2} (1, 5, 15 min) ")
    });
    let mut details = String::new();
    for part in [
        load,
        high("disk wait", cpu.io_wait),
        high("steal", cpu.steal),
        clock(cpu).filter(|_| !has_box),
        cpu.watts
            .filter(|_| !has_box)
            .map(|watts| format!(" {watts:.0} W ")),
    ] {
        if let Some(part) = part
            && details.len() + part.len() + 4 <= area.width.into()
        {
            details.insert_str(0, &part);
        }
    }
    if !details.is_empty() {
        block = block.title_bottom(Line::from(details).fg(theme::DIM).right_aligned());
    }
    frame.render_widget(block, area);
    let end = numbers
        .as_ref()
        .map_or(inside.right() + 1, |numbers| numbers.area.x);
    let graph = Rect {
        x: inside.x + 1,
        width: end.saturating_sub(inside.x + 3),
        ..inside
    };
    draw_percent(frame, app, targets, graph, 0, theme::CPU, |reading| {
        reading.cpu
    });
    if let Some(numbers) = numbers {
        draw_numbers(frame, app, cpu, &numbers);
    }
}

fn clock(cpu: &Cpu) -> Option<String> {
    let mhz = cpu.clock_mhz?;
    Some(format!(" {:.1} GHz ", mhz as f32 / 1000.0))
}

/// `GPU`, with a number from the second one on.
fn card_name(index: usize, count: usize) -> String {
    match count {
        1 => "GPU".into(),
        _ => format!("GPU{index}"),
    }
}

/// Where the numbers next to the graph go.
struct Numbers {
    area: Rect,
    /// Without room for its own border, only the cores are there.
    has_box: bool,
    has_load: bool,
    cards: usize,
    /// Of the cores. There are none when each core is only one character.
    columns: u16,
    rows: u16,
}

impl Numbers {
    /// Tries to show everything first, then without the cards, and then only the cores.
    fn fit(inside: Rect, cores: usize, cards: usize) -> Option<Self> {
        let most = inside.width * 2 / 3;
        let cores = u16::try_from(cores).ok().filter(|cores| *cores > 0)?;
        for has_names in [true, false] {
            for (has_box, cards) in [(true, cards), (true, 0), (false, 0)] {
                // Two for the border, and one for all cores together.
                let around = if has_box { 3 + cards as u16 } else { 0 };
                let free = inside.height.saturating_sub(around);
                let border = if has_box { 2 } else { 0 };
                if free == 0 || most < border + SMALLEST_CORE {
                    continue;
                }
                let columns = cores.div_ceil(free).max(if cores > 4 { 2 } else { 1 });
                let room = (columns.saturating_mul(CORE + 1) - 1).max(NUMBERS);
                let least = columns.saturating_mul(SMALLEST_CORE + 1) - 1;
                let width = room.min(most - border);
                let (columns, rows) = match has_names {
                    true if least > width => continue,
                    true => (columns, cores.div_ceil(columns)),
                    false => (0, cores.div_ceil(width)),
                };
                if rows > free {
                    continue;
                }
                let has_load = has_box && rows < free;
                let height = match has_box {
                    true => around + rows + u16::from(has_load),
                    false => inside.height,
                };
                let area = Rect {
                    // Without a border of its own, it keeps away from that of the panel.
                    x: inside.right() - width - border - u16::from(!has_box),
                    y: inside.y + (inside.height - height) / 2,
                    width: width + border,
                    height,
                };
                return Some(Self {
                    area,
                    has_box,
                    has_load,
                    cards,
                    columns,
                    rows,
                });
            }
        }
        None
    }
}

fn draw_numbers(frame: &mut Frame, app: &App, cpu: &Cpu, numbers: &Numbers) {
    let mut area = numbers.area;
    if numbers.has_box {
        let tone = theme::faded(theme::DIM);
        let title = |text: &str| {
            let text = text.trim().to_owned().fg(theme::TEXT).bold();
            Line::from(vec!["┐".fg(tone), text, "┌".fg(tone)])
        };
        let mut block = section("", theme::CPU);
        let (model, clock) = (title(&short_model(&cpu.model)), clock(cpu));
        let clock = clock.map(|clock| title(&clock));
        let used = clock.as_ref().map_or(0, Line::width);
        if model.width() + used + 4 <= area.width.into() {
            block = block.title(model);
        }
        if let Some(clock) = clock {
            block = block.title(clock.right_aligned());
        }
        let inner = block.inner(area);
        frame.render_widget(block, area);
        area = inner;
    }
    let mut rows = area.rows();
    let last = app.history.iter().rev();
    if numbers.has_box
        && let Some(line) = rows.next()
    {
        let mut more = Vec::new();
        if let Some(sensor) = processor_heat(&app.snapshot) {
            let limit = sensor.critical.filter(|limit| *limit > 0.0);
            let limit = f64::from(limit.unwrap_or(100.0));
            let values = last.clone().map(|reading| reading.celsius);
            more.push(Extra {
                graph: small_values(values, limit),
                text: celsius(sensor.celsius, sensor.critical),
            });
        }
        more.extend(cpu.watts.map(watts));
        draw_usage(frame, line, "CPU", theme::CPU, cpu.usage.into(), more);
    }
    let cores = Rect {
        y: area.y + u16::from(numbers.has_box),
        height: numbers.rows,
        ..area
    };
    draw_cores(frame, app, cores, &cpu.cores, numbers.columns);
    let mut rows = without_top(area, cores.bottom() - area.y).rows();
    if numbers.has_load
        && let (Some([one, five, fifteen]), Some(line)) = (cpu.load, rows.next())
    {
        let load = Line::from(vec![
            "Load avg: ".fg(theme::TEXT).bold(),
            format!("{one:.2} {five:.2} {fifteen:.2}").fg(theme::TEXT),
        ]);
        frame.render_widget(load.right_aligned(), line);
    }
    let gpus = &app.snapshot.gpus;
    for ((index, gpu), line) in gpus.iter().enumerate().take(numbers.cards).zip(rows) {
        let name = card_name(index, gpus.len());
        let Some(usage) = gpu.usage else {
            let state = match gpu.asleep {
                true => " asleep, left alone to save power",
                false => " usage unavailable",
            };
            let name = name.fg(theme::TEXT).bold();
            frame.render_widget(Line::from(vec![name, state.fg(theme::DIM)]), line);
            continue;
        };
        let readings = || last.clone().map(|reading| reading.gpus.get(index));
        let mut more = Vec::new();
        if let (Some(used), Some(total)) = (gpu.memory_used, gpu.memory_total) {
            let text = format!("{}/{}", format::bytes(used), format::bytes(total));
            more.push(Extra {
                graph: small_values(readings().map(|card| card?.memory), 100.0),
                text: format!("{text:>9}").fg(theme::level(percent(used, total) / 100.0)),
            });
        }
        if let Some(degrees) = gpu.celsius {
            more.push(Extra {
                graph: small_values(readings().map(|card| card?.celsius), 100.0),
                text: celsius(degrees, None),
            });
        }
        more.extend(gpu.watts.map(watts));
        draw_usage(frame, line, &name, theme::GPU, usage.into(), more);
    }
}

/// `Ryzen 7 4800H` instead of `AMD Ryzen 7 4800H with Radeon Graphics`.
fn short_model(model: &str) -> String {
    let ends = [" with ", " w/ ", " CPU @", " @ "];
    let end = ends.iter().filter_map(|end| model.find(end)).min();
    let words = model[..end.unwrap_or(model.len())].split_whitespace();
    let words = words.filter(|word| {
        !["AMD", "Intel(R)", "Intel", "Processor"].contains(word) && !word.ends_with("-Core")
    });
    let short = words.collect::<Vec<_>>().join(" ");
    let short = short.replace("(R)", "").replace("(TM)", "");
    if short.is_empty() {
        model.to_owned()
    } else {
        short
    }
}

/// What is behind a meter: a graph of the last seconds, and the number of now.
struct Extra {
    /// The newest first. Empty for no graph.
    graph: Vec<Option<f64>>,
    text: Span<'static>,
}

fn watts(watts: f32) -> Extra {
    let digits = match watts {
        ..10.0 => 2,
        ..100.0 => 1,
        _ => 0,
    };
    Extra {
        graph: Vec::new(),
        text: format!("{:>5}", format!("{watts:.digits$}W")).fg(theme::TEXT),
    }
}

/// The last readings for a graph of `SMALL_GRAPH` columns, up to `limit`.
fn small_values(values: impl Iterator<Item = Option<f32>>, limit: f64) -> Vec<Option<f64>> {
    let values = values.take(usize::from(SMALL_GRAPH) * 2);
    values
        .map(|value| value.map(|value| f64::from(value) / limit))
        .collect()
}

/// A graph of one line, brighter for more. The faintest dots stand for what is not known.
fn draw_small(
    frame: &mut Frame,
    area: Rect,
    color: Color,
    values: impl Iterator<Item = Option<f64>>,
) {
    let empty = "⣀".repeat(area.width.into()).fg(theme::BORDER);
    frame.render_widget(empty, area);
    draw_dotted(frame, area, values, |value| {
        theme::load(color, value, value)
    });
}

/// `CPU ■■■■■■■■■  52% ⣀⣤⣶ 76°C 51.0W`. What does not fit is left out, the graphs first.
fn draw_usage(
    frame: &mut Frame,
    line: Rect,
    name: &str,
    color: Color,
    percent: f64,
    mut more: Vec<Extra>,
) {
    const BAR: usize = 6;
    let around = name.len() + 1 + 5;
    let width = |more: &[Extra]| -> usize {
        let widths = more.iter().map(|extra| {
            let graph = if extra.graph.is_empty() {
                0
            } else {
                usize::from(SMALL_GRAPH) + 1
            };
            graph + 1 + extra.text.width()
        });
        widths.sum()
    };
    while !more.is_empty() && around + BAR + width(&more) > line.width.into() {
        match more.iter_mut().find(|extra| !extra.graph.is_empty()) {
            Some(extra) => extra.graph.clear(),
            None => drop(more.remove(0)),
        }
    }
    let bar = usize::from(line.width).saturating_sub(around + width(&more));
    let ratio = (percent / 100.0).clamp(0.0, 1.0);
    // Something that is there never looks like nothing.
    let filled = (bar as f64 * ratio).ceil() as usize;
    let mut text = Line::from(format!("{name} ").fg(theme::TEXT).bold());
    text.extend((0..filled).map(|part| {
        let height = (part as f64 + 0.5) / bar as f64;
        "■".fg(theme::load(color, height, ratio))
    }));
    text.push_span("■".repeat(bar - filled).fg(theme::BORDER));
    text.push_span(format!(" {percent:>3.0}%").fg(theme::level(ratio)));
    let mut graphs = Vec::new();
    for extra in more {
        text.push_span(" ");
        if !extra.graph.is_empty() {
            graphs.push((line.x + text.width() as u16, extra.graph));
            text.push_span(" ".repeat(usize::from(SMALL_GRAPH) + 1));
        }
        text.push_span(extra.text);
    }
    frame.render_widget(text, line);
    for (x, values) in graphs {
        let place = Rect::new(x, line.y, SMALL_GRAPH, 1).intersection(line);
        draw_small(frame, place, color, values.into_iter());
    }
}

/// A line for each core with its last seconds, or only one character each without any `columns`.
fn draw_cores(frame: &mut Frame, app: &App, area: Rect, cores: &[f32], columns: u16) {
    if columns == 0 {
        let blocks: Vec<Span> = cores
            .iter()
            .map(|core| {
                let load = f64::from(*core) / 100.0;
                super::graph::block(load).fg(theme::status(theme::CPU, load))
            })
            .collect();
        for (line, row) in area.rows().zip(blocks.chunks(area.width as usize)) {
            frame.render_widget(Line::from(row.to_vec()), line);
        }
        return;
    }
    // Columns of the same length.
    let rows = usize::from(area.height).min(cores.len()).max(1);
    let rows = rows.min(cores.len().div_ceil(columns.into()));
    let places = Layout::horizontal(vec![Constraint::Fill(1); columns.into()]).spacing(1);
    let places = places.split(area);
    let name = (cores.len() - 1).to_string().len() + 2;
    for (index, core) in cores.iter().enumerate() {
        let (place, row) = (places[index / rows], index % rows);
        let line = Rect::new(place.x, area.y + row as u16, place.width, 1);
        if index >= rows {
            let wall = &mut frame.buffer_mut()[(line.x - 1, line.y)];
            wall.set_symbol("│").set_fg(theme::faded(theme::DIM));
        }
        let label = format!("{:<name$}", format!("C{index}"));
        let color = theme::level(f64::from(*core) / 100.0);
        draw_split(
            frame,
            line,
            label.fg(theme::TEXT).bold().into(),
            format!("{core:.0}%").fg(color).into(),
        );
        let graph = Rect {
            x: line.x + name as u16,
            width: line.width.saturating_sub(name as u16 + 5),
            ..line
        };
        let values = app.history.iter().rev();
        let values = values.map(|reading| Some(f64::from(*reading.cores.get(index)?) / 100.0));
        draw_small(frame, graph, theme::CPU, values);
    }
}

/// A graph from 0% to 100%, which says so, and how far back it goes.
fn draw_percent(
    frame: &mut Frame,
    app: &App,
    targets: &mut Targets,
    area: Rect,
    chart: usize,
    color: Color,
    value: fn(&Reading) -> f64,
) {
    const GUTTER: u16 = 5;
    let has_time = area.height >= 5;
    let mut plot = Rect {
        height: area.height - u16::from(has_time),
        ..area
    };
    if plot.width > GUTTER * 4 && plot.height > 1 {
        plot.x += GUTTER;
        plot.width -= GUTTER;
        let mut label = |y, text: &'static str| {
            let place = Rect::new(area.x, y, GUTTER, 1);
            frame.render_widget(text.fg(theme::DIM), place);
        };
        label(plot.y, "100%");
        if plot.height >= 8 {
            // Next to the dots.
            label(plot.bottom() - 1 - (plot.height * 2 - 1) / 4, " 50%");
        }
        label(plot.bottom() - 1, "  0%");
    }
    let color = |percent: f64| theme::status(color, percent / 100.0);
    draw_live(frame, app, targets, plot, chart, value, 100.0, color);
    for column in 0..plot.width {
        draw_dots(frame, plot, column, 0.5, theme::BORDER);
    }
    if has_time {
        let line = Rect::new(plot.x, plot.bottom(), plot.width, 1);
        draw_time(frame, app, line);
    }
}

/// When the first column of the live graphs was, below them.
fn draw_time(frame: &mut Frame, app: &App, line: Rect) {
    let mut shown = app.history.iter().rev().take(line.width.into());
    let oldest = shown
        .next_back()
        .map_or(app.snapshot.time, |first| first.time);
    let seconds = (app.snapshot.time - oldest).max(0) as u64 / 1000;
    let left = match seconds {
        ..120 => format!("{seconds} s ago"),
        _ => format!("{} min ago", seconds / 60),
    };
    if seconds > 0 {
        // A graph that has only just begun is not as wide as its place.
        let free = usize::from(line.width).saturating_sub(app.history.len());
        let x = free.min(usize::from(line.width).saturating_sub(left.len() + 4)) as u16;
        let place = Rect {
            x: line.x + x,
            width: line.width - x,
            ..line
        };
        frame.render_widget(Line::from(left).fg(theme::DIM), place);
    }
    frame.render_widget(Line::from("now").fg(theme::DIM).right_aligned(), line);
}

fn draw_memory(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    let Some(memory) = &app.snapshot.memory else {
        draw_panel(frame, area, panel_with("Memory", theme::MEMORY, None));
        return;
    };
    let block = panel_with(
        "Memory",
        theme::MEMORY,
        Some(percent(memory.used, memory.total)),
    );
    let inner = draw_panel(frame, area, block);
    let rows = [
        ("RAM ", memory.used, memory.total),
        ("Swap", memory.swap_used, memory.swap_total),
    ];
    let numbers = 3.min(inner.height);
    let [graph, numbers] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(numbers)]).areas(inner);
    if graph.height > 1 {
        draw_percent(frame, app, targets, graph, 1, theme::MEMORY, |reading| {
            reading.memory
        });
    }
    for (line, (label, used, total)) in numbers.rows().zip(rows) {
        let widget = if total == 0 {
            Line::from(format!("{label} none")).fg(theme::DIM)
        } else {
            usage(label, used, total, line.width)
        };
        frame.render_widget(widget, line);
    }
    let rest = [("cache", memory.cache), ("free", memory.free)]
        .into_iter()
        .filter_map(|(name, bytes)| Some(format!("{name} {}", format::bytes(bytes?))))
        .collect::<Vec<_>>();
    if let Some(line) = numbers.rows().nth(rows.len()) {
        frame.render_widget(Line::from(rest.join("   ")).fg(theme::DIM), line);
    }
}

/// A meter with `used of total percent` behind it.
fn usage(label: &str, used: u64, total: u64, width: u16) -> Line<'static> {
    let percent = percent(used, total);
    let text = format!(
        "{:>5} of {:<5} {percent:>3.0}%",
        format::bytes(used),
        format::bytes(total)
    );
    meter(theme::MEMORY, label, percent, &text, width)
}

fn draw_batteries(frame: &mut Frame, app: &App, area: Rect) {
    let batteries = &app.snapshot.batteries;
    let mut block = section("Battery", theme::ACCENT);
    // Without the cycles where there is no room for both.
    let worn = [worn(batteries, true), worn(batteries, false)];
    let has_room = |text: &String| text.len() + 13 <= area.width.into();
    if let Some(text) = worn.into_iter().flatten().find(has_room) {
        let text = Line::from(format!(" {text} ")).fg(theme::DIM);
        block = block.title(text.right_aligned());
    }
    let inner = draw_panel(frame, area, block);
    for (line, battery) in inner.rows().zip(batteries) {
        let mut text = format!("{:.0}% ", battery.percent);
        text += match battery.state {
            BatteryState::Charging => "charging",
            BatteryState::Discharging => "on battery",
            BatteryState::Full => "full",
            BatteryState::Idle => "plugged in",
        };
        if let Some(seconds) = battery.seconds_left {
            text += &format!(", {} left", format::duration(seconds));
        }
        if let Some(watts) = battery.watts {
            let watts = format!(", {watts:.1} W");
            // The meter needs some room as well.
            if text.len() + watts.len() + 6 <= line.width.into() {
                text += &watts;
            }
        }
        // An empty battery is the problem, so the color is that of the missing part.
        let color = theme::status(theme::GOOD, 1.0 - f64::from(battery.percent) / 100.0);
        let mut widget = meter(color, "", battery.percent.into(), &text, line.width);
        widget.spans[1].style = Style::new().fg(color);
        frame.render_widget(widget, line);
    }
}

/// How worn the batteries are in a sentence, when it is known.
fn worn(batteries: &[Battery], with_cycles: bool) -> Option<String> {
    let list = |values: Vec<String>| (!values.is_empty()).then(|| values.join(" and "));
    let health = batteries.iter().filter_map(|battery| battery.health);
    let holds = list(health.map(|health| format!("{health:.0}%")).collect())
        .map(|health| format!("Holds {health} of its original capacity"));
    let cycles = batteries.iter().filter_map(|battery| battery.cycles);
    let cycles = list(cycles.map(|cycles| cycles.to_string()).collect())
        .filter(|_| with_cycles)
        .map(|cycles| format!("{cycles} cycles"));
    let parts: Vec<_> = holds.into_iter().chain(cycles).collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn draw_network(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    // The ends of containers inside this machine have no address, and their traffic is also that of
    // their bridge.
    let mut networks: Vec<_> = app
        .snapshot
        .networks
        .iter()
        .filter(|network| network.down_total + network.up_total > 0)
        .filter(|network| network.physical || !network.addresses.is_empty())
        .collect();
    networks.sort_by_key(|network| {
        let total = network.down_total + network.up_total;
        (!network.physical, std::cmp::Reverse(total))
    });
    // Graphs need two lines each, and get most of the space.
    let height = area.height - 2;
    let list_height = height
        .saturating_sub(4)
        .min((height / 3).max(1))
        .min(networks.len() as u16);
    let title = match list_height {
        0 => "Network".into(),
        shown => counted("Network", shown.into(), networks.len()),
    };
    let inner = draw_panel(frame, area, section(title, theme::DOWN));
    let [down, up, list] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Fill(1),
        Constraint::Length(list_height),
    ])
    .areas(inner);

    type Value = fn(&Reading) -> f64;
    let graphs: [(Rect, &str, f64, usize, Value, Color); 2] = [
        (down, "↓ Down", app.down_rate, 2, |r| r.down, theme::DOWN),
        (up, "↑ Up", app.up_rate, 3, |r| r.up, theme::UP),
    ];
    for (area, label, rate, chart, value, color) in graphs {
        let [text, graph] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        // Only the part of the history that is drawn sets the scale.
        let shown = app.history.iter().rev().take(graph.width.into());
        let peak = shown.map(value).fold(0.0, f64::max);
        let left = Line::from(vec![
            format!("{label} ").fg(color),
            format::rate(rate).fg(theme::TEXT),
        ]);
        let right = Line::from(format!("peak {}", format::rate(peak))).fg(theme::DIM);
        draw_split(frame, text, left, right);
        // A trickle is not a flood.
        let max = peak.max(1e5);
        draw_live(frame, app, targets, graph, chart, value, max, |_| color);
    }

    let longest = networks.iter().take(list_height.into());
    let longest = longest.map(|network| Span::raw(&network.name).width());
    let longest = longest.max().unwrap_or(0);
    // The first address of each comes before the totals, so a wider window never shows less.
    let listed = networks.iter().take(list_height.into());
    let first = listed.filter_map(|network| network.addresses.first());
    let first = first.map(|address| address.len() + 2).max().unwrap_or(0);
    for (line, network) in list.rows().zip(&networks) {
        let tone = |rate: f64| if rate < 1.0 { theme::DIM } else { theme::TEXT };
        let mut right = Line::from(vec![
            "↓".fg(theme::DOWN),
            format!("{:>7} ", format::rate(network.down_rate)).fg(tone(network.down_rate)),
            "↑".fg(theme::UP),
            format!("{:>7}", format::rate(network.up_rate)).fg(tone(network.up_rate)),
        ]);
        let totals = [
            "  total ".fg(theme::DIM),
            "↓".fg(theme::DOWN),
            format!("{:>5} ", format::bytes(network.down_total)).fg(theme::TEXT),
            "↑".fg(theme::UP),
            format!("{:>5}", format::bytes(network.up_total)).fg(theme::TEXT),
        ];
        // The totals go first when the line is too narrow, for all lines, so the rates line up.
        let width = right.width() + totals.iter().map(Span::width).sum::<usize>();
        let with_totals = longest + first + 1 + width <= line.width.into();
        if with_totals {
            right.spans.extend(totals);
        }
        // Addresses take what is left, each one whole or not at all.
        let room = usize::from(line.width).saturating_sub(right.width() + 1);
        let mut name = Line::from(format!("{:longest$}", network.name).fg(theme::DIM));
        // Without the totals only the first, or the others would go again where the totals come.
        let most = if with_totals { usize::MAX } else { 1 };
        for address in network.addresses.iter().take(most) {
            let address = Span::raw(format!("  {address}")).fg(theme::TEXT);
            if name.width() + address.width() > room {
                break;
            }
            name.spans.push(address);
        }
        draw_split(frame, line, name, right);
    }
}

fn draw_disks(frame: &mut Frame, app: &App, area: Rect) {
    let disks = &app.snapshot.disks;
    let height = area.height as usize - 2;
    let with_rates = height >= disks.len() * 2;
    let with_health = height >= disks.len() * 3;
    let title = counted("Disks", disks.len().min(height), disks.len());
    let inner = draw_panel(frame, area, section(title, theme::DISK));
    let shown = disks.iter().take(height);
    let longest = shown.map(|disk| Span::raw(&disk.mount).width()).max();
    let longest = longest.unwrap_or(0).min(inner.width as usize / 3);
    let mut rows = inner.rows();
    for disk in disks {
        let Some(line) = rows.next() else { break };
        let label: String = disk.mount.chars().take(longest).collect();
        let label = format!("{label:longest$}");
        // Only worth the room when they are running out.
        let inodes = disk
            .inodes_used_percent
            .filter(|used| *used > 80.0)
            .map(|used| format!("inodes {used:.0}%").fg(theme::WARN));
        // With more lines, they say it.
        let failing = (!with_rates && is_failing(disk)).then(|| "failing".fg(theme::BAD).bold());
        match failing.or(inodes.clone()) {
            Some(warning) if !with_rates => {
                let width = line.width.saturating_sub(warning.width() as u16 + 1);
                draw_split(frame, line, space(&label, disk, width), Line::from(warning));
            }
            _ => frame.render_widget(space(&label, disk, line.width), line),
        }
        if with_rates && let Some(line) = rows.next() {
            let rates = if disk.read_rate + disk.write_rate < 1.0 {
                Line::from("idle").fg(theme::DIM)
            } else {
                Line::from(vec![
                    "read ".fg(theme::DIM),
                    format!("{:<7}", format::rate(disk.read_rate)).fg(theme::TEXT),
                    " write ".fg(theme::DIM),
                    format::rate(disk.write_rate).fg(theme::TEXT),
                ])
            };
            let mut more = Vec::new();
            if let Some(busy) = disk.busy.filter(|busy| *busy >= 1.0) {
                more.push("busy ".fg(theme::DIM));
                more.push(format!("{busy:.0}%").fg(theme::TEXT));
            }
            if let Some(inodes) = inodes.clone() {
                more.extend([" ".into(), inodes]);
            }
            let mut more = Line::from(more);
            // Below the bar, so that the names of the disks stand alone.
            let indent = longest as u16 + 1;
            if !with_health {
                let used = usize::from(indent) + rates.width() + more.width() + 3;
                let room = usize::from(line.width).saturating_sub(used);
                let health = health(disk, room);
                if health.width() <= room || is_failing(disk) {
                    more.push_span("  ");
                    more.spans.extend(health.spans);
                }
            }
            let wanted = rates.width() + 1 + more.width();
            let line = match wanted + usize::from(indent) <= line.width.into() {
                true => Rect {
                    x: line.x + indent,
                    width: line.width - indent,
                    ..line
                },
                false => line,
            };
            if wanted <= line.width.into() {
                draw_split(frame, line, rates, more);
            } else if inodes.is_some() || is_failing(disk) {
                // A warning matters more than the traffic of this moment.
                frame.render_widget(more, line);
            } else {
                frame.render_widget(rates, line);
            }
        }
        if with_health && let Some(line) = rows.next() {
            let indent = (longest as u16 + 1).min(line.width);
            let line = Rect {
                x: line.x + indent,
                width: line.width - indent,
                ..line
            };
            frame.render_widget(health(disk, line.width.into()), line);
        }
    }
}

fn is_failing(disk: &Disk) -> bool {
    disk.health.as_ref().is_some_and(|health| health.failing)
}

/// What the drive below a disk says about itself, the most important first, as much as fits.
fn health(disk: &Disk, width: usize) -> Line<'static> {
    let mut line = Line::from("health ".fg(theme::DIM));
    let Some(health) = &disk.health else {
        line.push_span("not known".fg(theme::DIM));
        return line;
    };
    line.push_span(match health.failing {
        true => "failing".fg(theme::BAD).bold(),
        false => "ok".fg(theme::TEXT),
    });
    let some = |count: Option<u64>, one: &str, many: &str| {
        let count = count.filter(|count| *count > 0)?;
        Some(format!("{count} {}", if count == 1 { one } else { many }))
    };
    let more = [
        some(health.bad_sectors, "bad sector", "bad sectors"),
        some(health.media_errors, "error", "errors"),
        health.wear_percent.map(|wear| format!("{wear}% worn")),
        some(health.hours, "hour in use", "hours in use"),
    ];
    for text in more.into_iter().flatten() {
        if line.width() + 2 + text.len() > width {
            break;
        }
        line.push_span(format!("  {text}").fg(theme::DIM));
    }
    line
}

/// How full a disk is, and what is left, because that is the question.
fn space(label: &str, disk: &Disk, width: u16) -> Line<'static> {
    let percent = percent(disk.used, disk.total);
    let free = format::bytes(disk.total.saturating_sub(disk.used));
    let of = if width >= 40 {
        format!(" of {:<5}", format::bytes(disk.total))
    } else {
        String::new()
    };
    meter(
        theme::DISK,
        label,
        percent,
        &format!("{percent:>3.0}%  {free:>5} free{of}"),
        width,
    )
}

/// The programs that use the most memory of a card.
fn programs(gpu: &Gpu) -> &[GpuProgram] {
    let programs = gpu.programs.as_deref().unwrap_or_default();
    &programs[..programs.len().min(3)]
}

fn draw_gpus(frame: &mut Frame, app: &App, area: Rect) {
    let gpus = &app.snapshot.gpus;
    let shown = gpus.len().min((area.height as usize - 2) / 2);
    let inner = draw_panel(
        frame,
        area,
        section(counted("GPU", shown, gpus.len()), theme::GPU),
    );
    let mut rows = inner.rows();
    // Lines that no card needs for itself.
    let mut spare = usize::from(inner.height).saturating_sub(shown * 2);
    for gpu in &gpus[..shown] {
        let (Some(first), Some(second)) = (rows.next(), rows.next()) else {
            break;
        };
        let mut right = Line::default();
        if let Some(value) = gpu.celsius {
            right.spans.push(celsius(value, None));
        }
        if let Some(watts) = gpu.watts {
            right.spans.push(format!(" {watts:.0} W").fg(theme::TEXT));
        }
        draw_split(frame, first, gpu.name.clone().fg(theme::TEXT).into(), right);
        frame.render_widget(gpu_usage(gpu, second.width), second);
        for program in programs(gpu).iter().take(spare) {
            spare -= 1;
            let Some(line) = rows.next() else { break };
            let name = Line::from(format!("  {}", program.name)).fg(theme::DIM);
            let memory = Line::from(format::bytes(program.memory)).fg(theme::TEXT);
            draw_split(frame, line, name, memory);
        }
    }
}

fn gpu_usage(gpu: &Gpu, width: u16) -> Line<'static> {
    if gpu.asleep {
        return Line::from("asleep, left alone to save power").fg(theme::DIM);
    }
    let memory = match (gpu.memory_used, gpu.memory_total) {
        (Some(used), Some(total)) => {
            let (used, total) = (format::bytes(used), format::bytes(total));
            format!("  memory {used} of {total}")
        }
        (Some(used), None) => format!("  memory {}", format::bytes(used)),
        _ => String::new(),
    };
    match gpu.usage {
        Some(usage) => meter(
            theme::GPU,
            "busy",
            usage.into(),
            &format!("{usage:>3.0}%{memory}"),
            width,
        ),
        None => Line::from(format!("usage unavailable{memory}")).fg(theme::DIM),
    }
}

/// The temperatures, and the fans below them.
fn draw_temperatures(frame: &mut Frame, app: &App, area: Rect) {
    let temperatures = &app.snapshot.temperatures;
    let fans = &app.snapshot.fans;
    let height = area.height as usize - 2;
    // Fans are few, so they keep up to a third of the panel when there are many sensors.
    let spare = height.saturating_sub(temperatures.len());
    let shown_fans = fans.len().min(spare.max(height / 3));
    let shown = temperatures.len().min(height - shown_fans);
    let title = if fans.is_empty() {
        "Temperatures"
    } else {
        "Temperatures and fans"
    };
    let total = temperatures.len() + fans.len();
    let title = counted(title, shown + shown_fans, total);
    let inner = draw_panel(frame, area, section(title, theme::ACCENT));
    if total == 0 && app.ready {
        let text = Line::from("The system shares none").fg(theme::DIM);
        frame.render_widget(text, inner);
        return;
    }
    let mut rows = inner.rows();
    for (temperature, line) in temperatures.iter().take(shown).zip(rows.by_ref()) {
        let value = celsius(temperature.celsius, temperature.critical);
        let label = match part(&temperature.label) {
            Some(part) => Line::from(vec![
                format!("{part:<9} ").fg(theme::TEXT),
                temperature.label.clone().fg(theme::DIM),
            ]),
            None => temperature.label.clone().fg(theme::TEXT).into(),
        };
        draw_split(frame, line, label, value.into());
    }
    for (line, fan) in rows.zip(fans) {
        let value = format!("{} rpm", fan.rpm).fg(theme::TEXT);
        let label = fan.label.clone().fg(theme::TEXT);
        draw_split(frame, line, label.into(), value.into());
    }
}

/// What runs, with a choice of how to list it in the border.
fn draw_programs(frame: &mut Frame, app: &mut App, targets: &mut Targets, area: Rect) {
    let cores = app.snapshot.cpu.as_ref().map_or(1, |cpu| cpu.cores.len());
    let programs = &mut app.programs;
    let count = format!(" {} processes ", app.steady.processes.len());
    let right = count.len() as u16;
    let mut block =
        section("", theme::ACCENT).title(Line::from(count).fg(theme::DIM).right_aligned());
    if let Some(filter) = filter(&programs.table, app.filtering) {
        block = block.title_bottom(filter);
    }
    let share = format!(" CPU% is the share of all {cores} cores ");
    if share.len() * 2 <= area.width.into() {
        block = block.title_bottom(Line::from(share).fg(theme::DIM).right_aligned());
    }
    let look = Look {
        now: app.snapshot.time,
        filtering: app.filtering,
        empty: "Reading processes…",
        focus: None,
    };
    draw_in(
        frame,
        targets,
        area,
        block,
        &mut programs.table,
        &programs.items,
        look,
    );
    let border = border_of(area);
    let kinds = KINDS.iter().enumerate();
    let choices = kinds.map(|(index, (name, kind))| {
        let choice = (*kind == programs.kind).into();
        ((*name).to_owned(), choice, Action::Pane(index))
    });
    let left = draw_choices(frame, targets, border, choices);
    let free = Rect {
        x: border.x + left,
        width: border.width.saturating_sub(left + right),
        ..border
    };
    draw_paces(frame, app, targets, free);
}

/// The last readings, with the newest on the right. A click goes back to that moment.
#[expect(clippy::too_many_arguments)]
fn draw_live(
    frame: &mut Frame,
    app: &App,
    targets: &mut Targets,
    area: Rect,
    chart: usize,
    value: impl Fn(&Reading) -> f64,
    max: f64,
    color: impl Fn(f64) -> Color,
) {
    let columns = (0..area.width).rev();
    for (column, reading) in columns.zip(app.history.iter().rev()) {
        let value = value(reading);
        draw_bar(frame, area, column, value / max, color(value));
        let place = Rect::new(area.x + column, area.y, 1, area.height);
        targets.push((place, Action::GoBack(reading.time, Some(chart))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_processor_is_what_people_call_it() {
        for (model, short) in [
            ("AMD Ryzen 7 4800H with Radeon Graphics", "Ryzen 7 4800H"),
            ("AMD Ryzen 7 5800X 8-Core Processor", "Ryzen 7 5800X"),
            ("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz", "Core i7-9700K"),
            ("Apple M2", "Apple M2"),
            ("AMD Processor", "AMD Processor"),
            ("", ""),
        ] {
            assert_eq!(short_model(model), short);
        }
    }

    #[test]
    fn the_numbers_of_the_processor_fit_or_show_less() {
        let fit = |width, height, cores, cards| {
            let inside = Rect::new(1, 1, width, height);
            let numbers = Numbers::fit(inside, cores, cards)?;
            assert_eq!(numbers.area.intersection(inside), numbers.area);
            Some((
                numbers.has_box,
                numbers.has_load,
                numbers.cards,
                numbers.columns,
            ))
        };
        assert_eq!(fit(240, 20, 16, 2), Some((true, true, 2, 2)));
        assert_eq!(fit(98, 13, 16, 2), Some((true, false, 2, 2)));
        assert_eq!(fit(98, 7, 16, 1), Some((true, false, 0, 4)), "cores first");
        assert_eq!(fit(78, 6, 16, 1), Some((false, false, 0, 3)));
        assert_eq!(fit(240, 20, 256, 1), Some((true, true, 1, 0)), "blocks");
        assert_eq!(fit(98, 13, 2, 0), Some((true, true, 0, 1)));
        assert_eq!(fit(10, 6, 16, 0), None);
        assert_eq!(fit(98, 13, 0, 0), None);
    }

    #[test]
    fn stack_drops_what_does_not_fit_and_shares_the_rest() {
        let heights = |height, panels: &[(Panel, Heights)]| -> Vec<u16> {
            stack(Rect::new(0, 0, 10, height), panels)
                .iter()
                .map(|(_, place)| place.height)
                .collect()
        };
        let panels = [
            (Panel::Memory, (4, 4, 4)),
            (Panel::Network, (6, 9, NO_LIMIT)),
            (Panel::Battery, (3, 3, 3)),
        ];
        assert_eq!(heights(20, &panels), [4, 13, 3]);
        assert_eq!(heights(8, &panels), [4, 4 - 1], "network does not fit");
        assert!(heights(2, &panels).is_empty());
        let panels = [
            (Panel::Network, (5, 9, NO_LIMIT)),
            (Panel::Temperatures, (2, 8, 11)),
        ];
        assert_eq!(heights(30, &panels), [19, 11], "a graph gets what is left");
    }
}
