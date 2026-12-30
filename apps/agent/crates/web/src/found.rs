//! What the page can add without typing: machines of Tailscale where something answers on the port
//! of the agent.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::future::join_all;
use pocketop_remote::Found;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

use crate::Server;
use crate::link::clean;

/// Where agents listen for devices, when nobody chose another port.
pub const AGENT_PORT: u16 = 7677;
/// Together they stay below the 4 seconds that the page is promised.
const TAILNET: Duration = Duration::from_secs(2);
const PROBE: Duration = Duration::from_millis(1500);
/// Machines that are tried at once.
const MOST_PROBED: usize = 64;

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
    let tailscale: Vec<_> = answered.flatten().collect();
    Ok(json!({ "this": hidden, "tailscale": tailscale }))
}
