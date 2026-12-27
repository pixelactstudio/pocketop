//! What a person wrote into the config must not get into a file that ends up in public.

use std::process::{self, Command};
use std::{env, fs};

const CONFIG: &str = r#"
[sampling]
system = "7s"
[remote]
interface = "secret-0"
[alerting.heartbeat]
url = "https://secret-1.example.com/secret"
[alerting.routes]
info = ["secret-2"]
[receivers.secret-2]
type = "telegram"
token = "secret-3"
chat = "secret-4"
[receivers.secret-5]
type = "email"
host = "secret-6"
from = "secret-7@example.com"
to = ["secret-8@example.com"]
user = "secret-16"
password = "secret-9"
[ui]
face = "secret-14"
theme = "secret-15"
[ui.themes.secret-15]
base = "dark"
[[alerts]]
name = "secret-10"
when = 'disk.used_percent["/mnt/secret-11"] > 95'
message = "secret-12"
except = ["secret-13"]
notify = ["secret-5"]
"#;

#[test]
fn a_report_has_the_settings_and_no_secrets() {
    let place = env::temp_dir().join(format!("pocketop-report-{}", process::id()));
    fs::create_dir_all(&place).unwrap();
    fs::write(place.join("config.toml"), CONFIG).unwrap();
    let report = || {
        let output = Command::new(env!("CARGO_BIN_EXE_pocketop"))
            .arg("report")
            .current_dir(&place)
            .env("POCKETOP_CONFIG", place.join("config.toml"))
            .env("POCKETOP_SOCKET", place.join("none"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let mut files = fs::read_dir(&place).unwrap().map(|file| file.unwrap());
        let file = files.find(|file| file.file_name().to_string_lossy().starts_with("pocketop-"));
        let path = file.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        println!("{text}");
        assert!(!text.contains("secret"));
        text
    };
    let text = report();
    assert!(text.contains("system: Period(7s)"));
    assert!(text.contains(r#"["telegram", "email"]"#));
    assert!(text.contains("> 95"));

    // Not even TOML, and a condition without the quotes around a name.
    let rule = "[[alerts]]\nname = \"a\"\nwhen = \"service[secret].failed\"";
    for text in ["token = \"secret", rule] {
        fs::write(place.join("config.toml"), text).unwrap();
        assert!(report().contains("It has a mistake"));
    }
    fs::remove_dir_all(place).unwrap();
}
