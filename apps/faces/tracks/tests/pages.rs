//! Every page on three invented computers and in four sizes, and that keys and the mouse do what they
//! say.

use demo::{Kind, MOMENT, Machine, Stage};
use kit::{App as _, Input, News, Source};
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use tracks::App;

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
        ("1", "PROGRAMS"),
        ("2", "GROUPS"),
        ("3", "SERVICES"),
        ("4", "CONTAINERS"),
        ("5", "PORTS"),
        ("6", "5m"),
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
                        stage.keys("Down Down Space a z d n v s Left Right h / o Enter Esc Esc");
                        stage.keys(&format!("{page} Down Enter Left Down Enter x n r n"));
                        stage.keys(&format!("Esc Esc Esc ? Esc {page}"));
                        use_the_mouse(&mut stage, size);
                        stage.keys("Esc Esc");
                    }
                    stage.keys("6 c Up Up Space Left PageUp Enter e E o p + + - [ ] a 0 D N S");
                    stage.keys("2 t Down Space l End Home PageDown PageUp Enter 2 g");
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
fn every_core_has_its_own_place() {
    let mut stage = stage(Machine::new(Kind::Huge, MOMENT), (220, 74));
    let text = stage.draw();
    assert!(text.contains("128 CORES"));
    for size in [(80, 24), (113, 50), (300, 90)] {
        let text = stage.resize(size.0, size.1);
        assert!(text.contains("128 CORES"), "{size:?}:\n{text}");
    }
}

fn rows_with(text: &str, name: &str) -> usize {
    text.lines().filter(|line| line.contains(name)).count()
}

#[test]
fn a_group_folds_from_any_of_its_rows() {
    let mut stage = busy((113, 50));
    let open = stage.keys("2");
    let number = rows_with(&open, "  rustc ");
    assert!(number > 2, "{open}");
    // The second row is a process of the first group.
    let folded = stage.keys("Down Down Space");
    assert!(rows_with(&folded, "rustc") < number, "{folded}");
    assert!(folded.contains("▶ rustc"));
    assert!(stage.keys("Space").contains("▼ rustc"));
    assert!(!stage.keys("a").contains('▼'));
    assert!(stage.click_on("▶ rustc").contains("▼ rustc"));
}

#[test]
fn one_chooses_a_drive_and_an_adapter() {
    let mut stage = busy((113, 50));
    assert!(stage.draw().contains("‹ all drives ›"));
    assert!(stage.keys("d").contains("‹ / ›"));
    assert!(stage.click_on("›").contains("‹ /backup ›"));
    assert!(stage.keys("D D").contains("‹ all drives ›"));
    assert!(stage.keys("n").contains("‹ enp5s0 ›"));
    // The virtual ones are only one key away.
    let text = stage.keys("v");
    assert!(text.contains("docker0"), "{text}");
}

#[test]
fn the_calendar_shows_a_whole_month() {
    let mut stage = busy((113, 50));
    let text = stage.keys("6 c");
    assert!(text.contains("CHOOSE A TIME"), "{text}");
    let text = stage.keys("PageUp m");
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
    assert!(text.contains("the cursor stands at"), "{text}");
    assert!(!stage.keys("0").contains("the cursor stands at"));
}

#[test]
fn an_ended_process_is_gone() {
    let mut stage = busy((113, 50));
    stage.keys("2 / r u s t - a Enter");
    let text = stage.keys("Down x");
    assert!(text.contains("44 processes"), "{text}");
    assert!(text.contains("End rust-analyzer"), "{text}");
    let text = stage.click_on("y  end it");
    assert!(text.contains("rust-analyzer was asked to end."), "{text}");
    // Its graphs stay for as long as they are in the last minutes.
    assert!(
        text.contains("43 processes") && text.contains("ended"),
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
fn a_rule_is_switched_off_and_on() {
    let mut stage = busy((220, 74));
    let off = |text: &str| rows_with(text, "switched off");
    let before = off(&stage.keys("7"));
    assert_eq!(off(&stage.click_on("● too hot")), before + 1);
    assert_eq!(off(&stage.click_on("○ too hot")), before);
}

#[test]
fn one_process_is_shown_closely() {
    let mut stage = busy((220, 74));
    let text = stage.keys("2 / r u s t - a Enter Down Enter");
    for word in ["ABOUT IT", "command", "started by", "works in", "esc  back"] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    assert!(stage.keys("Esc").contains("GROUPS"));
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
    assert!(stage.keys("6").contains("ALL RECORDS"));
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
