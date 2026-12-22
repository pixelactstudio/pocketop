//! History in SQLite.
#![allow(unused_variables)] // Until it is written.

use std::path::Path;

use pocketop_config::History;
use pocketop_core::{
    Event, EventKind, GroupBy, HistoryQuery, ProcessesAt, Sample, Series, TimeRange, UsageTotal,
};

pub type Error = rusqlite::Error;

pub struct Store {}

impl Store {
    /// Opens or creates the database. Only the current user can read the file.
    pub fn open(path: &Path, limits: &History) -> Result<Self, Error> {
        todo!()
    }

    /// Applies changed limits. They take effect at the next flush.
    pub fn set_limits(&mut self, limits: &History) {
        todo!()
    }

    /// Keeps a sample in memory until the next flush.
    pub fn record(&mut self, sample: Sample) {
        todo!()
    }

    pub fn record_event(&mut self, event: Event) {
        todo!()
    }

    /// Writes what is waiting, builds averages, and removes what has expired or does not fit.
    pub fn flush(&mut self) -> Result<(), Error> {
        todo!()
    }

    // Queries also see what has not been flushed yet.

    pub fn history(&self, query: &HistoryQuery) -> Result<Vec<Series>, Error> {
        todo!()
    }

    /// The process scan closest to a moment.
    pub fn processes_at(&self, time: i64) -> Result<Option<ProcessesAt>, Error> {
        todo!()
    }

    pub fn usage(&self, range: TimeRange, by: GroupBy) -> Result<Vec<UsageTotal>, Error> {
        todo!()
    }

    /// Newest first. All kinds when `kinds` is empty.
    pub fn events(
        &self,
        range: TimeRange,
        kinds: &[EventKind],
        limit: u32,
    ) -> Result<Vec<Event>, Error> {
        todo!()
    }

    /// Start of the oldest record.
    pub fn oldest(&self) -> Result<Option<i64>, Error> {
        todo!()
    }

    pub fn size(&self) -> u64 {
        todo!()
    }
}
