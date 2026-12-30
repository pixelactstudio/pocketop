//! Everything that can be done, and the keys for it. Keys, the footer, the help and the command
//! palette all come from this one list.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::Action;
use crate::app::Screen::{self, *};

pub type Key = (KeyCode, KeyModifiers);

pub struct Command {
    /// The first one is shown first.
    pub keys: &'static [Key],
    /// The word in the footer. Nothing leaves it out there.
    pub hint: Option<&'static str>,
    pub about: &'static str,
    pub action: Action,
    /// Where it works. Empty for everywhere.
    pub on: &'static [Screen],
}

const fn key(code: KeyCode) -> Key {
    (code, KeyModifiers::NONE)
}

const fn char(char: char) -> Key {
    key(KeyCode::Char(char))
}

const fn command(
    keys: &'static [Key],
    hint: &'static str,
    about: &'static str,
    action: Action,
    on: &'static [Screen],
) -> Command {
    Command {
        keys,
        hint: if hint.is_empty() { None } else { Some(hint) },
        about,
        action,
        on,
    }
}

/// The screens that show what happens now.
const LIVE: &[Screen] = &[Overview, Processes, Services, Containers, Ports, Details];
const TABLES: &[Screen] = &[
    Overview, Processes, Services, Containers, Ports, History, Alerts, Rules, Receivers, Logs,
];
/// Where the arrows to the side are free.
const LISTS: &[Screen] = &[
    Overview, Processes, Services, Containers, Ports, Alerts, Rules, Receivers, Logs,
];
/// The lists that change only every few seconds.
const PACED: &[Screen] = &[Overview, Processes];
const MOVING: &[Screen] = &[
    Overview, Processes, Services, Containers, Ports, History, Alerts, Rules, Receivers, Logs,
    Details,
];

// One line each, so the list can be read as a table.
#[rustfmt::skip]
pub const COMMANDS: &[Command] = &[
    // What the current screen is about, most important first.
    command(&[key(KeyCode::Left)], "Time", "Move the cursor to the past", Action::Step(-1), &[History]),
    command(&[key(KeyCode::Right)], "", "Move the cursor towards now", Action::Step(1), &[History]),
    command(&[char('+'), char('=')], "Zoom", "Zoom in at the cursor", Action::Zoom(1), &[History]),
    command(&[char('-')], "", "Zoom out", Action::Zoom(-1), &[History]),
    command(&[char('['), (KeyCode::Left, KeyModifiers::SHIFT)], "", "Pan to the past", Action::Pan(-3), &[History]),
    command(&[char(']'), (KeyCode::Right, KeyModifiers::SHIFT)], "", "Pan towards now", Action::Pan(3), &[History]),
    command(&[char('p')], "Peak", "Go to the highest peak of the chart", Action::Peak, &[History]),
    command(&[char('v')], "View", "Switch between the moment, totals and events", Action::NextPane, &[History]),
    command(&[char('m')], "Chart", "Look at the next chart", Action::NextChart, &[History]),
    command(&[char('n')], "", "Go back to now", Action::Now, &[History]),
    command(&[char('g')], "", "Total by app, user, service, container or address", Action::NextGroup, &[History]),
    command(&[char('a')], "", "Addresses that the selected app talked to", Action::Addresses, &[History]),

    command(&[char('v')], "View", "Switch between programs, processes and tree", Action::NextPane, &[Overview]),
    command(&[key(KeyCode::Enter), char(' ')], "Open", "Show the processes of the program, or look closely at one", Action::Open, &[Overview]),
    command(&[key(KeyCode::Enter)], "Details", "Look closely at the process", Action::Open, &[Processes, Ports]),
    command(&[key(KeyCode::Enter)], "Logs", "Read the logs of the service", Action::Open, &[Services]),
    command(&[key(KeyCode::Enter)], "Processes", "Show the processes in the container", Action::Open, &[Containers]),
    command(&[key(KeyCode::Enter)], "Go to", "Details of the process, or go to the event", Action::Open, &[History]),
    command(&[key(KeyCode::Enter)], "What ran", "Show what ran when it happened", Action::Open, &[Alerts]),
    command(&[key(KeyCode::Enter)], "Open", "Look at the rule and change it", Action::Open, &[Rules]),
    command(&[key(KeyCode::Enter)], "Replace", "Replace the settings of the receiver", Action::Open, &[Receivers]),
    command(&[char('a')], "New", "Make a rule", Action::NewRule, &[Rules]),
    command(&[char('a')], "Add", "Add a receiver", Action::NewReceiver, &[Receivers]),
    command(&[char(' ')], "On/off", "Switch the rule on or off", Action::Switch, &[Rules]),
    command(&[char('t')], "Test", "Send a test message", Action::Test, &[Receivers]),
    command(&[char('x'), key(KeyCode::Delete)], "Remove", "Remove the rule, or bring the original back", Action::Remove, &[Rules]),
    command(&[char('x'), key(KeyCode::Delete)], "Remove", "Remove the receiver", Action::Remove, &[Receivers]),
    command(&[char('/')], "Filter", "Filter the list", Action::Filter, TABLES),
    command(&[char('x'), key(KeyCode::Delete)], "End", "End the process", Action::End, &[Processes, Details]),
    // Without a hint, so that there is room for how long the computer has been running.
    command(&[char('x'), key(KeyCode::Delete)], "", "End the process", Action::End, &[Overview]),
    // Windows has no nice values.
    #[cfg(unix)]
    command(&[char('n')], "", "Change the priority (nice value) of the process", Action::Priority, &[Overview, Processes, Details]),
    command(&[char('R')], "Restart", "Restart the service", Action::Restart, &[Services]),
    command(&[char('t')], "Tree", "Show processes below their parents", Action::ToggleTree, &[Processes]),
    command(&[char('t')], "", "Show processes below their parents", Action::ToggleTree, &[Overview, History]),
    command(&[char('p')], "Processes", "Show the processes of the service", Action::ItsProcesses, &[Services]),
    command(&[char('l')], "", "Read the logs of its service", Action::ItsLogs, &[Overview, Processes, Details]),
    command(&[char('f')], "Follow", "Keep showing the newest lines", Action::Follow, &[Logs]),
    command(&[char('s')], "Level", "Only warnings, only critical, or all lines", Action::NextSeverity, &[Logs]),
    command(&[char('a')], "All", "Read the logs of all services", Action::AllLogs, &[Logs]),

    command(&[char('v')], "View", "Switch between firing, history, rules and receivers", Action::NextPane, &[Alerts, Rules, Receivers]),
    command(&[char('a')], "", "Make a rule", Action::NewRule, &[Alerts]),
    command(&[char('m')], "", "Add a receiver, to get messages", Action::NewReceiver, &[Alerts, Rules]),
    command(&[char('+'), char('=')], "", "Change the list of processes less often, for more time to read it", Action::ChangePace(1), PACED),
    command(&[char('-')], "", "Change the list of processes more often", Action::ChangePace(-1), PACED),
    command(&[char('z')], "Pause", "Pause or continue the display", Action::Pause, LIVE),
    command(&[char('h')], "History", "Go back in time", Action::Show(History), &[Overview, Processes]),
    command(&[char('h')], "History", "Look for it in the past", Action::ItsHistory, &[Details]),

    command(&[key(KeyCode::Up), char('k')], "", "Up", Action::Move(-1), MOVING),
    command(&[key(KeyCode::Down), char('j')], "", "Down", Action::Move(1), MOVING),
    command(&[key(KeyCode::PageUp)], "", "One page up", Action::Page(-1), MOVING),
    command(&[key(KeyCode::PageDown)], "", "One page down", Action::Page(1), MOVING),
    command(&[key(KeyCode::Home)], "", "To the top", Action::Move(isize::MIN + 1), MOVING),
    command(&[key(KeyCode::End)], "", "To the bottom", Action::Move(isize::MAX), MOVING),
    command(&[key(KeyCode::Left)], "", "Sort by the column to the left", Action::NextSort(-1), LISTS),
    command(&[key(KeyCode::Right)], "", "Sort by the column to the right", Action::NextSort(1), LISTS),
    command(&[char('<')], "", "Sort by the column to the left", Action::NextSort(-1), &[History]),
    command(&[char('>')], "", "Sort by the column to the right", Action::NextSort(1), &[History]),
    command(&[char('r')], "", "Reverse the order", Action::Reverse, TABLES),
    command(&[char('c')], "", "Choose columns", Action::Columns, TABLES),
    command(&[key(KeyCode::Esc)], "Back", "Back to the list", Action::Clear, &[Details]),
    command(&[key(KeyCode::Esc)], "", "Clear the filter, then the selection", Action::Clear, TABLES),

    command(&[char(':'), (KeyCode::Char('p'), KeyModifiers::CONTROL)], "Commands", "Search commands, processes, views and themes", Action::Palette, &[]),
    command(&[char('?')], "Help", "All keys", Action::Help, &[]),
    command(&[char('w')], "", "Save this view under a name", Action::SaveView, &[]),
    command(&[], "", "About the agent", Action::About, &[]),
    command(&[], "", "Usage data and crash reports", Action::UsageData, &[]),
    command(&[char('q'), (KeyCode::Char('c'), KeyModifiers::CONTROL)], "Quit", "Quit", Action::Quit, &[]),
    command(&[char('1')], "", "Overview", Action::Show(Overview), &[]),
    command(&[char('2')], "", "Processes", Action::Show(Processes), &[]),
    command(&[char('3')], "", "Services", Action::Show(Services), &[]),
    command(&[char('4')], "", "Containers", Action::Show(Containers), &[]),
    command(&[char('5')], "", "Ports", Action::Show(Ports), &[]),
    command(&[char('6')], "", "History", Action::Show(History), &[]),
    command(&[char('7')], "", "Alerts", Action::Show(Alerts), &[]),
    command(&[char('8')], "", "Logs", Action::Show(Logs), &[]),
    command(&[key(KeyCode::Tab)], "", "Next tab", Action::NextTab(1), &[]),
    command(&[key(KeyCode::BackTab)], "", "Previous tab", Action::NextTab(-1), &[]),
];

impl Command {
    pub fn works_on(&self, screen: Screen) -> bool {
        self.on.is_empty() || self.on.contains(&screen)
    }

    /// Such as `x, Del`.
    pub fn key_names(&self) -> String {
        let names: Vec<String> = self.keys.iter().map(|key| key_name(*key)).collect();
        names.join(", ")
    }
}

/// What a key does on a screen.
pub fn find(event: KeyEvent, screen: Screen) -> Option<Action> {
    let pressed = (event.code, relevant(event));
    COMMANDS
        .iter()
        .find(|command| command.works_on(screen) && command.keys.contains(&pressed))
        .map(|command| command.action)
}

fn relevant(event: KeyEvent) -> KeyModifiers {
    let modifiers = event.modifiers;
    match event.code {
        // Shift is already part of the character. AltGr arrives as Ctrl and Alt on Windows.
        KeyCode::Char(_) | KeyCode::BackTab if !is_control(event) => KeyModifiers::NONE,
        KeyCode::Char(_) => KeyModifiers::CONTROL,
        _ => modifiers & (KeyModifiers::SHIFT | KeyModifiers::CONTROL | KeyModifiers::ALT),
    }
}

pub fn is_control(event: KeyEvent) -> bool {
    event.modifiers.contains(KeyModifiers::CONTROL) && !event.modifiers.contains(KeyModifiers::ALT)
}

pub fn key_name((code, modifiers): Key) -> String {
    let name = match code {
        KeyCode::Char(char) if modifiers.contains(KeyModifiers::CONTROL) => {
            char.to_uppercase().to_string()
        }
        KeyCode::Char(' ') => "Space".into(),
        KeyCode::Char(char) => char.to_string(),
        KeyCode::Left => "←".into(),
        KeyCode::Right => "→".into(),
        KeyCode::Up => "↑".into(),
        KeyCode::Down => "↓".into(),
        KeyCode::PageUp => "PgUp".into(),
        KeyCode::PageDown => "PgDn".into(),
        KeyCode::Delete => "Del".into(),
        KeyCode::BackTab => "Shift-Tab".into(),
        other => other.to_string(),
    };
    if modifiers.contains(KeyModifiers::CONTROL) {
        format!("Ctrl-{name}")
    } else if modifiers.contains(KeyModifiers::SHIFT) {
        format!("Shift-{name}")
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_means_two_things_on_one_screen() {
        for screen in Screen::TABS.into_iter().chain([Details, Rules, Receivers]) {
            let mut seen = Vec::new();
            for command in COMMANDS.iter().filter(|command| command.works_on(screen)) {
                for key in command.keys {
                    assert!(!seen.contains(key), "{} on {screen:?}", key_name(*key));
                    seen.push(*key);
                }
            }
        }
    }

    #[test]
    fn modifiers_count_only_where_they_mean_something() {
        let on = |code, modifiers| find(KeyEvent::new(code, modifiers), History);
        let (none, shift) = (KeyModifiers::NONE, KeyModifiers::SHIFT);
        assert_eq!(on(KeyCode::Left, none), Some(Action::Step(-1)));
        assert_eq!(on(KeyCode::Left, shift), Some(Action::Pan(-3)));
        assert_eq!(on(KeyCode::Char('?'), shift), Some(Action::Help));
        assert_eq!(on(KeyCode::BackTab, shift), Some(Action::NextTab(-1)));
        let alt_gr = KeyModifiers::CONTROL | KeyModifiers::ALT;
        assert_eq!(on(KeyCode::Char('['), alt_gr), Some(Action::Pan(-3)));
        assert_eq!(on(KeyCode::Char('q'), KeyModifiers::CONTROL), None);
    }
}
