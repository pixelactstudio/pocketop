//! The whole screen is one table. The columns are what the machine has, the rows are the programs that
//! use it, and the graph at the head of a column is made of the rows below it, in their colors.

mod about;
mod alerts;
mod app;
mod calendar;
mod graph;
mod grid;
mod head;
mod history;
mod lists;
mod look;
mod model;
mod now;
mod paint;
mod parts;
mod processes;
mod records;
mod scene;
mod shell;
mod table;
mod words;

pub use app::App;
