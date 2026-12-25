//! The machine as clear panels, one for each resource. All of them have the same three parts: what it is,
//! what it did, and the readings. Every program keeps one color, on all pages.

mod alerts;
mod app;
mod calendar;
mod cores;
mod devices;
mod grid;
mod history;
mod layers;
mod lists;
mod look;
mod model;
mod overview;
mod paint;
mod piles;
mod processes;
mod records;
mod resource;
mod scene;
mod shell;
mod table;
mod words;

pub use app::App;
