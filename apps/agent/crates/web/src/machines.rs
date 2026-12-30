//! The machines of the page: how one is added, and `web-machines.json` with the key of this
//! computer for each of them and the address that worked last.

use std::iter;
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use pocketop_core::protocol::{Call, Message, Reply, Request};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{Instant, timeout, timeout_at};

use crate::dial::{self, Answer, Reason};
use crate::link::{self, MAX_HOSTS, clean};
use crate::store::{Store, new_id};
use crate::{Server, found, live};

pub const FILE: &str = "web-machines.json";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    /// 16 letters or digits, the name in the addresses of the page.
    pub id: String,
    pub name: String,
    /// SHA-256 of its certificate, base64url.
    pub fingerprint: String,
    /// `host:port`, in the order to try them.
    pub hosts: Vec<String>,
    /// The ID that the machine gave this browser.
    pub device: String,
    /// The key that signs for this machine only, PKCS#8 as base64url.
    pub key: String,
    /// The address that worked last.
    pub last: Option<String>,
    /// It let this computer in without pairing. It keeps nothing about that, so it is asked the
    /// same way each time.
    #[serde(default)]
    pub joined: bool,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    machines: Vec<Machine>,
    /// This computer is left out of the list.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hidden: bool,
}

impl Machine {
    /// What the page gets to know. Never the key.
    pub fn public(&self) -> Value {
        let mut known = json!({ "id": self.id, "name": self.name, "hosts": self.hosts });
        if self.joined {
            known["joined"] = json!(true);
        }
        known
    }

    /// The address that worked last first, then the others.
    pub fn order(&self) -> Vec<String> {
        let mut hosts = self.hosts.clone();
        if let Some(last) = &self.last {
            hosts.sort_by_key(|host| host != last);
        }
        hosts
    }
}

/// The addresses to keep: the one that worked first, then those that the machine names. When it
/// names none, as an older one does, those from `before` stay.
pub fn hosts_after(worked: &str, named: &[String], before: &[String]) -> Vec<String> {
    if named.is_empty() {
        return before.to_vec();
    }
    let others = named.iter().map(String::as_str);
    iter::once(worked)
        .chain(others.filter(|host| *host != worked))
        .take(MAX_HOSTS)
        .map(str::to_owned)
        .collect()
}

/// Why a machine could not be added.
pub enum NotPaired {
    /// It is this computer.
    Own,
    Refused(Reason),
    /// A file of the page cannot be used.
    State(String),
}

/// Pairs with the machine of this link, with a key of its own.
pub async fn pair(server: &Server, link: &str) -> Result<Machine, NotPaired> {
    let link = link::parse(link).map_err(NotPaired::Refused)?;
    if link.name == clean(&server.host_name) && is_listened_on(server, &link.hosts).await {
        return Err(NotPaired::Own);
    }
    let fingerprint = BASE64URL_NOPAD.encode(&link.fingerprint);
    // The same key again, so that the machine knows it is the same device.
    let known = server.store.machine_with(&fingerprint);
    let key = key_for(known.map_err(NotPaired::State)?.as_ref())?;
    let answer = Answer::Pair {
        code: &link.code,
        name: &browser_name(server),
    };
    let dial = server.times.dial;
    let connected = dial::connect(&link.hosts, link.fingerprint, &key, answer, dial)
        .await
        .map_err(NotPaired::Refused)?;
    let machine = Machine {
        id: String::new(),
        name: link.name,
        fingerprint,
        hosts: hosts_after(&connected.host, &connected.welcome.hosts, &link.hosts),
        device: connected.welcome.device,
        key,
        last: Some(connected.host),
        joined: false,
    };
    server.store.keep_machine(machine).map_err(NotPaired::State)
}

/// Adds a machine of Tailscale that lets this computer in without pairing.
pub async fn join(server: &Server, host: &str) -> Result<Machine, NotPaired> {
    let offline = NotPaired::Refused(Reason::Offline);
    let deadline = Instant::now() + server.times.dial;
    // Only one that Tailscale names right now. Nothing is dialed just because the page says so.
    let listed = found::listed(server).await;
    let Some(one) = listed
        .into_iter()
        .find(|one| found::address(server, one) == host)
    else {
        return Err(offline);
    };
    let opened = match timeout_at(deadline, dial::look(host.to_owned())).await {
        Ok(opened) => opened.map_err(NotPaired::Refused)?,
        Err(_) => return Err(offline),
    };
    let fingerprint = BASE64URL_NOPAD.encode(&opened.fingerprint);
    let own = own_status(server).await.and_then(|own| own.fingerprint);
    if own.is_some_and(|own| own == fingerprint) {
        return Err(NotPaired::Own);
    }
    let known = server.store.machine_with(&fingerprint);
    let known = known.map_err(NotPaired::State)?;
    let key = key_for(known.as_ref())?;
    let name = browser_name(server);
    let join = dial::greet(opened, &key, Answer::Join { name: &name });
    let connected = match timeout_at(deadline, join).await {
        Ok(connected) => connected.map_err(NotPaired::Refused)?,
        Err(_) => return Err(offline),
    };
    let welcome = connected.welcome;
    let before: Vec<String> = iter::once(connected.host.clone())
        .chain(known.iter().flat_map(|known| known.hosts.clone()))
        .collect();
    let name = Some(welcome.host_name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| clean(&one.name));
    let machine = Machine {
        id: String::new(),
        name,
        fingerprint,
        hosts: hosts_after(&connected.host, &welcome.hosts, &before),
        // A machine that still knows this computer as paired says the same ID again.
        joined: known
            .as_ref()
            .is_none_or(|known| known.joined || known.device != welcome.device),
        device: welcome.device,
        key,
        last: Some(connected.host),
    };
    server.store.keep_machine(machine).map_err(NotPaired::State)
}

/// The key that the entry has, or a new one.
fn key_for(known: Option<&Machine>) -> Result<String, NotPaired> {
    match known {
        Some(known) => Ok(known.key.clone()),
        None => dial::new_key().map_err(NotPaired::Refused),
    }
}

/// How the machine lists this browser.
pub fn browser_name(server: &Server) -> String {
    // The agent takes 64 characters.
    let name: String = clean(&server.host_name).chars().take(55).collect();
    format!("{name}, browser")
}

/// What the agent of this computer says about how devices reach it.
struct Own {
    address: Option<String>,
    fingerprint: Option<String>,
}

async fn own_status(server: &Server) -> Option<Own> {
    let ask = async {
        let mut child = live::api(server).ok()?;
        let mut stdin = child.stdin.take()?;
        let call = Call {
            id: 1,
            request: Request::Status,
        };
        let mut line = serde_json::to_string(&call).ok()?;
        line.push('\n');
        stdin.write_all(line.as_bytes()).await.ok()?;
        stdin.flush().await.ok()?;
        let mut lines = BufReader::new(child.stdout.take()?).lines();
        while let Some(line) = lines.next_line().await.ok()? {
            let reply = serde_json::from_str(&line);
            if let Ok(Message::Reply { id: 1, reply }) = reply {
                let Reply::Status(status) = reply else {
                    return None;
                };
                return Some(Own {
                    address: status.address,
                    fingerprint: status.fingerprint,
                });
            }
        }
        None
    };
    timeout(Duration::from_secs(1), ask).await.ok().flatten()
}

/// Whether the agent of this computer listens for devices on one of these addresses.
async fn is_listened_on(server: &Server, hosts: &[String]) -> bool {
    let addresses = own_status(server).await.and_then(|own| own.address);
    addresses.is_some_and(|addresses| {
        let mut addresses = addresses.split(", ");
        addresses.any(|address| hosts.iter().any(|host| host == address))
    })
}

impl Store {
    fn machines_data<T>(&self, change: impl FnOnce(&mut Data) -> T) -> Result<T, String> {
        self.change(FILE, "add your machines again", change)
    }

    fn machines_file<T>(&self, change: impl FnOnce(&mut Vec<Machine>) -> T) -> Result<T, String> {
        self.machines_data(|data| change(&mut data.machines))
    }

    pub fn machines(&self) -> Result<Vec<Machine>, String> {
        self.machines_file(|machines| machines.clone())
    }

    pub fn machine(&self, id: &str) -> Result<Option<Machine>, String> {
        self.machines_file(|machines| machines.iter().find(|one| one.id == id).cloned())
    }

    pub fn machine_with(&self, fingerprint: &str) -> Result<Option<Machine>, String> {
        self.machines_file(|machines| {
            let mut all = machines.iter();
            all.find(|one| one.fingerprint == fingerprint).cloned()
        })
    }

    /// Adds a machine, which gets an ID. One that is added again keeps its entry, with its ID
    /// and its name.
    pub fn keep_machine(&self, machine: Machine) -> Result<Machine, String> {
        self.machines_file(|machines| {
            let mut all = machines.iter_mut();
            match all.find(|one| one.fingerprint == machine.fingerprint) {
                Some(known) => {
                    *known = Machine {
                        id: known.id.clone(),
                        name: known.name.clone(),
                        ..machine
                    };
                    known.clone()
                }
                None => {
                    let machine = Machine {
                        id: new_id(),
                        ..machine
                    };
                    machines.push(machine.clone());
                    machine
                }
            }
        })
    }

    /// False when there is no such machine.
    pub fn rename_machine(&self, id: &str, name: &str) -> Result<bool, String> {
        self.machines_file(|machines| {
            let found = machines.iter_mut().find(|one| one.id == id);
            found.map(|one| name.clone_into(&mut one.name)).is_some()
        })
    }

    /// Forgets the machine and the key for it. False when there is no such machine.
    pub fn forget_machine(&self, id: &str) -> Result<bool, String> {
        self.machines_file(|machines| {
            let count = machines.len();
            machines.retain(|one| one.id != id);
            machines.len() < count
        })
    }

    /// The machine answered at `host`, and named the addresses where it can be reached now.
    pub fn reached(&self, id: &str, host: &str, named: &[String]) -> Result<(), String> {
        self.machines_file(|machines| {
            if let Some(one) = machines.iter_mut().find(|one| one.id == id) {
                one.hosts = hosts_after(host, named, &one.hosts);
                one.last = Some(host.to_owned());
            }
        })
    }

    pub fn is_hidden(&self) -> Result<bool, String> {
        self.machines_data(|data| data.hidden)
    }

    /// Leaves this computer out of the list, or not. True when that changed.
    pub fn hide(&self, hidden: bool) -> Result<bool, String> {
        self.machines_data(|data| std::mem::replace(&mut data.hidden, hidden) != hidden)
    }
}
