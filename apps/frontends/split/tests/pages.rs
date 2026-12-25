//! The whole program on invented computers: nothing may panic, and what is pressed must happen.

use demo::{Kind, MOMENT, Stage};
use kit::rows::Key;
use kit::{App as _, Input, Machine, News};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use split::App;

const SMALL: (u16, u16) = (113, 50);
const LARGE: (u16, u16) = (220, 74);

fn computer(kind: Kind) -> demo::Machine {
    demo::Machine::new(kind, MOMENT)
}

fn busy(size: (u16, u16)) -> Stage<App> {
    Stage::new(computer(Kind::Busy), size, App::new)
}

fn alone(size: (u16, u16)) -> Stage<App> {
    let mut quiet = computer(Kind::Quiet);
    quiet.agent = false;
    Stage::new(quiet, size, App::new)
}

fn huge(size: (u16, u16)) -> Stage<App> {
    let mut huge = computer(Kind::Huge);
    huge.nasty = true;
    Stage::new(huge, size, App::new)
}

const PAGES: [&str; 8] = ["1", "2", "3", "4", "5", "6", "6 c", "7"];

/// Every page with all keys that it knows.
fn press_everything(new: fn((u16, u16)) -> Stage<App>, size: (u16, u16)) -> Stage<App> {
    let mut stage = new(size);
    let pages = [
        "1 c m d d D n N v Space Down Down Enter Esc s S Esc Esc",
        "1 Space End Home PageDown PageUp Enter Enter x n Esc Esc x Esc",
        "2 Down Space Space a a Left Right t Down End l s s s s s S g",
        "2 / o Backspace x Esc / z z z Enter Down x Enter Esc",
        "3 Down Enter Esc r n Down End r Esc s Enter Esc",
        "4 a a Down Enter Esc Space End Enter Down x Esc Esc",
        "5 Down Down Enter Esc End Enter x Esc Esc",
        "6 + + - [ ] Left Right p E e Up Down o o w w d n N D Enter 0 a",
        "6 c Left Up [ < > ] Space Right Enter c m c y c Esc / a Enter Esc",
        "7 Down Space Space End Enter Esc 7 / z Enter Space Esc",
        "Tab ? Esc 1 ?",
    ];
    for keys in pages {
        stage.keys(keys);
        assert!(!stage.has_quit, "{keys}");
    }
    stage
}

/// Clicks everywhere and turns the wheel here and there. It draws after every second place, which a slow
/// computer can still do in time.
fn click_everywhere(stage: &mut Stage<App>, (width, height): (u16, u16)) {
    let (rows, columns) = if width > 150 { (5, 23) } else { (3, 11) };
    let mut spots = 0;
    for row in (0..height).step_by(rows) {
        for column in (row % 7..width).step_by(columns) {
            let mut mouse = |kind| {
                let modifiers = KeyModifiers::NONE;
                stage.app.event(Input::Mouse(MouseEvent {
                    kind,
                    column,
                    row,
                    modifiers,
                }))
            };
            mouse(MouseEventKind::Down(MouseButton::Left));
            mouse(MouseEventKind::Up(MouseButton::Left));
            spots += 1;
            if spots % 3 == 0 {
                mouse(MouseEventKind::ScrollDown);
            }
            if spots % 2 == 0 {
                stage.draw();
            }
        }
    }
    stage.settle();
}

fn try_everything(new: fn((u16, u16)) -> Stage<App>, size: (u16, u16)) {
    let mut stage = press_everything(new, size);
    for page in PAGES {
        stage.keys("Esc Esc");
        stage.keys(page);
        click_everywhere(&mut stage, size);
        assert!(!stage.has_quit, "{page}");
    }
}

macro_rules! nothing_panics {
    ($($name:ident: $test:ident on $computer:ident $size:expr;)*) => {
        $(#[test]
        fn $name() {
            $test($computer, $size);
        })*
    };
}

// A large window has many places to click, and one computer is enough for that.
nothing_panics! {
    busy_tiny: try_everything on busy (80, 24);
    busy_small: try_everything on busy SMALL;
    busy_large: try_everything on busy LARGE;
    busy_too_small: try_everything on busy (20, 5);
    alone_tiny: try_everything on alone (80, 24);
    alone_small: try_everything on alone SMALL;
    alone_large: press_everything on alone LARGE;
    alone_too_small: try_everything on alone (20, 5);
    huge_tiny: try_everything on huge (80, 24);
    huge_small: try_everything on huge SMALL;
    huge_large: press_everything on huge LARGE;
    huge_too_small: try_everything on huge (20, 5);
}

#[test]
fn any_size() {
    let mut stage = huge(SMALL);
    let sizes = [
        (1, 1),
        (60, 16),
        (60, 90),
        (100, 20),
        (170, 16),
        (170, 40),
        (300, 90),
        (300, 16),
    ];
    for page in [
        "1",
        "1 d",
        "1 Down Enter",
        "2",
        "3",
        "4",
        "5",
        "6",
        "6 c",
        "7 ?",
    ] {
        stage.keys("Esc Esc Esc 1 Esc");
        stage.keys(page);
        for (width, height) in sizes {
            stage.resize(width, height);
        }
    }
}

#[test]
fn every_core_is_there() {
    let numbers = |screen: &str, from: &str| {
        let below = screen.split(from).nth(1).unwrap_or_default();
        below.matches('%').count()
    };
    assert!(numbers(&busy(LARGE).draw(), "32 CORES") >= 32);
    assert!(numbers(&busy(SMALL).draw(), "32 CORES") >= 32);
    assert!(numbers(&huge(LARGE).draw(), "128 CORES") >= 128);
    assert!(numbers(&huge(SMALL).draw(), "128 CORES") >= 128);
    let mut tiny = busy((80, 24));
    assert!(tiny.draw().contains("32 CORES") && tiny.draw().contains("/backup"));
    assert!(numbers(&tiny.keys("c"), "32 CORES") >= 32);
}

#[test]
fn groups_fold_from_any_row() {
    let mut stage = busy(LARGE);
    let count = |screen: &str| screen.matches("  rustc ").count();
    let open = count(&stage.keys("2"));
    // One of its processes is picked, and the whole group folds.
    stage.keys("Down Down");
    assert!(matches!(stage.app.rows.picked, Some(Key::Process(_))));
    let folded = count(&stage.keys("Space"));
    assert!(folded + 3 <= open, "{folded} of {open}");
    assert_eq!(count(&stage.keys("Right")), open);
    assert_eq!(count(&stage.click_on("▼ ")), folded);
    assert_eq!(count(&stage.click_on("► ")), open);
    assert!(stage.keys("a").contains("unfold all"));
    assert!(!stage.click_on("unfold all").contains("unfold all"));
}

#[test]
fn drives_and_adapters_are_switched() {
    let mut stage = busy(LARGE);
    assert!(stage.draw().contains("◄ all drives ►"));
    assert!(stage.keys("d").contains("◄ / ►"));
    assert!(stage.click_on("►").contains("◄ /backup ►"));
    assert!(stage.click_on("all 12 drives").contains("◄ all drives ►"));
    assert!(stage.click_on("/data/2").contains("◄ /data/2 ►"));
    assert!(stage.keys("n").contains("◄ enp5s0 ►"));
    assert!(!stage.draw().contains("docker0"));
    assert!(stage.click_on("show them").contains("docker0"));
    // The same one is seen in the past.
    assert!(stage.keys("6").contains("◄ /data/2 ►"));
}

#[test]
fn a_month_of_the_past() {
    let mut stage = busy(LARGE);
    assert!(stage.keys("6").contains("to now"));
    let screen = stage.keys("c [ m");
    assert!(screen.contains("◄ December 2025 ►"), "{screen}");
    // The same with the mouse, and the calendar stays there to compare.
    stage.keys("c");
    let screen = stage.click_on("November");
    assert!(screen.contains("◄ November 2025 ►"), "{screen}");
    assert!(screen.contains("CALENDAR") && screen.contains("WHAT RAN"));
    assert!(stage.click_on("0 to now").contains(" to now ►"));
}

#[test]
fn a_process_ends() {
    let mut stage = busy(LARGE);
    let screen = stage.keys("2 / f o o t Enter Down x");
    assert!(screen.contains("End foot, process 5114?"), "{screen}");
    // Enter is no answer.
    assert!(stage.keys("Enter").contains("End foot"));
    assert!(
        stage
            .click_on("y end it")
            .contains("foot was asked to end.")
    );
    let screen = stage.keys("Esc Esc 1 2");
    assert!(!screen.contains(" 5114 "), "{screen}");
}

#[test]
fn a_refusal_says_why() {
    let mut stage = busy(SMALL);
    stage.keys("2 l / s s h d Enter x");
    let screen = stage.keys("y");
    assert!(screen.contains("sshd still runs."), "{screen}");
    assert!(screen.contains("Operation not permitted."), "{screen}");
    let screen = stage.keys("Esc 3 / n g i n x Enter r y");
    assert!(screen.contains("nginx was not restarted."), "{screen}");
    assert!(screen.contains("authentication"), "{screen}");
    let screen = stage.keys("Esc 3 / j e l l y f i n Enter r y");
    assert!(screen.contains("jellyfin runs again."), "{screen}");
}

#[test]
fn a_rule_is_turned_on_and_off() {
    let mut stage = busy(SMALL);
    assert!(stage.keys("7").contains("8 rules watch"));
    assert!(stage.click_on("off").contains("9 rules watch"));
    assert!(stage.keys("Space").contains("8 rules watch"));
}

#[test]
fn an_alert_leads_to_its_time() {
    let mut stage = busy(SMALL);
    let screen = stage.keys("7 Down Enter");
    assert!(
        screen.contains("ALL RECORDS") && screen.contains("cursor"),
        "{screen}"
    );
}

#[test]
fn it_works_without_the_agent() {
    let mut stage = alone(SMALL);
    assert!(stage.draw().contains("No agent"));
    assert!(stage.draw().contains("needs agent"));
    for page in ["6", "7"] {
        assert!(stage.keys(page).contains("pocketop install"));
    }
    assert!(stage.keys("6").contains("WHAT HAPPENED"));
    // Then somebody installs it.
    let extra = {
        let (requests, messages) = demo::connect(computer(Kind::Quiet)).expect("no pipe");
        let (machine, _) = Machine::connect(requests, messages, MOMENT).expect("no reading");
        machine.extra
    };
    stage.app.news(News::Extra(Box::new(extra)));
    let screen = stage.settle();
    assert!(
        screen.contains("ALL RECORDS") && !screen.contains("pocketop install"),
        "{screen}"
    );
}

#[test]
fn the_end() {
    let mut stage = busy(SMALL);
    stage.app.news(News::Ended);
    let screen = stage.settle();
    assert!(screen.contains("Pocketop has ended") && screen.contains("rustc"));
    let flow = |stage: &mut Stage<App>, code, modifiers| {
        let key = KeyEvent::new(code, modifiers);
        stage.app.event(Input::Key(key))
    };
    let c = KeyCode::Char('c');
    assert_eq!(flow(&mut stage, c, KeyModifiers::NONE), kit::Flow::Draw);
    assert_eq!(flow(&mut stage, c, KeyModifiers::CONTROL), kit::Flow::Quit);
    stage.keys("q");
    assert!(stage.has_quit);
}

#[test]
fn what_cannot_be_read_is_not_shown_as_empty() {
    let mut machine = computer(Kind::Busy);
    machine.broken = ["alertRules", "events", "usage"].map(Into::into).to_vec();
    let mut stage = Stage::new(machine, (220, 74), App::new);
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
