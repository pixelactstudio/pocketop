//! Answers that come from the machine and not from the history: its log, a close look at one
//! process, and the names of addresses. Each can take a while, so it gets a thread of its own.

use std::net::SocketAddr;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use pocketop_config::Commands;
use pocketop_core::actions::ENDED;
use pocketop_core::protocol::{Reply, Request};
use pocketop_core::{LogQuery, Reader, TimeRange, host_name_of, process_details_as};
use pocketop_store::shown;
use tokio::sync::{Semaphore, oneshot};

use crate::agent::{Agent, sane};
use crate::history::Turn;

/// The app waits for 20 seconds, and can ask for the lines and for their number at once.
const LOG_PATIENCE: Duration = Duration::from_secs(8);
const MAX_LINES: usize = 1_000;
const LONGEST_MESSAGE: usize = 2_000;
const MOST_LOG_BYTES: usize = 900_000;
const LONGEST_ACTIVITY: i64 = 24 * 3_600_000;

/// Works on a thread, but not on one of the runtime, which ends the program when the system has
/// none left. `work` can ask whether somebody still waits for it.
pub async fn aside<T: Send + 'static>(
    name: &str,
    work: impl FnOnce(&(dyn Fn() -> bool + Sync)) -> T + Send + 'static,
) -> Result<T, String> {
    let (done, result) = oneshot::channel();
    let work = move || {
        let answer = work(&|| !done.is_closed());
        let _ = done.send(answer);
    };
    let thread = thread::Builder::new().name(name.into()).spawn(work);
    thread.map_err(|error| error.to_string())?;
    result.await.map_err(|error| error.to_string())
}

impl Agent {
    /// Answers a permitted request about the log. The turn ends when both the caller and the thread
    /// are done with it, because the thread goes on for a moment when the client leaves.
    pub async fn log(&self, request: Request, turn: Arc<Turn>) -> Reply {
        let commands = *self.shown_commands.borrow();
        let answer = aside("log", move |is_wanted| {
            let _turn = turn;
            read_log(request, commands, is_wanted)
        });
        let answer = answer.await.and_then(|answer| answer);
        answer.unwrap_or_else(Reply::Failed)
    }

    /// The start time guards against a PID that was given to another process, so it has to be
    /// there. For `turn` see [`Agent::log`].
    pub async fn details(&self, pid: u32, started: Option<u64>, turn: Arc<Turn>) -> Reply {
        let Some(started) = started else {
            return Reply::Failed("The start time of the process is missing".into());
        };
        let commands = *self.shown_commands.borrow();
        let details = aside("details", move |is_wanted| {
            let _turn = turn;
            let show = |name: &str, command: &str| shown(commands, name, command);
            process_details_as(pid, started, show, is_wanted)
        });
        match details.await {
            Ok(Some(details)) => {
                let remotes = details.connections.iter().map(|one| one.remote.parse());
                self.names
                    .give(remotes.flatten().map(|remote: SocketAddr| remote.ip()));
                Reply::ProcessDetails(Box::new(details))
            }
            Ok(None) => Reply::Failed(ENDED.into()),
            Err(error) => Reply::Failed(error),
        }
    }

    /// Asks the resolver of the machine. What it does not know in time has no name.
    pub async fn names(&self, addresses: Vec<String>, turns: &Arc<Semaphore>) -> Reply {
        match self.names.look_up(addresses, turns, host_name_of).await {
            Ok(names) => Reply::Names(names),
            Err(error) => Reply::Failed(error),
        }
    }
}

fn read_log(
    request: Request,
    commands: Commands,
    is_wanted: &(dyn Fn() -> bool + Sync),
) -> Result<Reply, String> {
    let user = std::env::var("USER").unwrap_or_else(|_| "pocketop".into());
    let advice = if cfg!(windows) {
        "The agent may not read the event log. Make its account a member of Event Log Readers, and \
         restart it. See docs/install.md"
            .to_owned()
    } else {
        format!(
            "The agent may not read the log of the whole system. Run `sudo usermod -aG \
             systemd-journal {user}` and restart it. See docs/install.md"
        )
    };
    let reader = Reader {
        // A message has no name that could stand for it, so `name` hides what `redacted` hides.
        show: &|message| match commands {
            Commands::Full => message.to_owned(),
            Commands::Redacted | Commands::Name => shown(Commands::Redacted, "", message),
        },
        is_wanted,
        patience: LOG_PATIENCE,
        longest_message: LONGEST_MESSAGE,
        most_bytes: MOST_LOG_BYTES,
        advice: Some(&advice),
    };
    match request {
        Request::Logs { query } => {
            let query = LogQuery {
                limit: query.limit.min(MAX_LINES),
                ..query
            };
            reader.logs(&query).map(Reply::Logs)
        }
        Request::LogActivity { range, service } => {
            let range = short(sane(range)?)?;
            reader.activity(range, service).map(Reply::LogActivity)
        }
        _ => Err("This is no question about the log".into()),
    }
}

fn short(range: TimeRange) -> Result<TimeRange, String> {
    // `sane` can add a moment.
    if range.to - range.from > LONGEST_ACTIVITY + 1_000 {
        return Err("At most 24 hours at once".into());
    }
    Ok(range)
}
