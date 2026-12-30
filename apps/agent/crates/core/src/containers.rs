//! Containers of Docker and Podman, asked over the socket that their own programs use.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use crate::processes::{elapsed, rate};
use crate::{Container, Process, Text};

#[derive(Default)]
pub(crate) struct Containers {
    /// Full ID and name of every container with a process in it. No name when nobody knows it.
    names: HashMap<String, Option<Text>>,
    /// The last answer of the engines.
    listed: Vec<Listed>,
    /// A question that was not answered in time. Another one waits until this one is, so an
    /// engine that hangs does not collect threads.
    asked: Option<Receiver<Answers>>,
    /// Why `listed` does not have everything.
    missing: Option<String>,
    has_answered: bool,
    /// Nanoseconds of CPU time per container at the last reading.
    cpu_times: HashMap<String, u64>,
    read_at: Option<Instant>,
}

/// Of all engines, and why one of them gave none.
type Answers = (Vec<Listed>, Option<String>);

/// One entry of `GET /containers/json`. Podman answers in the same form.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Listed {
    id: String,
    #[serde(default)]
    names: Option<Vec<String>>,
    #[serde(default)]
    image: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    status: String,
}

impl Listed {
    fn name(&self) -> Option<&str> {
        Some(self.names.as_ref()?.first()?.trim_start_matches('/'))
    }
}

impl Containers {
    /// `groups` has the cgroup of every container with a process in it, by full ID.
    pub(crate) fn read(
        &mut self,
        groups: &HashMap<&str, &str>,
        processes: &[Process],
    ) -> Vec<Container> {
        let elapsed = elapsed(&mut self.read_at);
        self.ask(processes);
        let mut cpu_times = HashMap::new();
        let mut containers: Vec<_> = self
            .listed
            .iter()
            .map(|listed| {
                let (cpu_time, memory) = groups
                    .get(listed.id.as_str())
                    .map_or((None, None), |group| usage(group));
                let cpu = cpu_time.map(|now| {
                    // One that started since the last reading did everything after it.
                    let before = self.cpu_times.get(&listed.id).copied().unwrap_or(0);
                    cpu_times.insert(listed.id.clone(), now);
                    (rate(now.saturating_sub(before), elapsed) / 1e7) as f32
                });
                Container {
                    id: short(&listed.id).to_owned(),
                    name: listed.name().unwrap_or(short(&listed.id)).to_owned(),
                    image: listed.image.clone(),
                    running: matches!(listed.state.as_str(), "running" | "paused"),
                    status: listed.status.clone(),
                    cpu,
                    memory,
                }
            })
            .collect();
        self.cpu_times = cpu_times;
        containers.sort_by(|a, b| (!a.running, &a.name).cmp(&(!b.running, &b.name)));
        containers
    }

    /// Why the last list does not have everything. An engine that has stopped since is no reason:
    /// then its containers have stopped too.
    pub(crate) fn missing(&self) -> Option<&str> {
        self.missing.as_deref()
    }

    /// Replaces the full IDs in `processes` by names.
    pub(crate) fn name(&mut self, groups: &HashMap<&str, &str>, processes: &mut [Process]) {
        self.names.retain(|id, _| groups.contains_key(id.as_str()));
        let unknown: Vec<_> = groups
            .keys()
            .filter(|id| !self.names.contains_key(**id))
            .collect();
        if !unknown.is_empty() {
            let mut names: Vec<_> = unknown.iter().map(|id| name_from_files(id)).collect();
            // The files are cheaper than a question, which can even start Podman.
            if names.contains(&None) {
                self.ask(processes);
            }
            for (id, name) in unknown.into_iter().zip(&mut names) {
                self.names
                    .insert((*id).to_owned(), name.take().map(Text::from));
            }
        }
        for listed in &self.listed {
            if let (Some(known), Some(name)) = (self.names.get_mut(&listed.id), listed.name()) {
                // Also after a container was given another name.
                *known = Some(name.into());
            }
        }
        for id in processes
            .iter_mut()
            .filter_map(|process| process.container.as_mut())
        {
            *id = match self.names.get(&**id) {
                Some(Some(name)) => name.clone(),
                _ => short(id).into(),
            };
        }
    }

    /// The same for crashes. Call it before [`Containers::name`], which forgets a container that has
    /// ended with its program.
    #[cfg(target_os = "linux")]
    pub(crate) fn name_crashes(&self, crashes: &mut [crate::ProgramCrash]) {
        for id in crashes
            .iter_mut()
            .filter_map(|crash| crash.container.as_mut())
        {
            let known = self.names.get(&**id).cloned().flatten();
            let name = known.or_else(|| name_from_files(id).map(Text::from));
            *id = name.unwrap_or_else(|| short(id).into());
        }
    }

    /// Asks every engine that runs. Keeps the old answer when there is no new one in time.
    fn ask(&mut self, processes: &[Process]) {
        let (answer, patience) = match self.asked.take() {
            Some(answer) => (answer, Duration::ZERO),
            None => {
                let sockets = sockets(processes);
                if sockets.is_empty() {
                    self.listed.clear();
                    let missing = || "neither Docker nor Podman runs here".to_owned();
                    self.missing = (!self.has_answered).then(missing);
                    return;
                }
                let (send, answer) = channel();
                let work = move || {
                    let mut answers = (Vec::new(), None);
                    for socket in sockets {
                        match list(&socket) {
                            Ok(listed) => answers.0.extend(listed),
                            Err(error) => answers.1 = Some(format!("{socket}: {error}")),
                        }
                    }
                    // Nobody listens any more when the collector is gone.
                    let _ = send.send(answers);
                };
                let thread = std::thread::Builder::new().name("containers".into());
                if thread.spawn(work).is_err() {
                    return;
                }
                (answer, Duration::from_secs(2))
            }
        };
        match answer.recv_timeout(patience) {
            Ok((listed, missing)) => {
                self.has_answered |= missing.is_none();
                (self.listed, self.missing) = (listed, missing);
            }
            Err(RecvTimeoutError::Timeout) => {
                self.missing = Some("the engine does not answer".into());
                self.asked = Some(answer);
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.listed.clear();
                self.missing = Some("the engine cannot be asked".into());
            }
        }
    }
}

/// The form that the engines print themselves.
fn short(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

#[cfg(target_os = "linux")]
fn usage(group: &str) -> (Option<u64>, Option<u64>) {
    (crate::cgroup::cpu_time(group), crate::cgroup::memory(group))
}

/// Containers run inside a virtual machine here, so their processes cannot be seen.
#[cfg(not(target_os = "linux"))]
fn usage(_: &str) -> (Option<u64>, Option<u64>) {
    (None, None)
}

#[cfg(target_os = "linux")]
fn sockets(processes: &[Process]) -> Vec<String> {
    let user = std::env::var("XDG_RUNTIME_DIR").ok();
    let folders = || ["/run"].into_iter().chain(user.as_deref());
    // systemd starts Docker as soon as someone connects to its socket. Watching must not do that.
    let docker = processes.iter().any(|process| process.name == "dockerd");
    let docker = docker.then(|| folders().map(|folder| format!("{folder}/docker.sock")));
    docker
        .into_iter()
        .flatten()
        .chain(folders().map(|folder| format!("{folder}/podman/podman.sock")))
        .filter(|socket| std::path::Path::new(socket).exists())
        .collect()
}

#[cfg(target_os = "macos")]
fn sockets(_: &[Process]) -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    // The first one is often a link to the second.
    [
        "/var/run/docker.sock".to_owned(),
        format!("{home}/.docker/run/docker.sock"),
    ]
    .into_iter()
    .find(|socket| std::path::Path::new(socket).exists())
    .into_iter()
    .collect()
}

#[cfg(windows)]
fn sockets(processes: &[Process]) -> Vec<String> {
    let engines = ["com.docker.backend.exe", "dockerd.exe"];
    let docker = processes
        .iter()
        .any(|process| engines.contains(&process.name.as_str()));
    docker
        .then(|| r"\\.\pipe\docker_engine".to_owned())
        .into_iter()
        .collect()
}

#[cfg(unix)]
fn connect(socket: &str) -> std::io::Result<impl Read + Write> {
    std::os::unix::net::UnixStream::connect(socket)
}

#[cfg(windows)]
fn connect(pipe: &str) -> std::io::Result<impl Read + Write> {
    use std::os::windows::fs::OpenOptionsExt;

    use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;

    const PIPE_BUSY: i32 = 231;
    let open = || {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            // While Docker does not run, any program can offer this pipe. Do not let it act as
            // this user.
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(pipe)
    };
    let mut result = open();
    // Busy for the moment between one client and the next.
    for _ in 0..20 {
        match &result {
            Err(error) if error.raw_os_error() == Some(PIPE_BUSY) => {
                std::thread::sleep(Duration::from_millis(20));
                result = open();
            }
            _ => break,
        }
    }
    result
}

fn list(socket: &str) -> std::io::Result<Vec<Listed>> {
    const LARGEST_ANSWER: u64 = 16 << 20;

    let mut stream = connect(socket)?;
    // With version 1.0 the answer comes in one piece and ends with the connection.
    stream.write_all(b"GET /containers/json?all=1 HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
    let mut answer = Vec::new();
    stream.take(LARGEST_ANSWER).read_to_end(&mut answer)?;
    parse_answer(&answer).ok_or_else(|| std::io::ErrorKind::InvalidData.into())
}

fn parse_answer(answer: &[u8]) -> Option<Vec<Listed>> {
    let body = answer.windows(4).position(|end| end == b"\r\n\r\n")? + 4;
    let status = answer.split(|byte| *byte == b' ').nth(1)?;
    (status == b"200").then(|| serde_json::from_slice(&answer[body..]).ok())?
}

/// Looks where Kubernetes and Podman note names, because Kubernetes has no such socket, and that
/// of Podman is usually off.
fn name_from_files(id: &str) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let logs = std::fs::read_dir("/var/log/containers").into_iter();
    let kubernetes = logs
        .flatten()
        .flatten()
        .find_map(|log| kubernetes_name(log.file_name().to_str()?, id));
    kubernetes.or_else(|| {
        let home = std::env::var("HOME").unwrap_or_default();
        ["/var/lib".to_owned(), format!("{home}/.local/share")]
            .iter()
            .find_map(|folder| {
                let list = "containers/storage/overlay-containers/containers.json";
                podman_name(&std::fs::read(format!("{folder}/{list}")).ok()?, id)
            })
    })
}

/// Log files are named `<pod>_<namespace>_<container>-<id>.log`.
fn kubernetes_name(log: &str, id: &str) -> Option<String> {
    let name = log.strip_suffix(".log")?.strip_suffix(id)?;
    let mut parts = name.strip_suffix('-')?.split('_');
    let (pod, _, container) = (parts.next()?, parts.next()?, parts.next()?);
    Some(format!("{pod}/{container}"))
}

fn podman_name(list: &[u8], id: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Stored {
        id: String,
        #[serde(default)]
        names: Vec<String>,
    }
    let stored: Vec<Stored> = serde_json::from_slice(list).ok()?;
    stored
        .into_iter()
        .find(|container| container.id == id)?
        .names
        .into_iter()
        .next()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEB: &str = "5b731fb000d00faaa0bde1ccc387dfd39392716df4853a74449ec0a94365f025";
    const JOB: &str = "c836acdeb4517b9c15787053993fcb30937541755ef9d8f2b1cd4321c58a145f";

    fn answer() -> Vec<u8> {
        format!(
            "HTTP/1.0 200 OK\r\nApi-Version: 1.52\r\nContent-Type: application/json\r\n\r\n\
             [{{\"Id\":\"{JOB}\",\"Names\":[\"/job\"],\"Image\":\"alpine\",\"State\":\"exited\",\
             \"Status\":\"Exited (0) 2 days ago\",\"Ports\":[]}},\
             {{\"Id\":\"{WEB}\",\"Names\":[\"/web\"],\"Image\":\"nginx:1\",\"State\":\"running\",\
             \"Status\":\"Up 3 hours (healthy)\",\"Labels\":{{\"a\":\"b\"}}}}]\n"
        )
        .into_bytes()
    }

    #[test]
    fn reads_the_answer_of_an_engine() {
        let listed = parse_answer(&answer()).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[1].name(), Some("web"));
        assert_eq!(listed[1].status, "Up 3 hours (healthy)");

        // Podman leaves names empty for a container that is just being made.
        let nameless = format!("HTTP/1.1 200 OK\r\n\r\n[{{\"Id\":\"{WEB}\",\"Names\":null}}]");
        assert_eq!(parse_answer(nameless.as_bytes()).unwrap()[0].name(), None);
        assert_eq!(parse_answer(b"HTTP/1.0 500 Oops\r\n\r\n[]"), None);
        assert_eq!(parse_answer(b"HTTP/1.0 200 OK\r\n\r\n[{"), None);
        assert_eq!(parse_answer(b""), None);
    }

    #[test]
    fn puts_names_and_containers_together() {
        let mut containers = Containers {
            listed: parse_answer(&answer()).unwrap(),
            ..Containers::default()
        };
        let other = "f".repeat(64);
        let groups = HashMap::from([(WEB, "/nowhere"), (other.as_str(), "/nowhere")]);
        let process = |id: &str| Process {
            container: Some(id.into()),
            ..Process::default()
        };
        // Known to be nameless, so nothing asks a real engine.
        containers.names = HashMap::from([(WEB.to_owned(), None), (other.clone(), None)]);
        let mut processes = [process(WEB), process(&other), Process::default()];
        containers.name(&groups, &mut processes);
        assert_eq!(processes[0].container.as_deref(), Some("web"));
        assert_eq!(processes[1].container.as_deref(), Some("ffffffffffff"));
        assert_eq!(processes[2].container, None);

        // Forgets what is gone.
        containers.name(&HashMap::new(), &mut []);
        assert!(containers.names.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn asks_over_a_socket() {
        let path = std::env::temp_dir().join(format!("pocketop-engine-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let server = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let thread = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 256];
            let length = stream.read(&mut request).unwrap();
            stream.write_all(&answer()).unwrap();
            String::from_utf8_lossy(&request[..length]).into_owned()
        });
        let listed = list(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(
            thread
                .join()
                .unwrap()
                .starts_with("GET /containers/json?all=1 HTTP/1.0\r\n")
        );
    }

    #[test]
    fn finds_names_without_an_engine() {
        let log = format!("web-7d4b9c_default_nginx-{WEB}.log");
        assert_eq!(
            kubernetes_name(&log, WEB).as_deref(),
            Some("web-7d4b9c/nginx")
        );
        assert_eq!(kubernetes_name(&log, JOB), None);

        let stored = format!(
            "[{{\"id\":\"{JOB}\",\"names\":[\"job\"],\"image\":\"1f\",\"layer\":\"2e\",\
             \"metadata\":\"{{}}\",\"created\":\"2026-12-01T10:00:00Z\"}},{{\"id\":\"{WEB}\"}}]"
        );
        assert_eq!(podman_name(stored.as_bytes(), JOB).as_deref(), Some("job"));
        assert_eq!(podman_name(stored.as_bytes(), WEB), None);
    }
}
