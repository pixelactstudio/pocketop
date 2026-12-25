//! A map of the memory. Every program is a block: its area is its memory, and its color says how hard it
//! works. The same blocks and the same colors stand for processes, cores, drives and days.

mod alerts;
mod app;
mod calendar;
mod close;
mod computer;
mod graph;
mod history;
mod home;
mod land;
mod lists;
mod map;
mod model;
mod paint;
mod parts;
mod processes;
mod records;
mod shell;
mod table;
mod words;

pub use app::App;
