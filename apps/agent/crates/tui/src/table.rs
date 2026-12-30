//! The state behind every table: sorting, filter, selection and scrolling. What a table shows is
//! up to the type of its rows, see `Entry`.

use std::cmp::Ordering;
use std::collections::{HashSet, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

use pocketop_core::{ServiceState, Severity};
use ratatui::layout::Constraint;

use crate::fuzzy::Fuzzy;

pub struct Column {
    pub name: &'static str,
    pub width: Constraint,
    /// Numbers are aligned to the right.
    pub number: bool,
    /// Largest first when it becomes the sorted column.
    pub descending: bool,
    /// Left out by default when the table is narrower than this.
    pub from: u16,
}

impl Column {
    pub const fn number(name: &'static str, width: u16) -> Self {
        Self {
            name,
            width: Constraint::Length(width),
            number: true,
            descending: true,
            from: 0,
        }
    }

    pub const fn text(name: &'static str, width: Constraint) -> Self {
        Self {
            name,
            width,
            number: false,
            descending: false,
            from: 0,
        }
    }

    pub const fn ascending(mut self) -> Self {
        self.descending = false;
        self
    }

    pub const fn descending(mut self) -> Self {
        self.descending = true;
        self
    }

    pub const fn from(mut self, width: u16) -> Self {
        self.from = width;
        self
    }
}

/// What a cell holds. Decides how it is sorted and how it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    /// Unknown or not measured.
    Missing,
    Text(&'a str),
    /// Text that matters less.
    Aside(&'a str),
    /// A number that is only a name, such as a PID.
    Id(u64),
    Count(u64),
    /// Percent of one core.
    Cpu(f64),
    Bytes(u64),
    /// Bytes per second.
    Rate(f64),
    Seconds(u64),
    /// Unix milliseconds.
    Moment(i64),
    Severity(Severity),
    State(ServiceState),
    Running(bool),
    /// Switched on or off.
    On(bool),
    Flag(bool),
}

impl Value<'_> {
    fn order(self, other: Self) -> Ordering {
        match (self, other) {
            (Self::Text(a) | Self::Aside(a), Self::Text(b) | Self::Aside(b)) => {
                let lower = |text: &str| -> String { text.to_lowercase() };
                // Most texts differ in the first letters, so do not convert all of them.
                match (a.chars().next(), b.chars().next()) {
                    (Some(a), Some(b))
                        if a.is_ascii_alphanumeric()
                            && b.is_ascii_alphanumeric()
                            && !a.eq_ignore_ascii_case(&b) =>
                    {
                        a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase())
                    }
                    _ => lower(a).cmp(&lower(b)),
                }
            }
            _ => self.rank().total_cmp(&other.rank()),
        }
    }

    fn rank(self) -> f64 {
        match self {
            Self::Missing => f64::NEG_INFINITY,
            // Never compared with a number in practice: a column has one kind, or nothing.
            Self::Text(_) | Self::Aside(_) => 0.0,
            Self::Id(value) | Self::Count(value) | Self::Bytes(value) | Self::Seconds(value) => {
                value as f64
            }
            Self::Cpu(value) | Self::Rate(value) => value,
            Self::Moment(value) => value as f64,
            Self::Severity(value) => f64::from(value as u8),
            // What needs attention comes first.
            Self::State(state) => match state {
                ServiceState::Failed => 0.0,
                ServiceState::Changing => 1.0,
                ServiceState::Running => 2.0,
                ServiceState::Stopped => 3.0,
            },
            Self::Running(value) | Self::On(value) => f64::from(u8::from(!value)),
            Self::Flag(value) => f64::from(u8::from(value)),
        }
    }
}

/// Something that a table lists.
pub trait Entry: Sized {
    const COLUMNS: &'static [Column];

    /// The column that has the lines of a tree. Nothing for the last one.
    const BRANCHES: Option<&'static str> = None;

    /// The same after every update, so the selection stays on the same thing.
    fn key(&self) -> u64;
    /// `now` is in Unix milliseconds.
    fn value(&self, column: &str, now: i64) -> Value<'_>;
    /// What the filter looks at.
    fn text(&self) -> String;
    /// What the filter compares when nothing matches exactly. Long texts look like everything.
    fn short(&self) -> &str;

    /// Decides between rows that are equal in the sorted column. The order of the items is next.
    fn tie(&self, _other: &Self) -> Ordering {
        Ordering::Equal
    }
    /// For the filter by severity. Things without one always pass.
    fn severity(&self) -> Severity {
        Severity::Critical
    }
    /// Columns that have nothing to show for these items.
    fn is_unused(_column: &str, _items: &[Self]) -> bool {
        false
    }
    /// Positions with the lines drawn before them. Only for items that have parents.
    fn tree(_items: &[Self], _order: &[usize], _matching: HashSet<usize>) -> Vec<(usize, String)> {
        Vec::new()
    }
}

pub fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Position in the list of items.
    pub index: usize,
    pub key: u64,
    /// Tree lines drawn before the last column.
    pub branch: String,
}

/// The words that must all be in a text, and those that must not be.
type Side<'a> = (Vec<&'a str>, Vec<&'a str>);

/// What a filter asks for: any of the sides that `|` separates. A `!` before a word means "not".
/// A side or a `!` that is still being typed asks for nothing, so the list does not empty.
fn sides(filter: &str) -> Vec<Side<'_>> {
    fn side(text: &str) -> Option<Side<'_>> {
        let (mut wanted, mut unwanted) = (Vec::new(), Vec::new());
        for word in text.split_whitespace() {
            match word.strip_prefix('!') {
                Some("") => {}
                Some(word) => unwanted.push(word),
                None => wanted.push(word),
            }
        }
        (!wanted.is_empty() || !unwanted.is_empty()).then_some((wanted, unwanted))
    }
    filter.split('|').filter_map(side).collect()
}

fn has_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

pub struct Table {
    pub columns: &'static [Column],
    pub sort: usize,
    pub descending: bool,
    pub tree: bool,
    pub filter: String,
    /// Leaves out what is less severe.
    pub least: Severity,
    /// The columns the user wants, instead of those that fit best.
    pub chosen: Option<Vec<usize>>,
    /// The columns on screen, set while drawing.
    pub visible: Vec<usize>,

    pub rows: Vec<Row>,
    /// Without the filter.
    pub total: usize,
    /// Nothing matches the filter exactly, so these only look like it.
    pub similar: bool,
    pub selected: Option<u64>,
    /// Row of the selected item, and the first row on screen.
    pub cursor: usize,
    pub offset: usize,
    /// Rows that fit on screen, set while drawing.
    pub page: usize,
}

impl Table {
    pub fn new<T: Entry>(sort: &str) -> Self {
        let mut table = Self {
            columns: T::COLUMNS,
            sort: 0,
            descending: false,
            tree: false,
            filter: String::new(),
            least: Severity::Info,
            chosen: None,
            visible: Vec::new(),
            rows: Vec::new(),
            total: 0,
            similar: false,
            selected: None,
            cursor: 0,
            offset: 0,
            page: 0,
        };
        table.sort_by_name(sort);
        table
    }

    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|column| column.name.eq_ignore_ascii_case(name))
    }

    pub fn sort_by_name(&mut self, name: &str) {
        if let Some(column) = self.column(name) {
            self.sort_by(column);
        }
    }

    pub fn sort_by(&mut self, column: usize) {
        self.sort = column;
        self.descending = self.columns[column].descending;
    }

    /// A click on the sorted column reverses it.
    pub fn click_title(&mut self, column: usize) {
        if column == self.sort {
            self.descending = !self.descending;
        } else {
            self.sort_by(column);
        }
    }

    pub fn next_sort(&mut self, by: isize) {
        let now = self.visible.iter().position(|column| *column == self.sort);
        let next = now.unwrap_or(0) as isize + by;
        let next = next.rem_euclid(self.visible.len().max(1) as isize);
        if let Some(column) = self.visible.get(next as usize) {
            self.sort_by(*column);
        }
    }

    /// Shows a column, or hides it.
    pub fn toggle_column(&mut self, column: usize) {
        let mut chosen = self.chosen.take().unwrap_or_else(|| self.visible.clone());
        match chosen.iter().position(|chosen| *chosen == column) {
            Some(place) => _ = chosen.remove(place),
            None => {
                chosen.push(column);
                chosen.sort_unstable();
            }
        }
        self.visible.clone_from(&chosen);
        self.chosen = Some(chosen).filter(|chosen| !chosen.is_empty());
    }

    /// Positions of the columns to draw at a width.
    pub fn shown<T: Entry>(&self, items: &[T], width: u16) -> Vec<usize> {
        match &self.chosen {
            Some(chosen) => chosen.clone(),
            None => (0..self.columns.len())
                .filter(|index| {
                    let column = &self.columns[*index];
                    column.from <= width && !T::is_unused(column.name, items)
                })
                .collect(),
        }
    }

    pub fn move_by(&mut self, by: isize) {
        let row = match self.selected {
            Some(_) => self.cursor.saturating_add_signed(by),
            // The first press selects the top row on screen instead of skipping it.
            None if by.abs() == 1 => self.offset,
            None => self.offset.saturating_add_signed(by),
        };
        self.select(row);
    }

    pub fn scroll(&mut self, by: isize) {
        self.offset = self.offset.saturating_add_signed(by);
        if self.selected.is_some() {
            self.select(self.cursor.saturating_add_signed(by));
        }
    }

    pub fn select(&mut self, row: usize) {
        let row = row.min(self.rows.len().saturating_sub(1));
        self.selected = self.rows.get(row).map(|row| row.key);
        self.cursor = row;
    }

    /// Selects an item, even one that has not arrived yet.
    pub fn reveal(&mut self, key: u64) {
        self.filter.clear();
        self.selected = Some(key);
        self.cursor = usize::MAX;
    }

    /// Position of the selected item in the list of items.
    pub fn selected_item(&self) -> Option<usize> {
        self.selected?;
        self.rows.get(self.cursor).map(|row| row.index)
    }

    /// Works out the rows again after the items, the order or the filter changed.
    pub fn update<T: Entry>(&mut self, items: &[T], now: i64) {
        self.total = items.len();
        self.rows = self.arrange(items, now);
        let Some(key) = self.selected else { return };
        let here = |row: &Row| row.key == key;
        // Two rows can look the same, so prefer the one where the cursor is.
        if self.rows.get(self.cursor).is_some_and(here) {
            return;
        }
        match self.rows.iter().position(here) {
            Some(row) => self.cursor = row,
            // It was asked for, but is not in the list yet.
            None if self.cursor == usize::MAX => {}
            // It ended or was filtered out. Stay at the same place in the list.
            None => self.select(self.cursor),
        }
    }

    fn arrange<T: Entry>(&mut self, items: &[T], now: i64) -> Vec<Row> {
        let column = self.columns[self.sort].name;
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by(|&a, &b| {
            let (first, second) = (&items[a], &items[b]);
            let order = first.value(column, now).order(second.value(column, now));
            let order = if self.descending {
                order.reverse()
            } else {
                order
            };
            // Equal rows would otherwise swap places on every update.
            order.then_with(|| first.tie(second)).then(a.cmp(&b))
        });

        self.similar = false;
        let mut matching = order.clone();
        matching.retain(|&index| items[index].severity() >= self.least);
        let filter = self.filter.to_lowercase();
        let sides = sides(&filter);
        if !sides.is_empty() {
            matching.retain(|&index| {
                let text = items[index].text().to_lowercase();
                sides.iter().any(|(wanted, unwanted)| {
                    wanted.iter().all(|word| text.contains(word)) && !has_any(&text, unwanted)
                })
            });
            if matching.is_empty() {
                // A side with only "not" has nothing that a text could look like.
                let mut alike: Vec<(Fuzzy, &[&str])> = sides
                    .iter()
                    .filter(|(wanted, _)| !wanted.is_empty())
                    .map(|(wanted, unwanted)| (Fuzzy::new(&wanted.join(" ")), unwanted.as_slice()))
                    .collect();
                let mut scores: Vec<(u32, usize)> = order
                    .iter()
                    .filter(|&&index| items[index].severity() >= self.least)
                    .filter_map(|&index| {
                        let item = &items[index];
                        let score = alike.iter_mut().filter_map(|(fuzzy, unwanted)| {
                            // The long text is only worth building when something is left out.
                            let left_out = !unwanted.is_empty()
                                && has_any(&item.text().to_lowercase(), unwanted);
                            if left_out {
                                None
                            } else {
                                fuzzy.score(item.short())
                            }
                        });
                        Some((score.max()?, index))
                    })
                    .collect();
                // Stable, so equal scores stay in the order of the table.
                scores.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
                matching = scores.into_iter().map(|(_, index)| index).collect();
                self.similar = !matching.is_empty();
            }
        }

        let row = |(index, branch): (usize, String)| Row {
            index,
            key: items[index].key(),
            branch,
        };
        if self.tree {
            let matching = matching.into_iter().collect();
            T::tree(items, &order, matching)
                .into_iter()
                .map(row)
                .collect()
        } else {
            let flat = matching.into_iter().map(|index| (index, String::new()));
            flat.map(row).collect()
        }
    }

    /// Scrolls so the selected row is on a screen of `page` rows.
    pub fn scroll_into_view(&mut self, page: usize) {
        self.page = page;
        if self.selected.is_some() && self.cursor < self.rows.len() {
            self.offset = self
                .offset
                .clamp((self.cursor + 1).saturating_sub(page), self.cursor);
        }
        self.offset = self.offset.min(self.rows.len().saturating_sub(page));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Item(u64, &'static str, f64);

    impl Entry for Item {
        const COLUMNS: &'static [Column] = &[
            Column::text("NAME", Constraint::Fill(1)),
            Column::number("SIZE", 5),
            Column::number("WIDE", 5).from(80),
        ];

        fn key(&self) -> u64 {
            self.0
        }
        fn value(&self, column: &str, _now: i64) -> Value<'_> {
            match column {
                "NAME" => Value::Text(self.1),
                _ if self.2 < 0.0 => Value::Missing,
                _ => Value::Rate(self.2),
            }
        }
        fn text(&self) -> String {
            self.1.into()
        }
        fn short(&self) -> &str {
            self.1
        }
    }

    fn names(table: &mut Table, items: &[Item]) -> Vec<&'static str> {
        table.update(items, 0);
        table.rows.iter().map(|row| items[row.index].1).collect()
    }

    #[test]
    fn sorts_text_without_case_and_puts_missing_numbers_last() {
        let items = [
            Item(1, "beta", 2.0),
            Item(2, "Alpha", -1.0),
            Item(3, "_x", 9.0),
        ];
        let mut table = Table::new::<Item>("name");
        assert_eq!(names(&mut table, &items), ["_x", "Alpha", "beta"]);
        table.click_title(1);
        assert_eq!(names(&mut table, &items), ["_x", "beta", "Alpha"]);
        table.click_title(1);
        assert_eq!(names(&mut table, &items), ["Alpha", "beta", "_x"]);
    }

    #[test]
    fn exact_matches_win_and_similar_ones_show_only_without_them() {
        let items = [
            Item(1, "firefox --profile work", 0.0),
            Item(2, "file-roller", 0.0),
            Item(3, "Fire alarm", 0.0),
        ];
        let mut table = Table::new::<Item>("NAME");
        table.filter = "fire".into();
        assert_eq!(names(&mut table, &items).len(), 2);
        assert!(!table.similar);
        table.filter = "work FIRE".into();
        assert_eq!(names(&mut table, &items), ["firefox --profile work"]);
        table.filter = "frfx".into();
        assert_eq!(names(&mut table, &items), ["firefox --profile work"]);
        assert!(table.similar);
        table.filter = "zzz".into();
        assert!(names(&mut table, &items).is_empty() && !table.similar);
    }

    #[test]
    fn a_filter_can_say_or_and_not() {
        let items = [
            Item(1, "firefox --profile work", 0.0),
            Item(2, "chrome --type=gpu", 0.0),
            Item(3, "kworker/0:1", 0.0),
            Item(4, "bash", 0.0),
        ];
        let mut table = Table::new::<Item>("NAME");
        let mut found = |filter: &str| {
            table.filter = filter.into();
            (names(&mut table, &items), table.similar)
        };
        let (firefox, chrome) = (items[0].1, items[1].1);
        let (kworker, bash) = (items[2].1, items[3].1);
        let exact = |names: &[&'static str]| (names.to_vec(), false);

        assert_eq!(found("firefox | CHROME"), exact(&[chrome, firefox]));
        assert_eq!(found("firefox|chrome"), exact(&[chrome, firefox]));
        assert_eq!(found("!kworker"), exact(&[bash, chrome, firefox]));
        assert_eq!(found("!kworker !--"), exact(&[bash]));
        // Words side by side belong together, more tightly than "or".
        assert_eq!(found("fire work | bash"), exact(&[bash, firefox]));
        assert_eq!(found("-- !gpu | kworker"), exact(&[firefox, kworker]));
        // Half typed.
        for filter in ["|", "!", " ! | ", "| !"] {
            assert_eq!(found(filter).0.len(), 4, "{filter:?}");
        }
        for filter in ["bash |", "| bash", "bash !", "bash | !"] {
            assert_eq!(found(filter), exact(&[bash]), "{filter:?}");
        }
        // A `!` inside a word is a letter like any other.
        assert_eq!(found("a!b"), exact(&[]));
        // Similar names keep what was left out away.
        assert_eq!(found("frfx | chrm"), (vec![chrome, firefox], true));
        assert_eq!(found("frfx !work"), exact(&[]));
        assert_eq!(found("!a !e !/"), exact(&[]));
    }

    #[test]
    fn moves_through_rows_that_look_the_same() {
        let items = [Item(7, "a", 0.0), Item(7, "a", 0.0), Item(7, "a", 0.0)];
        let mut table = Table::new::<Item>("NAME");
        table.update(&items, 0);
        for expected in [0, 1, 2, 2] {
            table.move_by(1);
            table.update(&items, 0);
            assert_eq!(table.cursor, expected);
        }
    }

    #[test]
    fn an_item_can_be_selected_before_it_arrives() {
        let mut table = Table::new::<Item>("NAME");
        table.reveal(5);
        table.update::<Item>(&[], 0);
        table.scroll_into_view(10);
        assert_eq!(table.selected_item(), None);
        table.update(&[Item(4, "a", 0.0), Item(5, "b", 0.0)], 0);
        assert_eq!(table.selected_item(), Some(1));
    }

    #[test]
    fn narrow_tables_leave_out_columns_unless_they_were_chosen() {
        let mut table = Table::new::<Item>("NAME");
        assert_eq!(table.shown::<Item>(&[], 79), [0, 1]);
        assert_eq!(table.shown::<Item>(&[], 80), [0, 1, 2]);
        table.chosen = Some(vec![2, 0]);
        assert_eq!(table.shown::<Item>(&[], 20), [2, 0]);
        table.visible = vec![2, 0];
        table.next_sort(1);
        assert_eq!(table.sort, 2, "the sorted column was the last one shown");
        table.toggle_column(1);
        assert_eq!(table.chosen, Some(vec![0, 1, 2]));
        for column in 0..3 {
            table.toggle_column(column);
        }
        assert_eq!(table.chosen, None, "back to those that fit best");
    }
}
