//! A system monitor like the home screen of a phone: every part of the machine is a tile with a color
//! and a picture of its own, and opens into a page. Each part is one file with its picture, its tile
//! and its page.

mod alerts;
mod app;
mod battery;
mod choice;
mod closer;
mod containers;
mod draft;
mod gauge;
mod graph;
mod graphics;
mod heat;
mod help;
mod home;
mod input;
mod look;
mod memory;
mod model;
mod network;
mod paint;
mod past;
mod ports;
mod processor;
mod programs;
mod services;
mod sheet;
mod shell;
mod storage;
mod table;
mod tile;
mod words;

pub use app::App;
