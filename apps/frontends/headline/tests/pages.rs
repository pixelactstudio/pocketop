//! The whole program on invented computers, with keys and clicks like a person would use it.

use demo::{Kind, MOMENT, Machine, Stage};
use headline::App;
use kit::{App as _, Flow, Input, News, Source};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

const TINY: (u16, u16) = (80, 24);
const SMALL: (u16, u16) = (113, 50);
const FULL: (u16, u16) = (220, 74);
const NOTHING: (u16, u16) = (20, 5);

fn stage(machine: Machine, size: (u16, u16)) -> Stage<App> {
    Stage::new(machine, size, App::new)
}

fn busy(size: (u16, u16)) -> Stage<App> {
    stage(Machine::new(Kind::Busy, MOMENT), size)
}

fn alone(size: (u16, u16)) -> Stage<App> {
    let mut machine = Machine::new(Kind::Quiet, MOMENT);
    machine.agent = false;
    stage(machine, size)
}

fn huge(size: (u16, u16)) -> Stage<App> {
    let mut machine = Machine::new(Kind::Huge, MOMENT);
    machine.nasty = true;
    stage(machine, size)
}

/// Clicks on everything on this page that can be clicked, or on a part of it when there is very much,
/// and turns the wheel there. What a click opens is clicked as well.
fn click_all(stage: &mut Stage<App>) {
    const MOST: usize = 8;
    let spots: Vec<_> = stage.app.hits.iter().map(|(area, _)| *area).collect();
    for spot in spots.iter().step_by(spots.len().div_ceil(MOST).max(1)) {
        for kind in [
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Up(MouseButton::Left),
            MouseEventKind::ScrollDown,
        ] {
            let flow = stage.app.event(Input::Mouse(MouseEvent {
                kind,
                column: spot.x + spot.width / 2,
                row: spot.y + spot.height / 2,
                modifiers: KeyModifiers::NONE,
            }));
            assert!(flow != Flow::Quit);
        }
        stage.draw();
    }
    stage.settle();
}

/// Everything that one can press, on every page, and clicks everywhere on each of them.
fn use_all(new: fn((u16, u16)) -> Stage<App>, size: (u16, u16)) {
    const KEYS: [&str; 8] = [
        "Down Up s S d D n N PageDown End Home Enter Esc Esc",
        "g t l Down Left Right Space a a End Enter Down Enter Esc Esc g / s s Enter Esc Esc",
        "Down s r Esc End Enter Esc Esc",
        "Down Left Right Space a a Down Enter Esc Esc",
        "Down End Enter Esc Esc / 4 4 Esc",
        "+ - - [ ] Left Right r R p e E o o 0 c Left Up [ ] < > Space Down Enter 0 c m c y a 0",
        "Down Down Enter Enter End Up Enter Esc",
        "? ? 1 x Esc 2 Down x Esc x n",
    ];
    let mut stage = new(size);
    for (page, keys) in ('1'..).zip(KEYS) {
        if page < '8' {
            stage.keys(&page.to_string());
        }
        stage.keys(keys);
        click_all(&mut stage);
        // Clicks can open anything. These close it again.
        stage.keys("Esc Esc Esc Esc");
    }
    for (width, height) in [(1, 1), (300, 90), NOTHING, (60, 90), (300, 10), size] {
        stage.resize(width, height);
    }
    assert!(!stage.has_quit);
}

macro_rules! uses {
    ($($name:ident: $new:ident $size:ident,)*) => {
        $(#[test]
        fn $name() {
            use_all($new, $size);
        })*
    };
}

uses! {
    busy_tiny: busy TINY,
    busy_small: busy SMALL,
    busy_full: busy FULL,
    busy_nothing: busy NOTHING,
    alone_tiny: alone TINY,
    alone_small: alone SMALL,
    alone_full: alone FULL,
    alone_nothing: alone NOTHING,
    huge_tiny: huge TINY,
    huge_small: huge SMALL,
    huge_full: huge FULL,
    huge_nothing: huge NOTHING,
}

#[test]
fn any_size_draws() {
    let mut stage = busy(SMALL);
    for page in [
        "1",
        "1 Down Enter",
        "2",
        "3",
        "4",
        "5",
        "6",
        "6 c",
        "7",
        "1 ?",
    ] {
        stage.keys("Esc Esc Esc");
        stage.keys(page);
        for (width, height) in (1..=300).step_by(59).flat_map(|width| {
            let heights = (1..=90).step_by(17);
            heights.map(move |height| (width, height))
        }) {
            let Ok(mut terminal) = Terminal::new(TestBackend::new(width, height));
            let Ok(_) = terminal.draw(|frame| stage.app.draw(frame));
        }
    }
}

/// The rows of the screen that have this text.
fn rows(screen: &str, text: &str) -> usize {
    screen.lines().filter(|line| line.contains(text)).count()
}

#[test]
fn every_core_has_a_number() {
    // The smallest window has a tile for each, and says from which number a row of them counts.
    let screen = busy(TINY).draw();
    assert!(
        screen.contains("cores   1") && screen.contains("     17"),
        "{screen}"
    );
    for size in [SMALL, FULL] {
        let screen = busy(size).draw();
        assert!(screen.contains("32 CORES"), "{screen}");
        for core in 1..=32 {
            let is_there = screen.split(' ').any(|word| word == core.to_string());
            assert!(is_there, "core {core} is not there:\n{screen}");
        }
    }
}

#[test]
fn groups_fold_from_any_row() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("2");
    assert!(rows(&screen, " firefox ") > 2, "{screen}");
    // From a process in the group, and not from its head.
    let screen = stage.keys("Down Down Down Space");
    assert!(screen.contains("▶ rustc"), "{screen}");
    let screen = stage.keys("Right");
    assert!(screen.contains("▼ rustc"), "{screen}");
    let screen = stage.click_on("▼ jellyfin");
    assert!(screen.contains("▶ jellyfin"), "{screen}");
    let screen = stage.keys("a");
    assert!(!screen.contains('▼'), "{screen}");
    let screen = stage.keys("a");
    assert!(!screen.contains('▶'), "{screen}");
}

#[test]
fn search_finds_and_ends() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("2 / n g i n x");
    assert!(screen.contains("nginx"), "{screen}");
    assert!(!screen.contains("firefox"), "{screen}");
    let screen = stage.keys("Esc");
    assert!(screen.contains("firefox"), "{screen}");
}

#[test]
fn drives_and_adapters_switch() {
    let mut stage = busy(FULL);
    assert!(stage.draw().contains("‹ all 12 drives ›"));
    let screen = stage.keys("d d");
    assert!(screen.contains("‹ /backup ›"), "{screen}");
    let screen = stage.keys("D D");
    assert!(screen.contains("‹ all 12 drives ›"), "{screen}");
    let screen = stage.click_on("/media");
    assert!(screen.contains("‹ /media ›"), "{screen}");
    let screen = stage.keys("n");
    assert!(screen.contains("‹ enp5s0 ›"), "{screen}");
    // The choice stays on the page of the past.
    let screen = stage.keys("6");
    assert!(screen.contains("‹ /media ›"), "{screen}");
}

#[test]
fn a_process_ends() {
    let mut stage = busy(SMALL);
    stage.keys("2 / m p d Enter");
    let screen = stage.keys("x");
    assert!(screen.contains("End mpd"), "{screen}");
    // Nothing happens when one changes one's mind.
    let screen = stage.keys("Esc");
    assert!(screen.contains("6844"), "{screen}");
    stage.keys("x y");
    // Another page asks for another reading.
    let screen = stage.keys("3 2 / m p d");
    assert!(!screen.contains("6844"), "{screen}");
}

#[test]
fn a_refusal_says_why() {
    let mut stage = busy(SMALL);
    stage.keys("2 / s s h d Enter");
    let screen = stage.keys("x y");
    assert!(screen.contains("Operation not permitted"), "{screen}");
    let screen = stage.keys("Esc Esc 3");
    assert!(screen.contains("SERVICES"), "{screen}");
}

#[test]
fn a_service_restarts() {
    let mut stage = busy(SMALL);
    stage.keys("3 / j e l l y Enter");
    let screen = stage.keys("r");
    assert!(screen.contains("Restart jellyfin"), "{screen}");
    let screen = stage.keys("y");
    assert!(!screen.contains("authentication"), "{screen}");
    stage.keys("Esc Esc 3 / n g i n x Enter");
    let screen = stage.keys("r y");
    assert!(screen.contains("Interactive authentication"), "{screen}");
}

#[test]
fn a_rule_switches() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("7");
    assert!(screen.contains("8 rules watch"), "{screen}");
    let screen = stage.click_on("●━ off");
    assert!(screen.contains("9 rules watch"), "{screen}");
    let screen = stage.click_on("━● on");
    assert!(screen.contains("8 rules watch"), "{screen}");
}

#[test]
fn a_month_and_a_year() {
    let mut stage = busy(FULL);
    let screen = stage.keys("6 c");
    assert!(screen.contains("CHOOSE THE TIME"), "{screen}");
    stage.keys("<");
    let screen = stage.click_on("August");
    assert!(!screen.contains("CHOOSE THE TIME"), "{screen}");
    assert!(screen.contains("August 2025"), "{screen}");
    let screen = stage.keys("Esc");
    assert!(screen.contains("to now"), "{screen}");
    for (range, words) in [
        ("5m  15m", "5 minutes"),
        ("7d  30d", "7 days"),
        ("1y  all", "365 days"),
    ] {
        let screen = stage.click_on(range);
        assert!(screen.contains(words), "{screen}");
    }
}

#[test]
fn an_event_leads_to_its_time() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("7 Enter");
    assert!(screen.contains("EVERYTHING"), "{screen}");
    let screen = stage.keys("Esc");
    assert!(screen.contains("NEEDS A LOOK NOW"), "{screen}");
}

#[test]
fn a_group_opens_and_closes() {
    let mut stage = busy(FULL);
    let screen = stage.click_on("jellyfin ×2");
    let screen = if screen.contains("ABOUT IT") {
        screen
    } else {
        stage.keys("Enter")
    };
    assert!(screen.contains("ABOUT IT"), "{screen}");
    assert!(screen.contains("Jellyfin Media Server"), "{screen}");
    assert!(screen.contains("listens on"), "{screen}");
    assert!(screen.contains("WHAT HAPPENED"), "{screen}");
    let screen = stage.click_on("r restart it");
    assert!(screen.contains("Restart jellyfin"), "{screen}");
    let screen = stage.keys("Esc Esc");
    assert!(screen.contains("PROGRAMS"), "{screen}");
}

#[test]
fn without_the_agent_it_says_so() {
    let mut stage = alone(SMALL);
    for page in ["6", "7"] {
        let screen = stage.keys(page);
        assert!(screen.contains("pocketop install"), "{screen}");
    }
    let screen = stage.keys("1");
    assert!(screen.contains("battery"), "{screen}");
}

#[test]
fn an_empty_history_says_that_it_loads() {
    let mut stage = busy(SMALL);
    let key = KeyEvent::new(KeyCode::Char('6'), KeyModifiers::NONE);
    stage.app.event(Input::Key(key));
    // Nothing has taken the answers yet.
    let screen = stage.draw();
    assert_eq!(rows(&screen, "Reading the records"), 3, "{screen}");
    let screen = stage.settle();
    assert_eq!(rows(&screen, "Reading the records"), 0, "{screen}");
}

#[test]
fn an_opened_program_fits_in_a_low_window() {
    for size in [(178, 18), (60, 18)] {
        let mut stage = busy(SMALL);
        stage.keys("1 Down Enter");
        let screen = stage.resize(size.0, size.1);
        assert!(screen.contains("% of the whole"), "{screen}");
    }
    // Three small cards beside each other: no word lies over another.
    let mut stage = busy(TINY);
    stage.keys("1 Down Enter");
    let screen = stage.draw();
    assert!(
        screen.contains("highest") && !screen.contains("highest average"),
        "{screen}"
    );
    assert!(!screen.contains("written"), "{screen}");
}

#[test]
fn it_quits() {
    let mut stage = busy(TINY);
    stage.keys("2 / q");
    assert!(!stage.has_quit, "a letter of a name is no key");
    stage.keys("Esc q");
    assert!(stage.has_quit);
}

#[test]
fn the_agent_can_go_and_the_connection_end() {
    let mut stage = busy(SMALL);
    let source = Source {
        agent: false,
        problem: Some("It speaks a newer language.".into()),
    };
    stage.app.news(News::Source(source));
    for page in ["1", "6", "7"] {
        let screen = stage.keys(page);
        assert!(screen.contains("speaks a newer language"), "{screen}");
    }
    stage.app.news(News::Ended);
    let screen = stage.keys("1");
    assert!(screen.contains("Pocketop has ended"), "{screen}");
    assert!(screen.contains("PROGRAMS"), "{screen}");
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
