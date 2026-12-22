//! Serves one client: its live screen, and its requests.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pocketop_core::protocol::{Access, Call, Message, Reply, Request, Update};
use pocketop_core::{EventKind, Needs, Severity, Snapshot, now};
use pocketop_ipc::Session;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::agent::Agent;
use crate::changes::event;
use crate::collecting::{Command, Live};
use crate::schedule::{covers, union};

/// Requests of one client that are worked on at the same time.
const AT_ONCE: usize = 4;
/// A device that pairs is there within minutes. Later it is an old friend.
const JUST_PAIRED: i64 = 10 * 60_000;

/// What the clients want to see. All of it together goes to the collecting thread.
pub struct Watched {
    clients: Mutex<Clients>,
    commands: Sender<Command>,
}

#[derive(Default)]
struct Clients {
    needs: HashMap<u64, Needs>,
    last: u64,
    together: Needs,
}

/// A place in [`Watched`]. Gives it back when the client is gone, however it left.
struct Place<'a> {
    watched: &'a Watched,
    id: u64,
}

impl Watched {
    pub fn new(commands: Sender<Command>) -> Self {
        Self {
            clients: Mutex::default(),
            commands,
        }
    }

    pub fn count(&self) -> usize {
        self.clients.lock().unwrap().needs.len()
    }

    fn enter(&self) -> Place<'_> {
        let mut clients = self.clients.lock().unwrap();
        clients.last += 1;
        let id = clients.last;
        clients.needs.insert(id, Needs::default());
        Place { watched: self, id }
    }

    fn change(&self, change: impl FnOnce(&mut HashMap<u64, Needs>)) {
        let mut clients = self.clients.lock().unwrap();
        change(&mut clients.needs);
        let together = clients
            .needs
            .values()
            .fold(Needs::default(), |all, needs| union(all, *needs));
        if together != clients.together {
            clients.together = together;
            let _ = self.commands.send(Command::Watch(together));
        }
    }
}

impl Place<'_> {
    fn watch(&self, needs: Needs) {
        self.watched.change(|clients| {
            clients.insert(self.id, needs);
        });
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.watched.change(|clients| {
            clients.remove(&self.id);
        });
    }
}

/// Runs until the client leaves.
pub async fn serve(agent: Arc<Agent>, mut session: Session) {
    greet(&agent, &session.access);
    let place = agent.watched.enter();
    let mut screen = Screen::default();
    let mut live = agent.live.clone();
    let mut alerts = agent.alerts.clone();
    alerts.mark_unchanged();
    let mut requests = JoinSet::new();
    loop {
        tokio::select! {
            call = session.calls.recv(), if requests.len() < AT_ONCE => {
                let Some(Call { id, request }) = call else { break };
                let Some(access) = agent.current(&session.access) else { break };
                if let Request::Watch { needs } = request && access.allows(&request) {
                    let reply = Message::Reply { id, reply: Reply::Done };
                    if session.messages.send(reply).await.is_err() {
                        break;
                    }
                    screen = Screen { needs, sent: None };
                    place.watch(needs);
                    // There may already be a reading for somebody else.
                    if !screen.show(&live.borrow_and_update(), &session.messages) {
                        break;
                    }
                    continue;
                }
                let agent = agent.clone();
                let messages = session.messages.clone();
                requests.spawn(async move {
                    let reply = agent.answer(&access, request).await;
                    // Fails when the client has left meanwhile.
                    let _ = messages.send(Message::Reply { id, reply }).await;
                });
            }
            Some(_) = requests.join_next() => {}
            Ok(()) = live.changed() => {
                if !screen.show(&live.borrow_and_update(), &session.messages) {
                    break;
                }
            }
            Ok(()) = alerts.changed() => {
                let alerts = alerts.borrow_and_update().clone();
                if session.messages.send(Message::Alerts { alerts }).await.is_err() {
                    break;
                }
            }
        }
    }
    // An action that has begun is also finished and recorded without the client.
    requests.detach_all();
}

/// Records devices that are here for the first time.
fn greet(agent: &Agent, access: &Access) {
    let Access::Device { id, name, .. } = access else {
        return;
    };
    let devices = agent.remote().map(|remote| remote.devices());
    let is_new = devices.iter().flatten().any(|device| {
        device.id == *id && now() - device.paired < JUST_PAIRED && agent.is_first_visit(id)
    });
    if is_new {
        agent.history.event(event(
            now(),
            EventKind::Device,
            Severity::Info,
            name.clone(),
            format!("{name} was paired with this machine"),
        ));
    }
}

/// What the client sees.
#[derive(Default)]
struct Screen {
    needs: Needs,
    /// What the client has, or nothing after a change of the screen.
    sent: Option<Arc<Snapshot>>,
}

impl Screen {
    /// Sends what changed. False when the client is gone.
    fn show(&mut self, live: &Option<Live>, messages: &mpsc::Sender<Message>) -> bool {
        let Some(live) = live else { return true };
        // Somebody just asked for something else, so the right reading is still to come.
        if self.needs == Needs::default() || !covers(live.needs, self.needs) {
            return true;
        }
        // The client is slow. The next update has what this one would have. The connection ends
        // by itself when the client does not read at all.
        if messages.max_capacity() - messages.capacity() > 2 {
            return true;
        }
        let update = match &self.sent {
            Some(sent) => Update::between(sent, &live.snapshot, self.needs),
            None => Update::between(&Snapshot::default(), &live.snapshot, self.needs),
        };
        self.sent = Some(live.snapshot.clone());
        let update = Box::new(update);
        !matches!(
            messages.try_send(Message::Update { update }),
            Err(mpsc::error::TrySendError::Closed(_))
        )
    }
}

/// Starts a task for each client that comes.
pub async fn welcome(agent: &Arc<Agent>, sessions: &mut mpsc::Receiver<Session>) {
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            session = sessions.recv() => match session {
                Some(session) => {
                    clients.spawn(serve(agent.clone(), session));
                }
                None => return,
            },
            Some(_) = clients.join_next() => {}
        }
    }
}

/// Keeps the server for devices as the config says.
pub async fn keep_remote(
    agent: Arc<Agent>,
    mut config: watch::Receiver<pocketop_config::Remote>,
    state: std::path::PathBuf,
    sessions: mpsc::Sender<Session>,
) {
    const RETRY: Duration = Duration::from_secs(30);
    loop {
        let wanted = config.borrow_and_update().clone();
        if agent.set_remote(None) {
            crate::log("Devices can no longer connect");
            // The old server ends when the runtime gets to it, and its port is needed again.
            tokio::task::yield_now().await;
        }
        let mut retry = false;
        if wanted.enabled {
            let (host, sessions) = (&agent.host_name, sessions.clone());
            match pocketop_remote::Remote::start(&wanted, host, &state, sessions).await {
                Ok(remote) => {
                    crate::log(&format!("Devices can connect to {}", remote.address()));
                    agent.problems.clear("remote");
                    agent.set_remote(Some(remote));
                }
                // Such as a VPN that starts later than the agent.
                Err(error) => {
                    let text = format!("Devices cannot connect: {error}");
                    agent.problems.set("remote", text);
                    retry = true;
                }
            }
        } else {
            agent.problems.clear("remote");
        }
        tokio::select! {
            changed = config.changed() => if changed.is_err() { return },
            () = tokio::time::sleep(RETRY), if retry => {}
        }
    }
}
