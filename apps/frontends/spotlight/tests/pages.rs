//! Every page on three invented computers and in four sizes, and that keys and the mouse do what they
//! say.

use demo::{Kind, MOMENT, Machine, Stage};
use kit::{App as _, Input, News, Source};
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use spotlight::App;

fn stage(machine: Machine, size: (u16, u16)) -> Stage<App> {
    Stage::new(machine, size, App::new)
}

fn busy(size: (u16, u16)) -> Stage<App> {
    stage(Machine::new(Kind::Busy, MOMENT), size)
}

fn without_agent() -> Machine {
    let mut machine = Machine::new(Kind::Quiet, MOMENT);
    machine.agent = false;
    machine
}

/// What stands on the stage, without the list, of a window with 113 columns.
fn shown(text: &str) -> String {
    let lines = text
        .lines()
        .map(|line| line.chars().skip(27).collect::<String>());
    lines.collect::<Vec<_>>().join("\n")
}

fn rows_with(text: &str, name: &str) -> usize {
    text.lines().filter(|line| line.contains(name)).count()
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
        ("1", "CORE"),
        ("2", "GROUPS"),
        ("3", "RUNNING"),
        ("4", "RUNNING"),
        ("5", "PORTS"),
        ("6", "5m"),
        ("7", "Alert"),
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
                        stage.keys("Enter Down Down Space a z s Left Right h / o Enter Esc Esc");
                        // Everything that is waited for takes a while, so this is one row of keys.
                        let more = "Enter Down Enter Left Down Enter x n r n Esc Esc Esc ? Esc";
                        stage.keys(&format!("{page} {more} {page}"));
                        use_the_mouse(&mut stage, size);
                        stage.keys("Esc Esc");
                    }
                    // All parts of the computer, each with its cursor.
                    stage.keys("1 c c d d n n v v Tab Left Left Enter Down Enter Esc Esc Esc");
                    stage.keys("Tab Left Enter Tab Left Enter Esc Tab Left Enter Esc Tab Esc");
                    stage.keys("6 c Up Up Space Left PageUp Enter e E o p + + - [ ] a 0 D N S");
                    stage.keys("2 t Enter Down Space l End Home PageDown PageUp Enter 2 g Esc c c");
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
    every_page(without_agent);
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
    assert!(
        text.contains("128 CORES") && text.contains(" 128 "),
        "{text}"
    );
    // A small window has the busiest ones, and one key away all of them.
    let text = stage.resize(80, 24);
    assert!(text.contains("busiest, c shows all"), "{text}");
    let text = stage.keys("c");
    let row = |number: &str| text.lines().any(|line| line.contains(number));
    assert!(row(" 1 ") && row(" 64 ") && row(" 128 "), "{text}");
    let text = busy((80, 24)).draw();
    assert!(text.contains("32 CORES  how busy each one is"), "{text}");
}

#[test]
fn the_list_leads_to_every_part() {
    let mut stage = busy((113, 50));
    for word in [
        "ALL 32G",
        "12 DRIVES",
        "2 ADAPTERS",
        "RTX A6000 1",
        "limit 95°C",
        "GROUPS",
    ] {
        let text = stage.keys("Down");
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    // With something picked, the arrows move in the page.
    assert!(stage.keys("Enter Down").contains("GROUPS"));
    assert!(stage.keys("Esc Down").contains("RUNNING"));
    assert!(stage.click_on("Graphics").contains("RTX A6000 1"));
}

#[test]
fn a_group_folds_from_any_of_its_rows() {
    let mut stage = busy((113, 50));
    let open = shown(&stage.keys("2"));
    // The rows of its processes stand a step farther right.
    assert_eq!(rows_with(&open, "▍   rustc  "), 4, "{open}");
    // The second row is a process of the first group.
    let folded = shown(&stage.keys("Enter Down Space"));
    assert_eq!(rows_with(&folded, "▍   rustc  "), 0, "{folded}");
    assert!(folded.contains("▸ rustc"));
    assert!(stage.keys("Space").contains("▾ rustc"));
    assert!(!stage.keys("a").contains("▾ rustc"));
    assert!(stage.click_on("▸ rustc").contains("▾ rustc"));
}

#[test]
fn one_chooses_a_drive_and_an_adapter() {
    let mut stage = busy((113, 50));
    // The first press leads to the drives.
    assert!(stage.keys("d").contains("d ‹ all 12 drives ›"));
    assert!(stage.keys("d").contains("d ‹ / ›"));
    assert!(stage.click_on("› ").contains("d ‹ /backup ›"));
    assert!(stage.keys("D D").contains("d ‹ all 12 drives ›"));
    assert!(stage.click_on("/media").contains("d ‹ /media ›"));
    assert!(stage.keys("n n").contains("n ‹ enp5s0 ›"));
    // The virtual ones are only one key away.
    let text = stage.keys("v");
    assert!(text.contains("docker0"), "{text}");
}

#[test]
fn the_cursor_reads_the_graphs_at_another_time() {
    let mut stage = busy((220, 74));
    let text = stage.keys("Left Left Left");
    assert!(text.contains("as it was at"), "{text}");
    let text = stage.keys("h");
    assert!(text.contains("ALL RECORDS"), "{text}");
    assert!(text.contains("CPU at "), "{text}");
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
    assert!(text.contains("CPU at "), "{text}");
    assert!(stage.keys("0").contains("CPU on average"));
}

#[test]
fn a_program_that_is_gone_keeps_its_name_in_history() {
    let text = busy((220, 74)).keys("6");
    // Over its peak and in the list.
    assert!(text.matches("backup ").count() >= 2, "{text}");
    assert!(text.contains("service, end"), "{text}");
}

#[test]
fn a_part_of_history_becomes_the_large_one() {
    let mut stage = busy((113, 50));
    stage.keys("6");
    let text = stage.click_on("Memory 2");
    assert!(text.contains("Memory on average"), "{text}");
}

#[test]
fn a_search_shows_only_what_it_finds() {
    let mut stage = busy((113, 50));
    let text = shown(&stage.keys("2 / f i r e Enter"));
    assert!(
        text.contains("firefox") && !text.contains("jellyfin"),
        "{text}"
    );
    let text = shown(&stage.keys("3 / j e l l y Enter"));
    let is_own = text.contains("jellyfin st") && !text.contains("backup started");
    assert!(is_own, "{text}");
}

#[test]
fn an_ended_process_is_gone() {
    let mut stage = busy((113, 50));
    let is_number = |text: &str, number: &str| {
        text.lines()
            .any(|line| line.contains("2 Processes") && line.contains(number))
    };
    stage.keys("2 / r u s t - a Enter");
    let text = stage.keys("Enter x");
    assert!(is_number(&text, " 44"), "{text}");
    assert!(text.contains("End rust-analyzer"), "{text}");
    let text = stage.click_on("y end it");
    assert!(text.contains("rust-analyzer was asked to end."), "{text}");
    assert!(is_number(&text, " 43"), "{text}");
}

#[test]
fn a_refused_end_says_why() {
    let mut stage = busy((113, 50));
    let text = stage.keys("2 l / s s h d Enter Enter x y");
    assert!(text.contains("Operation not permitted."), "{text}");
    assert!(!stage.keys("Enter").contains("Operation not permitted."));
}

#[test]
fn a_service_restarts_or_says_why_not() {
    let mut stage = busy((113, 50));
    let text = stage.keys("3 / j e l l y Enter Enter r y");
    assert!(text.contains("jellyfin runs again."), "{text}");
    let text = stage.keys("3 / n g i n x Enter Enter r y");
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
    let text = stage.keys("2 / r u s t - a Enter Enter Enter");
    for word in ["command", "started by", "works in", "esc back"] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    assert!(stage.keys("Esc").contains("GROUPS"));
}

#[test]
fn without_an_agent_it_says_what_nobody_knows() {
    let mut stage = stage(without_agent(), (220, 74));
    let text = stage.keys("n");
    assert!(text.contains("Only the agent knows for whom."), "{text}");
    let text = stage.keys("2 Enter Enter");
    assert!(text.contains("network use only with the agent"), "{text}");
    assert!(stage.keys("3").contains("no agent, no alerts"));
}

#[test]
fn the_agent_comes_and_goes() {
    let mut stage = busy((113, 50));
    let source = |agent: bool, problem: Option<&str>| {
        let problem = problem.map(str::to_owned);
        News::Source(Source { agent, problem })
    };
    stage.app.news(source(false, Some("It is too old.")));
    assert!(stage.draw().contains("the agent fails"));
    for page in ["6", "7"] {
        let text = stage.keys(page);
        assert!(text.contains("pocketop install"), "{text}");
        assert!(text.contains("It is too old."), "{text}");
    }
    stage.app.news(source(true, None));
    assert!(stage.keys("6").contains("CPU on average"));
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
