//! Picking dates: a day, a month, a year, or a first and a last day. Knows nothing about how it looks.

use std::collections::HashMap;

use jiff::ToSpan;
use jiff::civil::Date;
use ratatui::crossterm::event::KeyCode;

use crate::Trouble;

/// What was recorded on a date.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mark {
    /// Use of the processor on average, in percent.
    pub busy: f64,
    pub trouble: Trouble,
}

pub struct Calendar {
    pub is_open: bool,
    /// Where the mark stands. Its month and year are the ones to show.
    pub at: Date,
    /// The first day, while one picks a range.
    pub first: Option<Date>,
    /// The dates with records. The others are empty.
    pub marks: HashMap<Date, Mark>,
    /// The first and the last date that can be picked.
    pub ends: (Date, Date),
}

/// First and last date, both included.
pub type Picked = Option<(Date, Date)>;

/// What one can click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Press {
    Day(Date),
    /// The whole month of this date.
    Month(Date),
    /// The whole year of this date.
    Year(Date),
    /// Walks by so many months.
    Turn(i32),
    /// Shows what is marked.
    Show,
    /// The marked day is the first one of a range.
    First,
    Close,
}

impl Calendar {
    pub(crate) fn new(today: Date) -> Self {
        Self {
            is_open: false,
            at: today,
            first: None,
            marks: HashMap::new(),
            ends: (today, today),
        }
    }

    pub fn open(&mut self, at: Date) {
        (self.is_open, self.first) = (true, None);
        self.stand(at);
    }

    fn stand(&mut self, at: Date) {
        self.at = at.clamp(self.ends.0, self.ends.1);
    }

    fn walk(&mut self, days: i32) {
        self.stand(self.at.saturating_add(days.days()));
    }

    /// The same day of another month, or the last one that it has.
    fn turn(&mut self, months: i32) {
        self.stand(self.at.saturating_add(months.months()));
    }

    /// The marked range, or only the marked day.
    pub fn range(&self) -> (Date, Date) {
        let first = self.first.unwrap_or(self.at);
        (first.min(self.at), first.max(self.at))
    }

    pub fn is_marked(&self, date: Date) -> bool {
        let (from, to) = self.range();
        (from..=to).contains(&date)
    }

    fn done(&mut self, from: Date, to: Date) -> Picked {
        if to < self.ends.0 || from > self.ends.1 {
            return None;
        }
        self.is_open = false;
        Some((from.max(self.ends.0), to.min(self.ends.1)))
    }

    /// Arrows walk by days and weeks, PageUp and PageDown by months, `<` and `>` by years. Space marks
    /// the first day of a range, Enter shows it, `m` the month and `y` the year.
    pub fn key(&mut self, code: KeyCode) -> Picked {
        match code {
            KeyCode::Left => self.walk(-1),
            KeyCode::Right => self.walk(1),
            KeyCode::Up => self.walk(-7),
            KeyCode::Down => self.walk(7),
            KeyCode::PageUp | KeyCode::Char('[') => self.turn(-1),
            KeyCode::PageDown | KeyCode::Char(']') => self.turn(1),
            KeyCode::Char('<' | ',') => self.turn(-12),
            KeyCode::Char('>' | '.') => self.turn(12),
            KeyCode::Home => self.stand(self.ends.0),
            KeyCode::End => self.stand(self.ends.1),
            KeyCode::Char(' ') => return self.press(Press::First),
            KeyCode::Char('m') => return self.press(Press::Month(self.at)),
            KeyCode::Char('y') => return self.press(Press::Year(self.at)),
            KeyCode::Enter => return self.press(Press::Show),
            KeyCode::Esc | KeyCode::Backspace if self.first.is_some() => self.first = None,
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('c') => self.is_open = false,
            _ => {}
        }
        None
    }

    pub fn press(&mut self, on: Press) -> Picked {
        match on {
            Press::Day(day) if !(self.ends.0..=self.ends.1).contains(&day) => {}
            // The second click on a day shows it, and a click on another one makes a range.
            Press::Day(day) => {
                self.at = day;
                if self.first.is_some() {
                    return self.press(Press::Show);
                }
                self.first = Some(day);
            }
            Press::Month(date) => return self.done(date.first_of_month(), date.last_of_month()),
            Press::Year(date) => return self.done(date.first_of_year(), date.last_of_year()),
            Press::Turn(months) => self.turn(months),
            Press::First if self.first == Some(self.at) => self.first = None,
            Press::First => self.first = Some(self.at),
            Press::Show => {
                let (from, to) = self.range();
                return self.done(from, to);
            }
            Press::Close => self.is_open = false,
        }
        None
    }

    /// The mouse goes over a day with its button down.
    pub fn drag(&mut self, to: Date) {
        self.first.get_or_insert(to);
        self.stand(to);
    }

    /// The button went up. Ends a range that was dragged.
    pub fn release(&mut self) -> Picked {
        if self.is_open && self.first.is_some_and(|first| first != self.at) {
            return self.press(Press::Show);
        }
        None
    }

    /// In words, which dates are shown: `December 2026`, `2026`, or a first and a last day.
    pub fn title(&self, from: Date, to: Date) -> String {
        let is_whole = |first: Date, last: Date| {
            let ends = (first.max(self.ends.0), last.min(self.ends.1));
            (from, to) == ends || (from, to) == (first, last)
        };
        let day = |date: Date| date.strftime("%a %-d %b %Y").to_string();
        if from == to {
            day(from)
        } else if is_whole(from.first_of_month(), from.last_of_month()) {
            from.strftime("%B %Y").to_string()
        } else if is_whole(from.first_of_year(), from.last_of_year()) {
            from.strftime("%Y").to_string()
        } else {
            format!("{} to {}", day(from), day(to))
        }
    }
}

/// The weeks of a month from Monday on, with nothing where other months are.
pub fn weeks(month: Date) -> Vec<[Option<Date>; 7]> {
    let first = month.first_of_month();
    let before = first.weekday().to_monday_zero_offset();
    let mut weeks = vec![[None; 7]];
    for day in 0..month.days_in_month() {
        let place = (before + day) as usize;
        if place / 7 >= weeks.len() {
            weeks.push([None; 7]);
        }
        weeks[place / 7][place % 7] = first.checked_add(i32::from(day).days()).ok();
    }
    weeks
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn calendar() -> Calendar {
        let mut calendar = Calendar::new(date(2026, 12, 24));
        calendar.ends = (date(2025, 11, 22), date(2026, 12, 24));
        calendar.open(date(2026, 12, 24));
        calendar
    }

    #[test]
    fn a_day_a_month_and_a_year() {
        let mut one = calendar();
        one.key(KeyCode::Left);
        let day = date(2026, 12, 23);
        assert_eq!(one.key(KeyCode::Enter), Some((day, day)));
        assert!(!one.is_open);
        let month = calendar().key(KeyCode::Char('m'));
        assert_eq!(
            month,
            Some((date(2026, 12, 1), date(2026, 12, 24))),
            "not past today"
        );
        let mut year = calendar();
        year.key(KeyCode::Char('<'));
        assert_eq!(year.at, date(2025, 12, 24));
        assert_eq!(
            year.key(KeyCode::Char('y')),
            Some((date(2025, 11, 22), date(2025, 12, 31)))
        );
    }

    #[test]
    fn a_range_in_both_directions_and_by_mouse() {
        let week = Some((date(2026, 12, 17), date(2026, 12, 24)));
        let mut keys = calendar();
        keys.key(KeyCode::Char(' '));
        keys.key(KeyCode::Up);
        assert!(keys.is_marked(date(2026, 12, 20)) && !keys.is_marked(date(2026, 12, 16)));
        assert_eq!(keys.key(KeyCode::Enter), week);
        let mut clicks = calendar();
        assert_eq!(clicks.press(Press::Day(date(2026, 12, 24))), None);
        assert_eq!(clicks.release(), None);
        assert_eq!(clicks.press(Press::Day(date(2026, 12, 17))), week);
        let mut drag = calendar();
        drag.press(Press::Day(date(2026, 12, 17)));
        drag.drag(date(2026, 12, 24));
        assert_eq!(drag.release(), week);
    }

    #[test]
    fn the_mark_stays_in_the_archive() {
        let mut one = calendar();
        one.key(KeyCode::Down);
        assert_eq!(one.at, one.ends.1);
        one.at = date(2026, 3, 31);
        one.key(KeyCode::PageUp);
        assert_eq!(one.at, date(2026, 2, 28));
        assert_eq!(one.press(Press::Day(date(2027, 1, 5))), None);
        assert_eq!(one.press(Press::Year(date(2024, 1, 1))), None);
    }

    #[test]
    fn names_and_weeks() {
        let one = calendar();
        assert_eq!(
            one.title(date(2026, 12, 1), date(2026, 12, 24)),
            "December 2026"
        );
        assert_eq!(one.title(date(2026, 1, 1), date(2026, 12, 24)), "2026");
        let (monday, tuesday) = (date(2026, 8, 3), date(2026, 8, 4));
        assert_eq!(one.title(monday, monday), "Mon 3 Aug 2026");
        assert_eq!(
            one.title(monday, tuesday),
            "Mon 3 Aug 2026 to Tue 4 Aug 2026"
        );

        let february = weeks(date(2026, 2, 14));
        assert_eq!(february.len(), 5, "it begins on a Sunday");
        assert_eq!(
            (february[0][6], february[4][5]),
            (Some(date(2026, 2, 1)), Some(date(2026, 2, 28)))
        );
    }
}
