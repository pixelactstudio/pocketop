//! What all ready-made frontends share: the connection to `pocketop api`, the types of its data, the
//! archive, local time and the terminal. How things look is up to each frontend.
//!
//! ```no_run
//! struct Frontend(kit::Machine);
//! # impl kit::App for Frontend {
//! #     fn news(&mut self, _: kit::News) -> kit::Flow { kit::Flow::Draw }
//! #     fn event(&mut self, _: kit::Input) -> kit::Flow { kit::Flow::Quit }
//! #     fn draw(&mut self, _: &mut ratatui::Frame) {}
//! # }
//! fn main() -> std::process::ExitCode {
//!     kit::run(Frontend)
//! }
//! ```

mod api;
mod archive;
pub mod calendar;
mod clean;
pub mod clock;
mod condition;
mod machine;
mod missing;
mod past;
pub mod rows;
mod terminal;
mod types;
pub mod wish;

pub use api::{Answer, Api, Failure, Need, Wake};
pub use archive::{Archive, Moment, Part, Then, Window};
pub use clean::clean;
pub use condition::condition;
pub use jiff::civil::Date;
pub use machine::{Extra, Machine, News, Source};
pub use missing::{Missing, Topic};
pub use past::{Entry, Past, RANGES, Trouble};
pub use ratatui::crossterm::event::Event as Input;
pub use terminal::{App, Flow, run};
pub use types::*;
