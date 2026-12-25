//! A system monitor with two sides: how the computer is, and which programs keep it busy.

mod alerts;
mod app;
mod background;
mod calendar;
mod close;
mod containers;
mod cores;
mod graph;
mod history;
mod machine;
mod model;
mod overview;
mod paint;
mod parts;
mod ports;
mod processes;
mod services;
mod shell;
mod span;
mod table;
mod time;

pub use app::App;
