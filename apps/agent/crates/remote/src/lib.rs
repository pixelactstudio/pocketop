//! Access from paired devices. The format is described in docs/protocol.md.

mod connection;
mod gate;
pub mod helper;
mod identity;
mod interface;
mod private;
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
use pocketop_core::protocol::{Device, Pairing, Permissions, Route};
use pocketop_ipc::Session;
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::mpsc;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{interval, sleep};

use connection::{TIMES, Times};
use gate::Gate;
use identity::Identity;
use interface::Interface;
pub use interface::addresses;

/// How often to look whether the interface has another address, such as in another network.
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
    listening: Mutex<Listening>,
}

struct Listening {
    interface: Interface,
    addresses: Vec<SocketAddr>,
    /// Why it does not listen right now, for example because the interface is gone.
    problem: Option<String>,
}

impl Remote {
    /// Listens on the configured interface. Creates the certificate on first use.
    ///
    /// Later it follows the interface on its own, when that gets another address or comes back.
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
        let interface = interface::find(&config.interface)?;
        let (listeners, addresses) = listen(&interface, config.port)?;
        let shared = Arc::new(Shared {
            gate: Arc::new(gate),
            identity,
            host_name: host_name.to_owned(),
            sessions,
            times,
            listening: Mutex::new(Listening {
                interface,
                addresses,
                problem: None,
            }),
        });
        let task = tokio::spawn(run(shared.clone(), config.clone(), listeners));
        Ok(Self { shared, task })
    }

    /// Address and port.
    pub fn address(&self) -> String {
        self.shared.listening.lock().unwrap().addresses[0].to_string()
    }

    /// Why no device can connect right now, for example because the interface is gone.
    pub fn problem(&self) -> Option<String> {
        self.shared.listening.lock().unwrap().problem.clone()
    }

    /// Lets one device pair during the next five minutes. Replaces an earlier pairing that was
    /// not used.
    pub fn pair(&self, route: Option<Route>, permissions: Permissions) -> Result<Pairing, String> {
        let listening = self.shared.listening.lock().unwrap();
        if let Some(problem) = &listening.problem {
            return Err(problem.clone());
        }
        let is_tailscale = interface::is_tailscale(listening.addresses[0].ip());
        let wanted = match route {
            Some(Route::Tailscale) if !is_tailscale => "tailscale",
            Some(Route::Lan) if is_tailscale => "lan",
            _ => {
                let (code, expires) = self.shared.gate.open_pairing(permissions);
                let fingerprint = &self.shared.identity.fingerprint;
                let host_name = &self.shared.host_name;
                return Ok(Pairing {
                    link: link(&listening.addresses, fingerprint, &code, host_name),
                    expires,
                });
            }
        };
        Err(format!(
            "The agent only listens on {}. Set interface = \"{wanted}\" under [remote] in the \
             config file first.",
            listening.interface.name
        ))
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
        self.shared.gate.revoke(device)
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn run(
    shared: Arc<Shared>,
    config: pocketop_config::Remote,
    mut listeners: Vec<TcpListener>,
) {
    // Ends them all when this task ends.
    let mut connections = JoinSet::new();
    let mut recheck = interval(RECHECK);
    recheck.tick().await;
    loop {
        tokio::select! {
            accepted = accept(&listeners) => match accepted {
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
            _ = recheck.tick() => follow(&shared, &config, &mut listeners),
            () = shared.sessions.closed() => return,
        }
    }
}

async fn accept(listeners: &[TcpListener]) -> io::Result<(TcpStream, SocketAddr)> {
    if listeners.is_empty() {
        return std::future::pending().await;
    }
    select_all(listeners.iter().map(|listener| Box::pin(listener.accept())))
        .await
        .0
}

/// Listens again if the interface has changed.
fn follow(shared: &Shared, config: &pocketop_config::Remote, listeners: &mut Vec<TcpListener>) {
    let found = interface::find(&config.interface);
    let mut listening = shared.listening.lock().unwrap();
    let result = match found {
        Ok(found) if !listeners.is_empty() && found == listening.interface => return,
        Ok(found) => {
            // The old ones may use the same address.
            listeners.clear();
            listen(&found, config.port).map(|(new, addresses)| {
                log(&format!("Devices can connect to {}", addresses[0]));
                listening.addresses = addresses;
                listening.interface = found;
                *listeners = new;
            })
        }
        Err(problem) => {
            listeners.clear();
            Err(problem)
        }
    };
    let problem = result.err();
    if let Some(problem) = &problem
        && listening.problem.is_none()
    {
        log(&format!("Devices cannot connect: {problem}"));
    }
    listening.problem = problem;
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
