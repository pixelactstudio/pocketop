//! The whole program on invented computers, with keys and clicks like a person would use it.

use demo::{Kind, MOMENT, Machine, Stage};
use kit::{App as _, Flow, Input, News, Source};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use tiles::App;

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

fn quiet(size: (u16, u16)) -> Stage<App> {
    stage(Machine::new(Kind::Quiet, MOMENT), size)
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

/// Clicks on what can be clicked on this page, or on a part of it when there is very much, and turns the
/// wheel there.
fn click_all(stage: &mut Stage<App>) {
    const MOST: usize = 6;
    let spots: Vec<_> = stage.app.hits.iter().map(|(area, _)| *area).collect();
    for spot in spots.iter().step_by(spots.len().div_ceil(MOST).max(1)) {
        for kind in [
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Drag(MouseButton::Left),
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
}

/// Everything that one can press on some of the pages, and clicks everywhere on each of them.
fn use_all(mut stage: Stage<App>, size: (u16, u16), pages: &[(&str, &str)]) {
    for (page, keys) in pages {
        // The clicks before can have opened anything. The first keys close it again.
        stage.keys(&format!("Esc Esc Esc Esc Esc Esc {page} {keys}"));
        click_all(&mut stage);
    }
    for (width, height) in [(1, 1), (300, 90), NOTHING, (60, 90), (300, 10), size] {
        stage.resize(width, height);
    }
    assert!(!stage.has_quit);
}

const LIVE: [(&str, &str); 8] = [
    (
        "Tab",
        "Left Right Up Down Down Down Right Tab d D n N v v Enter",
    ),
    (
        "1",
        "Down Up PageDown End Home Space Left Right a a Enter Esc x Esc",
    ),
    ("2", "Down Down Down Space Enter Down Enter Esc Esc"),
    ("3", "d d D Down x n Enter Esc"),
    ("4", "n n N v Down Enter Esc v"),
    ("G", "Down Enter x r"),
    ("T", "Down Enter"),
    ("B", "Down Enter ?"),
];
const OTHERS: [(&str, &str); 6] = [
    (
        "5",
        "g t l Down Left Right Space a a s S End Enter Esc g / s s Enter Down Enter Esc",
    ),
    (
        "6",
        "+ - - [ ] Left Right p e E o o 0 c Left Up [ ] < > Space Down Enter 0 c m c y a 0",
    ),
    ("7", "Down s r Esc End Enter Esc / x Esc"),
    ("8", "Down Down Enter Esc End Enter Esc / p Enter Esc"),
    ("9", "Down End Enter Esc / 4 4 Enter Esc"),
    ("0", "Down Down Enter Enter End Up Enter Esc"),
];

macro_rules! uses {
    ($($name:ident: $new:ident $size:ident $pages:ident,)*) => {
        $(#[test]
        fn $name() {
            use_all($new($size), $size, &$pages);
        })*
    };
}

uses! {
    busy_tiny: busy TINY LIVE,
    busy_small: busy SMALL LIVE,
    busy_full: busy FULL LIVE,
    busy_nothing: busy NOTHING LIVE,
    busy_tiny_others: busy TINY OTHERS,
    busy_small_others: busy SMALL OTHERS,
    busy_full_others: busy FULL OTHERS,
    alone_tiny: alone TINY LIVE,
    alone_small: alone SMALL LIVE,
    alone_full: alone FULL LIVE,
    alone_nothing: alone NOTHING OTHERS,
    alone_tiny_others: alone TINY OTHERS,
    alone_small_others: alone SMALL OTHERS,
    alone_full_others: alone FULL OTHERS,
    huge_tiny: huge TINY LIVE,
    huge_small: huge SMALL LIVE,
    huge_full: huge FULL LIVE,
    huge_nothing: huge NOTHING OTHERS,
    huge_tiny_others: huge TINY OTHERS,
    huge_small_others: huge SMALL OTHERS,
    huge_full_others: huge FULL OTHERS,
}

#[test]
fn any_size_draws() {
    let mut stage = busy(SMALL);
    let pages = [
        "Tab",
        "1",
        "2",
        "3",
        "4",
        "5",
        "5 Down Enter",
        "6",
        "6 c",
        "7",
        "8",
        "9",
        "0",
        "G",
        "T",
        "1 ?",
    ];
    for page in pages {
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
    for size in [TINY, SMALL, FULL] {
        let mut stage = busy(size);
        for screen in [stage.draw(), stage.keys("1")] {
            // The mark of the chosen tile can stand right before a number.
            let words = screen
                .split_whitespace()
                .map(|word| word.trim_start_matches('▌'));
            let words: Vec<&str> = words.collect();
            for core in 1..=32 {
                let number = core.to_string();
                let mut pairs = words.windows(2);
                let is_there = pairs.any(|two| two[0] == number && two[1].ends_with('%'));
                assert!(is_there, "core {core} is not there:\n{screen}");
            }
        }
    }
    assert!(huge(FULL).draw().contains("128 cores"));
}

#[test]
fn a_tile_opens_and_closes() {
    let mut stage = busy(FULL);
    let screen = stage.click_on("Memory  ");
    assert!(screen.contains("each layer is a program"), "{screen}");
    let screen = stage.click_on("‹ Home");
    assert!(screen.contains("find a program"), "{screen}");
    // The tile that one came from is still the chosen one.
    let screen = stage.keys("Enter");
    assert!(screen.contains("each layer is a program"), "{screen}");
    stage.keys("Esc");
    let screen = stage.keys("Right Enter");
    assert!(screen.contains("12 drives"), "{screen}");
}

/// The way there and back takes some pictures, and the last one is the page and not a plain surface.
#[test]
fn a_tile_opens_without_waiting_for_news() {
    let mut stage = busy(FULL);
    for (key, text) in [(KeyCode::Char('1'), "‹ Home"), (KeyCode::Esc, "Containers")] {
        let key = KeyEvent::new(key, KeyModifiers::NONE);
        stage.app.event(Input::Key(key));
        let mut pictures = 1;
        let mut screen = stage.draw();
        while stage.app.pause().is_some() {
            screen = stage.draw();
            pictures += 1;
        }
        assert!(screen.contains(text), "{screen}");
        assert!((2..5).contains(&pictures), "{pictures} pictures");
        assert_eq!(screen, stage.draw(), "a picture of the way was left");
    }
}

#[test]
fn groups_fold_from_any_row() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("5");
    assert!(rows(&screen, " firefox ") > 2, "{screen}");
    // From a process in the group, and not from its head.
    let screen = stage.keys("Down Down Down Space");
    assert!(rows(&screen, "rustc") == 1, "{screen}");
    let screen = stage.keys("Right");
    assert!(rows(&screen, "rustc") > 2, "{screen}");
    let screen = stage.keys("a");
    assert!(!screen.contains("▾  "), "{screen}");
    assert!(screen.contains("unfold all"), "{screen}");
    let screen = stage.click_on("a unfold all");
    assert!(rows(&screen, " firefox ") > 2, "{screen}");
    // The arrow of a row folds only that one.
    let screen = stage.click_on("▾  J");
    assert!(
        !screen.contains("ffmpeg") && screen.contains("firefox"),
        "{screen}"
    );
}

#[test]
fn search_finds_and_ends() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("/ n g i n x");
    assert!(screen.contains("find nginx"), "{screen}");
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
    let screen = stage.click_on("media");
    assert!(screen.contains("‹ /media ›"), "{screen}");
    let screen = stage.keys("n");
    assert!(screen.contains("‹ enp5s0 ›"), "{screen}");
    // The choice stays on the page of the past.
    let screen = stage.keys("6");
    assert!(screen.contains("‹ /media ›"), "{screen}");
}

#[test]
fn virtual_adapters_are_out_of_the_way() {
    let mut stage = busy(FULL);
    let screen = stage.keys("4");
    assert!(!screen.contains("docker0"), "{screen}");
    let screen = stage.click_on("▸ 6 virtual ones");
    assert!(screen.contains("docker0"), "{screen}");
}

#[test]
fn a_process_ends() {
    let mut stage = busy(SMALL);
    stage.keys("5 / m p d Enter");
    let screen = stage.keys("x");
    assert!(screen.contains("End mpd"), "{screen}");
    // Nothing happens when one changes one's mind.
    let screen = stage.keys("Esc");
    assert!(rows(&screen, " mpd ") > 0, "{screen}");
    stage.keys("x y");
    // Another page asks for another reading.
    let screen = stage.keys("7 5 / m p d");
    assert!(screen.contains("Nothing runs with this name"), "{screen}");
}

#[test]
fn a_refusal_says_why() {
    let mut stage = busy(SMALL);
    stage.keys("5 / s s h d Enter");
    let screen = stage.keys("x y");
    assert!(screen.contains("Operation not permitted"), "{screen}");
    let screen = stage.keys("Esc");
    assert!(!screen.contains("Operation not permitted"), "{screen}");
}

#[test]
fn a_service_restarts() {
    let mut stage = busy(SMALL);
    stage.keys("7 / j e l l y Enter");
    let screen = stage.keys("r");
    assert!(screen.contains("Restart jellyfin"), "{screen}");
    let screen = stage.keys("y");
    assert!(!screen.contains("authentication"), "{screen}");
    stage.keys("7 / n g i n x Enter");
    let screen = stage.keys("r y");
    assert!(screen.contains("Interactive authentication"), "{screen}");
}

#[test]
fn a_rule_switches() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("0");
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
    assert!(screen.contains("Choose the time"), "{screen}");
    let screen = stage.keys("<");
    assert!(screen.contains("August 2024"), "{screen}");
    stage.keys(">");
    let screen = stage.click_on("August");
    assert!(!screen.contains("Choose the time"), "{screen}");
    assert!(screen.contains("August 2025"), "{screen}");
    let screen = stage.keys("0");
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
fn a_short_peak_has_a_name() {
    // The backup ended hours ago, and is still in the list of colors.
    let screen = busy(FULL).keys("6");
    assert!(rows(&screen, " backup ") >= 2, "{screen}");
}

#[test]
fn an_alert_leads_to_its_time() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("0 Enter");
    assert!(screen.contains("o only problems"), "{screen}");
    let screen = stage.keys("Esc");
    assert!(screen.contains("rules watch"), "{screen}");
}

#[test]
fn a_program_opens_and_closes() {
    let mut stage = busy(FULL);
    let screen = stage.click_on("jellyfin ×2");
    assert!(screen.contains("About it"), "{screen}");
    assert!(screen.contains("Jellyfin Media Server"), "{screen}");
    assert!(screen.contains("listens on"), "{screen}");
    let screen = stage.click_on("r restart it");
    assert!(screen.contains("Restart jellyfin"), "{screen}");
    let screen = stage.keys("Esc Esc");
    assert!(screen.contains("find a program"), "{screen}");
}

#[test]
fn a_battery_has_a_tile_and_a_page() {
    let mut stage = quiet(SMALL);
    assert!(stage.draw().contains("Battery"));
    let screen = stage.keys("B");
    assert!(screen.contains("discharging"), "{screen}");
    // Without one, its key does nothing.
    let screen = busy(SMALL).keys("B");
    assert!(!screen.contains("Battery"), "{screen}");
}

#[test]
fn without_the_agent_it_says_so() {
    let mut stage = alone(SMALL);
    for page in ["4", "6", "Esc", "0"] {
        let screen = stage.keys(page);
        if page != "Esc" {
            assert!(screen.contains("pocketop install"), "{screen}");
        }
    }
}

#[test]
fn an_empty_history_says_that_it_loads() {
    let mut stage = busy(SMALL);
    let key = KeyEvent::new(KeyCode::Char('6'), KeyModifiers::NONE);
    stage.app.event(Input::Key(key));
    let screen = stage.settle();
    assert_eq!(rows(&screen, "Reading the records"), 0, "{screen}");
}

#[test]
fn a_failure_keeps_what_has_arrived() {
    let mut stage = busy(FULL);
    stage.keys("6");
    let past = &mut stage.app.history.past;
    past.failure = Some("The agent has gone.".into());
    let screen = stage.draw();
    assert!(screen.contains("Temperature"), "{screen}");
    let past = &mut stage.app.history.past;
    past.window.series.clear();
    let screen = stage.draw();
    assert!(screen.contains("The agent has gone."), "{screen}");
    assert!(screen.contains("The records cannot be read"), "{screen}");
}

#[test]
fn help_has_all_keys() {
    let screen = busy(TINY).keys("?");
    assert!(screen.contains("fold a group"), "{screen}");
    let screen = busy(SMALL).keys("?");
    assert!(screen.contains("back to now"), "{screen}");
}

#[test]
fn it_quits() {
    let mut stage = busy(TINY);
    stage.keys("5 / q");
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
    for page in ["Tab", "1", "6", "Esc", "0"] {
        let screen = stage.keys(page);
        assert!(screen.contains("speaks a newer language"), "{screen}");
    }
    stage.app.news(News::Ended);
    let screen = stage.keys("5");
    assert!(screen.contains("Pocketop has ended"), "{screen}");
    assert!(screen.contains("firefox"), "{screen}");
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
    stage.keys("Esc");
    let screen = stage.keys("0");
    let rules = "The alert rules are not available: The agent has another version";
    assert!(screen.contains(rules), "{screen}");
    let events = "The events are not available: The agent has another version";
    assert!(screen.contains(events), "{screen}");
    for wrong in ["0 rules", "0 OF 0", "spoke before", "There are none"] {
        assert!(!screen.contains(wrong), "{wrong}: {screen}");
    }
}
