//! A system monitor like the front page of a newspaper: the processor leads, everything else follows
//! in smaller cards that are all built alike, and then come the programs.

mod alerts;
mod app;
mod cards;
mod choice;
mod closer;
mod containers;
mod cores;
mod events;
mod graph;
mod graphics;
mod grid;
mod help;
mod history;
mod input;
mod lead;
mod live;
mod look;
mod model;
mod overview;
mod paint;
mod ports;
mod processes;
mod running;
mod services;
mod shell;
mod table;
mod words;

pub use app::App;
