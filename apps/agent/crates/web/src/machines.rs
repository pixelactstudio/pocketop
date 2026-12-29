//! The paired machines of the page: pairing, and `web-machines.json` with the key of this
//! computer for each of them and the address that worked last.

use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use pocketop_core::protocol::{Call, Message, Permissions, Reply, Request};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::timeout;

use crate::dial::{self, Answer, Reason};
use crate::link::{self, clean};
use crate::store::{Store, new_id};
use crate::{Server, live};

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
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    machines: Vec<Machine>,
}

impl Machine {
    /// What the page gets to know. Never the key.
    pub fn public(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "hosts": self.hosts })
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

/// Why pairing did not work.
pub enum NotPaired {
    /// The link is one of this computer.
    Own,
    Refused(Reason),
    /// A file of the page cannot be used.
    State(String),
}

/// Pairs with the machine of this link, with a key of its own.
pub async fn pair(server: &Server, link: &str) -> Result<Machine, NotPaired> {
    let link = link::parse(link).map_err(NotPaired::Refused)?;
    let host_name = clean(&server.host_name);
    if link.name == host_name && is_listened_on(server, &link.hosts).await {
        return Err(NotPaired::Own);
    }
    let fingerprint = BASE64URL_NOPAD.encode(&link.fingerprint);
    // The same key again, so that the machine knows it is the same device.
    let known = server.store.machine_with(&fingerprint);
    let key = match known.map_err(NotPaired::State)? {
        Some(known) => known.key,
        None => dial::new_key().map_err(NotPaired::Refused)?,
    };
    // The agent takes 64 characters.
    let name: String = host_name.chars().take(55).collect();
    let name = format!("{name}, browser");
    let answer = Answer::Pair {
        code: &link.code,
        name: &name,
    };
    let dial = server.times.dial;
    let connected = dial::connect(&link.hosts, link.fingerprint, &key, answer, dial)
        .await
        .map_err(NotPaired::Refused)?;
    let machine = Machine {
        id: String::new(),
        name: link.name,
        fingerprint,
        hosts: link.hosts,
        device: connected.welcome.device,
        key,
        last: Some(connected.host),
    };
    server.store.keep_machine(machine).map_err(NotPaired::State)
}

/// Whether the agent of this computer listens for devices on one of these addresses.
async fn is_listened_on(server: &Server, hosts: &[String]) -> bool {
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
                return status.address;
            }
        }
        None
    };
    let addresses = timeout(Duration::from_secs(1), ask).await.ok().flatten();
    addresses.is_some_and(|addresses| {
        let mut addresses = addresses.split(", ");
        addresses.any(|address| hosts.iter().any(|host| host == address))
    })
}

/// What the machine allows this browser, and no more than the login may do.
pub fn both(machine: Permissions, login: Permissions) -> Permissions {
    Permissions {
        kill: machine.kill && login.kill,
        services: machine.services && login.services,
        alerts: machine.alerts && login.alerts,
        logs: machine.logs && login.logs,
        settings: machine.settings && login.settings,
    }
}

impl Store {
    fn machines_file<T>(&self, change: impl FnOnce(&mut Vec<Machine>) -> T) -> Result<T, String> {
        self.change(FILE, "add your machines again", |data: &mut Data| {
            change(&mut data.machines)
        })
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

    /// Adds a machine, which gets an ID. One that is paired again keeps its entry, with its ID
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

    pub fn reached(&self, id: &str, host: &str) -> Result<(), String> {
        self.machines_file(|machines| {
            if let Some(one) = machines.iter_mut().find(|one| one.id == id) {
                one.last = Some(host.to_owned());
            }
        })
    }
}
