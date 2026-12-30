//! What the page can add without typing: machines of Tailscale where something answers on the port
//! of the agent, and the hosts of the SSH config.

use std::fs::{self, File};
use std::io::Read;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use futures_util::future::join_all;
use pocketop_remote::Found;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

use crate::link::clean;
use crate::{Server, ssh};

/// Where agents listen for devices, when nobody chose another port.
pub const AGENT_PORT: u16 = 7677;
/// Together they stay below the 4 seconds that the page is promised.
const TAILNET: Duration = Duration::from_secs(2);
const PROBE: Duration = Duration::from_millis(1500);
const CONFIG: Duration = Duration::from_secs(1);
/// Machines that are tried at once.
const MOST_PROBED: usize = 64;
/// Of the SSH config: files that are included, one in the other and in total, bytes of each, and
/// names.
const MOST_DEEP: u32 = 4;
const MOST_FILES: usize = 64;
const MOST_BYTES: u64 = 256 << 10;
const MOST_HOSTS: usize = 200;
/// Hosts that everybody has in their SSH config, and that are no machine to look at.
const GIT: [&str; 8] = [
    "github.com",
    "ssh.github.com",
    "gitlab.com",
    "altssh.gitlab.com",
    "bitbucket.org",
    "codeberg.org",
    "git.sr.ht",
    "ssh.dev.azure.com",
];

/// The machines of Tailscale that are on. None when it cannot say in time.
pub async fn listed(server: &Server) -> Vec<Found> {
    let tailnet = server.tailnet.clone();
    let listed = timeout(TAILNET, spawn_blocking(move || tailnet())).await;
    listed.ok().and_then(Result::ok).unwrap_or_default()
}

/// Where its agent would be.
pub fn address(server: &Server, found: &Found) -> String {
    SocketAddr::new(found.address, server.agent_port).to_string()
}

/// The answer of `GET /api/found`, without what the page has already.
pub async fn all(server: &Server) -> Result<Value, String> {
    let hidden = server.store.is_hidden()?;
    let machines = server.store.machines()?;
    let tailscale = async {
        let listed = listed(server).await.into_iter().take(MOST_PROBED);
        let probes = listed.map(|one| {
            let host = address(server, &one);
            let is_new = !machines.iter().any(|known| known.hosts.contains(&host));
            async move {
                let answers =
                    is_new && matches!(timeout(PROBE, TcpStream::connect(&host)).await, Ok(Ok(_)));
                answers.then(|| json!({ "name": clean(&one.name), "host": host }))
            }
        });
        let answered = join_all(probes).await.into_iter();
        answered.flatten().collect::<Vec<_>>()
    };
    let config = async {
        let folder = server.ssh_folder.clone();
        let read =
            spawn_blocking(move || folder.map_or_else(Vec::new, |folder| ssh_hosts(&folder)));
        let read = timeout(CONFIG, read).await;
        read.ok().and_then(Result::ok).unwrap_or_default()
    };
    let (tailscale, names) = tokio::join!(tailscale, config);
    let ssh: Vec<Value> = names
        .into_iter()
        .filter(|name| !machines.iter().any(|one| one.ssh.as_ref() == Some(name)))
        .map(|name| json!({ "name": name }))
        .collect();
    Ok(json!({ "this": hidden, "tailscale": tailscale, "ssh": ssh }))
}

/// The hosts of `config` in the SSH folder of the user.
fn ssh_hosts(folder: &Path) -> Vec<String> {
    let mut files = 0;
    let mut included = |pattern: &str| {
        // Relative to the SSH folder, which is in the home folder.
        let path = match (pattern.strip_prefix("~/"), folder.parent()) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => folder.join(pattern),
        };
        let mut texts = Vec::new();
        for path in matching(&path) {
            if files == MOST_FILES {
                break;
            }
            files += 1;
            texts.extend(read(&path));
        }
        texts
    };
    let mut found = Vec::new();
    if let Some(text) = read(&folder.join("config")) {
        names(&text, &mut included, 0, &mut found);
    }
    found
}

/// Only a file: reading a pipe could wait for ever.
fn read(path: &Path) -> Option<String> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MOST_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The files of an `Include`, which may have `*` and `?` in the name of the file.
fn matching(path: &Path) -> Vec<std::path::PathBuf> {
    let pattern = path.file_name().and_then(|name| name.to_str());
    let Some((pattern, folder)) = pattern
        .filter(|name| name.contains(['*', '?']))
        .zip(path.parent())
    else {
        return vec![path.to_owned()];
    };
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // As in a shell, a hidden file has to be named.
            (!name.starts_with('.') || pattern.starts_with('.'))
                && matches(pattern.as_bytes(), name.as_bytes())
        })
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

fn matches(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => (0..=name.len()).any(|skip| matches(rest, &name[skip..])),
        Some((&wanted, rest)) => name.split_first().is_some_and(|(&first, name)| {
            (wanted == b'?' || wanted == first) && matches(rest, name)
        }),
    }
}

/// Adds the names of the `Host` lines of an SSH config to `found`, in their order. `included` gives
/// the texts of the files of an `Include`.
fn names(
    text: &str,
    included: &mut impl FnMut(&str) -> Vec<String>,
    deep: u32,
    found: &mut Vec<String>,
) {
    let is_between = |c: char| c.is_whitespace() || c == '=';
    let is_git = |name: &str| GIT.iter().any(|git| name.eq_ignore_ascii_case(git));
    // Where the names of the last `Host` line start.
    let mut block = found.len();
    for line in text.lines() {
        let (keyword, rest) = line.trim().split_once(is_between).unwrap_or_default();
        let mut arguments = rest
            .trim_start_matches(is_between)
            .split_whitespace()
            .take_while(|one| !one.starts_with('#'))
            .map(|one| one.trim_matches('"'));
        if keyword.eq_ignore_ascii_case("host") {
            block = found.len();
            for name in arguments {
                // Only names that can be added, so no patterns.
                let is_alias =
                    !name.contains(['@', ':']) && ssh::destination(name).is_some() && !is_git(name);
                if is_alias && found.len() < MOST_HOSTS && !found.iter().any(|one| one == name) {
                    found.push(name.to_owned());
                }
            }
        } else if keyword.eq_ignore_ascii_case("hostname") {
            // Such as a second account at one of them, under a name of its own.
            if arguments.any(is_git) {
                found.truncate(block);
            }
        } else if keyword.eq_ignore_ascii_case("include") && deep < MOST_DEEP {
            for pattern in arguments {
                for text in included(pattern) {
                    names(&text, included, deep + 1, found);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_hosts_of_an_ssh_config() {
        let config = "
# Host no
Host carbon box.lan  # a comment
  User me
host=Zeus
HOST * !bad what? me@there -oX a:1 \"quoted\"
Host github.com gitlab.com bitbucket.org
Host work-code
  HostName GitHub.com
  User git
Host atlas carbon
  HostName 10.0.0.7
Include more
Host last
";
        let mut included = |pattern: &str| {
            assert_eq!(pattern, "more");
            vec!["Host inner carbon\n".to_owned()]
        };
        let mut found = Vec::new();
        names(config, &mut included, 0, &mut found);
        assert_eq!(
            found,
            [
                "carbon", "box.lan", "Zeus", "quoted", "atlas", "inner", "last"
            ]
        );

        // One that includes itself ends.
        let mut forever = |_: &str| vec!["Include again\nHost a\n".to_owned()];
        let mut found = Vec::new();
        names("Include again", &mut forever, 0, &mut found);
        assert_eq!(found, ["a"]);
    }

    #[test]
    fn follows_the_includes_of_a_folder() {
        let dir = crate::tests::Directory::new();
        let folder = dir.0.join(".ssh");
        fs::create_dir_all(folder.join("config.d")).unwrap();
        let write = |name: &str, text: &str| fs::write(folder.join(name), text).unwrap();
        write(
            "config",
            "Include config.d/*.conf ~/.ssh/other none\nHost last\n",
        );
        write("config.d/b.conf", "Host b\n");
        write("config.d/a.conf", "Host a\n");
        write("config.d/.hidden.conf", "Host hidden\n");
        write("config.d/c.txt", "Host c\n");
        write("other", "Host other\n");
        assert_eq!(ssh_hosts(&folder), ["a", "b", "other", "last"]);
        assert!(ssh_hosts(&dir.0.join("none")).is_empty());
        assert!(matches(b"a*b?", b"axxbc"));
        assert!(!matches(b"a*b?", b"axxb"));
    }
}
