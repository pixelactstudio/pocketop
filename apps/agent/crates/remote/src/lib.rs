//! Access from paired devices. The format is described in docs/protocol.md.

mod connection;
mod gate;
pub mod helper;
mod identity;
mod interface;
pub mod private;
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
use pocketop_core::log;
use pocketop_core::protocol::{Device, Pairing, PairingNetwork, Permissions, Route};
use pocketop_ipc::Session;
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::{Notify, mpsc};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{interval, sleep};

use connection::{TIMES, Times};
use gate::Gate;
pub use gate::signed_bytes;
use identity::Identity;
use interface::Interface;
pub use interface::addresses;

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
        host_name: &str,
        state_dir: &Path,
        sessions: mpsc::Sender<Session>,
    ) -> Result<Self, String> {
        Self::open(config, host_name, state_dir, sessions, TIMES)
    }

    fn open(
        config: &pocketop_config::Remote,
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
        networks.iter().filter_map(|n| n.problem.clone()).collect()
    }

    /// Why this machine may have the certificate of another one.
    pub fn copy(&self) -> Option<String> {
        self.shared.copy.clone()
    }

    /// The networks that a device could be paired for right now, the best one first.
    pub fn networks(&self) -> Result<Vec<PairingNetwork>, String> {
        let network = |interface: Interface| PairingNetwork {
            route: route_of(interface.addresses[0]),
            address: interface.addresses[0].to_string(),
        };
        let config = &self.shared.config;
        if !is_auto(config) {
            return Ok(vec![network(interface::find(&config.interface)?)]);
        }
        let found: Vec<_> = ROUTES
            .iter()
            .filter_map(|route| interface::find(name_of(*route)).ok())
            .map(network)
            .collect();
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
    pub fn pair(&self, route: Option<Route>, permissions: Permissions) -> Result<Pairing, String> {
        let shared = &self.shared;
        let wanted = match route {
            _ if !is_auto(&shared.config) => shared.config.interface.clone(),
            Some(route) => name_of(route).to_owned(),
            None => name_of(self.networks()?[0].route).to_owned(),
        };
        let mut networks = shared.networks.lock().unwrap();
        // It looks at the new network, or gives up the one that nobody needs after all.
        shared.changed.notify_one();
        let index = networks.iter().position(|network| network.wanted == wanted);
        let index = index.unwrap_or_else(|| {
            networks.push(Network::new(wanted));
            networks.len() - 1
        });
        let network = &mut networks[index];
        if network.listeners.is_empty() {
            network.look(shared.config.port);
        }
        if let Some(problem) = &network.problem {
            return Err(problem.clone());
        }
        let is = route_of(network.addresses[0].ip());
        if route.is_some_and(|route| route != is) {
            let interface = network.interface.as_ref().map_or("", |found| &found.name);
            return Err(format!(
                "The agent only listens on {interface}. Set interface = \"auto\" under [remote] in \
                 the config file first."
            ));
        }
        let (code, expires) = shared.gate.open_pairing(is, permissions);
        let fingerprint = &shared.identity.fingerprint;
        Ok(Pairing {
            link: link(&network.addresses, fingerprint, &code, &shared.host_name),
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
                Ok((stream, address)) => {
                    let _ = stream.set_nodelay(true);
                    let (place, cut) = shared.gate.enter(address.ip());
                    connections.spawn(connection::serve(shared.clone(), stream, place, cut));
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

async fn accept(shared: &Shared) -> io::Result<(TcpStream, SocketAddr)> {
    let listeners: Vec<_> = {
        let networks = shared.networks.lock().unwrap();
        let listeners = networks.iter().flat_map(|network| &network.listeners);
        listeners.cloned().collect()
    };
    if listeners.is_empty() {
        return std::future::pending().await;
    }
    select_all(listeners.iter().map(|listener| Box::pin(listener.accept())))
        .await
        .0
}

impl Shared {
    /// Listens on the networks that are needed now, and again on those that have changed. Not while
    /// something accepts connections, because that holds on to the old listeners.
    fn follow(&self) {
        let mut networks = self.networks.lock().unwrap();
        let wanted = if is_auto(&self.config) {
            let routes = self.gate.routes();
            let needed = ROUTES.iter().filter(|route| routes.contains(route));
            needed.map(|route| name_of(*route).to_owned()).collect()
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
        for wanted in wanted {
            if networks.iter().all(|network| network.wanted != wanted) {
                networks.push(Network::new(wanted));
            }
        }
        for network in networks.iter_mut() {
            network.look(self.config.port);
        }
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

    /// Listens again if the interface has changed.
    fn look(&mut self, port: u16) {
        let result = match interface::find(&self.wanted) {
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
