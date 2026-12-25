//! Every page on three invented computers and in four sizes, and that keys and the mouse do what they
//! say.

use std::collections::HashSet;

use blocks::App;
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
                MouseEventKind::Moved,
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
    const PAGES: [(&str, &str); 8] = [
        ("1", "area"),
        ("2", "CORES"),
        ("3", "fold all"),
        ("4", "services"),
        ("5", "containers"),
        ("6", "ports"),
        ("7", " 5m "),
        ("8", "lerts"),
    ];
    // Two at a time, because it takes a while to invent a computer.
    std::thread::scope(|scope| {
        for sizes in [&[(220, 74)][..], &[(113, 50), (80, 24), (20, 5)]] {
            let machine = &machine;
            scope.spawn(move || {
                let mut stage = stage(machine(), sizes[0]);
                for &size in sizes {
                    stage.resize(size.0, size.1);
                    for (page, name) in PAGES {
                        let text = stage.keys(page);
                        let is_there = text.contains(name) || size == (20, 5);
                        assert!(is_there, "{name} is missing:\n{text}");
                        stage.keys("Down Down Space a z d n v s Left Right / o Enter Esc Esc");
                        let again = "Down Enter Left Down Enter x n r n Esc Esc Esc ? Esc";
                        stage.keys(&format!("{page} {again} {page}"));
                        use_the_mouse(&mut stage, size);
                        stage.keys("Esc Esc");
                    }
                    stage.keys("7 c Up Up Space Left PageUp Enter e E o p + + - [ ] a 0 D N S");
                    stage.keys("3 t Down Space l End Home PageDown PageUp Enter g 1 c Down c");
                    stage.keys("1 s s s s Up Up Left Left Enter s Enter Esc Esc S");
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

#[test]
fn a_window_of_any_size_gets_a_picture() {
    let mut stage = busy((113, 50));
    for page in ["1", "2", "4", "7", "8"] {
        stage.keys(page);
        for (width, height) in [
            (1, 1),
            (71, 40),
            (72, 18),
            (300, 18),
            (72, 90),
            (159, 37),
            (160, 38),
        ] {
            stage.resize(width, height);
        }
    }
    assert!(stage.resize(20, 5).contains("A little more room"));
}

/// Whether each core has its number and its use on the page of the computer.
#[test]
fn every_core_has_its_own_place() {
    let mut stage = stage(Machine::new(Kind::Huge, MOMENT), (220, 74));
    assert!(stage.keys("2").contains("128 CORES"));
    for size in [(80, 24), (113, 50), (300, 90), (220, 74)] {
        // In a small window the page is higher than the window.
        stage.resize(size.0, size.1);
        let mut text = stage.keys("Home");
        for _ in 0..20 {
            text += &stage.keys("Down");
        }
        let words: HashSet<&str> = text.split_whitespace().collect();
        let missing = (1..=128).find(|number| !words.contains(number.to_string().as_str()));
        assert_eq!(missing, None, "{size:?}\n{text}");
    }
}

fn rows_with(text: &str, name: &str) -> usize {
    text.lines().filter(|line| line.contains(name)).count()
}

#[test]
fn one_goes_into_a_block_and_out_again() {
    let mut stage = busy((220, 74));
    let text = stage.click_on("rustc ×4");
    // The first click picks it, and the words below the map are about it.
    assert!(text.contains("program, 4 processes"), "{text}");
    let text = stage.keys("Enter");
    for word in [
        "--crate-name engine",
        "36% of the map",
        "ABOUT IT",
        "main command",
    ] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    let text = stage.keys("Esc");
    assert!(text.contains("in use, the map shows it"), "{text}");
    assert!(text.contains("rust-analyzer"), "{text}");
}

#[test]
fn small_programs_have_a_map_of_their_own() {
    let mut stage = busy((220, 74));
    let text = stage.click_on(" small");
    assert!(text.contains("enter shows them"), "{text}");
    let text = stage.keys("Enter");
    assert!(
        text.contains("wireplumber") && !text.contains("firefox ×4"),
        "{text}"
    );
    assert!(stage.keys("Esc").contains("firefox ×4"));
}

#[test]
fn the_area_can_mean_something_else() {
    let mut stage = busy((113, 50));
    assert!(stage.draw().contains("in use, the map shows it"));
    assert!(stage.keys("s").contains("the map shows the last minute"));
    assert!(stage.click_on("disk").contains("M/s written"));
    assert!(
        stage
            .click_on("memory")
            .contains("in use, the map shows it")
    );
}

#[test]
fn a_group_folds_from_any_of_its_rows() {
    let mut stage = busy((113, 50));
    let open = stage.keys("3");
    let number = rows_with(&open, " rustc ");
    assert!(number > 2, "{open}");
    // The second row is a process of the first group.
    let folded = stage.keys("Down Down Space");
    assert!(rows_with(&folded, " rustc ") < number, "{folded}");
    assert!(folded.contains("▸ rustc"));
    assert!(stage.keys("Space").contains("▾ rustc"));
    assert!(!stage.keys("a").contains("▾ rustc"));
    assert!(stage.click_on("▸ rustc").contains("▾ rustc"));
}

#[test]
fn one_chooses_a_drive_and_an_adapter() {
    let mut stage = busy((220, 74));
    assert!(stage.draw().contains("‹ all 12 drives ›"));
    assert!(stage.keys("d").contains("‹ / ›"));
    assert!(stage.click_on("›").contains("‹ /backup ›"));
    assert!(stage.keys("D D").contains("‹ all 12 drives ›"));
    assert!(stage.click_on("/media").contains("‹ /media ›"));
    assert!(stage.keys("n").contains("‹ enp5s0 ›"));
    // The virtual ones are only one key away.
    let text = stage.draw();
    assert!(!text.contains("docker0"), "{text}");
    let text = stage.click_on("6 virtual ones");
    assert!(text.contains("docker0"), "{text}");
}

#[test]
fn the_calendar_shows_a_whole_month() {
    let mut stage = busy((113, 50));
    let text = stage.keys("7 c");
    assert!(text.contains("choose dates  "), "{text}");
    let month = kit::clock::date(MOMENT).first_of_month().yesterday();
    let month = month.expect("a month").strftime("%B %Y").to_string();
    stage.keys("PageUp");
    let text = stage.click_on(&month);
    assert!(text.contains("the map of these 31 days"), "{text}");
}

#[test]
fn the_map_follows_the_cursor() {
    let mut stage = busy((113, 50));
    let text = stage.keys("7");
    assert!(text.contains("the map of these 24 hours"), "{text}");
    assert!(stage.click_on(" 6h ").contains("the map of these 6 hours"));
    let text = stage.keys("Left Left Left");
    assert!(text.contains("the map at "), "{text}");
    assert!(stage.keys("0").contains("the map of these 6 hours"));
}

/// It runs only at night, so in the morning it is a peak without a process.
#[test]
fn a_program_that_no_longer_runs_has_a_name_and_a_color() {
    for size in [(80, 24), (113, 50), (220, 74)] {
        let text = busy(size).keys("7");
        // Above the list of programs, on its own peak.
        let graphs = text.split_once("▼ cpu").expect("the list of programs").0;
        assert!(graphs.contains(" backup "), "{text}");
    }
}

#[test]
fn an_ended_process_is_gone() {
    let mut stage = busy((113, 50));
    stage.keys("3 / r u s t - a Enter");
    let text = stage.keys("Down x");
    assert!(text.contains("End rust-analyzer"), "{text}");
    let text = stage.click_on("y  end it");
    assert!(text.contains("rust-analyzer was asked to end."), "{text}");
    let text = stage.keys("Esc Esc 1");
    assert!(!text.contains("rust-analyzer  "), "{text}");
}

#[test]
fn a_refused_end_says_why() {
    let mut stage = busy((113, 50));
    let text = stage.keys("3 l / s s h d Enter Down x y");
    assert!(text.contains("Operation not permitted."), "{text}");
    assert!(!stage.keys("Enter").contains("Operation not permitted."));
}

#[test]
fn a_service_restarts_or_says_why_not() {
    let mut stage = busy((113, 50));
    let text = stage.keys("4 / j e l l y Enter Down r y");
    assert!(text.contains("jellyfin runs again."), "{text}");
    let text = stage.keys("4 / n g i n x Enter Down r y");
    assert!(text.contains("nginx was not restarted."), "{text}");
}

#[test]
fn a_program_with_many_ports_is_counted_once() {
    let text = busy((113, 50)).keys("6");
    let row = |port: &str| text.lines().find(|line| line.contains(port));
    let has_memory = |row: &str| row.contains("100M");
    assert!(row(" 2283 ").is_some_and(has_memory), "{text}");
    for port in [" 8123 ", " 6379 "] {
        assert!(row(port).is_some_and(|row| !has_memory(row)), "{text}");
    }
}

#[test]
fn a_rule_is_switched_off_and_on() {
    let mut stage = busy((220, 74));
    assert!(stage.keys("8").contains("8 of 9 rules on"));
    assert!(stage.click_on("on    too hot").contains("7 of 9 rules on"));
    assert!(stage.click_on("off   too hot").contains("8 of 9 rules on"));
    // Conditions are said in words.
    assert!(!stage.draw().contains("up_rate"));
}

#[test]
fn one_process_is_shown_closely() {
    let mut stage = busy((220, 74));
    let text = stage.keys("3 / r u s t - a Enter Down Enter");
    for word in [
        "ABOUT IT",
        "command",
        "started by",
        "works in",
        "esc  back",
        "IN 24 HOURS",
    ] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    assert!(stage.click_on("7  History").contains("WHAT HAPPENED"));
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
    for page in ["7", "8"] {
        let text = stage.keys(page);
        assert!(text.contains("pocketop install"), "{text}");
        assert!(text.contains("It is too old."), "{text}");
    }
    let source = Source {
        agent: true,
        problem: None,
    };
    stage.app.news(News::Source(source));
    assert!(stage.keys("7").contains("choose dates"));
    stage.app.news(News::Ended);
    assert!(stage.draw().contains("Pocketop has ended."));
}

#[test]
fn q_leaves_but_not_while_one_types() {
    let mut stage = busy((113, 50));
    stage.keys("3 / q");
    assert!(!stage.has_quit);
    stage.keys("Esc Esc q");
    assert!(stage.has_quit);
}

#[test]
fn what_cannot_be_read_is_not_shown_as_empty() {
    let mut machine = Machine::new(Kind::Busy, MOMENT);
    machine.broken = ["alertRules", "events", "usage"].map(Into::into).to_vec();
    let mut stage = stage(machine, (220, 74));
    let screen = stage.keys("7");
    let programs =
        "The records of single programs are not available: The agent has another version";
    assert!(screen.contains(programs), "{screen}");
    let screen = stage.keys("8");
    let rules = "The alert rules are not available: The agent has another version";
    assert!(screen.contains(rules), "{screen}");
    let events = "The events are not available: The agent has another version";
    assert!(screen.contains(events), "{screen}");
    for wrong in ["0 rules", "0 OF 0", "spoke before", "There are none"] {
        assert!(!screen.contains(wrong), "{wrong}: {screen}");
    }
}
