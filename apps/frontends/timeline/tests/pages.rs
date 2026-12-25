//! Every page on three invented computers and in four sizes, and that keys and the mouse do what they
//! say.

use demo::{Kind, MOMENT, Machine, Stage};
use kit::{App as _, Input, News, Source};
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use timeline::App;

fn stage(machine: Machine, size: (u16, u16)) -> Stage<App> {
    Stage::new(machine, size, App::new)
}

fn busy(size: (u16, u16)) -> Stage<App> {
    stage(Machine::new(Kind::Busy, MOMENT), size)
}

fn mouse(stage: &mut Stage<App>, kind: MouseEventKind, column: u16, row: u16) {
    stage.app.event(Input::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }));
}

/// Clicks, drags and scrolls everywhere. It draws only now and then, because a click can also come before
/// the picture that it was meant for.
fn use_the_mouse(stage: &mut Stage<App>, size: (u16, u16)) {
    let left = MouseButton::Left;
    let mut number = 0;
    for row in (0..size.1).step_by(3) {
        for column in (row % 5..size.0).step_by(11) {
            mouse(stage, MouseEventKind::Down(left), column, row);
            mouse(stage, MouseEventKind::Drag(left), column + 1, row);
            mouse(stage, MouseEventKind::Up(left), column + 1, row);
            mouse(stage, MouseEventKind::ScrollDown, column, row);
            mouse(stage, MouseEventKind::ScrollUp, column, row);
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
        ("2", "PROCESSES"),
        ("3", "SERVICES RUN"),
        ("4", "CONTAINERS RUN"),
        ("5", "OPEN TO THE NETWORK"),
        ("6", "5m"),
        ("7", "7"),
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
                        stage
                            .keys("Down Down Space a z d n v s m c Left Right h / o Enter Esc Esc");
                        stage.keys(&format!("{page} p Down Enter Left Down Enter x n r n"));
                        stage.keys(&format!("Esc Esc Esc ? Esc {page}"));
                        use_the_mouse(&mut stage, size);
                        stage.keys("Esc Esc Esc");
                    }
                    stage.keys("6 c Up Up Space Left PageUp Enter e E o p + + - [ ] a 0 D N S");
                    stage.keys("2 t Down Space l End Home PageDown PageUp , < Enter 2 g");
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
fn any_size_is_fine() {
    let mut stage = busy((220, 74));
    for page in ["1", "3", "6", "7"] {
        stage.keys(page);
        for size in [
            (1, 1),
            (300, 4),
            (12, 90),
            (44, 10),
            (59, 33),
            (100, 34),
            (300, 90),
        ] {
            stage.resize(size.0, size.1);
        }
    }
    assert!(stage.resize(30, 8).contains("too small"));
}

fn rows_with(text: &str, name: &str) -> usize {
    text.lines().filter(|line| line.contains(name)).count()
}

#[test]
fn every_core_has_its_own_place() {
    let mut stage = busy((220, 74));
    let text = stage.draw();
    for core in 1..=32 {
        assert!(text.contains(&format!("core {core} ")), "{core}:\n{text}");
    }
    let mut stage = self::stage(Machine::new(Kind::Huge, MOMENT), (113, 50));
    assert!(stage.draw().contains("128 CORES"));
    // Each one has a graph too, and one goes through all of them.
    assert!(stage.keys("c").contains("core 1 "));
    assert!(stage.keys("End").contains("core 128"));
}

#[test]
fn one_click_marks_the_same_moment_on_all_pages() {
    let mut stage = busy((113, 50));
    assert!(!stage.draw().contains("ago:"));
    let text = stage.click(50, 20);
    assert!(text.contains("ago: the processor was"), "{text}");
    let moment = |text: &str| {
        let row = text.lines().nth(1).unwrap_or_default();
        row.split(',').next().unwrap_or_default().trim().to_owned()
    };
    let first = moment(&text);
    for page in ["3", "4", "5"] {
        let text = stage.keys(page);
        assert!(text.contains("back to now"), "{text}");
        assert_eq!(moment(&text), first);
    }
    assert!(!stage.keys("0").contains("ago:"));
}

#[test]
fn the_peak_of_a_program_stands_right_above_it() {
    let mut stage = busy((220, 74));
    let text = stage.keys("1 Down p");
    let line = text
        .lines()
        .find(|line| line.contains("peak "))
        .expect("a program with a peak");
    let peak = line
        .split("peak ")
        .nth(1)
        .expect("a time")
        .split_whitespace()
        .next();
    let words = text.lines().nth(1).expect("a sentence").trim();
    assert!(
        words.starts_with(peak.expect("a time")),
        "{peak:?}:\n{text}"
    );
}

#[test]
fn a_group_folds_from_any_of_its_rows() {
    let mut stage = busy((113, 50));
    let open = stage.keys("2");
    let number = rows_with(&open, "    rustc ");
    assert!(number > 2, "{open}");
    // The second row is a process of the first group.
    let folded = stage.keys("Down Down Space");
    assert_eq!(rows_with(&folded, "    rustc "), 0, "{folded}");
    assert!(folded.contains("▸ rustc"), "{folded}");
    assert!(stage.keys("Space").contains("▾ rustc"));
    assert!(!stage.keys("a").contains('▾'));
    assert!(stage.click_on("▸ rustc").contains("▾ rustc"));
    // The arrows do the same.
    assert!(stage.keys("Left").contains("▸ rustc"));
    assert!(stage.keys("Right").contains("▾ rustc"));
}

#[test]
fn a_program_opens_on_the_overview_too() {
    let mut stage = busy((113, 50));
    assert!(stage.draw().contains("▸ rustc"));
    assert!(stage.keys("Down Space").contains("▾ rustc"));
}

#[test]
fn one_chooses_a_drive_and_an_adapter() {
    let mut stage = busy((113, 50));
    assert!(stage.draw().contains("‹ all drives ›"));
    assert!(stage.keys("d").contains("‹ / ›"));
    assert!(stage.click_on("›").contains("‹ /backup ›"));
    assert!(stage.keys("D D").contains("‹ all drives ›"));
    assert!(stage.click_on("/media").contains("‹ /media ›"));
    assert!(stage.keys("n").contains("‹ enp5s0 ›"));
    // The virtual ones are only one key away.
    let text = stage.keys("v");
    assert!(text.contains("docker0"), "{text}");
}

#[test]
fn programs_have_graphs_of_cpu_and_of_memory() {
    let mut stage = busy((113, 50));
    assert!(stage.draw().contains("cpu stands, memory hangs"));
    let only_cpu = stage.click_on(" cpu ");
    let only_memory = stage.keys("m");
    assert_ne!(only_cpu, only_memory);
    assert!(
        stage
            .click_on(" both ")
            .contains("cpu stands, memory hangs")
    );
}

#[test]
fn the_calendar_shows_a_whole_month() {
    let mut stage = busy((113, 50));
    let text = stage.keys("6 c");
    assert!(text.contains("CHOOSE DATES"), "{text}");
    let text = stage.keys("PageUp m");
    assert!(!text.contains("CHOOSE DATES"), "{text}");
    let month = kit::clock::date(MOMENT).first_of_month().yesterday();
    let month = month.expect("a month").strftime("%B %Y").to_string();
    assert!(text.contains(&month), "{month} is missing:\n{text}");
}

#[test]
fn a_shorter_range_and_back_to_now() {
    let mut stage = busy((113, 50));
    stage.keys("6");
    assert!(stage.click_on(" 6h ").contains("In these 6 hours"));
    assert!(stage.keys("Left Left Left").contains("back to now"));
    assert!(!stage.keys("0").contains("back to now"));
}

#[test]
fn an_ended_process_is_gone() {
    let mut stage = busy((113, 50));
    let text = stage.keys("2 / r u s t - a Enter Down x");
    assert!(text.contains("44 PROCESSES"), "{text}");
    assert!(text.contains("End rust-analyzer"), "{text}");
    let text = stage.click_on("y  end it");
    assert!(text.contains("rust-analyzer was asked to end."), "{text}");
    assert!(text.contains("43 PROCESSES"), "{text}");
}

#[test]
fn a_refused_end_says_why() {
    let mut stage = busy((113, 50));
    let text = stage.keys("2 l / s s h d Enter Down x y");
    assert!(text.contains("THAT DID NOT WORK"), "{text}");
    assert!(text.contains("Operation not permitted."), "{text}");
    assert!(!stage.keys("Enter").contains("Operation not permitted."));
}

#[test]
fn a_service_restarts_or_says_why_not() {
    let mut stage = busy((113, 50));
    let text = stage.keys("3 / j e l l y Enter Down r y");
    assert!(text.contains("jellyfin runs again."), "{text}");
    let text = stage.keys("Esc Esc 3 / n g i n x Enter Down r y");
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
    for word in [
        "ITS CPU",
        "ITS MEMORY",
        "command",
        "started by",
        "works in",
        "esc back",
    ] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    assert!(stage.keys("Esc").contains("44 PROCESSES"));
}

#[test]
fn the_help_names_all_keys() {
    let mut stage = busy((220, 74));
    for size in [(220, 74), (113, 50)] {
        stage.resize(size.0, size.1);
        let text = stage.keys("?");
        for words in [
            "back to now",
            "these keys, quit",
            "as a tree",
            "move the list",
        ] {
            assert!(text.contains(words), "{words} is missing:\n{text}");
        }
        stage.keys("Esc");
    }
    stage.resize(80, 24);
    let text = stage.keys("2 ?");
    assert!(
        text.contains("quit") && text.contains("as a tree"),
        "{text}"
    );
    let text = stage.keys("Esc 6 ?");
    assert!(
        text.contains("quit") && text.contains("choose dates"),
        "{text}"
    );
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
    assert!(stage.keys("6").contains("In these 24 hours"));
    stage.app.news(News::Ended);
    assert!(stage.keys("1").contains("Pocketop has ended."));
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
