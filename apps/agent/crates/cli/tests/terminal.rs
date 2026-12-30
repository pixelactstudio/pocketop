//! Drives the real program in a real terminal: a pty on Unix, ConPTY on Windows.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use std::{env, fs, process};

use portable_pty::{Child, CommandBuilder, PtySize, native_pty_system};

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

type Program = Box<dyn Child + Send + Sync>;

impl Terminal {
    fn open(arguments: &[&str], environment: &[(&str, &str)]) -> (Self, Program) {
        let pair = native_pty_system().openpty(SIZE).unwrap();
        let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_pocketop"));
        command.args(arguments);
        command.env("TERM", "xterm-256color");
        if !environment.is_empty() {
            // It would come before the file of the user.
            command.env_remove("POCKETOP_CONFIG");
        }
        // Where the questions of the first start were already asked.
        let state = env::temp_dir().join("pocketop-terminal-test");
        fs::create_dir_all(&state).unwrap();
        fs::write(
            state.join("setup-asked"),
            "docker\nlook\nalerts\ndevices\nphone",
        )
        .unwrap();
        // And without the face of whoever runs this.
        command.env(Home::VARIABLE, &state);
        command.env("POCKETOP_STATE", state);
        for (name, value) in environment {
            command.env(name, value);
        }
        let program = pair.slave.spawn_command(command).unwrap();
        drop(pair.slave);

        let terminal = Self {
            screen: Arc::new(Mutex::new(vt100::Parser::new(
                SIZE.rows.try_into().unwrap(),
                SIZE.cols.try_into().unwrap(),
                0,
            ))),
            keyboard: Arc::new(Mutex::new(pair.master.take_writer().unwrap())),
        };
        let mut output = pair.master.try_clone_reader().unwrap();
        let (screen, keyboard) = (terminal.screen.clone(), terminal.keyboard.clone());
        thread::spawn(move || {
            // Closing the terminal would end the program.
            let _master = pair.master;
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
        (terminal, program)
    }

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
    let (terminal, mut program) = Terminal::open(&[], &[]);

    terminal.wait_for(
        "Overview",
        &["CPU", "Memory", "Disks", "Network", "Programs", "Quit"],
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
    let output = Command::new(env!("CARGO_BIN_EXE_pocketop"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("needs a terminal"));
}

/// A home for the settings of a user, with one face.
struct Home(PathBuf);

impl Home {
    const VARIABLE: &str = if cfg!(windows) {
        "APPDATA"
    } else {
        "XDG_CONFIG_HOME"
    };

    fn new(name: &str, config: &str, manifest: &str) -> Self {
        let home = env::temp_dir().join(format!("pocketop-{name}-{}", process::id()));
        let face = home.join("pocketop/faces/mine");
        fs::create_dir_all(&face).unwrap();
        fs::write(home.join("pocketop/config.toml"), config).unwrap();
        fs::write(face.join("face.toml"), manifest).unwrap();
        Self(home)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn opens_the_face_of_the_config_file() {
    // Any program can be a face, so this one is too. TOML does not touch what is in ''.
    let manifest = format!(
        "api = 1\nrun = ['{}', 'face', 'list']\ndescription = 'Mine alone'",
        env!("CARGO_BIN_EXE_pocketop")
    );
    let home = Home::new("chosen", "[ui]\nface = \"mine\"", &manifest);
    let place = [(Home::VARIABLE, home.0.to_str().unwrap())];
    let (terminal, _program) = Terminal::open(&[], &place);
    terminal.wait_for("Face", &["default", "* ", "mine", "Mine alone"]);

    let (terminal, mut program) = Terminal::open(&["--face", "default"], &place);
    terminal.wait_for("Built in", &["CPU", "Memory", "Disks"]);
    program.kill().unwrap();
}

#[test]
fn a_broken_face_leaves_the_interface() {
    for (name, manifest, problem) in [
        ("future", "api = 999\nrun = ['a']", "version 999"),
        ("lost", "api = 1\nrun = ['no-such-program']", "cannot start"),
        // What Windows says when a library is missing.
        #[cfg(windows)]
        (
            "unloadable",
            "api = 1\nrun = ['cmd', '/c', 'exit -1073741515']",
            "0xC0000135",
        ),
    ] {
        let home = Home::new(name, "[ui]\nface = \"mine\"", manifest);
        let place = [(Home::VARIABLE, home.0.to_str().unwrap())];
        let (terminal, mut program) = Terminal::open(&[], &place);
        terminal.wait_for(name, &["This is the built-in interface", problem]);
        program.kill().unwrap();
    }
}

/// With an agent of its own.
#[test]
#[cfg(target_os = "linux")]
fn the_first_start_asks_once() {
    let directory = env::temp_dir().join(format!("pocketop-setup-{}", process::id()));
    fs::create_dir(&directory).unwrap();
    let path = |name: &str| directory.join(name).to_str().unwrap().to_owned();
    let (config, state, socket) = (path("config.toml"), path("state"), path("agent.sock"));
    // As in the config file of version 0.2.
    fs::write(&config, "[remote]\nenabled = false\n").unwrap();
    let environment = [
        ("POCKETOP_CONFIG", &*config),
        ("POCKETOP_STATE", &*state),
        ("POCKETOP_SOCKET", &*socket),
        ("POCKETOP_INGEST", ""),
        // Without the Tailscale of this machine, which would add a question.
        ("PATH", ""),
    ];
    let mut agent = Command::new(env!("CARGO_BIN_EXE_pocketop"))
        .arg("agent")
        .envs(environment)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !PathBuf::from(&socket).exists() && start.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(50));
    }

    let (terminal, mut program) = Terminal::open(&[], &environment);
    terminal.wait_for(
        "Look",
        &[
            "3 short questions, and then",
            "1 of 3: Look",
            "> built-in",
            "  timeline",
        ],
    );
    terminal.press("\r");
    terminal.wait_for("Alerts", &["alerts go as well?", "> Nowhere else"]);
    terminal.press("j\r");
    terminal.wait_for("Topic", &["address of the topic"]);
    // Whoever stops here goes on here the next time.
    program.kill().unwrap();
    let (terminal, mut program) = Terminal::open(&[], &environment);
    terminal.wait_for("Again", &["2 short questions", "1 of 2: Alerts"]);
    terminal.press("j\r");
    terminal.wait_for("Topic", &["address of the topic"]);
    terminal.press("http://127.0.0.1:1/topic\r");
    terminal.wait_for("No server", &["That did not work", "press Enter to skip"]);
    terminal.press("\r");
    terminal.wait_for("Phone", &["Connect a phone?", "> Not now"]);
    terminal.press("\r");
    terminal.wait_for("Interface", &["CPU", "Memory", "Quit"]);
    program.kill().unwrap();
    // One that does not work does not stay.
    let edits = fs::read_to_string(path("state/alert-edits.json")).unwrap();
    assert!(!edits.contains("127.0.0.1"), "{edits}");

    let (terminal, mut program) = Terminal::open(&[], &environment);
    terminal.wait_for("Not again", &["CPU", "Memory", "Quit"]);
    program.kill().unwrap();

    let (terminal, mut program) = Terminal::open(&["setup"], &environment);
    terminal.wait_for("On request", &["How should Pocketop look?"]);
    terminal.press("\x1b");
    assert!(program.wait().unwrap().success());

    agent.kill().unwrap();
    agent.wait().unwrap();
    fs::remove_dir_all(&directory).unwrap();
}

/// With an agent of its own, on the loopback interface.
#[test]
#[cfg(target_os = "linux")]
fn pairing_asks_what_it_needs_to_know() {
    let directory = env::temp_dir().join(format!("pocketop-pairing-{}", process::id()));
    fs::create_dir(&directory).unwrap();
    let path = |name: &str| directory.join(name).to_str().unwrap().to_owned();
    let (config, state, socket) = (path("config.toml"), path("state"), path("agent.sock"));
    fs::write(
        &config,
        "[remote]\nenabled = false\ninterface = \"lo\"\nport = 17677\n",
    )
    .unwrap();
    let environment = [
        ("POCKETOP_CONFIG", &*config),
        ("POCKETOP_STATE", &*state),
        ("POCKETOP_SOCKET", &*socket),
        ("POCKETOP_INGEST", ""),
        // Without the Tailscale of this machine, which would add a question.
        ("PATH", ""),
    ];
    let mut agent = Command::new(env!("CARGO_BIN_EXE_pocketop"))
        .arg("agent")
        .envs(environment)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !PathBuf::from(&socket).exists() && start.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(50));
    }

    let (terminal, mut program) = Terminal::open(&["pair"], &environment);
    terminal.wait_for("Off", &["Turn it on?", "> Yes"]);
    terminal.press("\r");
    terminal.wait_for("Rights", &["besides looking?", "> [ ] End processes"]);
    terminal.press("jj ");
    terminal.wait_for("Chosen", &["> [x] Change alerts"]);
    terminal.press(" \r");
    terminal.wait_for(
        "Code",
        &["None of these", "pocketop://pair?", "The device may: look."],
    );
    assert!(!terminal.text().contains("Space to choose"));
    assert!(
        fs::read_to_string(&config)
            .unwrap()
            .contains("enabled = true")
    );
    program.kill().unwrap();

    let (terminal, mut program) = Terminal::open(&["pair", "--lan"], &environment);
    terminal.wait_for("Rights", &["besides looking?"]);
    terminal.press("\x1b");
    terminal.wait_for("Stopped", &["nothing was changed"]);
    assert!(!program.wait().unwrap().success());

    agent.kill().unwrap();
    agent.wait().unwrap();
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn one_line_gets_the_numbers() {
    let mut program = Command::new(env!("CARGO_BIN_EXE_pocketop"))
        .arg("api")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let watch = r#"{"id":1,"request":{"type":"watch","needs":{"memory":true}}}"#;
    let mut stdin = program.stdin.take().unwrap();
    writeln!(stdin, "{watch}").unwrap();
    drop(stdin);
    let output = program.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success());
    assert!(text.contains(r#"{"type":"reply","id":1,"reply":{"type":"done"}}"#));
    assert!(text.contains(r#""memory":{"total":"#), "{text}");
}
