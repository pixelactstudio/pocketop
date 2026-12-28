//! Whether there is a newer release. This only asks for its version, and never downloads one.

use std::env;
use std::sync::Arc;
use std::time::Duration;

use pocketop_core::now;
use tokio::sync::watch;
use tokio::time::sleep;

use crate::agent::Agent;
use crate::outside::aside;

pub const RELEASES: &str = "https://github.com/pixelactstudio/pocketop/releases";

const TIMEOUT: Duration = Duration::from_secs(20);
/// The network can come later than the agent.
const FIRST: Duration = Duration::from_secs(300);
/// How often to see whether a day has gone by. A long sleep would not count the time that the
/// machine sleeps.
const STEP: Duration = Duration::from_secs(3_600);
const DAY: u64 = 24 * 3_600_000;

/// Asks once a day while `wanted` is true. Without an answer, it tries again after an hour.
pub(crate) async fn keep_looking(agent: Arc<Agent>, mut wanted: watch::Receiver<bool>) {
    let mut last: Option<i64> = None;
    sleep(FIRST).await;
    loop {
        if !*wanted.borrow_and_update() {
            last = None;
            *agent.update.lock().unwrap() = None;
        } else if last.is_none_or(|last| now().abs_diff(last) >= DAY)
            && let Ok(Ok(found)) = aside("updates", |_| newer()).await
        {
            last = Some(now());
            *agent.update.lock().unwrap() = found;
        }
        tokio::select! {
            changed = wanted.changed() => if changed.is_err() { return },
            () = sleep(STEP) => {}
        }
    }
}

/// Another place for the releases, for tests, as in the install scripts. A process that UAC has
/// raised does not take it: the variable can be from a program without these rights.
pub fn other_releases() -> Option<String> {
    let may = !pocketop_ipc::is_raised();
    may.then(|| env::var("POCKETOP_DOWNLOADS").ok()).flatten()
}

/// The newest version, when it is newer than this program. A release only follows the releases, and
/// a nightly build only the nightly builds.
pub fn newer() -> Result<Option<String>, String> {
    let releases = other_releases().unwrap_or_else(|| RELEASES.into());
    let newest = if env!("CARGO_PKG_VERSION_PRE").is_empty() {
        newest(&format!("{releases}/latest"))?
    } else {
        newest_nightly(&format!("{releases}/download/nightly/VERSION"))?
    };
    Ok(is_newer(&newest, env!("CARGO_PKG_VERSION")).then_some(newest))
}

/// The address of the nightly release has no version, so one of its files says it.
fn newest_nightly(address: &str) -> Result<String, String> {
    let failed = |reason: String| format!("cannot reach {address}: {reason}");
    // GitHub sends the way to another server.
    let mut response = pocketop_alerts::http(TIMEOUT, 5)
        .get(address)
        .header("User-Agent", "pocketop")
        .call()
        .map_err(|error| failed(error.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(failed(status.to_string()));
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(100)
        .read_to_string()
        .map_err(|error| failed(error.to_string()))?;
    Some(text.trim())
        .filter(|version| version.contains("-nightly.") && numbers(version).is_some())
        .map(str::to_owned)
        .ok_or_else(|| format!("{address} does not say which build is the newest"))
}

/// GitHub answers with the address of the newest release, which ends with its version.
fn newest(address: &str) -> Result<String, String> {
    let answer = pocketop_alerts::http(TIMEOUT, 0)
        .head(address)
        // Without the version of this program, which nobody needs to know.
        .header("User-Agent", "pocketop")
        .call()
        .map_err(|error| format!("cannot reach {address}: {error}"))?;
    answer
        .headers()
        .get("Location")
        .and_then(|place| place.to_str().ok()?.rsplit_once("/tag/v"))
        .map(|(_, version)| version)
        .filter(|version| numbers(version).is_some())
        .map(str::to_owned)
        .ok_or_else(|| format!("{address} does not say which release is the newest"))
}

/// Major, minor, patch, night and run of `1.2.3` or `1.2.3-nightly.20261228.11`, and nothing else.
/// A release comes after all nightly builds of its number.
fn numbers(version: &str) -> Option<[u32; 5]> {
    let number = |part: &str| {
        let is_number = part.bytes().all(|byte| byte.is_ascii_digit());
        is_number.then(|| part.parse().ok()).flatten()
    };
    let (release, night) = match version.split_once("-nightly.") {
        Some((release, night)) => (release, Some(night)),
        None => (version, None),
    };
    let mut parts = release.split('.').map(number);
    let [major, minor, patch] = [parts.next()??, parts.next()??, parts.next()??];
    if parts.next().is_some() {
        return None;
    }
    let (day, run) = match night {
        None => (u32::MAX, 0),
        // The first nightly builds had no run number.
        Some(night) => {
            let (day, run) = night.split_once('.').unwrap_or((night, "0"));
            (number(day)?, number(run)?)
        }
    };
    Some([major, minor, patch, day, run])
}

fn is_newer(newest: &str, own: &str) -> bool {
    numbers(newest) > numbers(own)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    #[test]
    fn versions_are_compared_by_number() {
        for (newest, own, expected) in [
            ("0.2.0", "0.1.0", true),
            ("0.10.0", "0.9.9", true),
            ("1.0.0", "0.99.0", true),
            ("0.2.0", "0.2.0", false),
            ("0.1.9", "0.2.0", false),
            ("0.1.1", "0.1.1-nightly.20261227", true),
            ("0.1.0", "0.1.1-nightly.20261227", false),
            (
                "0.1.1-nightly.20261228.11",
                "0.1.1-nightly.20261228.9",
                true,
            ),
            (
                "0.1.1-nightly.20261228.9",
                "0.1.1-nightly.20261228.11",
                false,
            ),
            ("0.1.1-nightly.20261228.11", "0.1.1-nightly.20261227", true),
            ("0.2.1-nightly.20261228.11", "0.2.0", true),
        ] {
            assert_eq!(is_newer(newest, own), expected, "{newest} after {own}");
        }
        for wrong in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.+3",
            "1.2.x",
            "1.2.3-rc",
            "1..3",
            "1.2.3-nightly.",
            "1.2.3-nightly.20261228.",
            "1.2.3-nightly.20261228.1.2",
        ] {
            assert_eq!(numbers(wrong), None, "{wrong}");
        }
    }

    fn asked(
        ask: fn(&str) -> Result<String, String>,
        answer: String,
    ) -> (Result<String, String>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/latest", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let lines = BufReader::new(connection.try_clone().unwrap()).lines();
            let request: Vec<String> = lines
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .collect();
            connection.write_all(answer.as_bytes()).unwrap();
            request.join("\n").to_lowercase()
        });
        (ask(&address), server.join().unwrap())
    }

    fn redirected(location: &str) -> (Result<String, String>, String) {
        let answer = format!("HTTP/1.1 302 Found\r\n{location}Content-Length: 0\r\n\r\n");
        asked(newest, answer)
    }

    #[test]
    fn a_nightly_build_reads_the_version_from_a_file() {
        let file = |status: &str, body: &str| {
            let length = body.len();
            let answer = format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n{body}");
            asked(newest_nightly, answer)
        };
        let (found, request) = file("200 OK", "1.2.3-nightly.20261228.11\n");
        assert_eq!(found.unwrap(), "1.2.3-nightly.20261228.11");
        assert!(request.starts_with("get /latest "), "{request}");
        assert!(!request.contains(env!("CARGO_PKG_VERSION")), "{request}");

        let long = "1".repeat(200);
        for wrong in ["", "1.2.3", "1.2.3-nightly.x", "<html>", &long] {
            assert!(file("200 OK", wrong).0.is_err(), "{wrong}");
        }
        assert!(
            file("404 Not Found", "1.2.3-nightly.20261228.11")
                .0
                .is_err()
        );
    }

    #[test]
    fn only_the_version_of_the_release_is_asked_for() {
        let (found, request) = redirected("Location: https://example.com/releases/tag/v1.2.3\r\n");
        assert_eq!(found.unwrap(), "1.2.3");
        assert!(request.starts_with("head /latest "), "{request}");
        assert!(request.contains("user-agent: pocketop\n") || request.ends_with("pocketop"));
        assert!(!request.contains(env!("CARGO_PKG_VERSION")), "{request}");

        for wrong in [
            "",
            "Location: https://example.com/login\r\n",
            "Location: https://example.com/releases/tag/v1.2.3`reboot`\r\n",
        ] {
            assert!(redirected(wrong).0.is_err(), "{wrong}");
        }
    }
}
