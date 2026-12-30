//! Serves one client: its live screen, and its requests.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pocketop_core::protocol::{Access, Call, Message, Reply, Request, Update};
use pocketop_core::{Needs, Service, Snapshot, log, now};
use pocketop_ipc::Session;
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::JoinSet;

use crate::agent::Agent;
use crate::collecting::{Command, ForDevices, Live};
use crate::schedule::{covers, union};

/// Requests of one client that are worked on at the same time.
const AT_ONCE: usize = 4;
/// Services that `watch` can name. As many as there can be in `names`.
const MOST_SERVICES: usize = 50;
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
    let turns = agent.turns(&session.access);
    // An answer is only made when the connection has taken the one before. Otherwise a client that
    // does not read fills the memory.
    let reply_place = Arc::new(Semaphore::new(1));
    let testing = Arc::new(Semaphore::new(1));
    let mut screen = Screen::new(&session.access);
    let mut live = agent.live.clone();
    let mut alerts = agent.alerts.clone();
    alerts.mark_unchanged();
    // Ends with the connection, so nobody can leave work behind.
    let mut requests = JoinSet::new();
    let messages = &session.messages;
    let is_waiting = loop {
        tokio::select! {
            () = messages.closed() => break false,
            call = session.calls.recv(), if requests.len() < AT_ONCE => {
                let Some(Call { id, request }) = call else { break true };
                let Some(access) = agent.current(&session.access) else { break false };
                if !agent.permits(&access, &request) {
                    let reply = Message::Reply { id, reply: Reply::Denied };
                    if messages.send(reply).await.is_err() {
                        break false;
                    }
                    continue;
                }
                let (agent, messages) = (agent.clone(), messages.clone());
                match request {
                    Request::Watch { needs, services } => {
                        let is_too_many = services.len() > MOST_SERVICES;
                        let reply = if is_too_many {
                            Reply::Failed(format!("At most {MOST_SERVICES} services at once"))
                        } else {
                            Reply::Done
                        };
                        if messages.send(Message::Reply { id, reply }).await.is_err() {
                            break false;
                        }
                        if is_too_many {
                            continue;
                        }
                        screen.change(needs, services);
                        place.watch(needs);
                        // There may already be a reading for somebody else.
                        if !screen.show(&live.borrow_and_update(), &messages) {
                            break false;
                        }
                    }
                    Request::Kill { .. } | Request::RestartService { .. } => {
                        // What has begun is finished and recorded without the client as well.
                        let action = tokio::spawn(async move {
                            let reply = agent.act(&access, &request).await;
                            let _ = messages.send(Message::Reply { id, reply }).await;
                        });
                        requests.spawn(async move {
                            let _ = action.await;
                        });
                    }
                    // Without a place or a turn, because the network must not hold up the screens.
                    // Only one, because more would fill `AT_ONCE`.
                    Request::TestReceiver { name } => {
                        let testing = testing.clone().try_acquire_owned();
                        requests.spawn(async move {
                            let reply = match testing {
                                Ok(_testing) => agent.test_receiver(name).await,
                                Err(_) => Reply::Failed("another test is still running".into()),
                            };
                            let _ = messages.send(Message::Reply { id, reply }).await;
                        });
                    }
                    // The same for names, which are few.
                    Request::Names { addresses } => {
                        let turns = turns.names.clone();
                        requests.spawn(async move {
                            let reply = agent.names(addresses, &turns).await;
                            let _ = messages.send(Message::Reply { id, reply }).await;
                        });
                    }
                    // Takes seconds, so it only needs the place at the end. Until then, its turn
                    // makes sure that there is no second answer in memory.
                    Request::Logs { .. } | Request::LogActivity { .. } => {
                        let (place, turns) = (reply_place.clone(), turns.log.clone());
                        requests.spawn(async move {
                            let Ok(turn) = turns.acquire_owned().await else { return };
                            let turn = Arc::new(turn);
                            let reply = agent.log(request, turn.clone()).await;
                            let _place = place.acquire_owned().await;
                            hand_over(&messages, id, reply).await;
                            drop(turn);
                        });
                    }
                    Request::ProcessDetails { pid, started } => {
                        let (place, turns) = (reply_place.clone(), turns.details.clone());
                        requests.spawn(async move {
                            let Ok(turn) = turns.acquire_owned().await else { return };
                            let turn = Arc::new(turn);
                            let reply = agent.details(pid, started, turn.clone()).await;
                            let _place = place.acquire_owned().await;
                            hand_over(&messages, id, reply).await;
                            drop(turn);
                        });
                    }
                    request => {
                        let (place, turns) = (reply_place.clone(), turns.history.clone());
                        requests.spawn(async move {
                            let _place = place.acquire_owned().await;
                            let Ok(turn) = turns.acquire_owned().await else { return };
                            let reply = agent.answer(&access, request, turn).await;
                            hand_over(&messages, id, reply).await;
                        });
                    }
                }
            }
            Some(_) = requests.join_next() => {}
            Ok(()) = live.changed() => {
                if !screen.show(&live.borrow_and_update(), messages) {
                    break false;
                }
            }
            Ok(()) = alerts.changed() => {
                let alerts = alerts.borrow_and_update().clone();
                if messages.send(Message::Alerts { alerts }).await.is_err() {
                    break false;
                }
            }
        }
    };
    drop(place);
    // It has nothing more to say, but may still wait for replies.
    while is_waiting && !requests.is_empty() {
        tokio::select! {
            () = messages.closed() => break,
            _ = requests.join_next() => {}
        }
    }
}

/// Sends a reply, and waits until the connection has taken it.
async fn hand_over(messages: &mpsc::Sender<Message>, id: u32, reply: Reply) {
    if messages.send(Message::Reply { id, reply }).await.is_ok() {
        let _ = messages.reserve_many(messages.max_capacity()).await;
    }
}

/// Records devices that are here for the first time.
fn greet(agent: &Agent, access: &Access) {
    let Access::Device { id, name, .. } = access else {
        return;
    };
    let devices = agent.remote().map(|remote| remote.devices());
    let new = devices.iter().flatten().find(|device| {
        device.id == *id && now() - device.paired < JUST_PAIRED && agent.is_first_visit(id)
    });
    if let Some(device) = new {
        let text = if device.person.is_some() {
            "got in without pairing, because of whose device it is"
        } else {
            "was paired with this machine"
        };
        agent.record_device(name, text);
    }
}

/// What the client sees.
struct Screen {
    needs: Needs,
    /// The only services the client wants. All of them when empty.
    services: Vec<String>,
    /// What the client has, or nothing after a change of the screen.
    sent: Option<Arc<Snapshot>>,
    is_device: bool,
    /// The last reading in the form for devices, to make the next one from.
    seen: Option<ForDevices>,
}

impl Screen {
    fn new(access: &Access) -> Self {
        Self {
            needs: Needs::default(),
            services: Vec::new(),
            sent: None,
            is_device: matches!(access, Access::Device { .. }),
            seen: None,
        }
    }

    fn change(&mut self, needs: Needs, services: Vec<String>) {
        self.needs = needs;
        self.services = services;
        self.sent = None;
        if !needs.processes {
            self.seen = None;
        }
    }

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
        let snapshot = if self.is_device && self.needs.processes {
            let seen = live.for_devices(self.seen.as_ref()).clone();
            self.seen.insert(seen).shown.clone()
        } else {
            live.snapshot.clone()
        };
        let mut needs = self.needs;
        // Named services are compared on their own, so that another one does not send them.
        needs.services &= self.services.is_empty();
        let update = match &self.sent {
            Some(sent) => Update::between(sent, &snapshot, needs),
            None => Update::between(&Snapshot::default(), &snapshot, needs),
        };
        let mut update = Box::new(update);
        if self.needs.services && !self.services.is_empty() {
            update.services = self.named_services(&snapshot);
        }
        match messages.try_send(Message::Update { update }) {
            Ok(()) => self.sent = Some(snapshot),
            Err(mpsc::error::TrySendError::Full(_)) => {}
            Err(mpsc::error::TrySendError::Closed(_)) => return false,
        }
        true
    }

    /// The named services, when the client does not have them like this. An empty list is sent too,
    /// because it says that they are gone. Without any service at all, they could not be read.
    fn named_services(&self, snapshot: &Snapshot) -> Option<Vec<Service>> {
        let named = |all: &[Service]| -> Vec<Service> {
            let wanted = all.iter().filter(|one| self.services.contains(&one.name));
            wanted.cloned().collect()
        };
        if snapshot.services.is_empty() {
            return None;
        }
        let now = named(&snapshot.services);
        let is_known = self
            .sent
            .as_ref()
            .is_some_and(|sent| !sent.services.is_empty() && named(&sent.services) == now);
        (!is_known).then_some(now)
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
    mut config: watch::Receiver<(pocketop_config::Remote, pocketop_config::People)>,
    state: std::path::PathBuf,
    sessions: mpsc::Sender<Session>,
) {
    const RETRY: Duration = Duration::from_secs(30);
    loop {
        let (wanted, people) = config.borrow_and_update().clone();
        if agent.set_remote(None) {
            log("Devices can no longer connect");
            // The old server ends when the runtime gets to it, and its port is needed again.
            tokio::task::yield_now().await;
        }
        let mut retry = false;
        if wanted.enabled {
            let (host, sessions) = (&agent.host_name, sessions.clone());
            match pocketop_remote::Remote::start(&wanted, people, host, &state, sessions).await {
                Ok(remote) => {
                    agent.problems.clear("remote");
                    agent.set_remote(Some(remote));
                }
                // Such as a full disk.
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
