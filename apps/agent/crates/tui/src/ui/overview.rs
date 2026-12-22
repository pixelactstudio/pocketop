use std::collections::VecDeque;

use pocketop_core::{BatteryState, Gpu};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{RenderDirection, Sparkline, SparklineBar};

use super::{celsius, counted, draw_panel, draw_split, meter, panel, percent};
use crate::app::App;
use crate::{format, theme};

#[derive(Clone, Copy)]
enum Panel {
    Cpu,
    Memory,
    Battery,
    Network,
    Disks,
    Gpus,
    Temperatures,
}

/// Width of one core in the grid: number, bar and percent.
const CORE_WIDTH: u16 = 14;
const NO_LIMIT: u16 = u16::MAX;

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let snapshot = &app.snapshot;
    let two_lines_each = |count: usize| (count * 2 + 2) as u16;

    let cores = snapshot.cpu.as_ref().map_or(0, |cpu| cpu.cores.len()) as u16;
    let core_rows = cores.div_ceil((area.width * 3 / 5 / CORE_WIDTH).max(1));
    let cpu_height = (core_rows + 2).clamp(6, (area.height / 2).max(6));

    let cpu = (Panel::Cpu, 6, cpu_height);
    let memory = (Panel::Memory, 4, 4);
    let network = (Panel::Network, 6, NO_LIMIT);
    let disks = (
        Panel::Disks,
        snapshot.disks.len().clamp(1, 3) as u16 + 2,
        two_lines_each(snapshot.disks.len()).max(3),
    );
    let temperatures = (Panel::Temperatures, 3, NO_LIMIT);
    let battery = (!snapshot.batteries.is_empty()).then_some((
        Panel::Battery,
        3,
        snapshot.batteries.len() as u16 + 2,
    ));
    let gpus = (!snapshot.gpus.is_empty()).then_some((
        Panel::Gpus,
        two_lines_each(snapshot.gpus.len().min(2)),
        two_lines_each(snapshot.gpus.len()),
    ));

    let mut places = Vec::new();
    if area.width < 80 {
        let mut panels = vec![cpu, memory, network, disks];
        panels.extend(gpus);
        panels.extend(battery);
        panels.push(temperatures);
        places.extend(stack(area, &panels));
    } else {
        let [top, bottom] =
            Layout::vertical([Constraint::Length(cpu_height), Constraint::Min(0)]).areas(area);
        let [left, right] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).areas(bottom);
        places.push((Panel::Cpu, top));
        let mut panels = vec![memory];
        panels.extend(battery);
        panels.push(network);
        places.extend(stack(left, &panels));
        let mut panels = vec![disks];
        panels.extend(gpus);
        panels.push(temperatures);
        places.extend(stack(right, &panels));
    }
    for (panel, area) in places {
        match panel {
            Panel::Cpu => draw_cpu(frame, app, area),
            Panel::Memory => draw_memory(frame, app, area),
            Panel::Battery => draw_batteries(frame, app, area),
            Panel::Network => draw_network(frame, app, area),
            Panel::Disks => draw_disks(frame, app, area),
            Panel::Gpus => draw_gpus(frame, app, area),
            Panel::Temperatures => draw_temperatures(frame, app, area),
        }
    }
}

/// Places panels, each with a smallest and a largest height, from top to bottom. Panels that do
/// not fit are left out, and spare lines go to the first panels that can use them.
fn stack(area: Rect, panels: &[(Panel, u16, u16)]) -> Vec<(Panel, Rect)> {
    let mut spare = area.height;
    let mut placed = Vec::new();
    for &(panel, smallest, largest) in panels {
        if smallest <= spare {
            spare -= smallest;
            placed.push((panel, smallest, largest));
        }
    }
    let mut y = area.y;
    placed
        .into_iter()
        .map(|(panel, smallest, largest)| {
            let extra = (largest - smallest).min(spare);
            spare -= extra;
            let place = Rect::new(area.x, y, area.width, smallest + extra);
            y += place.height;
            (panel, place)
        })
        .collect()
}

fn draw_cpu(frame: &mut Frame, app: &App, area: Rect) {
    let mut block = panel("CPU");
    let Some(cpu) = &app.snapshot.cpu else {
        draw_panel(frame, area, block);
        return;
    };
    block = block.title(Line::from(format!(" {} ", cpu.model)).fg(theme::DIM));
    if let Some([one, five, fifteen]) = cpu.load {
        let load = format!(" load {one:.2} {five:.2} {fifteen:.2} ");
        block = block.title(Line::from(load).fg(theme::DIM).right_aligned());
    }
    let inner = draw_panel(frame, area, block);
    let [graph, cores] = Layout::horizontal([Constraint::Fill(2), Constraint::Fill(3)])
        .spacing(2)
        .areas(inner);
    let color = |tenths: u64| theme::load(tenths as f64 / 1000.0);
    draw_graph(frame, graph, &app.history.cpu, 1000, color);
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
            .map(|core| "■".fg(theme::load(f64::from(*core) / 100.0)))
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

fn draw_network(frame: &mut Frame, app: &App, area: Rect) {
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

    for (area, arrow, label, rate, history, color) in [
        (
            down,
            "↓",
            "Down",
            app.down_rate,
            &app.history.down,
            theme::DOWN,
        ),
        (up, "↑", "Up", app.up_rate, &app.history.up, theme::UP),
    ] {
        let [text, graph] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        // Only the part of the history that is drawn sets the scale.
        let peak = history
            .iter()
            .rev()
            .take(graph.width as usize)
            .max()
            .copied()
            .unwrap_or(0);
        let left = Line::from(vec![
            format!("{arrow} {label} ").fg(color),
            format::rate(rate).fg(theme::TEXT),
        ]);
        let right = Line::from(format!("peak {}", format::rate(peak as f64))).fg(theme::DIM);
        draw_split(frame, text, left, right);
        draw_graph(frame, graph, history, peak, |_| color);
    }

    for (line, network) in list.rows().zip(&networks) {
        let right = Line::from(vec![
            "total ".fg(theme::DIM),
            "↓".fg(theme::DOWN),
            format!("{:>5} ", format::bytes(network.down_total)).fg(theme::TEXT),
            "↑".fg(theme::UP),
            format!("{:>5}", format::bytes(network.up_total)).fg(theme::TEXT),
        ]);
        draw_split(
            frame,
            line,
            network.name.clone().fg(theme::DIM).into(),
            right,
        );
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
        frame.render_widget(usage(&label, disk.used, disk.total, line.width), line);
        if with_rates && let Some(line) = rows.next() {
            let rates = Line::from(vec![
                "read ".fg(theme::DIM),
                format!("{:<8}", format::rate(disk.read_rate)).fg(theme::TEXT),
                " write ".fg(theme::DIM),
                format::rate(disk.write_rate).fg(theme::TEXT),
            ]);
            frame.render_widget(rates, line);
        }
    }
}

fn draw_gpus(frame: &mut Frame, app: &App, area: Rect) {
    let gpus = &app.snapshot.gpus;
    let shown = gpus.len().min((area.height as usize - 2) / 2);
    let inner = draw_panel(frame, area, panel(counted("GPU", shown, gpus.len())));
    let mut rows = inner.rows();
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

fn draw_temperatures(frame: &mut Frame, app: &App, area: Rect) {
    let temperatures = &app.snapshot.temperatures;
    let shown = temperatures.len().min(area.height as usize - 2);
    let title = counted("Temperatures", shown, temperatures.len());
    let inner = draw_panel(frame, area, panel(title));
    if temperatures.is_empty() && app.ready {
        let text = Line::from("The system shares none").fg(theme::DIM);
        frame.render_widget(text, inner);
        return;
    }
    for (line, temperature) in inner.rows().zip(temperatures) {
        let value = celsius(temperature.celsius, temperature.critical);
        let label = temperature.label.clone().fg(theme::DIM);
        draw_split(frame, line, label.into(), value.into());
    }
}

/// Newest value on the right.
fn draw_graph(
    frame: &mut Frame,
    area: Rect,
    history: &VecDeque<u64>,
    max: u64,
    color: impl Fn(u64) -> Color,
) {
    let bars: Vec<SparklineBar> = history
        .iter()
        .rev()
        .take(area.width as usize)
        .map(|&value| SparklineBar::from(value).style(Style::new().fg(color(value))))
        .collect();
    let graph = Sparkline::default()
        .data(bars)
        .max(max.max(1))
        .direction(RenderDirection::RightToLeft);
    frame.render_widget(graph, area);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_drops_what_does_not_fit_and_shares_the_rest() {
        let heights = |height, panels: &[(Panel, u16, u16)]| -> Vec<u16> {
            stack(Rect::new(0, 0, 10, height), panels)
                .iter()
                .map(|(_, place)| place.height)
                .collect()
        };
        let panels = [
            (Panel::Memory, 4, 4),
            (Panel::Network, 6, NO_LIMIT),
            (Panel::Battery, 3, 3),
        ];
        assert_eq!(heights(20, &panels), [4, 13, 3]);
        assert_eq!(heights(8, &panels), [4, 4 - 1], "network does not fit");
        assert_eq!(heights(2, &panels), []);
    }
}
