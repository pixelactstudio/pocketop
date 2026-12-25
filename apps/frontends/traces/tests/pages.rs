//! Every page on three invented computers and in four sizes, and that keys and the mouse do what they
//! say.

use demo::{Kind, MOMENT, Machine, Stage};
use kit::{App as _, Input, News, Source};
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use traces::App;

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
                        // Everything that is waited for takes a while, so this is one row of keys.
                        let more = "Down Enter Left Down Enter x n r n Esc Esc Esc ? Esc";
                        stage.keys(&format!("{page} {more} {page}"));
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
    assert!(stage.draw().contains("128 CORES each one"));
    // A small window has the busiest ones, and one key away all of them.
    let text = stage.resize(80, 24);
    assert!(text.contains("the busiest, enter shows all"), "{text}");
    let text = stage.keys("Down Down Enter");
    let row = |number: &str| text.lines().any(|line| line.contains(number));
    assert!(text.contains("128 CORES how busy each one is"), "{text}");
    assert!(row(" 1 ") && row(" 64 ") && row(" 128 "), "{text}");
    let text = busy((80, 24)).draw();
    assert!(
        text.contains("32 CORES how busy each one is, in %"),
        "{text}"
    );
}

fn rows_with(text: &str, name: &str) -> usize {
    text.lines().filter(|line| line.contains(name)).count()
}

#[test]
fn a_part_gets_the_whole_page() {
    let mut stage = busy((113, 50));
    let text = stage.keys("Down Down Down Down Enter");
    assert!(text.contains("each drive by itself"), "{text}");
    assert!(!text.contains("NETWORK"), "{text}");
    assert!(stage.keys("Esc").contains("NETWORK"));
}

#[test]
fn a_group_folds_from_any_of_its_rows() {
    let mut stage = busy((113, 50));
    // The rows of its processes stand a step farther right.
    let open = stage.keys("2");
    assert_eq!(rows_with(&open, "     rustc  "), 4, "{open}");
    // The second row is a process of the first group.
    let folded = stage.keys("Down Down Space");
    assert_eq!(rows_with(&folded, "     rustc  "), 0, "{folded}");
    assert!(folded.contains("▶ rustc"));
    assert!(stage.keys("Space").contains("▼ rustc"));
    assert!(!stage.keys("a").contains("▼ rustc"));
    assert!(stage.click_on("▶ rustc").contains("▼ rustc"));
}

#[test]
fn one_chooses_a_drive_and_an_adapter() {
    let mut stage = busy((113, 50));
    assert!(stage.draw().contains("d ‹ all 12 drives ›"));
    assert!(stage.keys("d").contains("d ‹ / ›"));
    assert!(stage.click_on("› ").contains("d ‹ /backup ›"));
    assert!(stage.keys("D D").contains("d ‹ all 12 drives ›"));
    assert!(stage.click_on("/media").contains("d ‹ /media ›"));
    assert!(stage.keys("n").contains("n ‹ enp5s0 ›"));
    // The virtual ones are only one key away.
    let text = stage.keys("v");
    assert!(text.contains("docker0"), "{text}");
}

#[test]
fn the_cursor_reads_the_graphs_at_another_time() {
    let mut stage = busy((113, 50));
    let text = stage.keys("Left Left Left");
    assert!(text.contains("as it was at"), "{text}");
    let text = stage.click_on("h show in History");
    assert!(text.contains("ALL RECORDS"), "{text}");
    assert!(text.contains("the cursor is at"), "{text}");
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
    assert!(text.contains("the cursor is at"), "{text}");
    assert!(!stage.keys("0").contains("the cursor is at"));
}

#[test]
fn a_program_that_is_gone_keeps_its_name_in_history() {
    let text = busy((220, 74)).keys("6");
    // Over its peak, at the end of its line, and in the list.
    assert!(text.matches(" backup ").count() >= 3, "{text}");
    assert!(text.contains("does not run now"), "{text}");
}

#[test]
fn a_search_shows_only_what_it_finds() {
    let mut stage = busy((113, 50));
    let text = stage.keys("2 / f i r e Enter");
    // Neither in the list nor as a line over it. The first row says who keeps the machine busy.
    let page = text.split_once('\n').map_or("", |parts| parts.1);
    assert!(
        page.contains("firefox") && !page.contains("jellyfin"),
        "{text}"
    );
    let text = stage.keys("3 / j e l l y Enter");
    assert!(
        text.contains("jellyfin st") && !text.contains("backup started"),
        "{text}"
    );
}

#[test]
fn an_ended_process_is_gone() {
    let mut stage = busy((113, 50));
    stage.keys("2 / r u s t - a Enter");
    let text = stage.keys("Down x");
    assert!(text.contains("44 processes"), "{text}");
    assert!(text.contains("End rust-analyzer"), "{text}");
    let text = stage.click_on("y end it");
    assert!(text.contains("rust-analyzer was asked to end."), "{text}");
    // Its lines stay for as long as they are in the last minutes.
    let is_gone = text.contains("43 processes") && text.contains("ended");
    assert!(is_gone, "{text}");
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
    for word in ["command", "started by", "works in", "esc back"] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    assert!(stage.keys("Esc").contains("GROUPS"));
}

#[test]
fn without_an_agent_it_says_what_nobody_knows() {
    let mut machine = Machine::new(Kind::Quiet, MOMENT);
    machine.agent = false;
    let mut stage = stage(machine, (113, 50));
    let text = stage.draw();
    assert!(text.contains("only the agent knows who uses it"), "{text}");
    let text = stage.keys("2 Down Enter");
    assert!(text.contains("Only the agent knows how much"), "{text}");
}

#[test]
fn the_agent_comes_and_goes() {
    let mut stage = busy((113, 50));
    let source = |agent: bool, problem: Option<&str>| {
        let problem = problem.map(str::to_owned);
        News::Source(Source { agent, problem })
    };
    stage.app.news(source(false, Some("It is too old.")));
    assert!(stage.draw().contains("It is too old."));
    for page in ["6", "7"] {
        let text = stage.keys(page);
        assert!(text.contains("pocketop install"), "{text}");
        assert!(text.contains("It is too old."), "{text}");
    }
    stage.app.news(source(true, None));
    assert!(stage.keys("6").contains("ALL RECORDS"));
    stage.app.news(News::Ended);
    assert!(stage.draw().contains("Pocketop has ended."));
}

/// A wild order of keys and window sizes, always the same one for the same start.
fn press_wildly(kind: Kind, start: u32) {
    const KEYS: &str = "1 2 3 4 5 6 7 a c d D e E g h j k l m n N o p r s S t v x y + - [ ] 0 < > / \
                        ? Up Down Left Right Enter Esc Tab Space Backspace PageUp PageDown Home End";
    let keys: Vec<&str> = KEYS.split_whitespace().collect();
    let mut stage = stage(Machine::new(kind, MOMENT), (113, 50));
    let mut number = start;
    let mut next = |most: usize| {
        number = number.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (number >> 16) as usize % most
    };
    for _ in 0..30 {
        let some: Vec<&str> = (0..8).map(|_| keys[next(keys.len())]).collect();
        stage.keys(&some.join(" "));
        stage.resize(18 + next(190) as u16, 4 + next(70) as u16);
    }
    assert!(!stage.has_quit);
}

#[test]
fn no_order_of_keys_is_too_much() {
    press_wildly(Kind::Quiet, 7);
}

#[test]
fn no_order_of_keys_is_too_much_for_a_busy_computer() {
    press_wildly(Kind::Busy, 11);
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
