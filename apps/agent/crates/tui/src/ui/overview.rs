use pocketop_core::{BatteryState, Gpu, GpuProgram, Process};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};

use super::graph::draw_bar;
use super::{Targets, celsius, counted, draw_panel, draw_split, meter, panel, percent};
use crate::app::{Action, App, Panel, Reading, Screen};
use crate::table::Entry;
use crate::{format, theme};

/// Width of one core in the grid: number, bar and percent.
const CORE_WIDTH: u16 = 14;
const NO_LIMIT: u16 = u16::MAX;

/// Smallest height, the one it likes, and the largest it can use.
type Heights = (u16, u16, u16);

pub fn draw(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    let layout = &app.layout;
    let sized = |panels: &[(Panel, Option<u16>)]| -> Vec<(Panel, Heights)> {
        let sized = panels.iter().filter_map(|&(panel, fixed)| {
            let heights = heights(app, panel, area)?;
            Some((panel, fixed.map_or(heights, |fixed| (fixed, fixed, fixed))))
        });
        sized.collect()
    };
    let (top, left, right) = (
        sized(&layout.top),
        sized(&layout.left),
        sized(&layout.right),
    );

    let mut places = Vec::new();
    if area.width < 80 {
        places.extend(stack(area, &[top, left, right].concat()));
    } else if left.is_empty() && right.is_empty() {
        places.extend(stack(area, &top));
    } else {
        // The upper panels get what they like, and the ones below share the rest.
        let liked: Vec<_> = top
            .iter()
            .map(|&(panel, (smallest, liked, _))| (panel, (smallest, liked, liked)))
            .collect();
        places.extend(stack(area, &liked));
        let used: u16 = places.iter().map(|(_, place)| place.height).sum();
        let [_, below] =
            Layout::vertical([Constraint::Length(used), Constraint::Min(0)]).areas(area);
        let split = match (left.is_empty(), right.is_empty()) {
            (true, _) => 0,
            (_, true) => 100,
            _ => layout.split,
        };
        let sides = [Constraint::Percentage(split), Constraint::Fill(1)];
        let [on_left, on_right] = Layout::horizontal(sides).areas(below);
        places.extend(stack(on_left, &left));
        places.extend(stack(on_right, &right));
    }
    for (panel, area) in places {
        match panel {
            Panel::Cpu => draw_cpu(frame, app, targets, area),
            Panel::Memory => draw_memory(frame, app, area),
            Panel::Battery => draw_batteries(frame, app, area),
            Panel::Network => draw_network(frame, app, targets, area),
            Panel::Disks => draw_disks(frame, app, area),
            Panel::Gpus => draw_gpus(frame, app, area),
            Panel::Temperatures => draw_temperatures(frame, app, area),
            Panel::Processes => draw_processes(frame, app, targets, area),
        }
    }
}

/// Nothing for hardware that is not there.
fn heights(app: &App, panel: Panel, area: Rect) -> Option<Heights> {
    let snapshot = &app.snapshot;
    let two_lines_each = |count: usize| (count * 2 + 2) as u16;
    Some(match panel {
        Panel::Cpu => {
            let cores = snapshot.cpu.as_ref().map_or(0, |cpu| cpu.cores.len()) as u16;
            let core_rows = cores.div_ceil((area.width * 3 / 5 / CORE_WIDTH).max(1));
            let height = (core_rows + 2).clamp(6, (area.height / 2).max(6));
            (6, height, height)
        }
        // One more line for what is cache and what is free, where the system says.
        Panel::Memory => {
            let memory = snapshot.memory.as_ref();
            let more = memory.is_some_and(|memory| memory.cache.or(memory.free).is_some());
            (4, 4 + u16::from(more), 4 + u16::from(more))
        }
        Panel::Battery if snapshot.batteries.is_empty() => return None,
        Panel::Battery => {
            let height = snapshot.batteries.len() as u16 + 2;
            (3, height, height)
        }
        Panel::Network => (6, 12, NO_LIMIT),
        Panel::Disks => {
            let most = two_lines_each(snapshot.disks.len()).max(3);
            (snapshot.disks.len().clamp(1, 3) as u16 + 2, most, most)
        }
        Panel::Gpus if snapshot.gpus.is_empty() => return None,
        // It likes to show all cards, and can use a line for each of their programs.
        Panel::Gpus => {
            let cards = two_lines_each(snapshot.gpus.len());
            let programs = snapshot.gpus.iter().map(|gpu| programs(gpu).len() as u16);
            let smallest = two_lines_each(snapshot.gpus.len().min(2));
            (smallest, cards, cards + programs.sum::<u16>())
        }
        Panel::Temperatures => (3, 8, NO_LIMIT),
        Panel::Processes => (4, 12, NO_LIMIT),
    })
}

/// Places panels from top to bottom. Panels that do not fit are left out, and spare lines go to
/// the first panels that can use them.
fn stack(area: Rect, panels: &[(Panel, Heights)]) -> Vec<(Panel, Rect)> {
    let mut spare = area.height;
    let mut placed = Vec::new();
    for &(panel, heights) in panels {
        if heights.0 <= spare {
            spare -= heights.0;
            placed.push((panel, heights));
        }
    }
    let mut y = area.y;
    placed
        .iter()
        .enumerate()
        .map(|(index, &(panel, (smallest, liked, largest)))| {
            let extra = match panel {
                // A second line for each disk, or for none.
                Panel::Disks if spare < largest - smallest => 0,
                // Programs only get lines that the panels below do not want.
                Panel::Gpus => {
                    let cards = (liked - smallest).min(spare);
                    let below = placed[index + 1..].iter();
                    let below: u16 = below.map(|(_, (least, liked, _))| liked - least).sum();
                    cards + (largest - liked).min((spare - cards).saturating_sub(below))
                }
                _ => (largest - smallest).min(spare),
            };
            spare -= extra;
            let place = Rect::new(area.x, y, area.width, smallest + extra);
            y += place.height;
            (panel, place)
        })
        .collect()
}

fn draw_cpu(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    let mut block = panel("CPU");
    let Some(cpu) = &app.snapshot.cpu else {
        draw_panel(frame, area, block);
        return;
    };
    let model = format!(" {} ", cpu.model);
    // The corners and the title are already there.
    let room = usize::from(area.width).saturating_sub(2 + " CPU ".len() + model.len());
    block = block.title(Line::from(model).fg(theme::DIM));
    let watts = cpu.watts.map(|watts| format!(" {watts:.0} W "));
    let load = cpu
        .load
        .map(|[one, five, fifteen]| format!(" load {one:.2} {five:.2} {fifteen:.2} "));
    let mut right = watts.unwrap_or_default() + &load.unwrap_or_default();
    // Under 1% there is nothing to see.
    let high = |name: &str, percent: Option<f32>| {
        let percent = percent.filter(|percent| *percent >= 1.0)?;
        Some(format!(" {name} {percent:.0}% "))
    };
    let clock = cpu
        .clock_mhz
        .map(|mhz| format!(" {:.1} GHz ", mhz as f32 / 1000.0));
    // The most telling first. What would cover the name of the processor is left out.
    for part in [
        high("disk wait", cpu.io_wait),
        high("steal", cpu.steal),
        clock,
    ]
    .into_iter()
    .flatten()
    {
        if part.len() + right.len() <= room {
            right.insert_str(0, &part);
        }
    }
    if !right.is_empty() {
        block = block.title(Line::from(right).fg(theme::DIM).right_aligned());
    }
    let inner = draw_panel(frame, area, block);
    let [graph, cores] = Layout::horizontal([Constraint::Fill(2), Constraint::Fill(3)])
        .spacing(2)
        .areas(inner);
    let color = |percent: f64| theme::load(percent / 100.0);
    draw_live(
        frame,
        app,
        targets,
        graph,
        0,
        |reading| reading.cpu,
        100.0,
        color,
    );
    draw_cores(frame, cores, &cpu.cores);
}

fn draw_cores(frame: &mut Frame, area: Rect, cores: &[f32]) {
    if area.is_empty() || cores.is_empty() {
        return;
    }
    let columns = cores.len().div_ceil(area.height as usize);
    let width = area.width / columns as u16;
    if width < CORE_WIDTH {
        // Too many cores for bars. One block each still shows which are busy.
        let blocks: Vec<Span> = cores
            .iter()
            .map(|core| {
                let load = f64::from(*core) / 100.0;
                super::graph::block(load).fg(theme::load(load))
            })
            .collect();
        for (line, row) in area.rows().zip(blocks.chunks(area.width as usize)) {
            frame.render_widget(Line::from(row.to_vec()), line);
        }
        return;
    }
    let digits = (cores.len() - 1).to_string().len();
    for (index, core) in cores.iter().enumerate() {
        let (column, row) = (index / area.height as usize, index % area.height as usize);
        let place = Rect::new(
            area.x + column as u16 * width,
            area.y + row as u16,
            width - 1,
            1,
        );
        let label = format!("{index:>digits$}");
        let line = meter(&label, (*core).into(), &format!("{core:>3.0}%"), width - 1);
        frame.render_widget(line, place);
    }
}

fn draw_memory(frame: &mut Frame, app: &App, area: Rect) {
    let inner = draw_panel(frame, area, panel("Memory"));
    let Some(memory) = &app.snapshot.memory else {
        return;
    };
    let rows = [
        ("RAM ", memory.used, memory.total),
        ("Swap", memory.swap_used, memory.swap_total),
    ];
    for (line, (label, used, total)) in inner.rows().zip(rows) {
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
    if let Some(line) = inner.rows().nth(rows.len()) {
        frame.render_widget(Line::from(rest.join("   ")).fg(theme::DIM), line);
    }
}

/// A meter with `used / total percent` behind it.
fn usage(label: &str, used: u64, total: u64, width: u16) -> Line<'static> {
    let percent = percent(used, total);
    let text = format!(
        "{:>5} / {:<5} {percent:>3.0}%",
        format::bytes(used),
        format::bytes(total)
    );
    meter(label, percent, &text, width)
}

fn draw_batteries(frame: &mut Frame, app: &App, area: Rect) {
    let inner = draw_panel(frame, area, panel("Battery"));
    for (line, battery) in inner.rows().zip(&app.snapshot.batteries) {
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
            text += &format!(", {watts:.1} W");
        }
        // An empty battery is the problem, so the color is that of the missing part.
        let color = theme::load(1.0 - f64::from(battery.percent) / 100.0);
        let mut widget = meter("", battery.percent.into(), &text, line.width);
        widget.spans[1].style = Style::new().fg(color);
        frame.render_widget(widget, line);
    }
}

fn draw_network(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    let mut networks: Vec<_> = app
        .snapshot
        .networks
        .iter()
        .filter(|network| network.down_total + network.up_total > 0)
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
    let title = counted("Network", list_height.into(), networks.len());
    let inner = draw_panel(frame, area, panel(title));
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
        let mut right = Line::from(vec![
            "↓".fg(theme::DOWN),
            format!("{:>7} ", format::rate(network.down_rate)).fg(theme::TEXT),
            "↑".fg(theme::UP),
            format!("{:>7}", format::rate(network.up_rate)).fg(theme::TEXT),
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
    let title = counted("Disks", disks.len().min(height), disks.len());
    let inner = draw_panel(frame, area, panel(title));
    let mut rows = inner.rows();
    for disk in disks {
        let Some(line) = rows.next() else { break };
        let label: String = disk.mount.chars().take(line.width as usize / 3).collect();
        // Only worth the room when they are running out.
        let inodes = disk
            .inodes_used_percent
            .filter(|used| *used > 80.0)
            .map(|used| format!("inodes {used:.0}%").fg(theme::WARN));
        match &inodes {
            Some(inodes) if !with_rates => {
                let width = line.width.saturating_sub(inodes.width() as u16 + 1);
                let meter = usage(&label, disk.used, disk.total, width);
                draw_split(frame, line, meter, Line::from(inodes.clone()));
            }
            _ => frame.render_widget(usage(&label, disk.used, disk.total, line.width), line),
        }
        if with_rates && let Some(line) = rows.next() {
            let rates = Line::from(vec![
                "read ".fg(theme::DIM),
                format!("{:<7}", format::rate(disk.read_rate)).fg(theme::TEXT),
                " write ".fg(theme::DIM),
                format::rate(disk.write_rate).fg(theme::TEXT),
            ]);
            let mut more = Vec::new();
            if let Some(busy) = disk.busy {
                more.push("busy ".fg(theme::DIM));
                more.push(format!("{busy:.0}%").fg(theme::TEXT));
            }
            if let Some(inodes) = inodes.clone() {
                more.extend([" ".into(), inodes]);
            }
            let more = Line::from(more);
            if rates.width() + 1 + more.width() <= line.width as usize {
                draw_split(frame, line, rates, more);
            } else if inodes.is_some() {
                // Running out of inodes matters more than the traffic of this moment.
                frame.render_widget(more, line);
            } else {
                frame.render_widget(rates, line);
            }
        }
    }
}

/// The programs that use the most memory of a card.
fn programs(gpu: &Gpu) -> &[GpuProgram] {
    let programs = gpu.programs.as_deref().unwrap_or_default();
    &programs[..programs.len().min(3)]
}

fn draw_gpus(frame: &mut Frame, app: &App, area: Rect) {
    let gpus = &app.snapshot.gpus;
    let shown = gpus.len().min((area.height as usize - 2) / 2);
    let inner = draw_panel(frame, area, panel(counted("GPU", shown, gpus.len())));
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
            format!("{:>5} / {:<5}", format::bytes(used), format::bytes(total))
        }
        (Some(used), None) => format::bytes(used),
        _ => String::new(),
    };
    match gpu.usage {
        Some(usage) => meter("", usage.into(), &format!("{memory} {usage:>3.0}%"), width),
        None => Line::from(format!("usage unavailable {memory}")).fg(theme::DIM),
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
    let inner = draw_panel(frame, area, panel(title));
    if total == 0 && app.ready {
        let text = Line::from("The system shares none").fg(theme::DIM);
        frame.render_widget(text, inner);
        return;
    }
    let mut rows = inner.rows();
    for (temperature, line) in temperatures.iter().take(shown).zip(rows.by_ref()) {
        let value = celsius(temperature.celsius, temperature.critical);
        let label = temperature.label.clone().fg(theme::DIM);
        draw_split(frame, line, label.into(), value.into());
    }
    for (line, fan) in rows.zip(fans) {
        let value = format!("{} rpm", fan.rpm).fg(theme::TEXT);
        let label = fan.label.clone().fg(theme::DIM);
        draw_split(frame, line, label.into(), value.into());
    }
}

/// The busiest ones.
fn draw_processes(frame: &mut Frame, app: &App, targets: &mut Targets, area: Rect) {
    let processes = &app.snapshot.processes;
    let title = format!("Processes {}", processes.len());
    let inner = draw_panel(frame, area, panel(title));
    let mut busiest: Vec<&Process> = processes.iter().collect();
    busiest.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(a.pid.cmp(&b.pid)));
    for (line, process) in inner.rows().zip(busiest) {
        let right = Line::from(vec![
            format!("{:>6.1}%", process.cpu).fg(theme::load(f64::from(process.cpu) / 100.0)),
            format!("{:>7}", format::bytes(process.memory)).fg(theme::TEXT),
        ]);
        draw_split(frame, line, process.name.as_str().into(), right);
        targets.push((line, Action::Reveal(Screen::Processes, process.key())));
    }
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
    }
}
