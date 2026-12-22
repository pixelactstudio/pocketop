//! The command palette: one list of everything that can be done or found.

use crate::app::Action;
use crate::fuzzy::Fuzzy;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// What kind of thing it is, such as `Theme`.
    pub kind: &'static str,
    pub text: String,
    /// The keys that do the same.
    pub keys: String,
    pub action: Action,
}

pub struct Palette {
    pub typed: String,
    pub items: Vec<Item>,
    /// Positions of the matching items, best first.
    pub found: Vec<usize>,
    pub cursor: usize,
    pub offset: usize,
    /// Processes and services are part of the items.
    pub complete: bool,
}

impl Palette {
    pub fn new(typed: &str, items: Vec<Item>, complete: bool) -> Self {
        let mut palette = Self {
            typed: typed.to_owned(),
            items,
            found: Vec::new(),
            cursor: 0,
            offset: 0,
            complete,
        };
        palette.search();
        palette
    }

    pub fn typed(&mut self, change: impl FnOnce(&mut String)) {
        change(&mut self.typed);
        self.cursor = 0;
        self.offset = 0;
        self.search();
    }

    /// Other items, but the cursor stays on the same one.
    pub fn replace(&mut self, items: Vec<Item>) {
        let before = self.selected();
        self.items = items;
        self.search();
        let same = self.found.iter().position(|&index| {
            let item = &self.items[index];
            before.is_some_and(|action| item.action == action)
        });
        self.cursor = same.unwrap_or(0);
    }

    fn search(&mut self) {
        let mut fuzzy = Fuzzy::new(&self.typed);
        let mut found: Vec<(u32, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let score = fuzzy.score(&format!("{} {}", item.kind, item.text))?;
                Some((score, index))
            })
            .collect();
        // Stable, so equal ones stay in the order of the list.
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        self.found = found.into_iter().map(|(_, index)| index).collect();
    }

    pub fn move_by(&mut self, by: isize) {
        let last = self.found.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    pub fn selected(&self) -> Option<Action> {
        let index = *self.found.get(self.cursor)?;
        Some(self.items[index].action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &'static str, text: &str, action: Action) -> Item {
        Item {
            kind,
            text: text.into(),
            keys: String::new(),
            action,
        }
    }

    #[test]
    fn finds_by_kind_and_text_and_keeps_the_selection() {
        let items = vec![
            item("Command", "Quit", Action::Quit),
            item("Command", "Filter the list", Action::Filter),
            item("Theme", "light", Action::Theme(1)),
        ];
        let mut palette = Palette::new("", items.clone(), false);
        assert_eq!(palette.found, [0, 1, 2], "everything, in order");
        palette.typed(|typed| typed.push_str("thlig"));
        assert_eq!(palette.selected(), Some(Action::Theme(1)));
        palette.typed(String::clear);
        palette.move_by(1);

        let mut more = items;
        more.insert(0, item("Process", "file-roller 77", Action::Help));
        palette.replace(more);
        assert_eq!(palette.selected(), Some(Action::Filter));
        palette.typed(|typed| typed.push_str("zzz"));
        assert_eq!(palette.selected(), None);
    }
}
