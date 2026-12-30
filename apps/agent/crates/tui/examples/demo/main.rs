//! The interface with an invented machine behind it, for screenshots and for work on the screens:
//! `cargo run -p pocketop-tui --example demo`
//!
//! Only what the agent provides is invented. Logs and close looks at a process are real.
//!
//! `DEMO_PAIR=docker0` shows nothing here. It lets a phone pair with the invented machine, through the
//! interface of that name, and prints the link for that.

mod data;

use std::time::Duration;
use std::{env, io, thread};

use pocketop_core::protocol::{Message, Permissions, Update};
use pocketop_core::{Needs, Snapshot, now};
use pocketop_ipc::Session;
use tokio::sync::mpsc::channel;

fn main() -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    if let Ok(interface) = env::var("DEMO_PAIR") {
        return runtime.block_on(serve_devices(interface));
    }
    if env::var_os("POCKETOP_SOCKET").is_none() {
        eprintln!("Set POCKETOP_SOCKET to a path for the invented agent, such as /tmp/demo.sock");
        return Ok(());
    }
    thread::spawn(move || {
        runtime.block_on(async {
            let (sessions, mut inbox) = channel(4);
            tokio::join!(pocketop_ipc::serve(sessions), async {
                while let Some(session) = inbox.recv().await {
                    tokio::spawn(talk(session));
                }
            })
        })
    });
    // Until the socket is there.
    thread::sleep(Duration::from_millis(200));
    pocketop_tui::run(None)
}

async fn serve_devices(interface: String) -> io::Result<()> {
    let config = pocketop_config::Remote {
        enabled: true,
        interface,
        // Not the port of an installed agent.
        port: 7699,
    };
    let state = env::temp_dir().join("pocketop-demo");
    let (sessions, mut inbox) = channel(4);
    let remote =
        pocketop_remote::Remote::start(&config, Default::default(), "atlas", &state, sessions)
            .await
            .map_err(io::Error::other)?;
    let permissions = Permissions {
        alerts: true,
        ..Permissions::default()
    };
    let pairing = remote
        .pair(None, None, None, permissions)
        .map_err(io::Error::other)?;
    println!("{}", pairing.link);
    while let Some(session) = inbox.recv().await {
        tokio::spawn(talk(session));
    }
    Ok(())
}

async fn talk(mut session: Session) {
    let mut needs = Needs::default();
    let mut before = Snapshot::default();
    let mut wait = 1000;
    loop {
        let message = tokio::select! {
            call = session.calls.recv() => {
                let Some(call) = call else { return };
                if let pocketop_core::protocol::Request::Watch { needs: wanted, .. } = call.request {
                    needs = wanted;
                    before = Snapshot::default();
                    wait = 0;
                }
                let reply = data::answer(&call.request, now());
                Message::Reply { id: call.id, reply }
            }
            () = tokio::time::sleep(Duration::from_millis(wait)) => {
                wait = 1000;
                let after = data::snapshot(now());
                let update = Box::new(Update::between(&before, &after, needs));
                before = after;
                Message::Update { update }
            }
        };
        if session.messages.send(message).await.is_err() {
            return;
        }
    }
}
