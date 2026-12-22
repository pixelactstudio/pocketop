//! There is no helper for macOS.

use std::io;

use tokio::io::DuplexStream;

pub const ADDRESS: &str = "";

pub async fn connect(_: &str) -> io::Result<DuplexStream> {
    Err(io::Error::other("there is none for this system"))
}

pub fn log(_: &str) {}

pub async fn run() -> io::Result<()> {
    Err(io::Error::other("there is no helper for this system"))
}

pub fn is_critical_process(_: u32) -> Result<bool, String> {
    Ok(true)
}

pub fn is_critical_service(_: &str) -> bool {
    true
}
