use pocketop_core::{
    Battery, BatteryState, Cpu, Disk, Gpu, Memory, Network, Process, Snapshot, Temperature,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};

use super::draw;
use crate::app::{Action, App};
use crate::processes::Column;

const GB: u64 = 1 << 30;

fn snapshot(cores: usize) -> Snapshot {
    Snapshot {
        uptime_secs: 90_000,
        cpu: Some(Cpu {
            model: "Test CPU".into(),
            usage: 42.0,
            cores: (0..cores).map(|core| (core % 101) as f32).collect(),
            load: Some([1.0, 2.0, 3.0]),
        }),
        memory: Some(Memory {
            total: 16 * GB,
            used: 12 * GB,
            swap_total: 0,
            swap_used: 0,
        }),
        disks: (0..3)
            .map(|disk| Disk {
                mount: format!("/disk{disk}"),
                total: 100 * GB,
                used: 95 * GB,
                read_rate: 2048.0,
                write_rate: 0.0,
            })
            .collect(),
        networks: vec![Network {
            name: "eth0".into(),
            physical: true,
            down_rate: 1024.0 * 1024.0,
            up_rate: 1024.0,
            down_total: 700 * GB,
            up_total: GB,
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
                name: format!("process-{pid}"),
                command: format!("/bin/process-{pid} --flag"),
                user: "dev".into(),
                cpu: pid as f32 / 2.0,
                memory: GB,
                started: 1,
                running_secs: 60,
                ..Process::default()
            })
            .collect(),
    }
}

fn app(cores: usize) -> App {
    let mut app = App::new("test-host".into());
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

fn render(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    terminal.backend().to_string()
}

#[track_caller]
fn assert_shows(screen: &str, texts: &[&str]) {
    for text in texts {
        assert!(screen.contains(text), "{text:?} is missing from\n{screen}");
    }
}

#[test]
fn overview_shows_every_metric() {
    let screen = render(&mut app(16), 120, 40);
    assert_shows(
        &screen,
        &[
            "CPU  42%",
            "MEM  75%",
            "↓1.0M/s",
            "test-host",
            "up 1d 1h",
            "Test CPU",
            "load 1.00 2.00 3.00",
            "12.0G / 16.0G  75%",
            "Swap none",
            "50% on battery, 2h 00m left, 12.5 W",
            "eth0",
            "700G",
            "/disk2",
            "95.0G / 100G   95%",
            "read 2.0K/s",
            "Busy GPU",
            "70°C 100 W",
            "77%",
            "asleep",
            "sensor 0",
            "90°C",
            "Temperatures, ",
            " of 20",
        ],
    );
}

#[test]
fn a_standard_terminal_shows_the_main_metrics() {
    let screen = render(&mut app(16), 80, 24);
    assert_shows(
        &screen,
        &[
            "CPU",
            "RAM",
            "Down",
            "Up",
            "/disk0",
            "Busy GPU",
            "Laptop GPU",
            "Temperatures, 1 of 20",
            "sensor 0",
            "Quit",
        ],
    );
}

#[test]
fn a_long_host_name_does_not_hide_the_uptime() {
    let mut app = app(4);
    app.host = "host".repeat(30);
    assert_shows(&render(&mut app, 120, 40), &["up 1d 1h"]);
}

#[test]
fn many_cores_shrink_to_blocks() {
    let screen = render(&mut app(256), 80, 24);
    assert!(screen.matches('■').count() >= 256, "{screen}");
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

    press(&mut app, KeyCode::Char('/'));
    for key in "process-77".chars() {
        press(&mut app, KeyCode::Char(key));
    }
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
fn clicks_land_on_what_is_drawn() {
    let mut app = app(4);
    show_processes(&mut app);
    for width in [50, 80, 120] {
        let screen = render(&mut app, width, 30);
        let rows: Vec<&str> = screen.lines().collect();
        // The backend prints each line in quotes, so one character comes first.
        let cell = |row: u16, column: u16| rows[row as usize].chars().nth(column as usize + 1);
        for (area, action) in &app.targets {
            let first = match action {
                Action::Sort(Column::Command) => 'C',
                Action::Sort(Column::User) => 'U',
                Action::Quit => ' ',
                _ => continue,
            };
            assert_eq!(cell(area.y, area.x), Some(first), "{action:?}\n{screen}");
        }
        let select = app
            .targets
            .iter()
            .find(|(_, action)| *action == Action::Select(1))
            .unwrap();
        assert!(
            rows[select.0.y as usize].contains("process-199"),
            "{screen}"
        );
    }
}

#[test]
fn control_characters_in_names_never_reach_the_terminal() {
    let mut app = App::new("host".into());
    press(&mut app, KeyCode::Char('2'));
    let mut snapshot = snapshot(1);
    snapshot.processes.truncate(1);
    snapshot.processes[0].command = "evil\x1b[2J\r\n\x07name".into();
    app.on_snapshot(app.needs(), snapshot);
    let screen = render(&mut app, 80, 24);
    assert_shows(&screen, &["evil[2Jname"]);
    assert!(!screen.contains('\x1b') && !screen.contains('\x07'));
}

#[test]
fn draws_at_any_size_and_before_the_first_reading() {
    for (width, height) in [
        (1, 1),
        (39, 9),
        (40, 10),
        (60, 12),
        (79, 50),
        (80, 10),
        (300, 90),
    ] {
        for cores in [0, 1, 16, 256] {
            let mut app = app(cores);
            render(&mut app, width, height);
            show_processes(&mut app);
            press(&mut app, KeyCode::End);
            render(&mut app, width, height);
        }
        let mut empty = App::new(String::new());
        render(&mut empty, width, height);
        press(&mut empty, KeyCode::Char('2'));
        render(&mut empty, width, height);
    }
}
