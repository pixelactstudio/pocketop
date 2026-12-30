//! Decides who gets in, and knows who is connected. All rules are here, behind one lock, so two
//! devices cannot use the same code and a revoked device cannot slip through.

use std::cmp::Reverse;
use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use std::{fs, io};

use pocketop_core::protocol::{Device, Permissions, Route};
use pocketop_core::{log, now};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use tokio::sync::oneshot;

use crate::{base64url, name_of, private};

pub const FILE: &str = "devices.json";

pub const CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
const MINUTE: Duration = Duration::from_secs(60);
pub const MAX_FAILURES: usize = 10;
pub const MAX_WAITING: usize = 8;
/// Enough for a few screens, and for connections that the device has lost but the agent has not.
pub const MAX_PER_DEVICE: usize = 4;
/// Addresses with failed attempts to remember, so they cannot fill the memory.
const MAX_ADDRESSES: usize = 1024;
const MAX_NAME: usize = 64;
/// `last_seen` on disk may lag behind this much, so connecting does not write every time.
const SEEN_LAG: i64 = 10 * 60 * 1000;

/// How a device answers the challenge.
#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Answer {
    Pair {
        #[serde(with = "base64url")]
        code: Vec<u8>,
        #[serde(with = "base64url")]
        public_key: Vec<u8>,
        name: String,
        #[serde(with = "base64url")]
        signature: Vec<u8>,
    },
    Hello {
        device: String,
        #[serde(with = "base64url")]
        signature: Vec<u8>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Denied {
    Code,
    Unknown,
    Signature,
    Limit,
    Version,
    /// The agent has a problem of its own. The device only sees that the connection ends.
    #[serde(skip)]
    Broken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub id: String,
    pub name: String,
    #[serde(with = "base64url")]
    public_key: Vec<u8>,
    pub permissions: Permissions,
    /// The network it was paired for.
    #[serde(default = "before_routes")]
    route: Route,
    /// All of the networks it was paired for, by name. Empty from an older version, which only
    /// kept `route`. That stays for going back to one.
    #[serde(default)]
    networks: Vec<String>,
    paired: i64,
    last_seen: Option<i64>,
    /// What the file says about `last_seen`.
    #[serde(skip)]
    written: Option<i64>,
}

/// Older versions did not keep it. Tailscale was the default.
fn before_routes() -> Route {
    Route::Tailscale
}

impl Known {
    fn networks(&self) -> Vec<String> {
        if self.networks.is_empty() {
            return vec![name_of(self.route).into()];
        }
        self.networks.clone()
    }
}

struct Pairing {
    code: [u8; 16],
    networks: Vec<String>,
    permissions: Permissions,
    expires: i64,
    /// Setting the clock back must not make the code live longer.
    opened: Instant,
}

struct Connection {
    number: u64,
    address: IpAddr,
    /// Nothing until it has proven who it is.
    device: Option<String>,
    /// Dropping it ends the connection.
    _cut: oneshot::Sender<()>,
}

pub struct Gate {
    file: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    devices: Vec<Known>,
    pairing: Option<Pairing>,
    /// The oldest one comes first.
    connections: Vec<Connection>,
    last_number: u64,
    /// The latest failed attempts per address.
    failures: HashMap<IpAddr, VecDeque<Instant>>,
}

/// The place of one connection. It is free again when this is dropped.
pub struct Place {
    gate: Arc<Gate>,
    number: u64,
    address: IpAddr,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut state = self.gate.lock();
        let Some(index) = state
            .connections
            .iter()
            .position(|connection| connection.number == self.number)
        else {
            return;
        };
        if let Some(device) = state.connections.remove(index).device {
            self.gate.seen(&mut state, &device);
        }
    }
}

impl Gate {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let file = dir.join(FILE);
        let mut devices: Vec<Known> = match fs::read(&file) {
            Ok(text) => serde_json::from_slice(&text).map_err(|error| {
                format!(
                    "{} is damaged: {error}. Restore it from a backup, or delete it and pair \
                     your devices again.",
                    file.display()
                )
            })?,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(format!("cannot read {}: {error}", file.display())),
        };
        for device in &mut devices {
            device.written = device.last_seen;
        }
        Ok(Self {
            file,
            state: Mutex::new(State {
                devices,
                ..State::default()
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Gives a new connection a place among those that have not proven who they are. The
    /// receiver ends when the connection has to.
    pub fn enter(self: &Arc<Self>, address: IpAddr) -> (Place, oneshot::Receiver<()>) {
        let mut state = self.lock();
        let (cut, is_cut) = oneshot::channel();
        state.last_number += 1;
        let number = state.last_number;
        state.connections.push(Connection {
            number,
            address,
            device: None,
            _cut: cut,
        });
        // When it gets crowded, the address with the most places loses its oldest one. So nobody
        // keeps others out by holding on to places.
        let waiting: Vec<_> = state
            .connections
            .iter()
            .filter(|connection| connection.device.is_none())
            .map(|connection| (connection.address, connection.number))
            .collect();
        if waiting.len() > MAX_WAITING {
            let places = |of| waiting.iter().filter(|(address, _)| *address == of).count();
            let last = waiting
                .iter()
                .max_by_key(|(address, number)| (places(*address), Reverse(*number)));
            if let Some((_, last)) = last {
                state.connections.retain(|other| other.number != *last);
            }
        }
        let place = Place {
            gate: self.clone(),
            number,
            address,
        };
        (place, is_cut)
    }

    /// Lets the connection in if the answer to the challenge is right. Nothing if the device sent
    /// something that is no answer at all.
    pub fn admit(
        &self,
        place: &Place,
        answer: Option<Answer>,
        nonce: &[u8; 32],
        fingerprint: &[u8; 32],
    ) -> Result<Known, Denied> {
        let mut state = self.lock();
        // It may have lost its place in the meantime.
        if !state
            .connections
            .iter()
            .any(|other| other.number == place.number)
        {
            return Err(Denied::Broken);
        }
        let is_blocked = state.is_blocked(place.address);
        let result = match answer {
            None => Err(Denied::Version),
            Some(Answer::Pair { .. }) if is_blocked => Err(Denied::Limit),
            Some(Answer::Pair {
                code,
                public_key,
                name,
                signature,
            }) => {
                let signed = signed_bytes("pair", nonce, fingerprint);
                if !is_name(&name) {
                    Err(Denied::Version)
                } else if !is_signed(&public_key, &signed, &signature) {
                    Err(Denied::Signature)
                } else {
                    self.pair(&mut state, &code, public_key, name)
                }
            }
            // A block does not keep out a device that can prove who it is. Otherwise anyone
            // behind the same address could lock it out.
            Some(Answer::Hello { device, signature }) => {
                let signed = signed_bytes("hello", nonce, fingerprint);
                match state.devices.iter().find(|known| known.id == device) {
                    None => Err(Denied::Unknown),
                    Some(known) if !is_signed(&known.public_key, &signed, &signature) => {
                        Err(Denied::Signature)
                    }
                    Some(known) => Ok(known.clone()),
                }
            }
        };
        let device = match result {
            Ok(device) => device,
            Err(Denied::Broken) => return Err(Denied::Broken),
            Err(_) if is_blocked => return Err(Denied::Limit),
            Err(reason) => {
                state.failed(place.address);
                return Err(reason);
            }
        };

        let mut others = Vec::new();
        for connection in &mut state.connections {
            if connection.number == place.number {
                connection.device = Some(device.id.clone());
            } else if connection.device.as_ref() == Some(&device.id) {
                others.push(connection.number);
            }
        }
        if others.len() >= MAX_PER_DEVICE {
            state
                .connections
                .retain(|connection| connection.number != others[0]);
        }
        self.seen(&mut state, &device.id);
        Ok(device)
    }

    fn pair(
        &self,
        state: &mut State,
        code: &[u8],
        public_key: Vec<u8>,
        name: String,
    ) -> Result<Known, Denied> {
        let (networks, permissions) = match &state.pairing {
            Some(pairing) if pairing.is_open() && pairing.code.ct_eq(code).into() => {
                (pairing.networks.clone(), pairing.permissions)
            }
            _ => return Err(Denied::Code),
        };
        let route = if networks
            .iter()
            .any(|name| name == name_of(Route::Tailscale))
        {
            Route::Tailscale
        } else {
            Route::Lan
        };
        let before = state.devices.clone();
        let device = match state
            .devices
            .iter_mut()
            .find(|known| known.public_key == public_key)
        {
            // It pairs again, for example to get other permissions.
            Some(known) => {
                known.name = name;
                known.permissions = permissions;
                known.route = route;
                known.networks = networks;
                known.paired = now();
                known.last_seen = Some(now());
                known.clone()
            }
            None => {
                let known = Known {
                    id: new_id(),
                    name,
                    public_key,
                    permissions,
                    route,
                    networks,
                    paired: now(),
                    last_seen: Some(now()),
                    written: None,
                };
                state.devices.push(known.clone());
                known
            }
        };
        if let Err(error) = self.save(state) {
            log(&format!(
                "Cannot pair {}: cannot write {}: {error}",
                device.name,
                self.file.display()
            ));
            state.devices = before;
            return Err(Denied::Broken);
        }
        state.pairing = None;
        state.cut(&device.id);
        log(&format!("Paired {} as {}", device.name, device.id));
        Ok(device)
    }

    /// Makes a new code, which replaces the one before.
    pub fn open_pairing(&self, networks: Vec<String>, permissions: Permissions) -> ([u8; 16], i64) {
        let code = random();
        let expires = now() + CODE_LIFETIME.as_millis() as i64;
        self.lock().pairing = Some(Pairing {
            code,
            networks,
            permissions,
            expires,
            opened: Instant::now(),
        });
        (code, expires)
    }

    /// The networks that devices come from, and the one of a pairing that is still open.
    pub fn networks(&self) -> Vec<String> {
        let state = self.lock();
        let pairing = state.pairing.iter().filter(|pairing| pairing.is_open());
        let devices = state.devices.iter().flat_map(Known::networks);
        devices
            .chain(pairing.flat_map(|pairing| pairing.networks.clone()))
            .collect()
    }

    /// The networks that this device uses. Nothing when it is not here.
    pub fn networks_of(&self, id: &str) -> Vec<String> {
        let state = self.lock();
        state.known(id).map_or_else(Vec::new, Known::networks)
    }

    pub fn devices(&self) -> Vec<Device> {
        let state = self.lock();
        let is_online = |id: &str| {
            let mut connections = state.connections.iter();
            connections.any(|connection| connection.device.as_deref() == Some(id))
        };
        state
            .devices
            .iter()
            .map(|known| Device {
                id: known.id.clone(),
                name: known.name.clone(),
                permissions: known.permissions,
                paired: known.paired,
                last_seen: known.last_seen,
                online: is_online(&known.id),
            })
            .collect()
    }

    pub fn permissions(&self, id: &str) -> Option<Permissions> {
        let state = self.lock();
        Some(state.known(id)?.permissions)
    }

    pub fn set_permissions(&self, id: &str, permissions: Permissions) -> Result<(), String> {
        let mut state = self.lock();
        let known = state.devices.iter_mut().find(|known| known.id == id);
        let known = known.ok_or_else(|| unknown(id))?;
        if known.permissions != permissions {
            known.permissions = permissions;
            // The app connects again, and `welcome` tells it what it may do now.
            state.cut(id);
        }
        self.save(&mut state)
            .map_err(|error| self.unsaved("The permissions apply", &error))
    }

    pub fn revoke(&self, id: &str) -> Result<(), String> {
        let mut state = self.lock();
        let count = state.devices.len();
        state.devices.retain(|known| known.id != id);
        if state.devices.len() == count {
            return Err(unknown(id));
        }
        state.cut(id);
        self.save(&mut state)
            .map_err(|error| self.unsaved("The device is locked out", &error))
    }

    fn unsaved(&self, what: &str, error: &io::Error) -> String {
        format!(
            "{what}, but only until the agent restarts, because {} cannot be written: {error}",
            self.file.display()
        )
    }

    fn seen(&self, state: &mut State, id: &str) {
        let now = now();
        let Some(known) = state.devices.iter_mut().find(|known| known.id == id) else {
            return;
        };
        known.last_seen = Some(now);
        if known
            .written
            .is_none_or(|written| (now - written).abs() > SEEN_LAG)
        {
            // Not worth ending a connection for. The next one tries again.
            let _ = self.save(state);
        }
    }

    fn save(&self, state: &mut State) -> io::Result<()> {
        private::write(&self.file, &serde_json::to_vec_pretty(&state.devices)?)?;
        for device in &mut state.devices {
            device.written = device.last_seen;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn expire_pairing(&self) {
        if let Some(pairing) = &mut self.lock().pairing {
            pairing.expires = now() - 1;
        }
    }
}

impl State {
    fn known(&self, id: &str) -> Option<&Known> {
        self.devices.iter().find(|known| known.id == id)
    }

    /// Ends all connections of a device.
    fn cut(&mut self, id: &str) {
        self.connections
            .retain(|connection| connection.device.as_deref() != Some(id));
    }

    fn is_blocked(&self, address: IpAddr) -> bool {
        self.failures.get(&address).is_some_and(|times| {
            times.len() == MAX_FAILURES
                && times[MAX_FAILURES - 1].duration_since(times[0]) < MINUTE
                && times[MAX_FAILURES - 1].elapsed() < MINUTE
        })
    }

    fn failed(&mut self, address: IpAddr) {
        let last = |times: &VecDeque<Instant>| times.back().copied();
        self.failures
            .retain(|_, times| last(times).is_some_and(|last| last.elapsed() < MINUTE));
        if self.failures.len() >= MAX_ADDRESSES && !self.failures.contains_key(&address) {
            let oldest = self.failures.iter().min_by_key(|(_, times)| last(times));
            if let Some(oldest) = oldest.map(|(address, _)| *address) {
                self.failures.remove(&oldest);
            }
        }
        let times = self.failures.entry(address).or_default();
        times.push_back(Instant::now());
        if times.len() > MAX_FAILURES {
            times.pop_front();
        }
        if self.is_blocked(address) {
            log(&format!(
                "{address} failed to prove who it is too often, and has to wait a minute"
            ));
        }
    }
}

impl Pairing {
    fn is_open(&self) -> bool {
        now() < self.expires && self.opened.elapsed() < CODE_LIFETIME
    }
}

fn unknown(id: &str) -> String {
    format!("There is no paired device `{id}`. See `pocketop devices list`.")
}

/// What a device signs. The nonce makes it valid for one connection, the fingerprint for this
/// machine, and the kind for one type of message.
pub fn signed_bytes(kind: &str, nonce: &[u8; 32], fingerprint: &[u8; 32]) -> Vec<u8> {
    [b"pocketop-v1\0", kind.as_bytes(), b"\0", nonce, fingerprint].concat()
}

/// Refuses keys that are no point on the curve, too.
pub fn is_signed(public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, public_key)
        .verify(message, signature)
        .is_ok()
}

/// A name ends up in terminals and lists, so it must not control them or be invisible.
fn is_name(name: &str) -> bool {
    let is_bad = |c: char| {
        c.is_control()
            // Changes the direction of the text, or breaks the line.
            || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(c, '\u{2066}'..='\u{2069}')
    };
    name.chars().count() <= MAX_NAME
        && name.chars().any(char::is_alphanumeric)
        && !name.chars().any(is_bad)
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("the system must have random numbers");
    bytes
}

/// Hexadecimal, because an ID that starts with `-` looks like an option on the command line.
fn new_id() -> String {
    data_encoding::HEXLOWER.encode(&random::<6>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absurd_names_are_refused() {
        for good in [
            "Pixel 9",
            "Zoës Händi (alt)",
            "电话",
            "دستگاه",
            "👨\u{200d}👩 phone",
        ] {
            assert!(is_name(good), "{good}");
        }
        let long = "x".repeat(65);
        for bad in [
            "",
            " ",
            "a\nb",
            "a\u{1b}[2J",
            "a\u{202e}b",
            "\u{200b}",
            &long,
            "a\0",
        ] {
            assert!(!is_name(bad), "{bad:?}");
        }
        assert!(is_name(&"x".repeat(64)));
    }

    #[test]
    fn remembers_a_limited_number_of_addresses() {
        let mut state = State::default();
        let first = IpAddr::from([10, 0, 0, 0]);
        for _ in 0..MAX_FAILURES {
            assert!(!state.is_blocked(first));
            state.failed(first);
        }
        assert!(state.is_blocked(first));
        for number in 0..2 * MAX_ADDRESSES as u32 {
            state.failed(IpAddr::from((number + (11 << 24)).to_be_bytes()));
        }
        assert_eq!(state.failures.len(), MAX_ADDRESSES);
    }
}
