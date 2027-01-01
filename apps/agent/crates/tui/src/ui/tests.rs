use std::fmt::Write;
use std::mem::take;

use pocketop_config::{Config, Ui};
use pocketop_core::{
    Battery, BatteryState, Cpu, Disk, DiskHealth, Fan, Gpu, GpuProgram, Memory, Network, Process,
    Snapshot, Temperature,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::style::{Color, Modifier};

use super::draw;
use crate::app::{Action, App, Done, Job, Screen, Source};
use crate::demo;
use crate::lookup::Ask;
use crate::past::CHARTS;
use crate::theme::Depth;

/// Half past eleven in the morning, when the invented machine is busy.
const NOW: i64 = 1_798_111_800_000;
const GB: u64 = 1 << 30;

fn snapshot(cores: usize) -> Snapshot {
    Snapshot {
        uptime_secs: 90_000,
        cpu: Some(Cpu {
            model: "Test CPU".into(),
            usage: 42.0,
            cores: (0..cores).map(|core| (core % 101) as f32).collect(),
            watts: None,
            load: Some([1.0, 2.0, 3.0]),
            clock_mhz: None,
            io_wait: None,
            steal: None,
        }),
        memory: Some(Memory {
            total: 16 * GB,
            used: 12 * GB,
            swap_total: 0,
            swap_used: 0,
            cache: Some(3 * GB),
            free: Some(GB),
        }),
        disks: (0..3)
            .map(|disk| Disk {
                mount: format!("/disk{disk}"),
                total: 100 * GB,
                used: 95 * GB,
                read_rate: 2048.0,
                write_rate: 0.0,
                busy: None,
                inodes_used_percent: None,
                health: None,
            })
            .collect(),
        networks: vec![Network {
            name: "eth0".into(),
            physical: true,
            down_rate: 1024.0 * 1024.0,
            up_rate: 1024.0,
            down_total: 700 * GB,
            up_total: GB,
            addresses: vec!["192.0.2.24".into(), "2001:db8::24".into()],
        }],
        temperatures: (0..20)
            .map(|sensor| Temperature {
                label: format!("sensor {sensor}"),
                celsius: 90.0 - sensor as f32,
                critical: None,
            })
            .collect(),
        batteries: vec![Battery {
            percent: 50.0,
            state: BatteryState::Discharging,
            watts: Some(12.5),
            seconds_left: Some(7_200),
            health: Some(63.0),
            cycles: Some(212),
        }],
        gpus: vec![
            Gpu {
                name: "Busy GPU".into(),
                usage: Some(77.0),
                memory_used: Some(GB),
                memory_total: Some(4 * GB),
                celsius: Some(70.0),
                watts: Some(100.0),
                ..Gpu::default()
            },
            Gpu {
                name: "Laptop GPU".into(),
                asleep: true,
                ..Gpu::default()
            },
        ],
        processes: (1..=200)
            .map(|pid| Process {
                pid,
                parent: (pid > 1).then_some(pid / 2),
                name: format!("process-{pid}").into(),
                command: format!("/bin/process-{pid} --flag").into(),
                user: "dev".into(),
                cpu: pid as f32 / 2.0,
                memory: GB,
                started: 1,
                ..Process::default()
            })
            .collect(),
        ..Snapshot::default()
    }
}

fn app(cores: usize) -> App {
    let mut app = App::new("test-host".into(), Ui::default(), Depth::Full);
    for _ in 0..3 {
        app.on_snapshot(app.needs(), snapshot(cores));
    }
    app
}

/// With every panel in full, as a config file can ask for.
fn two_sides(cores: usize) -> App {
    let config = "[ui.overview]
        left = [\"memory\", \"processes\"]
        right = [\"disks\", \"network\", \"gpu\", \"battery\", \"temperatures\"]";
    let ui = Config::parse(config).unwrap().ui;
    let mut app = App::new("test-host".into(), ui, Depth::Full);
    for _ in 0..3 {
        app.on_snapshot(app.needs(), snapshot(cores));
    }
    app
}

fn press(app: &mut App, code: KeyCode) {
    app.on_input(Event::Key(KeyEvent::from(code)));
}

fn show_processes(app: &mut App) {
    press(app, KeyCode::Char('2'));
    app.on_snapshot(app.needs(), snapshot(4));
}

fn paint(app: &mut App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    terminal.backend().buffer().clone()
}

fn render(app: &mut App, width: u16, height: u16) -> String {
    let buffer = paint(app, width, height);
    let row = |y| {
        (0..width)
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>()
    };
    (0..height).map(|y| row(y) + "\n").collect()
}

/// The invented machine with its agent, on a tab, at a size.
fn demo(screen: Screen, width: u16, height: u16) -> App {
    let mut app = App::new("host".into(), Ui::default(), Depth::Full);
    app.on_source(Source::Agent { silent: false });
    app.act(Action::Show(screen));
    settle(&mut app, width, height);
    app
}

/// Until the agent and the threads for slow work have nothing more to say.
fn settle(app: &mut App, width: u16, height: u16) {
    let now = match app.snapshot.time {
        0 => NOW,
        time => time,
    };
    app.on_snapshot(app.needs(), demo::snapshot(now));
    if app.has_agent() && app.alerts.firing.is_empty() {
        app.on_alerts(demo::alerts(now));
    }
    loop {
        paint(app, width, height);
        app.ask();
        let (asks, jobs) = (take(&mut app.outbox.asks), take(&mut app.jobs));
        if asks.is_empty() && jobs.is_empty() {
            return;
        }
        for ask in asks {
            if let Ask::Call(id, request) = ask {
                app.on_reply(id, demo::answer(&request, now));
            }
        }
        for job in jobs {
            match job {
                Job::Look(pid, _) => app.on_done(Done::Look(pid, Some(Box::new(demo::details())))),
                Job::Logs(query) => app.on_done(Done::Logs(query, Ok(demo::logs(now)))),
                _ => {}
            }
        }
    }
}

fn type_in(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

#[track_caller]
fn assert_shows(screen: &str, texts: &[&str]) {
    for text in texts {
        assert!(screen.contains(text), "{text:?} is missing from\n{screen}");
    }
}

#[test]
fn a_newer_release_is_announced() {
    let mut app = demo(Screen::Overview, 120, 40);
    let mut status = app.status.answer.take().unwrap();
    status.update = Some("1.2.0".into());
    app.status.answer = Some(status);
    let screen = render(&mut app, 120, 40);
    assert_shows(&screen, &["● 1.2.0 is out"]);
    app.act(Action::About);
    assert_shows(&render(&mut app, 120, 40), &["pocketop update"]);
}

#[test]
fn the_overview_answers_the_first_questions() {
    for (width, height) in [(80, 24), (113, 50), (150, 60)] {
        let mut app = app(16);
        let mut machine = snapshot(16);
        machine.networks[0].down_rate = 3.0 * 1024.0 * 1024.0;
        let mut bridge = machine.networks[0].clone();
        (bridge.name, bridge.addresses) = ("docker0".into(), vec!["198.51.100.1".into()]);
        bridge.physical = false;
        machine.networks.push(bridge);
        app.on_snapshot(app.needs(), machine);
        let screen = render(&mut app, width, height);
        let texts = [
            "CPU  42%",
            "Test CPU",
            "Memory  75%",
            "12.0G of 16.0G",
            "Cache",
            "/disk2",
            "95%",
            "↓ Down",
            "3.0M/s",
            "192.0.2.24",
            "Hardware",
            "Battery",
            "77%  70°C",
            "Programs",
            "process-200",
        ];
        assert_shows(&screen, &texts);
        assert!(
            !screen.contains("198.51"),
            "only containers are there: {screen}"
        );
        // The boxes of the row are of one size and end in one line.
        let ends = screen.lines().map(|line| line.matches('╰').count());
        assert_eq!(
            ends.collect::<Vec<_>>()
                .iter()
                .filter(|ends| **ends == 4)
                .count(),
            1
        );
    }
}

#[test]
fn the_box_for_the_hardware_says_how_worn_a_battery_is() {
    let mut app = app(16);
    assert_shows(&render(&mut app, 130, 34), &["holds 63%  50%"]);
    // Too narrow to have both on one line.
    let screen = render(&mut app, 100, 60);
    assert_shows(&screen, &["Battery health", "Battery cycles"]);
    assert!(!screen.contains("holds 63%"), "{screen}");
    app.on_snapshot(app.needs(), {
        let mut machine = snapshot(16);
        (machine.batteries[0].health, machine.batteries[0].cycles) = (None, None);
        machine
    });
    let screen = render(&mut app, 130, 60);
    assert!(!screen.contains("holds") && !screen.contains("Battery cycles"));
}

#[test]
fn the_box_of_the_processor_has_a_line_for_each_card() {
    let shown = |cards: usize| {
        let mut app = App::new("host".into(), Ui::default(), Depth::Full);
        for _ in 0..60 {
            let mut machine = snapshot(16);
            machine.cpu.as_mut().unwrap().watts = Some(51.0);
            machine.temperatures[3].label = "k10temp Tctl".into();
            machine.gpus.truncate(cards);
            if let Some(second) = machine.gpus.get_mut(1) {
                (second.asleep, second.usage) = (false, Some(86.0));
            }
            app.on_snapshot(app.needs(), machine);
        }
        let screen = render(&mut app, 200, 60);
        assert_shows(&screen, &["┐Test CPU┌", "87°C 51.0W", "│C8 ", "15%"]);
        assert_shows(&screen, &["Load avg: 1.00 2.00 3.00"]);
        assert_shows(&screen, &["│ 100% ", "│  50% ", "│   0% ", "now"]);
        screen
    };
    let screen = shown(0);
    assert!(!screen.contains("GPU"), "{screen}");
    let screen = shown(1);
    assert_shows(&screen, &["GPU ■", " 77%", "1.0G/4.0G", "70°C  100W"]);
    assert!(!screen.contains("GPU0"), "{screen}");
    assert_shows(&shown(2), &["GPU0 ■", "GPU1 ■", " 86%"]);
}

#[test]
fn a_layout_with_two_sides_shows_every_metric() {
    let screen = render(&mut two_sides(16), 120, 44);
    assert_shows(
        &screen,
        &[
            "CPU  42%",
            "Memory  75%",
            "↓ Down 1.0M/s",
            "200 processes",
            "test-host",
            "up 1d 1h",
            "Test CPU",
            "Load avg: 1.00 2.00 3.00",
            "12.0G of 16.0G  75%",
            "Swap none",
            "cache 3.0G   free 1.0G",
            "50% on battery, 2h 00m left, 12.5 W",
            "Holds 63% of its original capacity, 212 cycles",
            "eth0",
            "192.0.2.24",
            "/disk2",
            "95%   5.0G free of 100G",
            "read 2.0K/s",
            "Busy GPU",
            "70°C 100 W",
            "77%  memory 1.0G of 4.0G",
            "asleep",
            "sensor 0",
            "90°C",
            "Temperatures, ",
            " of 20",
        ],
    );
}

#[test]
fn the_overview_says_what_is_wrong_and_opens_a_program() {
    let mut app = demo(Screen::Overview, 80, 24);
    let screen = render(&mut app, 80, 24);
    assert_shows(
        &screen,
        &["▲ /backup is 94% full", "Programs", "Tree", "MEMORY"],
    );
    // The worst comes first, and what has no room is counted.
    assert_shows(&render(&mut app, 50, 24), &["94% full", "and 1 more"]);
    type_in(&mut app, "/postgres");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    let closed = render(&mut app, 120, 50);
    assert_shows(&closed, &["▸ postgres", "service postgresql, 3 processes"]);
    // Nothing is ended before it is clear which one.
    press(&mut app, KeyCode::Char('x'));
    assert!(app.overlay.is_none());
    press(&mut app, KeyCode::Enter);
    let open = render(&mut app, 120, 50);
    assert_shows(&open, &["▾ postgres", "├─ postgres", "└─ postgres"]);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('x'));
    assert_shows(&render(&mut app, 120, 50), &["End this process?"]);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Enter);
    assert!(app.details.is_some());
}

#[test]
fn the_overview_lists_what_runs_in_three_ways() {
    let mut app = app(4);
    let screen = render(&mut app, 120, 50);
    // 100% of one of four cores.
    assert_shows(&screen, &["share of all 4 cores", "25.0", "  process-200"]);
    press(&mut app, KeyCode::Char('v'));
    let screen = render(&mut app, 120, 50);
    assert!(!screen.contains("─ process-"), "{screen}");
    press(&mut app, KeyCode::Char('v'));
    assert_shows(&render(&mut app, 120, 50), &["├─ process-", "└─ process-"]);
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.programs.kind, crate::programs::Kind::Programs);
}

#[test]
fn a_large_window_has_the_list_next_to_the_boxes() {
    let screen = render(&mut app(16), 280, 73);
    let row = |text: &str| screen.lines().position(|line| line.contains(text)).unwrap();
    assert_eq!(row(" Programs "), row(" Memory "), "{screen}");
    assert!(row(" Memory ") < row(" Disks ") && row(" Disks ") < row(" Network "));
    let texts = [
        "COMMAND",
        "/bin/process-200 --flag",
        "process-160",
        "Hardware",
        "peak",
    ];
    assert_shows(&screen, &texts);
    // Next to each other, so that no value is far away from its name.
    let mut app = demo(Screen::Overview, 280, 73);
    let screen = render(&mut app, 280, 73);
    let mut lines = screen.lines();
    assert!(lines.any(|line| line.contains("GPU ") && line.contains(" rpm")));
}

#[test]
fn a_meter_shows_halves_and_never_hides_what_is_there() {
    let bar = |percent| super::meter(crate::theme::CPU, "", percent, "", 5).to_string();
    let bars = [0.0, 1.0, 50.0, 60.0, 100.0].map(bar);
    assert_eq!(bars, ["──── ", "╾─── ", "━━── ", "━━╾─ ", "━━━━ "]);
}

#[test]
fn each_interface_shows_its_rate_and_the_totals_go_first() {
    let mut app = two_sides(4);
    assert_shows(
        &render(&mut app, 180, 40),
        &["↓ 1.0M/s ↑ 1.0K/s  total ↓ 700G ↑ 1.0G"],
    );
    let narrow = render(&mut app, 80, 30);
    assert_shows(&narrow, &["eth0  192.0.2.24", "↓ 1.0M/s ↑ 1.0K/s"]);
    assert!(!narrow.contains("total ↓"), "{narrow}");
    assert!(!narrow.contains("2001"), "whole or not at all: {narrow}");
    assert_shows(&render(&mut app, 200, 40), &["192.0.2.24  2001:db8::24"]);
}

#[test]
fn the_processor_says_its_clock_and_only_a_wait_worth_seeing() {
    let mut app = app(4);
    let mut machine = snapshot(4);
    let cpu = machine.cpu.as_mut().unwrap();
    (cpu.clock_mhz, cpu.io_wait, cpu.steal) = (Some(4_250), Some(12.4), Some(0.9));
    app.on_snapshot(app.needs(), machine);
    let screen = render(&mut app, 120, 40);
    assert_shows(&screen, &["4.2 GHz", "disk wait 12%", "Test CPU"]);
    assert!(!screen.contains("steal"), "{screen}");
}

#[test]
fn a_card_names_the_programs_that_use_its_memory_where_there_is_room() {
    let mut app = two_sides(4);
    let mut machine = snapshot(4);
    let program = |name: &str| GpuProgram {
        name: name.into(),
        memory: 2 * GB,
    };
    machine.gpus[0].programs = Some(["first", "second", "third", "fourth"].map(program).into());
    app.on_snapshot(app.needs(), machine);
    let screen = render(&mut app, 120, 60);
    assert_shows(&screen, &["first", "third", "2.0G", "Laptop GPU"]);
    assert!(!screen.contains("fourth"), "{screen}");
    // The panels below come first.
    let small = render(&mut app, 80, 28);
    assert_shows(&small, &["Busy GPU", "GPU, 1 of 2", "on battery"]);
    assert!(!small.contains("second"), "{small}");
}

#[test]
fn a_paused_screen_says_so_and_stands_still() {
    let mut app = app(4);
    press(&mut app, KeyCode::Char('z'));
    let mut machine = snapshot(4);
    machine.cpu.as_mut().unwrap().usage = 7.0;
    app.on_snapshot(app.needs(), machine);
    assert_shows(&render(&mut app, 120, 40), &["PAUSED", "CPU  42%"]);
    // A shorter mark where the long one would take the names of the tabs away.
    let texts = ["‖", "Overview", "Processes", "Containers", "Logs", "CPU"];
    assert_shows(&render(&mut app, 80, 40), &texts);
    press(&mut app, KeyCode::Char('z'));
    let screen = render(&mut app, 120, 40);
    assert_shows(&screen, &["CPU  7%"]);
    assert!(!screen.contains("PAUSED"), "{screen}");
}

#[test]
fn a_narrow_end_dialog_keeps_all_its_buttons() {
    let mut app = look_at_postgres(80, 24);
    press(&mut app, KeyCode::Char('x'));
    assert_shows(&render(&mut app, 40, 24), &["y End", "Esc Cancel"]);
    if cfg!(unix) {
        press(&mut app, KeyCode::Right);
        assert_shows(&render(&mut app, 40, 24), &["Enter Send HUP", "Esc Cancel"]);
    }
}

#[test]
fn a_wider_window_keeps_the_addresses() {
    let mut app = two_sides(4);
    for width in [100, 130, 160] {
        assert_shows(&render(&mut app, width, 40), &["192.0.2.24"]);
    }
    assert_shows(&render(&mut app, 180, 40), &["total ↓"]);
}

// Windows has no signals.
#[cfg(unix)]
#[test]
fn a_signal_can_be_chosen_in_the_dialog() {
    let mut app = look_at_postgres(80, 24);
    press(&mut app, KeyCode::Char('x'));
    assert_shows(&render(&mut app, 80, 24), &["←→ Signal"]);
    press(&mut app, KeyCode::Right);
    let texts = ["Send a signal?", "Signal HUP", "Enter Send HUP"];
    let screen = render(&mut app, 80, 24);
    assert_shows(&screen, &texts);
    assert!(!screen.contains("f Force"), "{screen}");
}

#[test]
fn a_priority_can_be_chosen_in_a_dialog() {
    let mut app = look_at_postgres(80, 24);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Right);
    let texts = [
        "Change the priority?",
        if cfg!(windows) { "ormal" } else { "Nice " },
        "Enter Set",
        if cfg!(windows) {
            "← Higher"
        } else {
            "← Lower"
        },
        if cfg!(windows) {
            "→ Lower"
        } else {
            "→ Higher"
        },
        "Esc Cancel",
    ];
    assert_shows(&render(&mut app, 80, 24), &texts);
}

#[test]
fn a_disk_says_how_busy_it_is_and_when_its_inodes_run_out() {
    let mut app = two_sides(4);
    let mut machine = snapshot(4);
    machine.disks[0].busy = Some(35.0);
    machine.disks[0].inodes_used_percent = Some(80.0);
    machine.disks[1].inodes_used_percent = Some(93.0);
    app.on_snapshot(app.needs(), machine);
    let screen = render(&mut app, 120, 40);
    assert_shows(&screen, &["busy 35%", "inodes 93%"]);
    assert!(!screen.contains("inodes 80%"), "{screen}");
    // Also where there is no second line for each disk.
    assert_shows(&render(&mut app, 80, 24), &["inodes 93%"]);
}

#[test]
fn a_disk_says_that_its_drive_fails_and_never_calls_an_unknown_one_ok() {
    let mut app = two_sides(4);
    let mut machine = snapshot(4);
    let worn = DiskHealth {
        drives: vec!["sda".into()],
        wear_percent: Some(8),
        hours: Some(17_793),
        media_errors: Some(0),
        ..Default::default()
    };
    machine.disks[0].health = Some(worn.clone());
    machine.disks[1].health = Some(DiskHealth {
        failing: true,
        bad_sectors: Some(24),
        ..worn
    });
    let failing = machine.clone();
    app.on_snapshot(app.needs(), machine);
    let screen = render(&mut app, 120, 60);
    assert_shows(
        &screen,
        &[
            "health ok  8% worn  17793 hours in use",
            "health failing  24 bad sectors  8% worn",
            "health not known",
        ],
    );
    assert!(!screen.contains("0 errors"), "{screen}");
    // In a smaller window it shares a line with what is read and written.
    let screen = render(&mut app, 120, 40);
    assert_shows(
        &screen,
        &[
            "health ok",
            "health failing",
            "health not known",
            "read 2.0K/s",
        ],
    );
    // Also where there is one line for each disk.
    assert_shows(&render(&mut app, 80, 24), &["failing"]);
    // And in the narrow box of the layout from the start.
    let mut app = self::app(4);
    app.on_snapshot(app.needs(), failing);
    assert_shows(&render(&mut app, 120, 40), &["failing"]);
}

#[test]
fn fans_keep_a_place_below_the_temperatures() {
    let mut app = two_sides(4);
    let mut machine = snapshot(4);
    let fan = |label: &str, rpm| Fan {
        label: label.into(),
        rpm,
    };
    machine.fans = vec![fan("case fan", 940), fan("pump", 0)];
    app.on_snapshot(app.needs(), machine);
    let screen = render(&mut app, 120, 50);
    assert_shows(
        &screen,
        &[
            "Temperatures and fans, ",
            " of 22",
            "sensor 0",
            "case fan",
            "940 rpm",
            "0 rpm",
        ],
    );
    let after = |text| screen.find(text).unwrap();
    assert!(after("sensor 0") < after("940 rpm"), "{screen}");
}

#[test]
fn a_long_host_name_does_not_hide_the_uptime() {
    let mut app = app(4);
    app.host = "host".repeat(30);
    assert_shows(&render(&mut app, 120, 40), &["up 1d 1h"]);
}

#[test]
fn many_cores_shrink_to_blocks_that_show_their_load() {
    let screen = render(&mut app(256), 80, 24);
    for block in ["▁", "▄", "█"] {
        assert!(screen.matches(block).count() >= 2, "{block}\n{screen}");
    }
    let blocks = screen.chars().filter(|c| "▁▂▃▄▅▆▇█".contains(*c));
    assert!(blocks.count() >= 256, "{screen}");
}

#[test]
fn the_overview_follows_the_config() {
    let config = "[ui.overview]
        top = [\"processes\"]
        left = [\"disks\"]
        right = [\"memory\", \"cpu\"]
        split = 30
        heights = { processes = 5 }";
    let ui = Config::parse(config).unwrap().ui;
    let mut app = App::new("host".into(), ui, Depth::Full);
    settle(&mut app, 100, 30);
    let screen = render(&mut app, 100, 30);
    let lines: Vec<&str> = screen.lines().collect();
    assert_shows(lines[1], &["Programs ", " processes"]);
    assert_shows(lines[2], &["NAME", "CPU%", "MEMORY"]);
    assert_shows(lines[6], &["Disks", "Memory"]);
    let start = lines[6].chars().position(|c| c == 'M');
    assert_eq!(start, Some(32), "{screen}");
    assert!(!screen.contains("Network"), "{screen}");
    assert_shows(&render(&mut app, 60, 40), &["Programs", "Disks", "Memory"]);
}

#[test]
fn processes_show_sort_filter_and_tree() {
    let mut app = app(4);
    show_processes(&mut app);
    let screen = render(&mut app, 120, 30);
    assert_shows(
        &screen,
        &[
            "Processes 200",
            "CPU%▼",
            "READ/s",
            "100.0",
            "/bin/process-200 --flag",
        ],
    );
    assert!(!screen.contains("DOWN/s"), "nobody measures it");

    type_in(&mut app, "/process-77");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('t'));
    let screen = render(&mut app, 120, 30);
    assert_shows(
        &screen,
        &[
            "Processes 7 of 200",
            "filter: process-77",
            "tree,",
            "└─ /bin/process-77",
        ],
    );
}

#[test]
fn every_tab_shows_what_it_is_for() {
    let expected: [(Screen, &[&str]); 7] = [
        (
            Screen::Processes,
            &["ffmpeg -hwaccel", "jellyfin", "● agent"],
        ),
        (
            Screen::Services,
            &["✖ failed", "backup-check.service", "● running", "○ stopped"],
        ),
        (
            Screen::Containers,
            &["photos-cache", "Up 8 days (healthy)", "Exited (0)"],
        ),
        (Screen::Ports, &["5432", "UDP", "127.0.0.53", "syncthing"]),
        (
            Screen::History,
            &["CPU", "Memory", "Download", "1h", "At the cursor", "CPU%▼"],
        ),
        (
            Screen::Alerts,
            &[
                "▲ critical",
                "/backup",
                "Firing 2",
                "History",
                "Rules 11",
                "Receivers 2",
            ],
        ),
        (
            Screen::Logs,
            &[
                "all services",
                "following",
                "● warning",
                "checkpoint complete",
            ],
        ),
    ];
    for (screen, texts) in expected {
        for (width, height) in [(80, 24), (120, 40)] {
            let mut app = demo(screen, width, height);
            let shown = render(&mut app, width, height);
            assert_shows(&shown, texts);
            assert_shows(&shown, &["▲2", "Commands", "Help", "Quit"]);
        }
    }
    let mut app = demo(Screen::Processes, 130, 40);
    assert_shows(
        &render(&mut app, 130, 40),
        &["DOWN/s", "UP/s", "1 Overview"][..2],
    );
    let mut app = demo(Screen::Alerts, 120, 40);
    press(&mut app, KeyCode::Char('v'));
    press(&mut app, KeyCode::Char('v'));
    assert_shows(
        &render(&mut app, 120, 40),
        &[
            "preset",
            "changed",
            "file",
            "○ off",
            "ntfy-phone, mail",
            "nobody",
        ],
    );
}

#[test]
fn history_shows_totals_events_and_the_cursor() {
    let mut app = demo(Screen::History, 120, 40);
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('m'));
    settle(&mut app, 120, 40);
    let screen = render(&mut app, 120, 40);
    assert_shows(&screen, &["│", "max ", "over 30 s", "rustc"]);
    assert_eq!(app.past.focus, 1, "the next chart");
    assert_shows(&screen, &["MEM▼"]);

    press(&mut app, KeyCode::Char('v'));
    app.act(Action::Span(5));
    app.act(Action::Group(4));
    settle(&mut app, 120, 40);
    let screen = render(&mut app, 120, 40);
    assert_shows(&screen, &["2a04:4e42::347", "address", "DOWN", "Events"]);
    assert!(!screen.contains("CPU TIME"), "addresses use none\n{screen}");

    press(&mut app, KeyCode::Char('v'));
    settle(&mut app, 120, 40);
    assert_shows(
        &render(&mut app, 120, 40),
        &["▲ critical", "disk almost full", "was not running"],
    );
}

#[test]
fn without_an_agent_the_screens_say_what_to_do() {
    for screen in [Screen::History, Screen::Alerts] {
        let mut app = App::new("host".into(), Ui::default(), Depth::Full);
        app.on_source(Source::Here(None));
        app.act(Action::Show(screen));
        let shown = render(&mut app, 80, 24);
        assert_shows(&shown, &["pocketop install", "○ no agent"]);
        app.on_source(Source::Here(Some("you may not talk to it".into())));
        assert_shows(&render(&mut app, 80, 24), &["you may not talk to it"]);
        app.on_source(Source::Agent { silent: true });
        assert_shows(&render(&mut app, 80, 24), &["does not answer"]);
    }
}

fn look_at_postgres(width: u16, height: u16) -> App {
    let mut app = demo(Screen::Processes, width, height);
    type_in(&mut app, "/var/lib/postgres");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    settle(&mut app, width, height);
    app
}

#[test]
fn details_show_files_ports_and_connections() {
    let mut app = look_at_postgres(120, 40);
    let screen = render(&mut app, 120, 40);
    let texts = [
        "postgres  PID 902",
        "● running for",
        "postgresql.service",
        "systemd 1",
        "Listening ports 1",
        "TCP 5432 on 127.0.0.1",
        "Connections 3",
        "established",
        "Open files 6",
        "pg_control",
        "Last 24 hours",
        "Processes it started 2",
        "Nothing in the last minutes",
        "Control group",
        "/system.slice/postgresql.service",
    ];
    assert_shows(&screen, &texts);

    let mut app = look_at_postgres(80, 24);
    assert!(!render(&mut app, 80, 24).contains("pg_control"));
    press(&mut app, KeyCode::End);
    assert_shows(&render(&mut app, 80, 24), &["pg_control"]);
    press(&mut app, KeyCode::Up);
    assert!(
        !render(&mut app, 80, 24).contains("pg_control"),
        "one line up"
    );
}

#[test]
fn dialogs_name_what_they_are_about() {
    let mut app = look_at_postgres(80, 24);
    press(&mut app, KeyCode::Char('x'));
    let texts = [
        "End this process?",
        "postgres  PID 902",
        "y End",
        "f Force",
        "Esc Cancel",
    ];
    assert_shows(&render(&mut app, 80, 24), &texts);
    press(&mut app, KeyCode::Esc);

    app.message("Broken", "reason ".repeat(20));
    let screen = render(&mut app, 60, 20);
    assert_eq!(screen.matches("reason").count(), 20, "{screen}");
    app.act(Action::About);
    settle(&mut app, 80, 24);
    assert_shows(
        &render(&mut app, 80, 24),
        &["Arch Linux", "212M", "0.3% of a core"],
    );
}

#[test]
fn the_help_and_the_palette_show_the_same_keys() {
    let mut app = demo(Screen::Processes, 80, 24);
    press(&mut app, KeyCode::Char('?'));
    assert_shows(&render(&mut app, 80, 24), &["x, Del", "End the process"]);
    press(&mut app, KeyCode::PageDown);
    press(&mut app, KeyCode::PageDown);
    press(&mut app, KeyCode::PageDown);
    assert_shows(&render(&mut app, 80, 24), &["Mouse", "Move the timeline"]);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(':'));
    type_in(&mut app, "end proc");
    assert_shows(
        &render(&mut app, 80, 24),
        &["› end proc█", "End the process", "x, Del"],
    );
    type_in(&mut app, "zzzz");
    assert_shows(&render(&mut app, 80, 24), &["Nothing matches"]);
}

#[test]
fn clicks_land_on_what_is_drawn() {
    for width in [50, 80, 120] {
        for screen in [
            Screen::Processes,
            Screen::Services,
            Screen::History,
            Screen::Alerts,
            Screen::Logs,
        ] {
            let mut app = demo(screen, width, 30);
            let buffer = paint(&mut app, width, 30);
            let text = |area: ratatui::layout::Rect| -> String {
                let cells = area
                    .columns()
                    .map(|cell| buffer[(cell.x, cell.y)].symbol().to_owned());
                cells.collect::<String>().trim().to_owned()
            };
            let mut seen = 0;
            for (area, action) in &app.targets {
                let expected = match action {
                    Action::Show(tab) if area.y == 0 && !text(*area).starts_with('▲') => {
                        let number =
                            Screen::TABS.iter().position(|other| other == tab).unwrap() + 1;
                        let shown = text(*area);
                        let title = tab.title();
                        assert!(
                            shown == number.to_string() || shown.contains(title),
                            "{shown}"
                        );
                        seen += 1;
                        continue;
                    }
                    Action::Chart(chart) => CHARTS[*chart].name,
                    Action::Span(3) => "6h",
                    Action::Quit => "q",
                    _ => continue,
                };
                let shown = text(*area);
                assert!(
                    shown.starts_with(expected) || shown == "Quit",
                    "{shown:?} {action:?}"
                );
                seen += 1;
            }
            assert!(seen >= 9, "{screen:?} at {width}: {seen}");
        }
    }
    let mut app = app(4);
    show_processes(&mut app);
    for width in [50, 80, 120] {
        let screen = render(&mut app, width, 30);
        let rows: Vec<Vec<char>> = screen.lines().map(|line| line.chars().collect()).collect();
        for (area, action) in &app.targets {
            let first = match action {
                Action::Sort(column) => match app.processes.columns[*column].name {
                    "COMMAND" => 'C',
                    "USER" => 'U',
                    _ => continue,
                },
                _ => continue,
            };
            assert_eq!(rows[area.y as usize][area.x as usize], first, "{screen}");
        }
        let select = app
            .targets
            .iter()
            .find(|(_, action)| *action == Action::Select(1));
        let row: String = rows[select.unwrap().0.y as usize].iter().collect();
        assert!(row.contains("process-199"), "{screen}");
    }
}

#[test]
fn a_click_on_a_live_graph_goes_back_to_that_moment() {
    let mut app = demo(Screen::Overview, 100, 30);
    paint(&mut app, 100, 30);
    let targets = app
        .targets
        .iter()
        .filter_map(|(area, action)| match action {
            Action::GoBack(time, Some(0)) => Some((*area, *time)),
            _ => None,
        });
    let targets: Vec<_> = targets.collect();
    assert!(targets.len() > 20, "one per column of the graph");
    let (area, time) = targets[10];
    let click = ratatui::crossterm::event::MouseEvent {
        kind: ratatui::crossterm::event::MouseEventKind::Down(
            ratatui::crossterm::event::MouseButton::Left,
        ),
        column: area.x,
        row: area.y,
        modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
    };
    app.on_input(Event::Mouse(click));
    assert_eq!((app.screen, app.past.cursor), (Screen::History, Some(time)));
    assert_eq!(app.past.focus, 0);
}

/// The alerts tab after `v` was pressed so often.
fn alerts(times: usize) -> App {
    let mut app = demo(Screen::Alerts, 80, 24);
    for _ in 0..times {
        press(&mut app, KeyCode::Char('v'));
    }
    settle(&mut app, 80, 24);
    app
}

#[test]
fn a_rule_can_be_made_without_knowing_the_language() {
    let mut app = alerts(2);
    press(&mut app, KeyCode::Char('a'));
    settle(&mut app, 80, 24);
    let shown = render(&mut app, 80, 24);
    let texts = [
        "New rule",
        "How long",
        "critical",
        "[x] as the config says  [ ] mail  [ ] ntfy-phone",
        "Leave out",
        "written by Pocketop",
        "Ctrl-S Save",
    ];
    assert_shows(&shown, &texts);
    press(&mut app, KeyCode::Tab);
    type_in(&mut app, "not running");
    let shown = render(&mut app, 80, 24);
    assert_shows(
        &shown,
        &["Service: is not running", "Process: is not running"],
    );

    // The second one, with the mouse.
    let click = |app: &mut App, wanted: Action| {
        let target = app.targets.iter().find(|(_, action)| *action == wanted);
        let area = target.unwrap_or_else(|| panic!("no {wanted:?}")).0;
        app.on_input(Event::Mouse(ratatui::crossterm::event::MouseEvent {
            kind: ratatui::crossterm::event::MouseEventKind::Down(
                ratatui::crossterm::event::MouseButton::Left,
            ),
            column: area.x,
            row: area.y,
            modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
        }));
    };
    click(&mut app, Action::Choose(1));
    type_in(&mut app, "postg");
    assert_shows(&render(&mut app, 80, 24), &["› postgres"]);
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, " now");
    let shown = render(&mut app, 80, 24);
    let texts = [
        "! When      process[\"postgres\"] stopped now",
        "cannot be combined",
    ];
    assert_shows(&shown, &texts);
    click(&mut app, Action::Mark(3, 2));
    click(&mut app, Action::Mark(5, 0));
    assert_shows(&render(&mut app, 80, 24), &["Now nobody gets a message"]);
    click(&mut app, Action::Save);
    assert!(app.outbox.asks.is_empty(), "not with a mistake");
    click(&mut app, Action::Close);
    assert_shows(&render(&mut app, 80, 24), &["y Throw away what you typed"]);
}

#[test]
fn rules_open_with_everything_they_have() {
    let mut app = alerts(2);
    type_in(&mut app, "/nginx down");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let path = pocketop_config::path().display().to_string();
    let texts = [
        "Rule: nginx down",
        "10m",
        &path,
        "changed there",
        "Esc Close",
    ];
    let shown = render(&mut app, 80, 24);
    assert_shows(&shown, &texts);
    assert!(!shown.contains("Save"), "{shown}");
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Esc);
    type_in(&mut app, "/disk almost full");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('x'));
    assert_shows(
        &render(&mut app, 80, 24),
        &["the original comes back", "y Undo"],
    );
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Up);
    assert_shows(&render(&mut app, 80, 24), &["it keeps its name"]);
}

#[test]
fn receivers_are_added_and_secrets_stay_hidden() {
    use pocketop_core::protocol::{ReceiverInfo, ReceiverSettings, Reply, Request};
    let mut app = alerts(3);
    let shown = render(&mut app, 80, 24);
    assert_shows(
        &shown,
        &["mail", "config file", "ntfy-phone", "a Add", "t Test"],
    );
    press(&mut app, KeyCode::Char('a'));
    for _ in 0..4 {
        press(&mut app, KeyCode::Right);
    }
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "gate");
    press(&mut app, KeyCode::Enter);
    app.on_input(Event::Paste("https://gotify.example.com\n".into()));
    press(&mut app, KeyCode::Enter);
    let token = "Ab1.".repeat(50);
    app.on_input(Event::Paste(
        token[..100].to_owned() + "\r" + &token[100..199],
    ));
    press(&mut app, KeyCode::Char('.'));
    let shown = render(&mut app, 80, 24);
    assert_shows(
        &shown,
        &["https://gotify.example.com", "••••••█", "200 characters"],
    );
    assert!(!shown.contains("Ab1"), "{shown}");
    press(&mut app, KeyCode::Enter);
    let Some(Ask::Call(_, request)) = app.outbox.asks.pop() else {
        panic!("Enter in the last field saves");
    };
    let receiver = ReceiverSettings::Gotify {
        url: "https://gotify.example.com".into(),
        token,
    };
    let name = "gate".into();
    let replace = false;
    assert_eq!(
        request,
        Request::SetReceiver {
            name,
            replace,
            receiver
        }
    );
    assert_shows(&render(&mut app, 80, 24), &["Saving…"]);

    let mut app = alerts(3);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    let shown = render(&mut app, 80, 24);
    assert_shows(
        &shown,
        &["Receiver: ntfy-phone", "fill in everything again"],
    );
    press(&mut app, KeyCode::Esc);

    // Without any, it says what that means and what to do.
    let mut empty = alerts(0);
    empty.act(Action::Show(Screen::Alerts));
    empty.ask();
    for ask in take(&mut empty.outbox.asks) {
        if let Ask::Call(id, request) = ask {
            empty.on_reply(
                id,
                match request {
                    Request::Receivers => Reply::Receivers(Vec::<ReceiverInfo>::new()),
                    other => demo::answer(&other, NOW),
                },
            );
        }
    }
    let hint = "nobody gets a message. Press m to add a receiver";
    assert_shows(&render(&mut empty, 80, 24), &[hint]);
    press(&mut empty, KeyCode::Char('m'));
    assert_shows(&render(&mut empty, 80, 24), &["New receiver"]);
}

/// Puts text that tries to break the screen into everything that has a name.
fn poison(text: &str) -> String {
    format!("\x1b[2J\r\n\x07\u{202e}漢字{text}漢字漢字\u{200b}e\u{301}")
}

#[test]
fn names_can_not_break_the_screen() {
    use pocketop_core::protocol::Reply;
    let mut snapshot = demo::snapshot(NOW);
    for process in &mut snapshot.processes {
        process.name = poison(&process.name).into();
        process.command = poison(&process.command).into();
        process.user = poison(&process.user).into();
        process.service = Some(poison("service").into());
        process.container = Some(poison("container").into());
    }
    for service in &mut snapshot.services {
        service.name = poison(&service.name);
        service.description = poison(&service.description);
    }
    for container in &mut snapshot.containers {
        container.name = poison(&container.name);
        container.image = poison(&container.image);
        container.status = poison(&container.status);
    }
    for port in &mut snapshot.ports {
        port.process = Some(poison("process"));
        port.address = poison(&port.address);
    }
    for disk in &mut snapshot.disks {
        disk.mount = poison(&disk.mount);
    }
    for network in &mut snapshot.networks {
        network.name = poison(&network.name);
    }
    for sensor in &mut snapshot.temperatures {
        sensor.label = poison(&sensor.label);
    }
    snapshot.gpus[0].name = poison("GPU");
    snapshot.cpu.as_mut().unwrap().model = poison("CPU");
    let mut alerts = demo::alerts(NOW);
    for alert in &mut alerts {
        alert.rule = poison(&alert.rule);
        alert.subject = poison(&alert.subject);
        alert.message = poison(&alert.message);
    }
    let answer = |request: &_| match demo::answer(request, NOW) {
        Reply::Events(mut events) => {
            for event in &mut events {
                event.subject = poison(&event.subject);
                event.message = poison(&event.message);
            }
            Reply::Events(events)
        }
        Reply::AlertRules(mut rules) => {
            for rule in &mut rules {
                rule.settings.name = poison(&rule.settings.name);
                rule.settings.when = poison(&rule.settings.when);
                rule.goes_to = vec![poison("receiver")];
            }
            Reply::AlertRules(rules)
        }
        Reply::Receivers(mut receivers) => {
            for receiver in &mut receivers {
                receiver.name = poison(&receiver.name);
                receiver.in_file = false;
            }
            Reply::Receivers(receivers)
        }
        Reply::Usage(mut totals) => {
            totals
                .iter_mut()
                .for_each(|total| total.name = poison(&total.name));
            Reply::Usage(totals)
        }
        Reply::Status(mut status) => {
            status.host_name = poison("host");
            status.problems = vec![poison("problem")];
            status.update = Some(poison("update"));
            Reply::Status(status)
        }
        other => other,
    };
    let mut lines = demo::logs(NOW);
    for line in &mut lines {
        line.source = poison(&line.source);
        line.message = poison(&line.message).repeat(8);
    }
    let mut details = demo::details();
    details.command = poison(&details.command);
    details.files = Some(vec![poison("file").repeat(20)]);
    details.connections[0].state = poison("state");

    let every_overlay = [
        None,
        Some(Action::Palette),
        Some(Action::About),
        Some(Action::End),
        Some(Action::Restart),
        Some(Action::Remove),
    ];
    for (width, height) in [(41, 12), (80, 24), (131, 40)] {
        for tab in Screen::TABS {
            let mut app = App::new(poison("host"), Ui::default(), Depth::Full);
            app.on_source(Source::Agent { silent: false });
            app.on_alerts(alerts.clone());
            for open in [false, true] {
                app.act(Action::Show(tab));
                app.on_snapshot(app.needs(), snapshot.clone());
                let panes = if tab == Screen::Alerts { 4 } else { 3 };
                for pane in 0..panes {
                    if tab == Screen::Alerts {
                        app.act(Action::Show(tab));
                    }
                    app.act(Action::Pane(pane));
                    paint(&mut app, width, height);
                    app.ask();
                    for ask in take(&mut app.outbox.asks) {
                        if let Ask::Call(id, request) = ask {
                            app.on_reply(id, answer(&request));
                        }
                    }
                    press(&mut app, KeyCode::Down);
                    if open {
                        press(&mut app, KeyCode::Enter);
                    }
                    for job in take(&mut app.jobs) {
                        app.on_done(match job {
                            Job::Look(pid, _) => Done::Look(pid, Some(Box::new(details.clone()))),
                            Job::Logs(query) => Done::Logs(query, Ok(lines.clone())),
                            _ => continue,
                        });
                    }
                    check_frame(&paint(&mut app, width, height), app.overlay.is_none());
                    for overlay in every_overlay {
                        app.act(overlay.unwrap_or(Action::Close));
                        check_frame(&paint(&mut app, width, height), overlay.is_none());
                    }
                    app.act(Action::Close);
                }
            }
        }
    }
}

/// Nothing in it can control a terminal, and nothing reaches into the free column on the right.
fn check_frame(buffer: &Buffer, border: bool) {
    let screen = |y: u16| -> String {
        let row = (0..buffer.area.width).map(|x| buffer[(x, y)].symbol());
        row.collect()
    };
    for cell in &buffer.content {
        let bad = |c: char| c.is_control() || c == '\u{202e}';
        assert!(!cell.symbol().contains(bad), "{:?}", cell.symbol());
    }
    for y in 1..buffer.area.height - 1 {
        let last = buffer[(buffer.area.width - 1, y)].symbol();
        assert!(
            !border || " ─┃│╮╯".contains(last),
            "{last:?} in {y}: {}",
            screen(y)
        );
    }
}

const SIZES: [(u16, u16); 9] = [
    (1, 1),
    (39, 9),
    (40, 10),
    (41, 11),
    (60, 12),
    (79, 50),
    (80, 10),
    (200, 12),
    (300, 90),
];

#[test]
fn draws_at_any_size_and_before_the_first_reading() {
    for (width, height) in SIZES {
        for cores in [0, 1, 16, 256] {
            let mut app = app(cores);
            render(&mut app, width, height);
            show_processes(&mut app);
            press(&mut app, KeyCode::End);
            render(&mut app, width, height);
        }
        for tab in Screen::TABS {
            for source in [Source::Starting, Source::Agent { silent: false }] {
                let mut empty = App::new(String::new(), Ui::default(), Depth::Full);
                empty.on_source(source);
                empty.act(Action::Show(tab));
                render(&mut empty, width, height);
            }
            let mut app = demo(tab, width, height);
            for action in [
                Action::NewReceiver,
                Action::Close,
                Action::NewRule,
                Action::Field(1),
                Action::Close,
                Action::Move(isize::MAX),
                Action::Open,
                Action::Close,
                Action::Remove,
                Action::Close,
                Action::NextPane,
                Action::NextPane,
                Action::Move(isize::MAX),
                Action::Step(-3),
                Action::Zoom(-20),
                Action::Open,
                Action::Help,
                Action::Palette,
                Action::About,
                Action::SaveView,
                Action::Close,
            ] {
                app.act(action);
                settle(&mut app, width, height);
            }
        }
        render(&mut look_at_postgres(width, height), width, height);
    }
}

#[test]
fn no_meaning_is_lost_without_color() {
    let mut app = demo(Screen::Services, 80, 24);
    app.theme = crate::theme::Theme::new("dark", &Default::default(), Depth::None);
    press(&mut app, KeyCode::Down);
    let buffer = paint(&mut app, 80, 24);
    let cells = buffer.content.iter();
    assert!(
        cells
            .clone()
            .all(|cell| (cell.fg, cell.bg) == (Color::Reset, Color::Reset))
    );
    // The tab and the selected line.
    let marked = cells.filter(|cell| cell.modifier.contains(Modifier::REVERSED));
    assert!(marked.count() > 80);
}

/// What a terminal gets for a screen, as `tmux capture-pane -e` would print it.
fn ansi(buffer: &Buffer) -> String {
    let color = |color, base: u8| match color {
        Color::Rgb(r, g, b) => format!(";{};2;{r};{g};{b}", base + 8),
        Color::Indexed(index) => format!(";{};5;{index}", base + 8),
        _ => String::new(),
    };
    let mut out = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            let cell = &buffer[(x, y)];
            let styles = [
                (Modifier::BOLD, ";1"),
                (Modifier::DIM, ";2"),
                (Modifier::REVERSED, ";7"),
            ];
            let styles = styles
                .iter()
                .filter(|(style, _)| cell.modifier.contains(*style));
            let styles: String = styles.map(|(_, code)| *code).collect();
            let (fg, bg) = (color(cell.fg, 30), color(cell.bg, 40));
            write!(out, "\x1b[0{styles}{fg}{bg}m{}", cell.symbol()).unwrap();
        }
        out.push_str("\x1b[0m\n");
    }
    out
}

#[test]
#[ignore = "writes the pictures for the documentation to POCKETOP_PICTURES"]
fn pictures() {
    // A large window, in the shape of the pictures of the faces.
    const WIDTH: u16 = 173;
    const HEIGHT: u16 = 50;
    let directory = std::path::PathBuf::from(std::env::var_os("POCKETOP_PICTURES").unwrap());
    let save = |name: &str, app: &mut App, width, height| {
        let text = ansi(&paint(app, width, height));
        std::fs::write(directory.join(name).with_extension("ansi"), text).unwrap();
    };
    // In the afternoon, just after a big build began.
    let builds = |time: &i64| {
        let processes = demo::snapshot(*time).processes;
        processes.iter().any(|process| process.name == "rustc")
    };
    let calm = NOW + 4 * 3_600_000 - 1_800_000;
    let now = (calm..).step_by(1000).find(builds).unwrap() + 90_000;
    // Some time passes, so the live graphs show something.
    let wait = |app: &mut App| {
        for second in -200..=0 {
            app.on_snapshot(app.needs(), demo::snapshot(now + second * 1000));
        }
    };
    let at = |tab| {
        let mut app = App::new("host".into(), Ui::default(), Depth::Full);
        app.on_source(Source::Agent { silent: false });
        app.act(Action::Show(tab));
        wait(&mut app);
        settle(&mut app, WIDTH, HEIGHT);
        app
    };
    for tab in Screen::TABS {
        let mut app = at(tab);
        if tab == Screen::History {
            app.act(Action::Span(4));
            settle(&mut app, WIDTH, HEIGHT);
            press(&mut app, KeyCode::Char('p'));
            settle(&mut app, WIDTH, HEIGHT);
        }
        save(&tab.title().to_lowercase(), &mut app, WIDTH, HEIGHT);
        settle(&mut app, 80, 24);
        save(
            &format!("{}-80x24", tab.title().to_lowercase()),
            &mut app,
            80,
            24,
        );
    }
    let mut app = at(Screen::History);
    app.act(Action::Span(6));
    app.act(Action::Pane(1));
    app.act(Action::Chart(2));
    settle(&mut app, WIDTH, HEIGHT);
    save("totals", &mut app, WIDTH, HEIGHT);
    let mut app = at(Screen::Processes);
    type_in(&mut app, "/var/lib/postgres");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    settle(&mut app, WIDTH, HEIGHT);
    save("details", &mut app, WIDTH, HEIGHT);
    let mut app = at(Screen::Processes);
    press(&mut app, KeyCode::Char(':'));
    settle(&mut app, WIDTH, HEIGHT);
    type_in(&mut app, "jelly");
    save("palette", &mut app, WIDTH, HEIGHT);
    for name in Ui::THEMES {
        let ui = Config::parse(&format!("[ui]\ntheme = \"{name}\""))
            .unwrap()
            .ui;
        let mut app = App::new("host".into(), ui, Depth::Full);
        app.on_source(Source::Agent { silent: false });
        app.act(Action::Show(Screen::History));
        wait(&mut app);
        settle(&mut app, WIDTH, HEIGHT);
        app.act(Action::Span(4));
        settle(&mut app, WIDTH, HEIGHT);
        save(&format!("theme-{name}"), &mut app, WIDTH, HEIGHT);
    }
}

#[test]
fn details_fit_every_window() {
    for (width, height) in [
        (40, 10),
        (60, 30),
        (99, 28),
        (140, 12),
        (200, 20),
        (280, 73),
    ] {
        let mut app = look_at_postgres(width, height);
        assert_shows(
            &render(&mut app, width, height),
            &["PID 902", "CPU", "Memory"],
        );
        // Without the agent there is no past, and nothing about the network.
        app.on_source(Source::Here(None));
        if let Some(details) = &mut app.details {
            details.past.clear();
            details.process.down_rate = None;
        }
        render(&mut app, width, height);
    }
}
