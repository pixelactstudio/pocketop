use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Alert, Container};

/// Why something did not work, in words for people.
pub type Failure = String;

type Reply = Result<Value, Failure>;

/// Longer than anything should take. Restarting a service can take a while.
const PATIENCE: Duration = Duration::from_secs(100);

/// What to read every second. Reading costs something, so ask only for what is on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Need {
    Cpu,
    Memory,
    Disks,
    Networks,
    Temperatures,
    Batteries,
    Gpus,
    Processes,
    Services,
    Containers,
    Ports,
}

impl Need {
    pub const ALL: [Self; 11] = [
        Self::Cpu,
        Self::Memory,
        Self::Disks,
        Self::Networks,
        Self::Temperatures,
        Self::Batteries,
        Self::Gpus,
        Self::Processes,
        Self::Services,
        Self::Containers,
        Self::Ports,
    ];
}

/// Makes the program look at what has arrived, from any thread.
#[derive(Clone)]
pub struct Wake(Arc<dyn Fn() + Send + Sync>);

impl Wake {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(wake))
    }

    pub fn now(&self) {
        (self.0)();
    }
}

/// The way to everything that Pocketop knows and can do. Clones share one connection.
#[derive(Clone)]
pub struct Api(Arc<Inner>);

struct Inner {
    output: Mutex<Box<dyn Write + Send>>,
    next: AtomicU32,
    /// Who waits for which reply. Nothing when the connection has ended.
    waiting: Mutex<Option<HashMap<u32, Sender<Reply>>>>,
    /// Calls of `watch` that were not answered yet.
    watches: Mutex<HashSet<u32>>,
    wake: Mutex<Option<Wake>>,
    /// Names of the containers by their short ID. The agent often knows only the ID.
    containers: Mutex<HashMap<String, String>>,
    /// Alerts of this program itself: what it could not find out.
    notes: Mutex<Vec<Alert>>,
}

/// A reply that may still be on its way.
pub struct Answer(Receiver<Reply>);

impl Answer {
    /// Nothing until it is there. The program is woken up then, so there is no need to ask often.
    pub fn poll(&self) -> Option<Result<Value, Failure>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(ended())),
        }
    }

    /// Waits. Not for the thread that draws.
    pub fn wait<T: DeserializeOwned>(self) -> Result<T, Failure> {
        let value = self
            .0
            .recv_timeout(PATIENCE)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => "Pocketop did not answer in time.".into(),
                RecvTimeoutError::Disconnected => ended(),
            })??;
        serde_json::from_value(value).map_err(|error| format!("Unexpected answer: {error}."))
    }
}

fn ended() -> Failure {
    "The connection to Pocketop has ended.".into()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Api {
    pub(crate) fn new(output: impl Write + Send + 'static) -> Self {
        Self(Arc::new(Inner {
            output: Mutex::new(Box::new(output)),
            next: AtomicU32::new(1),
            waiting: Mutex::new(Some(HashMap::new())),
            watches: Mutex::new(HashSet::new()),
            wake: Mutex::new(None),
            containers: Mutex::new(HashMap::new()),
            notes: Mutex::default(),
        }))
    }

    /// Sends any request of `docs/api.md`, such as `json!({"type": "status"})`, and does not wait.
    /// The answer is the `value` of the reply.
    pub fn call(&self, request: Value) -> Answer {
        let id = self.0.next.fetch_add(1, Relaxed);
        let (to, answer) = channel();
        if let Some(waiting) = &mut *lock(&self.0.waiting) {
            waiting.insert(id, to);
        }
        if request["type"] == "watch" {
            lock(&self.0.watches).insert(id);
        }
        if self.send(&json!({"id": id, "request": request})).is_err() {
            self.end();
        }
        Answer(answer)
    }

    fn send(&self, call: &Value) -> io::Result<()> {
        let mut output = lock(&self.0.output);
        output.write_all(format!("{call}\n").as_bytes())?;
        output.flush()
    }

    /// Asks and waits. For other threads than the one that draws.
    pub fn ask<T: DeserializeOwned>(&self, request: Value) -> Result<T, Failure> {
        self.call(request).wait()
    }

    /// What to read from now on. What is left out keeps its last value, except the processes: they are
    /// gone without [`Need::Processes`].
    pub fn watch(&self, needs: &[Need]) {
        let mut names = serde_json::Map::new();
        for need in needs {
            if let Ok(Value::String(name)) = serde_json::to_value(need) {
                names.insert(name, true.into());
            }
        }
        self.call(json!({"type": "watch", "needs": names}));
    }

    /// Asks a process to end, or ends it at once with `force`. Ask the person first. `started` is that
    /// of the process, so that no other one is hit that got its PID.
    pub fn end_process(&self, pid: u32, started: u64, force: bool) -> Answer {
        let kind = if force { "forceKill" } else { "kill" };
        self.call(json!({"type": kind, "pid": pid, "started": started}))
    }

    /// Ask the person first.
    pub fn restart_service(&self, name: &str) -> Answer {
        self.call(json!({"type": "restartService", "name": name}))
    }

    /// Whether answers are still on their way.
    pub fn is_waiting(&self) -> bool {
        lock(&self.0.waiting)
            .as_ref()
            .is_some_and(|all| !all.is_empty())
    }

    /// Makes the program call [`crate::App::woken`]. For threads that have finished something.
    pub fn wake(&self) {
        let wake = lock(&self.0.wake).clone();
        if let Some(wake) = wake {
            wake.now();
        }
    }

    pub(crate) fn wake_with(&self, wake: Wake) {
        *lock(&self.0.wake) = Some(wake);
    }

    pub(crate) fn notes(&self) -> Vec<Alert> {
        lock(&self.0.notes).clone()
    }

    /// A note that was there before keeps its time.
    pub(crate) fn note(&self, mut notes: Vec<Alert>) {
        let mut all = lock(&self.0.notes);
        for note in &mut notes {
            if let Some(old) = all.iter().find(|old| old.message == note.message) {
                note.since = old.since;
            }
        }
        *all = notes;
    }

    pub(crate) fn learn_containers(&self, all: &[Container]) {
        let names = all.iter().map(|one| (one.id.clone(), one.name.clone()));
        lock(&self.0.containers).extend(names);
    }

    /// Puts the name of a container in the place of its short ID.
    pub(crate) fn name_container(&self, id: &mut String) {
        if let Some(name) = lock(&self.0.containers).get(id) {
            id.clone_from(name);
        }
    }

    /// True when it was the answer to a `watch`: what arrives from now on starts from nothing.
    pub(crate) fn answered(&self, id: u32, mut reply: Value) -> bool {
        let value = reply["value"].take();
        let result = match reply["type"].as_str() {
            Some("failed") => Err(value.as_str().unwrap_or("Pocketop gave no reason.").into()),
            Some("denied") => Err("You are not allowed to do this.".into()),
            _ => Ok(value),
        };
        let to = lock(&self.0.waiting)
            .as_mut()
            .and_then(|all| all.remove(&id));
        if let Some(to) = to
            && to.send(result).is_ok()
        {
            self.wake();
        }
        lock(&self.0.watches).remove(&id)
    }

    /// Nobody gets an answer any more.
    pub(crate) fn end(&self) {
        *lock(&self.0.waiting) = None;
        self.wake();
    }
}
