//! The machine and its programs on one single axis of time. A peak in a graph stands right above the
//! program that caused it, and one cursor marks the same moment everywhere.

mod alerts;
mod app;
mod calendar;
mod close;
mod history;
mod lists;
mod model;
mod overview;
mod paint;
mod parts;
mod programs;
mod records;
mod scene;
mod sheet;
mod shell;
mod telling;
mod words;

pub use app::App;
