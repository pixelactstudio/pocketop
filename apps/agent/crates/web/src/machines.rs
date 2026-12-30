//! The machines of the page: how one is added, and `web-machines.json` with the key of this
//! computer for each of them, the address that worked last, and the way over SSH.

use std::iter;
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use futures_util::{SinkExt, StreamExt};
use pocketop_core::protocol::{Call, Message, Reply, Request};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{Instant, timeout, timeout_at};
use tokio_tungstenite::tungstenite::Message as Frame;

use crate::dial::{self, Answer, Connected, Reason};
use crate::link::{self, MAX_HOSTS, clean};
use crate::store::{Store, new_id};
use crate::{Server, found, live};

pub const FILE: &str = "web-machines.json";
/// To find out whether two are the same machine. The page waits meanwhile.
const COMPARE: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    /// 16 letters or digits, the name in the addresses of the page.
    pub id: String,
    pub name: String,
    /// SHA-256 of its certificate, base64url. Empty while it is only known over SSH and has not
    /// said it.
    pub fingerprint: String,
    /// `host:port`, in the order to try them.
    pub hosts: Vec<String>,
    /// The ID that the machine gave this browser.
    pub device: String,
    /// The key that signs for this machine only, PKCS#8 as base64url.
    pub key: String,
    /// The address that worked last.
    pub last: Option<String>,
    /// Where SSH reaches it, such as `me@box:2222`.
    #[serde(default)]
    pub ssh: Option<String>,
    /// It let this computer in without pairing. It keeps nothing about that, so it is asked the
    /// same way each time.
    #[serde(default)]
    pub joined: bool,
    /// The user has said that it is not the machine of the list that it says to be over SSH.
    #[serde(default)]
    pub apart: bool,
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
        let mut known = json!({ "id": self.id, "name": self.name });
        if !self.hosts.is_empty() {
            known["hosts"] = json!(self.hosts);
        }
        if let Some(ssh) = &self.ssh {
            known["ssh"] = json!(ssh);
        }
        if self.joined {
            known["joined"] = json!(true);
        }
        known
    }

    /// Whether it has proved that it has this certificate: only then there is a key for it.
    fn has_shown(&self, fingerprint: &str) -> bool {
        !self.key.is_empty() && self.fingerprint == fingerprint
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

/// What a machine said about itself over SSH.
pub struct Said {
    pub fingerprint: String,
    /// When its agent started, in Unix milliseconds.
    pub started: i64,
}

/// Connects to a machine at its addresses, as the device that it knows.
pub async fn reach(server: &Server, far: &Machine) -> Result<Connected, Reason> {
    let fingerprint = BASE64URL_NOPAD.decode(far.fingerprint.as_bytes()).ok();
    let fingerprint = fingerprint.and_then(|bytes| bytes.try_into().ok());
    let fingerprint = fingerprint.ok_or(Reason::Failed)?;
    let name = browser_name(server);
    let answer = if far.joined {
        Answer::Join { name: &name }
    } else {
        Answer::Hello {
            device: &far.device,
        }
    };
    let patience = server.times.dial;
    dial::connect(&far.order(), fingerprint, &far.key, answer, patience).await
}

/// When the agent at the other end started.
async fn started(socket: &mut dial::Socket) -> Option<i64> {
    let call = Call {
        id: 1,
        request: Request::Status,
    };
    let call = serde_json::to_string(&call).ok()?;
    socket.send(Frame::text(call)).await.ok()?;
    loop {
        match socket.next().await?.ok()? {
            Frame::Text(text) => {
                let message: Value = serde_json::from_str(&text).ok()?;
                if message["type"] == "reply" && message["id"] == 1 {
                    return message["reply"]["value"]["started"].as_i64();
                }
            }
            Frame::Ping(_) | Frame::Pong(_) => {}
            _ => return None,
        }
    }
}

/// Whether what says over SSH that it is `known` is that machine. Anybody can learn a certificate,
/// but the millisecond in which the agent started is only told to those whom it lets in. So this asks
/// `known` itself, whose certificate is pinned.
pub async fn is_same(server: &Server, known: &Machine, said: Option<i64>) -> bool {
    if said.is_none() || known.key.is_empty() || known.hosts.is_empty() {
        return false;
    }
    let ask = async {
        let mut connected = reach(server, known).await.ok()?;
        started(&mut connected.socket).await
    };
    matches!(timeout(COMPARE, ask).await, Ok(found) if found == said)
}

/// The ID of the entry that has only SSH and is the machine of this connection, as in [`is_same`].
async fn over_ssh(server: &Server, fingerprint: &str, socket: &mut dial::Socket) -> Option<String> {
    let said: Vec<(String, i64)> = {
        let said = server.said.lock().unwrap();
        let same = said
            .iter()
            .filter(|(_, one)| one.fingerprint == fingerprint);
        same.map(|(id, one)| (id.clone(), one.started)).collect()
    };
    if said.is_empty() {
        return None;
    }
    // Short, as the request that adds a machine has to be answered in time.
    let ask = timeout(Duration::from_secs(1), started(socket));
    let started = ask.await.ok()??;
    let mut said = said.into_iter();
    said.find(|(_, one)| *one == started).map(|(id, _)| id)
}

/// Another one than `id` with this certificate: one that has shown it before one that only said so.
fn position_of_other(machines: &[Machine], id: &str, fingerprint: &str) -> Option<usize> {
    let others = machines.iter().enumerate().filter(|(_, one)| {
        // Two that have not said theirs are not the same one.
        !fingerprint.is_empty() && one.fingerprint == fingerprint && one.id != id
    });
    let first = others.min_by_key(|(_, one)| one.key.is_empty());
    first.map(|(index, _)| index)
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
    let known = known.map_err(NotPaired::State)?;
    let key = key_for(known.as_ref())?;
    let answer = Answer::Pair {
        code: &link.code,
        name: &browser_name(server),
    };
    let dial = server.times.dial;
    let mut connected = dial::connect(&link.hosts, link.fingerprint, &key, answer, dial)
        .await
        .map_err(NotPaired::Refused)?;
    let same = match known {
        Some(_) => None,
        None => over_ssh(server, &fingerprint, &mut connected.socket).await,
    };
    let machine = Machine {
        id: String::new(),
        name: link.name,
        fingerprint,
        hosts: hosts_after(&connected.host, &connected.welcome.hosts, &link.hosts),
        device: connected.welcome.device,
        key,
        last: Some(connected.host),
        ssh: None,
        joined: false,
        apart: false,
    };
    let kept = server.store.keep_machine(machine, same.as_deref());
    kept.map_err(NotPaired::State)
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
    let mut connected = match timeout_at(deadline, join).await {
        Ok(connected) => connected.map_err(NotPaired::Refused)?,
        Err(_) => return Err(offline),
    };
    let same = match known {
        Some(_) => None,
        None => over_ssh(server, &fingerprint, &mut connected.socket).await,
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
        ssh: None,
        apart: false,
    };
    let kept = server.store.keep_machine(machine, same.as_deref());
    kept.map_err(NotPaired::State)
}

/// The key that the entry has, or a new one.
fn key_for(known: Option<&Machine>) -> Result<String, NotPaired> {
    match known.filter(|known| !known.key.is_empty()) {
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

impl Server {
    /// One of the list, or one that waits for its first answer over SSH.
    pub fn machine(&self, id: &str) -> Result<Option<Machine>, String> {
        let waiting = self.waiting.lock().unwrap().get(id).cloned();
        waiting.map_or_else(|| self.store.machine(id), |one| Ok(Some(one)))
    }

    /// The machine that SSH reaches at `destination`, and whether it is new. A new one only waits for
    /// a connection, which can ask for a password, and is in no list until Pocketop answers there.
    pub fn add_ssh(&self, destination: &str, name: &str) -> Result<(Machine, bool), String> {
        let is_it = |one: &Machine| one.ssh.as_deref() == Some(destination);
        let mut waiting = self.waiting.lock().unwrap();
        if let Some(known) = self.store.machines()?.into_iter().find(is_it) {
            return Ok((known, false));
        }
        if let Some(again) = waiting.values().find(|one| is_it(one)) {
            return Ok((again.clone(), true));
        }
        let machine = Machine {
            id: new_id(),
            name: name.to_owned(),
            fingerprint: String::new(),
            hosts: Vec::new(),
            device: String::new(),
            key: String::new(),
            last: None,
            ssh: Some(destination.to_owned()),
            joined: false,
            apart: false,
        };
        waiting.insert(machine.id.clone(), machine.clone());
        Ok((machine, true))
    }

    /// Pocketop has answered there over SSH, so it is one of the list from now on.
    pub fn has_answered(&self, id: &str) -> Result<(), String> {
        let mut waiting = self.waiting.lock().unwrap();
        // Kept before it stops waiting, so that a file that cannot be written loses nothing.
        if let Some(machine) = waiting.get(id) {
            self.store.keep_ssh(machine.clone())?;
            waiting.remove(id);
        }
        Ok(())
    }

    /// Forgets the machine, also one that waits. False when there is no such machine.
    pub fn forget_machine(&self, id: &str) -> Result<bool, String> {
        self.said.lock().unwrap().remove(id);
        let mut waiting = self.waiting.lock().unwrap();
        Ok(waiting.remove(id).is_some() || self.store.forget_machine(id)?)
    }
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

    /// The one with this certificate that has shown it, so not one that only said so over SSH.
    pub fn machine_with(&self, fingerprint: &str) -> Result<Option<Machine>, String> {
        self.machines_file(|machines| {
            let mut all = machines.iter();
            all.find(|one| one.has_shown(fingerprint)).cloned()
        })
    }

    /// Another one than `id` with this certificate, also when it only said so.
    pub fn other_with(&self, id: &str, fingerprint: &str) -> Result<Option<Machine>, String> {
        self.machines_file(|machines| {
            position_of_other(machines, id, fingerprint).map(|other| machines[other].clone())
        })
    }

    /// Adds a machine, which gets an ID. One that is added again keeps its entry, with its ID,
    /// its name and its way over SSH. So does `same`, the entry that had only SSH until now.
    pub fn keep_machine(&self, machine: Machine, same: Option<&str>) -> Result<Machine, String> {
        self.machines_file(|machines| {
            let shown = machines
                .iter()
                .position(|one| one.has_shown(&machine.fingerprint));
            let known = shown.or_else(|| {
                let mut all = machines.iter();
                all.position(|one| one.key.is_empty() && Some(one.id.as_str()) == same)
            });
            match known.map(|index| &mut machines[index]) {
                Some(known) => {
                    *known = Machine {
                        id: known.id.clone(),
                        name: known.name.clone(),
                        ssh: machine.ssh.or_else(|| known.ssh.clone()),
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

    /// Keeps a machine that has answered over SSH.
    fn keep_ssh(&self, machine: Machine) -> Result<(), String> {
        self.machines_file(|machines| machines.push(machine))
    }

    /// Notes the certificate that a machine named over SSH. When another entry has it, that one
    /// gets the way over SSH, this one is gone, and the ID of the other one is returned. Before that,
    /// it `is_proven` by [`is_same`], or the user has agreed, see [`crate::ssh::is_same`].
    pub fn seen_over_ssh(
        &self,
        id: &str,
        fingerprint: &str,
        is_proven: bool,
    ) -> Result<Option<String>, String> {
        self.machines_file(|machines| {
            let index = machines.iter().position(|one| one.id == id)?;
            // With a key, the certificate is pinned, and a program over SSH cannot change that.
            let one = &machines[index];
            if fingerprint.is_empty() || !one.key.is_empty() || (one.apart && !is_proven) {
                return None;
            }
            let Some(other) = position_of_other(machines, id, fingerprint) else {
                fingerprint.clone_into(&mut machines[index].fingerprint);
                return None;
            };
            machines[other].ssh = machines[index].ssh.clone();
            let to = machines[other].id.clone();
            machines.remove(index);
            Some(to)
        })
    }

    /// The user does not take it for the machine that it says to be.
    pub fn keep_apart(&self, id: &str) -> Result<(), String> {
        self.machines_file(|machines| {
            if let Some(one) = machines.iter_mut().find(|one| one.id == id) {
                one.apart = true;
                one.fingerprint.clear();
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
