//! Every page on three invented computers and in four sizes, and that keys and the mouse do what they
//! say.

use std::collections::HashSet;

use columns::App;
use demo::{Kind, MOMENT, Machine, Stage};
use kit::{App as _, Input, News, Source};
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

fn stage(machine: Machine, size: (u16, u16)) -> Stage<App> {
    Stage::new(machine, size, App::new)
}

fn busy(size: (u16, u16)) -> Stage<App> {
    stage(Machine::new(Kind::Busy, MOMENT), size)
}

/// Clicks, drags and scrolls everywhere. It draws only now and then, because a click can also come before
/// the picture that it was meant for.
fn use_the_mouse(stage: &mut Stage<App>, size: (u16, u16)) {
    let left = MouseButton::Left;
    let mut number = 0;
    for row in (0..size.1).step_by(3) {
        for column in (row % 5..size.0).step_by(11) {
            for kind in [
                MouseEventKind::Down(left),
                MouseEventKind::Drag(left),
                MouseEventKind::Up(left),
                MouseEventKind::ScrollDown,
                MouseEventKind::ScrollUp,
            ] {
                stage.app.event(Input::Mouse(MouseEvent {
                    kind,
                    column: column + u16::from(kind == MouseEventKind::Drag(left)),
                    row,
                    modifiers: KeyModifiers::NONE,
                }));
            }
            number += 1;
            if number % 30 == 0 {
                stage.draw();
            }
        }
    }
    stage.settle();
}

/// Goes over all pages with all keys and the mouse.
fn every_page(machine: impl Fn() -> Machine + Sync) {
    const PAGES: [(&str, &str); 7] = [
        ("1", " PROGRAMS"),
        ("2", " PROCESSES"),
        ("3", " SERVICES"),
        ("4", " CONTAINERS"),
        ("5", " PORTS"),
        ("6", " 5m "),
        ("7", "7 Alerts"),
    ];
    // Two at a time, because it takes a while to invent a computer.
    std::thread::scope(|scope| {
        for sizes in [[(220, 74), (20, 5)], [(113, 50), (80, 24)]] {
            let machine = &machine;
            scope.spawn(move || {
                let mut stage = stage(machine(), sizes[0]);
                for size in sizes {
                    stage.resize(size.0, size.1);
                    for (page, name) in PAGES {
                        let text = stage.keys(page);
                        let is_there = text.contains(name) || size == (20, 5);
                        assert!(is_there, "{name} is missing:\n{text}");
                        stage.keys("Down Down Space a z w d n v s Left Right h / o Enter Esc Esc");
                        stage.keys(&format!("{page} Down Enter Left Down Enter x n r n w"));
                        stage.keys(&format!("Esc Esc Esc ? Esc {page}"));
                        use_the_mouse(&mut stage, size);
                        stage.keys("Esc Esc");
                    }
                    stage.keys("6 c Up Up Space Left PageUp Enter e E o p + + - [ ] a 0 D N S");
                    stage.keys("2 t Down Space l End Home PageDown PageUp Enter 2 g 1 c Down c");
                }
                assert!(!stage.has_quit);
            });
        }
    });
}

#[test]
fn all_pages_of_a_busy_computer() {
    every_page(|| Machine::new(Kind::Busy, MOMENT));
}

#[test]
fn all_pages_without_an_agent() {
    every_page(|| {
        let mut machine = Machine::new(Kind::Quiet, MOMENT);
        machine.agent = false;
        machine
    });
}

#[test]
fn all_pages_of_a_huge_computer_with_nasty_names() {
    every_page(|| {
        let mut machine = Machine::new(Kind::Huge, MOMENT);
        machine.nasty = true;
        machine
    });
}

/// Whether each core has its number on the page that shows only cores.
#[test]
fn every_core_has_its_own_place() {
    let mut stage = stage(Machine::new(Kind::Huge, MOMENT), (220, 74));
    assert!(stage.keys("c").contains("128 CORES"));
    for size in [(80, 24), (113, 50), (300, 90), (220, 74)] {
        let text = stage.resize(size.0, size.1);
        let cores = text.split_once("the last minutes of each");
        let cores = cores.unwrap_or_else(|| panic!("{text}")).1;
        let words: HashSet<&str> = cores.split_whitespace().collect();
        let missing = (1..=128).find(|number| !words.contains(number.to_string().as_str()));
        assert_eq!(missing, None, "{text}");
    }
}

fn rows_with(text: &str, name: &str) -> usize {
    text.lines().filter(|line| line.contains(name)).count()
}

#[test]
fn a_group_folds_from_any_of_its_rows() {
    let mut stage = busy((113, 50));
    let open = stage.keys("2");
    let number = rows_with(&open, " rustc ");
    assert!(number > 2, "{open}");
    // The second row is a process of the first group.
    let folded = stage.keys("Down Down Space");
    assert!(rows_with(&folded, " rustc ") < number, "{folded}");
    assert!(folded.contains("▶ rustc"));
    assert!(stage.keys("Space").contains("▼ rustc"));
    assert!(!stage.keys("a").contains("▼ rustc"));
    assert!(stage.click_on("▶ rustc").contains("▼ rustc"));
}

#[test]
fn a_program_opens_on_the_first_page() {
    let mut stage = busy((113, 50));
    let text = stage.draw();
    assert!(text.contains("▶ rustc") && !text.contains("─ rustc"));
    let text = stage.click_on("▶ rustc");
    assert!(
        text.contains("▼ rustc") && text.contains("── rustc"),
        "{text}"
    );
}

#[test]
fn a_small_window_shows_two_wide_columns_at_a_time() {
    let mut stage = busy((113, 50));
    assert!(!stage.draw().contains("all drives"));
    assert!(stage.click_on("w  wide").contains("‹ all drives ›"));
    assert!(!stage.keys("w").contains("all drives"));
    // A large one has room for all four.
    assert!(stage.resize(220, 74).contains("‹ all drives ›"));
}

#[test]
fn one_chooses_a_drive_and_an_adapter() {
    let mut stage = busy((220, 74));
    assert!(stage.draw().contains("‹ all drives ›"));
    assert!(stage.keys("d").contains("‹ / ›"));
    assert!(stage.click_on("›").contains("‹ /backup ›"));
    assert!(stage.keys("D D").contains("‹ all drives ›"));
    assert!(stage.keys("n").contains("‹ enp5s0 ›"));
    // The virtual ones are only one key away.
    let text = stage.draw();
    assert!(!text.contains("docker0"), "{text}");
    let text = stage.keys("v");
    assert!(text.contains("docker0"), "{text}");
}

#[test]
fn the_calendar_shows_a_whole_month() {
    let mut stage = busy((113, 50));
    let text = stage.keys("6 c");
    assert!(text.contains("CHOOSE A TIME"), "{text}");
    let text = stage.keys("Up m");
    assert!(!text.contains("CHOOSE A TIME"), "{text}");
    let month = kit::clock::date(MOMENT).first_of_month().yesterday();
    let month = month.expect("a month").strftime("%B %Y").to_string();
    assert!(text.contains(&month), "{month} is missing:\n{text}");
}

#[test]
fn a_shorter_range_and_back_to_now() {
    let mut stage = busy((113, 50));
    stage.keys("6");
    assert!(stage.click_on(" 6h ").contains("6 hours"));
    let text = stage.keys("Left Left Left");
    assert!(text.contains("The numbers are"), "{text}");
    assert!(!stage.keys("0").contains("The numbers are"));
}

/// It runs only at night, so in the morning it is a peak without a process.
#[test]
fn a_program_that_no_longer_runs_has_a_name_and_a_color() {
    let mut stage = busy((113, 50));
    let text = stage.keys("6");
    let row = text.lines().find(|line| line.contains("▌  backup"));
    assert!(row.is_some_and(|row| row.contains('▂')), "{text}");
}

#[test]
fn an_ended_process_is_gone() {
    let mut stage = busy((113, 50));
    stage.keys("2 / r u s t - a Enter");
    let text = stage.keys("Down x");
    assert!(text.contains("44 PROCESSES"), "{text}");
    assert!(text.contains("End rust-analyzer"), "{text}");
    let text = stage.click_on("y  end it");
    assert!(text.contains("rust-analyzer was asked to end."), "{text}");
    // Its graphs stay for as long as they are in the last minutes.
    assert!(
        text.contains("43 PROCESSES") && text.contains("ended"),
        "{text}"
    );
}

#[test]
fn a_refused_end_says_why() {
    let mut stage = busy((113, 50));
    let text = stage.keys("2 l / s s h d Enter Down x y");
    assert!(text.contains("Operation not permitted."), "{text}");
    assert!(!stage.keys("Enter").contains("Operation not permitted."));
}

#[test]
fn a_service_restarts_or_says_why_not() {
    let mut stage = busy((113, 50));
    let text = stage.keys("3 / j e l l y Enter Down r y");
    assert!(text.contains("jellyfin runs again."), "{text}");
    let text = stage.keys("3 / n g i n x Enter Down r y");
    assert!(text.contains("nginx was not restarted."), "{text}");
}

#[test]
fn a_program_with_many_ports_is_counted_once() {
    let text = busy((113, 50)).keys("5");
    let row = |port: &str| text.lines().find(|line| line.contains(port));
    assert!(
        row(" 2283 ").is_some_and(|row| row.contains("100M")),
        "{text}"
    );
    for port in [" 8123 ", " 6379 "] {
        assert!(row(port).is_some_and(|row| !row.contains("100M")), "{text}");
    }
}

#[test]
fn a_rule_is_switched_off_and_on() {
    let mut stage = busy((220, 74));
    assert!(stage.keys("7").contains("8 OF 9 RULES ON"));
    assert!(stage.click_on("on  too hot").contains("7 OF 9 RULES ON"));
    assert!(stage.click_on("off too hot").contains("8 OF 9 RULES ON"));
    // Conditions are said in words.
    assert!(!stage.draw().contains("up_rate"));
}

#[test]
fn one_process_is_shown_closely() {
    let mut stage = busy((220, 74));
    let text = stage.keys("2 / r u s t - a Enter Down Enter");
    for word in ["ABOUT IT", "command", "started by", "works in", "esc  back"] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    assert!(stage.keys("Esc").contains("PROCESSES"));
}

#[test]
fn a_close_look_shows_the_longer_past_of_the_program() {
    let mut stage = busy((220, 74));
    let text = stage.keys("2 Down Down Enter");
    for word in ["IN 24 HOURS", "all of rustc", "processor time"] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    assert!(stage.click_on("6  History").contains("SYSTEM LOG"));
}

#[test]
fn high_rows_and_columns_are_picked_where_one_clicks() {
    let mut stage = busy((220, 74));
    stage.keys("3");
    // What is picked is also described at the top. The first is the second row of a line.
    for (place, about) in [
        ("/usr/bin/postgres -D", "PostgreSQL database server"),
        ("man-db", "Daily man-db regeneration"),
    ] {
        assert_eq!(rows_with(&stage.draw(), about), 1);
        let text = stage.click_on(place);
        assert_eq!(rows_with(&text, about), 2, "{text}");
    }
}

#[test]
fn without_an_agent_the_network_column_says_why_it_is_empty() {
    let mut machine = Machine::new(Kind::Quiet, MOMENT);
    machine.agent = false;
    let mut stage = stage(machine, (220, 74));
    for page in ["1", "2", "3"] {
        let text = stage.keys(page);
        assert!(text.contains("only with the agent"), "{text}");
    }
}

#[test]
fn the_agent_comes_and_goes() {
    let mut stage = busy((113, 50));
    let source = Source {
        agent: false,
        problem: Some("It is too old.".into()),
    };
    stage.app.news(News::Source(source));
    assert!(stage.draw().contains("It is too old."));
    for page in ["6", "7"] {
        let text = stage.keys(page);
        assert!(text.contains("pocketop install"), "{text}");
        assert!(text.contains("It is too old."), "{text}");
    }
    let source = Source {
        agent: true,
        problem: None,
    };
    stage.app.news(News::Source(source));
    assert!(stage.keys("6").contains("choose dates"));
    stage.app.news(News::Ended);
    assert!(stage.draw().contains("Pocketop has ended."));
}

#[test]
fn what_cannot_be_read_is_not_shown_as_empty() {
    let mut machine = Machine::new(Kind::Busy, MOMENT);
    machine.broken = ["alertRules", "events", "usage"].map(Into::into).to_vec();
    let mut stage = stage(machine, (220, 74));
    let screen = stage.keys("6");
    let programs =
        "The records of single programs are not available: The agent has another version";
    assert!(screen.contains(programs), "{screen}");
    let screen = stage.keys("7");
    let rules = "The alert rules are not available: The agent has another version";
    assert!(screen.contains(rules), "{screen}");
    let events = "The events are not available: The agent has another version";
    assert!(screen.contains(events), "{screen}");
    for wrong in ["0 rules", "0 OF 0", "spoke before", "There are none"] {
        assert!(!screen.contains(wrong), "{wrong}: {screen}");
    }
}
