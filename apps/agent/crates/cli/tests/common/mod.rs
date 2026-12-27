//! A release on this machine.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::{fs, thread};

/// Packs a folder in `build` the way the releases have it.
pub fn pack(build: &Path, folder: &str, archive: &str) -> Vec<u8> {
    let tar = if cfg!(windows) {
        r"C:\Windows\System32\tar.exe"
    } else {
        "tar"
    };
    // `-a` takes the format from the name.
    let packed = Command::new(tar)
        .args(["-a", "-cf", archive, folder])
        .current_dir(build)
        .status();
    assert!(packed.unwrap().success());
    fs::read(build.join(archive)).unwrap()
}

/// Serves files by path. `/latest` leads to version 999.0.0, as on GitHub.
pub fn serve(files: HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let mut lines = BufReader::new(connection.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let path = first.split(' ').nth(1).unwrap();
            let found = files.get(path);
            let status = match found {
                _ if path == "/latest" => "302 Found\r\nLocation: /tag/v999.0.0",
                Some(_) => "200 OK",
                None => "404 No",
            };
            let body = found.map(Vec::as_slice).unwrap_or_default();
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            connection.write_all(head.as_bytes()).unwrap();
            connection.write_all(body).unwrap();
        }
    });
    address
}
