//! Gets, chooses and removes faces, with a release on this machine.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, process, thread};

use ring::digest::{SHA256, digest};

const HOME: &str = if cfg!(windows) {
    "APPDATA"
} else {
    "XDG_CONFIG_HOME"
};

struct Place {
    home: PathBuf,
    downloads: String,
}

impl Place {
    fn new(name: &str) -> Self {
        let home = env::temp_dir().join(format!("pocketop-{name}-{}", process::id()));
        fs::create_dir_all(home.join("pocketop")).unwrap();
        Self {
            downloads: serve(release(&home.join("build"))),
            home,
        }
    }

    fn path(&self, path: &str) -> PathBuf {
        self.home.join("pocketop").join(path)
    }

    /// Whether it worked, and all that it said.
    fn run(&self, arguments: &[&str]) -> (bool, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_pocketop"))
            .arg("face")
            .args(arguments)
            .env(HOME, &self.home)
            .env("POCKETOP_DOWNLOADS", &self.downloads)
            .env_remove("POCKETOP_CONFIG")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        let text = String::from_utf8(text).unwrap();
        println!("{arguments:?}\n{text}");
        (output.status.success(), text)
    }

    #[track_caller]
    fn works(&self, arguments: &[&str]) -> String {
        let (works, text) = self.run(arguments);
        assert!(works, "{text}");
        text
    }

    #[track_caller]
    fn fails(&self, arguments: &[&str], reason: &str) {
        let (works, text) = self.run(arguments);
        assert!(!works && text.contains(reason), "{text}");
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

/// The files of a release: the face `panels`, `tiles` with a wrong checksum, and
/// `blocks` for a newer Pocketop.
fn release(build: &Path) -> HashMap<String, Vec<u8>> {
    let system = match env::consts::OS {
        "windows" => "pc-windows-msvc.zip",
        "macos" => "apple-darwin.tar.gz",
        _ => "unknown-linux-gnu.tar.gz",
    };
    let mut files = HashMap::new();
    let mut sums = String::new();
    for name in ["panels", "tiles", "blocks"] {
        let folder = build.join(name);
        fs::create_dir_all(&folder).unwrap();
        let api = if name == "blocks" { 999 } else { 1 };
        let program = format!("{name}{}", env::consts::EXE_SUFFIX);
        for (file, text) in [
            ("face.toml", format!("api = {api}\nrun = [\"{name}\"]")),
            ("README.md", "new".into()),
            ("LICENSE", String::new()),
            (&program, String::new()),
        ] {
            fs::write(folder.join(file), text).unwrap();
        }
        let archive = format!("pocketop-face-{name}-{}-{system}", env::consts::ARCH);
        let tar = if cfg!(windows) {
            r"C:\Windows\System32\tar.exe"
        } else {
            "tar"
        };
        // `-a` takes the format from the name.
        let packed = Command::new(tar)
            .args(["-a", "-cf", &archive, name])
            .current_dir(build)
            .status();
        assert!(packed.unwrap().success());
        let content = fs::read(build.join(&archive)).unwrap();
        let hash = digest(&SHA256, if name == "tiles" { b"" } else { &content });
        for byte in hash.as_ref() {
            sums += &format!("{byte:02x}");
        }
        sums += &format!("  {archive}\n");
        files.insert(format!("/{archive}"), content);
    }
    files.insert("/SHA256SUMS".into(), sums.into());
    files
}

fn serve(files: HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let mut lines = BufReader::new(connection.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let found = files.get(first.split(' ').nth(1).unwrap());
            let status = if found.is_some() { "200 OK" } else { "404 No" };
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

#[test]
fn a_face_comes_is_chosen_and_goes() {
    let place = Place::new("faces");
    let config = place.path("config.toml");
    fs::write(&config, "[ui]\ntheme = \"light\" # mine\n").unwrap();

    place.fails(&["use", "panels"], "pocketop face install panels");
    place.works(&["install", "panels"]);
    let readme = place.path("faces/panels/README.md");
    fs::write(&readme, "old").unwrap();
    place.works(&["install", "panels"]);
    assert_eq!(fs::read_to_string(&readme).unwrap(), "new", "it is updated");
    let left = fs::read_dir(place.path("faces")).unwrap().count();
    assert_eq!(left, 1, "nothing else stays");

    place.works(&["use", "panels"]);
    let text = fs::read_to_string(&config).unwrap();
    assert_eq!(text, "[ui]\nface = \"panels\"\ntheme = \"light\" # mine\n");
    assert!(place.works(&["list"]).contains("*  panels"));

    place.works(&["remove", "panels"]);
    assert!(!place.path("faces/panels").exists());
    let text = fs::read_to_string(&config).unwrap();
    assert_eq!(text, "[ui]\nface = \"default\"\ntheme = \"light\" # mine\n");
}

#[test]
fn wrong_downloads_and_own_work_change_nothing() {
    let place = Place::new("no-faces");
    place.fails(&["install", "tiles"], "the checksum of");
    place.fails(&["install", "blocks"], "Update Pocketop");
    place.fails(&["install", "other"], "These are: panels, tiles, blocks");
    place.fails(&["install", "../panels"], "cannot be the name");
    let left = fs::read_dir(place.path("faces")).unwrap().count();
    assert_eq!(left, 0, "nothing stays of a failure");

    place.works(&["new", "panels"]);
    place.fails(&["install", "panels"], "is not a ready-made face");
    place.fails(&["remove", "panels"], "nothing was removed");
    assert!(place.path("faces/panels/main.ts").exists());

    // The same files as a ready-made one, but another name.
    let mine = place.path("faces/mine");
    fs::create_dir_all(&mine).unwrap();
    let program = format!("mine{}", env::consts::EXE_SUFFIX);
    for file in ["face.toml", "README.md", "LICENSE", &program] {
        fs::write(mine.join(file), "").unwrap();
    }
    place.fails(&["remove", "mine"], "nothing was removed");
    assert!(mine.join("README.md").exists());
}
