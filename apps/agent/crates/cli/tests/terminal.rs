//! Drives the real program in a real terminal: a pty on Unix, ConPTY on Windows.

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

const SIZE: PtySize = PtySize {
    rows: 40,
    cols: 120,
    pixel_width: 0,
    pixel_height: 0,
};

struct Terminal {
    screen: Arc<Mutex<vt100::Parser>>,
    keyboard: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl Terminal {
    fn press(&self, keys: &str) {
        let mut keyboard = self.keyboard.lock().unwrap();
        keyboard.write_all(keys.as_bytes()).unwrap();
        keyboard.flush().unwrap();
    }

    fn text(&self) -> String {
        let parser = self.screen.lock().unwrap();
        let rows: Vec<String> = parser.screen().rows(0, SIZE.cols).collect();
        rows.join("\n")
    }

    /// Waits until the screen shows all texts, and prints it for the CI log.
    #[track_caller]
    fn wait_for(&self, step: &str, texts: &[&str]) {
        self.wait_until(step, |screen| {
            texts.iter().all(|text| screen.contains(text))
        });
    }

    #[track_caller]
    fn wait_until(&self, step: &str, is_ready: impl Fn(&str) -> bool) {
        let start = Instant::now();
        while !is_ready(&self.text()) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "{step}: this is not what the screen should show\n{}",
                self.text()
            );
            thread::sleep(Duration::from_millis(50));
        }
        println!("{step}, after {:?}:\n{}\n", start.elapsed(), self.text());
    }
}

#[test]
fn opens_switches_filters_and_quits_cleanly() {
    let pair = native_pty_system().openpty(SIZE).unwrap();
    let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_pocketop"));
    command.env("TERM", "xterm-256color");
    let mut program = pair.slave.spawn_command(command).unwrap();
    drop(pair.slave);

    let terminal = Terminal {
        screen: Arc::new(Mutex::new(vt100::Parser::new(SIZE.rows, SIZE.cols, 0))),
        keyboard: Arc::new(Mutex::new(pair.master.take_writer().unwrap())),
    };
    let mut output = pair.master.try_clone_reader().unwrap();
    let (screen, keyboard) = (terminal.screen.clone(), terminal.keyboard.clone());
    thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(read @ 1..) = output.read(&mut buffer) {
            let bytes = &buffer[..read];
            // ConPTY asks for the cursor position first, and waits for the answer.
            if bytes.windows(4).any(|window| window == b"\x1b[6n") {
                let _ = keyboard.lock().unwrap().write_all(b"\x1b[1;1R");
            }
            screen.lock().unwrap().process(bytes);
        }
    });

    terminal.wait_for(
        "Overview",
        &["CPU", "Memory", "RAM", "Disks", "Network", "peak", "up "],
    );
    terminal.press("2");
    terminal.wait_for("Processes", &["PID", "COMMAND", "sorted by CPU%"]);
    terminal.press("/pocketop\r");
    terminal.wait_for("Filter", &["filter: pocketop ", " of "]);
    // This program itself.
    terminal.wait_until("Process", |screen| {
        let is_row = |line: &str| line.contains("pocketop") && !line.contains("filter:");
        screen.lines().any(is_row)
    });
    terminal.press("t");
    terminal.wait_for("Tree", &["tree, sorted by"]);

    terminal.press("q");
    let start = Instant::now();
    let status = loop {
        if let Some(status) = program.try_wait().unwrap() {
            break status;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "q does not quit");
        thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "{status:?}");

    // ConPTY handles these modes itself and does not pass them on.
    if cfg!(unix) {
        thread::sleep(Duration::from_millis(200));
        let parser = terminal.screen.lock().unwrap();
        let screen = parser.screen();
        assert!(!screen.alternate_screen(), "the old screen is back");
        assert!(!screen.hide_cursor(), "the cursor is back");
        assert_eq!(
            screen.mouse_protocol_mode(),
            vt100::MouseProtocolMode::None,
            "the terminal has its mouse back"
        );
    }
}

#[test]
fn refuses_to_draw_into_a_pipe() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_pocketop"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("needs a terminal"));
}
