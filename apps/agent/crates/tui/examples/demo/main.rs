//! The interface with an invented machine behind it, for screenshots and for work on the screens:
//! `cargo run -p pocketop-tui --example demo`
//!
//! Only what the agent provides is invented. Logs and close looks at a process are real.

mod data;

use std::time::Duration;
use std::{env, io, thread};

use pocketop_core::protocol::{Message, Update};
use pocketop_core::{Needs, Snapshot, now};
use pocketop_ipc::Session;
use tokio::sync::mpsc::channel;

fn main() -> io::Result<()> {
    if env::var_os("POCKETOP_SOCKET").is_none() {
        eprintln!("Set POCKETOP_SOCKET to a path for the invented agent, such as /tmp/demo.sock");
        return Ok(());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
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
