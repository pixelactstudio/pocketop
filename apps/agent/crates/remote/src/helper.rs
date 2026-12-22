//! The only part that runs with full privileges. It does two things, and only for the agent: end
//! a process and restart a service. It is a separate process, and only installed on request.

/// What the agent may ask for.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Kill { pid: u32, started: u64 },
    RestartService { name: String },
}

/// Asks the helper. The error says so when it is not installed.
pub async fn ask(action: Action) -> Result<(), String> {
    todo!()
}

/// Runs the helper until it is stopped.
pub async fn run() -> std::io::Result<()> {
    todo!()
}
