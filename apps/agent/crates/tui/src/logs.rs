//! The state of the Logs screen.

use pocketop_core::{LogLine, LogQuery};

use crate::table::Table;

/// Lines to read at first.
const LIMIT: usize = 2_000;
/// Lines to keep while following.
const KEEP: usize = 5_000;
/// Milliseconds between two looks at the log.
/// shortcut: each look starts a program on Linux, which takes about 50 ms of CPU time. Shorten
/// this when `pocketop_core` can follow a log.
const EVERY: i64 = 3_000;

pub struct Logs {
    /// Nothing for all of them.
    pub service: Option<String>,
    pub lines: Vec<LogLine>,
    pub table: Table,
    /// Stay at the newest line.
    pub follow: bool,
    pub problem: Option<String>,
    /// The first lines have arrived.
    pub ready: bool,
    waiting: bool,
    /// Not before this time, in Unix milliseconds.
    next: i64,
}

impl Logs {
    pub fn new() -> Self {
        Self {
            service: None,
            lines: Vec::new(),
            table: Table::new::<LogLine>("TIME"),
            follow: true,
            problem: None,
            ready: false,
            waiting: false,
            next: 0,
        }
    }

    pub fn open(&mut self, service: Option<String>) {
        *self = Self {
            service,
            // Its lines are not wanted any more, but it has to come back before the next one.
            waiting: self.waiting,
            ..Self::new()
        };
    }

    /// What to read next, if it is time for it.
    pub fn ask(&mut self, now: i64) -> Option<LogQuery> {
        if self.waiting || now < self.next || !(self.follow || !self.ready) {
            return None;
        }
        self.waiting = true;
        self.next = now + EVERY;
        Some(LogQuery {
            service: self.service.clone(),
            after: self.lines.last().map(|line| line.time),
            limit: LIMIT,
            ..LogQuery::default()
        })
    }

    pub fn on_lines(&mut self, query: &LogQuery, lines: Result<Vec<LogLine>, String>) {
        self.waiting = false;
        if query.service != self.service {
            return;
        }
        self.ready = true;
        match lines {
            Ok(lines) => {
                self.problem = None;
                let after = query.after.unwrap_or(i64::MIN);
                self.lines
                    .extend(lines.into_iter().filter(|line| line.time > after));
                let surplus = self.lines.len().saturating_sub(KEEP);
                self.lines.drain(..surplus);
            }
            Err(problem) => self.problem = Some(problem),
        }
    }

    pub fn update_rows(&mut self) {
        self.table.update(&self.lines, 0);
        if self.follow {
            self.table.selected = None;
            // Drawing limits it to what exists.
            self.table.offset = usize::MAX;
        }
    }

    pub fn set_follow(&mut self, follow: bool) {
        self.follow = follow;
        if follow {
            self.next = 0;
            self.table.sort_by_name("TIME");
        }
    }

    /// Before the selection moves: going up starts at the newest line, not at the top.
    pub fn before_move(&mut self) {
        if self.follow {
            self.table.select(usize::MAX);
        }
    }

    /// Reading older lines stops following, and coming back to the end starts it again.
    pub fn after_move(&mut self) {
        let table = &self.table;
        let last = if table.selected.is_some() {
            table.cursor.saturating_add(1)
        } else {
            table.offset.saturating_add(table.page)
        };
        self.follow = last >= table.rows.len();
    }

    pub fn selected(&self) -> Option<&LogLine> {
        self.lines.get(self.table.selected_item()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketop_core::Severity;

    fn lines(times: std::ops::Range<i64>) -> Vec<LogLine> {
        times
            .map(|time| LogLine {
                time,
                severity: Severity::Info,
                source: "test".into(),
                message: format!("line {time}"),
            })
            .collect()
    }

    fn read(logs: &mut Logs, times: std::ops::Range<i64>) {
        let query = logs.ask(logs.next).unwrap();
        logs.on_lines(&query, Ok(lines(times)));
        logs.update_rows();
        logs.table.scroll_into_view(10);
    }

    #[test]
    fn follows_until_someone_reads_older_lines() {
        let mut logs = Logs::new();
        read(&mut logs, 0..50);
        assert_eq!(logs.table.offset, 40);
        assert!(logs.ask(EVERY - 1).is_none(), "not all the time");
        // The last line comes again when the system counts it as new.
        read(&mut logs, 49..60);
        assert_eq!((logs.lines.len(), logs.table.offset), (60, 50));

        logs.before_move();
        logs.table.move_by(-1);
        logs.after_move();
        assert_eq!(logs.selected().unwrap().time, 58);
        assert!(!logs.follow && logs.ask(logs.next).is_none());

        logs.table.move_by(5);
        logs.after_move();
        assert!(logs.follow);
        read(&mut logs, 60..61);
        assert_eq!(logs.table.offset, 51);
    }

    #[test]
    fn lines_of_another_service_are_dropped() {
        let mut logs = Logs::new();
        let query = logs.ask(0).unwrap();
        logs.open(Some("nginx.service".into()));
        assert!(logs.ask(0).is_none(), "one at a time");
        logs.on_lines(&query, Ok(lines(0..5)));
        assert!(logs.lines.is_empty() && !logs.ready);
        read(&mut logs, 0..3);
        assert_eq!(logs.lines.len(), 3);
    }

    #[test]
    fn a_busy_log_does_not_grow_forever() {
        let mut logs = Logs::new();
        read(&mut logs, 0..4_000);
        read(&mut logs, 4_000..8_000);
        assert_eq!(logs.lines.len(), KEEP);
        assert_eq!(logs.lines.last().unwrap().time, 7_999);
    }
}
