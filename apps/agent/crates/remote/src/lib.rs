//! Access from paired devices. The format is described in docs/protocol.md.

mod connection;
mod gate;
pub mod helper;
mod identity;
mod interface;
pub mod private;
mod providers;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;

use std::fmt::Write;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use futures_util::future::select_all;
use pocketop_config::People;
use pocketop_core::log;
use pocketop_core::protocol::{Device, Pairing, PairingNetwork, Permissions, Route};
use pocketop_ipc::Session;
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::{Notify, mpsc};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{interval, sleep};

use connection::{Peer, TIMES, Times};
use gate::Gate;
pub use gate::signed_bytes;
use identity::Identity;
use interface::Interface;
pub use interface::addresses;
use providers::Provider;
pub use providers::{Found, tailscale};

/// How often to look whether an interface has another address, such as in another network, and which
/// networks are still needed.
const RECHECK: Duration = Duration::from_secs(15);

/// The server for paired devices. Dropping it closes all connections.
pub struct Remote {
    shared: Arc<Shared>,
    task: JoinHandle<()>,
}

struct Shared {
    gate: Arc<Gate>,
    identity: Identity,
    host_name: String,
    sessions: mpsc::Sender<Session>,
    times: Times,
    config: pocketop_config::Remote,
    people: People,
    providers: Vec<Provider>,
    /// Why this machine may be a copy of another one.
    copy: Option<String>,
    /// Locked before the gate, never after it.
    networks: Mutex<Vec<Network>>,
    /// Somebody paired or was removed, so other networks can be needed.
    changed: Notify,
}

/// A network to listen on.
struct Network {
    /// `tailscale`, `lan` or the name of an interface.
    wanted: String,
    /// The one that was found last.
    interface: Option<Interface>,
    /// None while there is a problem.
    listeners: Vec<Arc<TcpListener>>,
    addresses: Vec<SocketAddr>,
    /// Why it does not listen right now, for example because the interface is gone.
    problem: Option<String>,
}

impl Remote {
    /// Listens on the configured interface, or on the networks that devices were paired for.
    /// Creates the certificate on first use.
    ///
    /// Later it follows the interfaces on its own, when one gets another address or comes back.
    pub async fn start(
        config: &pocketop_config::Remote,
        people: People,
        host_name: &str,
        state_dir: &Path,
        sessions: mpsc::Sender<Session>,
    ) -> Result<Self, String> {
        let providers = providers::ALL.to_vec();
        Self::open(
            config, people, providers, host_name, state_dir, sessions, TIMES,
        )
    }

    fn open(
        config: &pocketop_config::Remote,
        people: People,
        providers: Vec<Provider>,
        host_name: &str,
        state_dir: &Path,
        sessions: mpsc::Sender<Session>,
        times: Times,
    ) -> Result<Self, String> {
        private::directory(state_dir)
            .map_err(|error| format!("cannot create {}: {error}", state_dir.display()))?;
        let gate = Gate::open(state_dir)?;
        let identity = Identity::open(state_dir, !gate.devices().is_empty())?;
        let shared = Arc::new(Shared {
            gate: Arc::new(gate),
            identity,
            host_name: host_name.to_owned(),
            sessions,
            times,
            config: config.clone(),
            people,
            providers,
            copy: identity::copy(state_dir),
            networks: Mutex::default(),
            changed: Notify::new(),
        });
        shared.follow();
        let task = tokio::spawn(run(shared.clone()));
        Ok(Self { shared, task })
    }

    /// Address and port, of each network. Nothing while no device needs one.
    pub fn address(&self) -> Option<String> {
        let networks = self.shared.networks.lock().unwrap();
        let addresses: Vec<_> = networks
            .iter()
            .filter_map(|network| Some(network.addresses.first()?.to_string()))
            .collect();
        (!addresses.is_empty()).then(|| addresses.join(", "))
    }

    /// Why devices cannot connect right now, for example because the interface is gone.
    pub fn problems(&self) -> Vec<String> {
        let networks = self.shared.networks.lock().unwrap();
        // A laptop is not always in a local network. That is no problem while another one works.
        let has_other = networks.iter().any(|network| !network.listeners.is_empty());
        networks
            .iter()
            .filter(|network| !(has_other && network.wanted == name_of(Route::Lan)))
            .filter_map(|network| network.problem.clone())
            .collect()
    }

    /// Why this machine may have the certificate of another one.
    pub fn copy(&self) -> Option<String> {
        self.shared.copy.clone()
    }

    /// SHA-256 of the certificate, base64url.
    pub fn fingerprint(&self) -> String {
        encode(&self.shared.identity.fingerprint)
    }

    /// The networks that a device could be paired for right now, the best one first.
    pub fn networks(&self) -> Result<Vec<PairingNetwork>, String> {
        let network = |name: &str, interface: &Interface| PairingNetwork {
            route: route_of(interface.addresses[0]),
            name: name.into(),
            address: interface.addresses[0].to_string(),
        };
        let config = &self.shared.config;
        if !is_auto(config) {
            let found = interface::find(&config.interface)?;
            return Ok(vec![network(&config.interface, &found)]);
        }
        let mut found = Vec::new();
        let mut names = Vec::new();
        for route in ROUTES {
            if let Ok(interface) = interface::find(name_of(route)) {
                found.push(network(name_of(route), &interface));
                names.push(interface.name);
            }
        }
        // Such as WireGuard, or a second network card.
        for interface in interface::others(&names) {
            found.push(network(&interface.name, &interface));
        }
        if found.is_empty() {
            return Err(
                "This machine is in no network that a device could use. Connect it to a local \
                 network, or to Tailscale with `tailscale up`. If it is in another network, set \
                 remote.interface in the config file to the name of the interface."
                    .into(),
            );
        }
        Ok(found)
    }

    /// Lets one device pair during the next five minutes. Replaces an earlier pairing that was
    /// not used.
    ///
    /// With `names`, for those networks. Without them and without a `route`, for those that the
    /// device `asker` uses itself, so nobody opens another port from far away. Without one, for
    /// Tailscale and the local network.
    pub fn pair(
        &self,
        route: Option<Route>,
        names: Option<Vec<String>>,
        asker: Option<&str>,
        permissions: Permissions,
    ) -> Result<Pairing, String> {
        let shared = &self.shared;
        let wanted = if !is_auto(&shared.config) {
            vec![shared.config.interface.clone()]
        } else if let Some(asker) = asker {
            shared.gate.networks_of(asker)
        } else {
            let there = self.networks()?;
            let is_there = |name: &str| there.iter().any(|network| network.name == name);
            match (names, route) {
                (Some(mut names), _) if !names.is_empty() => {
                    names.sort();
                    names.dedup();
                    if let Some(name) = names.iter().find(|name| !is_there(name)) {
                        let there: Vec<_> = there.iter().map(|one| one.name.as_str()).collect();
                        return Err(format!(
                            "There is no network `{}` that a device could use, only {}.",
                            name.escape_default(),
                            there.join(", ")
                        ));
                    }
                    names
                }
                (_, Some(route)) => vec![name_of(route).to_owned()],
                _ => {
                    let usual = ROUTES.map(name_of).into_iter();
                    let usual: Vec<_> = usual.filter(|name| is_there(name)).collect();
                    let first = || vec![there[0].name.clone()];
                    if usual.is_empty() {
                        first()
                    } else {
                        usual.into_iter().map(str::to_owned).collect()
                    }
                }
            }
        };
        let mut networks = shared.networks.lock().unwrap();
        // It looks at the new network, or gives up the one that nobody needs after all.
        shared.changed.notify_one();
        for wanted in &wanted {
            if networks.iter().all(|network| network.wanted != *wanted) {
                networks.push(Network::new(wanted.clone()));
            }
        }
        look(&mut networks, shared.config.port);
        let addresses = addresses_of(&networks, &wanted);
        let Some(first) = addresses.first() else {
            let mut all = networks.iter().filter(|one| wanted.contains(&one.wanted));
            let problem = all.find_map(|network| network.problem.clone());
            return Err(problem.unwrap_or_else(|| "This machine is in no network.".into()));
        };
        let is = route_of(first.ip());
        if !is_auto(&shared.config) && route.is_some_and(|route| route != is) {
            return Err(format!(
                "The agent only listens on {}. Set interface = \"auto\" under [remote] in the \
                 config file first.",
                shared.config.interface
            ));
        }
        // Without `auto`, the name of the interface can mean nothing after a change of the config.
        let for_networks = if is_auto(&shared.config) {
            wanted
        } else {
            vec![name_of(is).to_owned()]
        };
        let (code, expires) = shared.gate.open_pairing(for_networks, permissions);
        let fingerprint = &shared.identity.fingerprint;
        Ok(Pairing {
            link: link(&addresses, fingerprint, &code, &shared.host_name),
            expires,
        })
    }

    pub fn devices(&self) -> Vec<Device> {
        self.shared.gate.devices()
    }

    /// What a device may do at this moment, nothing when it is not paired any more. The
    /// permissions in [`Session::access`] are those from the start of the connection. They stay
    /// right, because a change ends the connection, except for one call that may have been on its
    /// way. So ask here before changing anything on the machine.
    pub fn permissions(&self, device: &str) -> Option<Permissions> {
        self.shared.gate.permissions(device)
    }

    /// Applies to open connections as well: it ends them, and the app connects again.
    pub fn set_permissions(&self, device: &str, permissions: Permissions) -> Result<(), String> {
        self.shared.gate.set_permissions(device, permissions)
    }

    /// Forgets the device and closes its connection.
    pub fn revoke(&self, device: &str) -> Result<(), String> {
        let result = self.shared.gate.revoke(device);
        self.shared.changed.notify_one();
        result
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.task.abort();
        // Connections hold on to it until the runtime gets to them.
        self.shared.networks.lock().unwrap().clear();
    }
}

/// The best one first: Tailscale also works when the device is somewhere else.
const ROUTES: [Route; 2] = [Route::Tailscale, Route::Lan];

/// Addresses in one link, as clients take them.
const MAX_HOSTS: usize = 8;

/// Where the networks with these names listen, Tailscale first, because that also works elsewhere.
fn addresses_of(networks: &[Network], names: &[String]) -> Vec<SocketAddr> {
    let networks = networks.iter().filter(|one| names.contains(&one.wanted));
    let mut addresses: Vec<_> = networks
        .filter(|network| !network.listeners.is_empty())
        .flat_map(|network| network.addresses.iter().copied())
        .collect();
    addresses.sort_by_key(|address| !interface::is_tailscale(address.ip()));
    addresses.dedup();
    addresses.truncate(MAX_HOSTS);
    addresses
}

/// Looks at each network again. Two names can mean the same interface, which can only be used once.
fn look(networks: &mut [Network], port: u16) {
    let mut used = Vec::new();
    for network in networks {
        network.look(port, &used);
        if !network.listeners.is_empty() {
            used.extend(network.interface.as_ref().map(|found| found.name.clone()));
        }
    }
}

fn name_of(route: Route) -> &'static str {
    match route {
        Route::Tailscale => "tailscale",
        Route::Lan => "lan",
    }
}

fn route_of(address: IpAddr) -> Route {
    if interface::is_tailscale(address) {
        Route::Tailscale
    } else {
        Route::Lan
    }
}

fn is_auto(config: &pocketop_config::Remote) -> bool {
    config.interface == pocketop_config::Remote::AUTO
}

async fn run(shared: Arc<Shared>) {
    // Ends them all when this task ends.
    let mut connections = JoinSet::new();
    let mut recheck = interval(RECHECK);
    recheck.tick().await;
    loop {
        tokio::select! {
            accepted = accept(&shared) => match accepted {
                Ok((stream, peer)) => {
                    let _ = stream.set_nodelay(true);
                    let (place, cut) = shared.gate.enter(peer.address.ip());
                    connections.spawn(connection::serve(shared.clone(), stream, peer, place, cut));
                }
                // Someone hung up before it was accepted.
                Err(error) if matches!(
                    error.kind(),
                    ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
                ) => {}
                // Such as too many open files. Trying again at once would keep the CPU busy.
                Err(_) => sleep(Duration::from_millis(100)).await,
            },
            Some(_) = connections.join_next() => {}
            _ = recheck.tick() => shared.follow(),
            () = shared.changed.notified() => shared.follow(),
            () = shared.sessions.closed() => return,
        }
    }
}

async fn accept(shared: &Shared) -> io::Result<(TcpStream, Peer)> {
    let listeners: Vec<_> = {
        let networks = shared.networks.lock().unwrap();
        let of = |network: &Network| {
            let interface = network.interface.as_ref().map(|found| found.name.clone());
            let interface = interface.unwrap_or_default();
            let listeners = network.listeners.iter().cloned();
            listeners
                .map(|listener| (listener, interface.clone()))
                .collect::<Vec<_>>()
        };
        networks.iter().flat_map(of).collect()
    };
    if listeners.is_empty() {
        return std::future::pending().await;
    }
    let (accepted, index, _) = select_all(
        listeners
            .iter()
            .map(|(listener, _)| Box::pin(listener.accept())),
    )
    .await;
    let (stream, address) = accepted?;
    let interface = listeners[index].1.clone();
    Ok((stream, Peer { address, interface }))
}

impl Shared {
    /// Where this device can reach the machine now, for its next connection.
    fn hosts(&self, device: &str) -> Vec<String> {
        let networks = self.networks.lock().unwrap();
        let names = if is_auto(&self.config) {
            self.gate.networks_of(device)
        } else {
            vec![self.config.interface.clone()]
        };
        let addresses = addresses_of(&networks, &names);
        addresses.iter().map(SocketAddr::to_string).collect()
    }

    /// Listens on the networks that are needed now, and again on those that have changed. Not while
    /// something accepts connections, because that holds on to the old listeners.
    fn follow(&self) {
        let mut networks = self.networks.lock().unwrap();
        let wanted = if is_auto(&self.config) {
            let mut wanted = self.gate.networks();
            // Their devices come in there without pairing.
            let has_people = |provider: &&Provider| {
                let mut people = self.people.values();
                people.any(|person| person.is_from(provider.name))
            };
            let from = self.providers.iter().filter(has_people);
            wanted.extend(from.map(|provider| provider.name.to_owned()));
            // The names that follow another interface go first, so that they win.
            let usual = ROUTES.map(name_of);
            wanted.sort_by_key(|name| {
                let place = usual.iter().position(|one| one == name);
                (place.unwrap_or(usual.len()), name.clone())
            });
            wanted.dedup();
            wanted
        } else {
            vec![self.config.interface.clone()]
        };
        networks.retain(|network| {
            let is_needed = wanted.contains(&network.wanted);
            if !is_needed && !network.listeners.is_empty() {
                log(&format!(
                    "Devices can no longer connect to {}",
                    network.addresses[0]
                ));
            }
            is_needed
        });
        for wanted in &wanted {
            if networks.iter().all(|network| network.wanted != *wanted) {
                networks.push(Network::new(wanted.clone()));
            }
        }
        networks.sort_by_key(|network| wanted_place(&wanted, &network.wanted));
        look(&mut networks, self.config.port);
    }
}

impl Network {
    fn new(wanted: String) -> Self {
        Self {
            wanted,
            interface: None,
            listeners: Vec::new(),
            addresses: Vec::new(),
            problem: None,
        }
    }

    /// Listens again if the interface has changed. Not on one that another network of `used` has.
    fn look(&mut self, port: u16, used: &[String]) {
        let result = match interface::find(&self.wanted) {
            Ok(found) if used.contains(&found.name) => {
                self.listeners.clear();
                self.interface = Some(found);
                Ok(())
            }
            Ok(found) if !self.listeners.is_empty() && self.interface.as_ref() == Some(&found) => {
                return;
            }
            Ok(found) => {
                // The old ones may use the same address.
                self.listeners.clear();
                listen(&found, port).map(|(listeners, addresses)| {
                    log(&format!("Devices can connect to {}", addresses[0]));
                    self.listeners = listeners.into_iter().map(Arc::new).collect();
                    self.addresses = addresses;
                    self.interface = Some(found);
                })
            }
            Err(problem) => {
                self.listeners.clear();
                Err(problem)
            }
        };
        let problem = result.err();
        if let Some(problem) = &problem
            && self.problem.is_none()
        {
            log(&format!("Devices cannot connect: {problem}"));
        }
        self.problem = problem;
    }
}

fn wanted_place(wanted: &[String], name: &str) -> usize {
    let place = wanted.iter().position(|one| one == name);
    place.unwrap_or(wanted.len())
}

/// At least one listener and its address, or an error.
fn listen(interface: &Interface, port: u16) -> Result<(Vec<TcpListener>, Vec<SocketAddr>), String> {
    let mut listeners = Vec::new();
    let mut problem = String::new();
    for ip in &interface.addresses {
        let address = SocketAddr::new(*ip, port);
        match listen_on(interface, address) {
            Ok(listener) => listeners.push(listener),
            Err(error) => problem = format!("cannot listen on {address}: {error}"),
        }
    }
    if listeners.is_empty() {
        return Err(problem);
    }
    Ok(listeners.into_iter().unzip())
}

fn listen_on(interface: &Interface, address: SocketAddr) -> io::Result<(TcpListener, SocketAddr)> {
    let socket = match address.ip() {
        IpAddr::V4(_) => TcpSocket::new_v4()?,
        IpAddr::V6(_) => TcpSocket::new_v6()?,
    };
    // Lets the agent restart while old connections are still closing. On Windows it would mean
    // that other programs can take the port.
    #[cfg(unix)]
    socket.set_reuseaddr(true)?;
    // Linux accepts packets for any of its addresses on any interface. Without this, someone in
    // the local network could reach the address in the tunnel without being in the tunnel. Not
    // for real networks, where a machine with two connections may get them on either.
    #[cfg(target_os = "linux")]
    if !interface.is_hardware {
        // Before Linux 5.7 it needs more rights. Then the address alone has to do.
        let _ = socket.bind_device(Some(interface.name.as_bytes()));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = interface;
    socket.bind(address)?;
    let listener = socket.listen(64)?;
    let address = listener.local_addr()?;
    Ok((listener, address))
}

fn link(addresses: &[SocketAddr], fingerprint: &[u8], code: &[u8], host_name: &str) -> String {
    let mut link = "pocketop://pair?v=1".to_owned();
    for address in addresses {
        let _ = write!(link, "&h={}", percent(&address.to_string(), b":"));
    }
    let _ = write!(
        link,
        "&f={}&c={}&n={}",
        encode(fingerprint),
        encode(code),
        percent(host_name, b"")
    );
    link
}

/// Percent-encodes everything but letters, digits, `-._~` and what is in `also`.
fn percent(text: &str, also: &[u8]) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) || also.contains(&byte) {
            encoded.push(byte.into());
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn encode(bytes: &[u8]) -> String {
    BASE64URL_NOPAD.encode(bytes)
}

/// Bytes as text in JSON.
mod base64url {
    use data_encoding::BASE64URL_NOPAD;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&BASE64URL_NOPAD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(from)?;
        BASE64URL_NOPAD
            .decode(text.as_bytes())
            .map_err(D::Error::custom)
    }
}
