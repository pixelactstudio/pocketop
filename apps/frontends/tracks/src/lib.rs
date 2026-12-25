//! The machine as tracks over one time, like in a video editor: every resource and every program is a
//! wide graph, and a peak in one stands exactly over its cause in the next.

mod alerts;
mod app;
mod calendar;
mod facts;
mod history;
mod lists;
mod look;
mod machine;
mod model;
mod overview;
mod paint;
mod piles;
mod processes;
mod records;
mod scene;
mod shell;
mod table;
mod track;
mod words;

pub use app::App;
