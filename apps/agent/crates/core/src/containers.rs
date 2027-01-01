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
    /// What the engine says it has used. Only asked for where its processes cannot be seen.
    #[serde(skip)]
    used: Option<Used>,
    /// Percent of one core since the answer before.
    #[serde(skip)]
    cpu: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Used {
    /// Nanoseconds since it started.
    cpu_time: u64,
    memory: Option<u64>,
    at: Instant,
}

impl Listed {
    fn name(&self) -> Option<&str> {
        Some(self.names.as_ref()?.first()?.trim_start_matches('/'))
    }

    fn is_running(&self) -> bool {
        matches!(self.state.as_str(), "running" | "paused")
    }

    fn compare(&mut self, before: &[Self]) {
        let before = before.iter().find(|before| before.id == self.id);
        if let (Some(now), Some(before)) = (self.used, before.and_then(|before| before.used)) {
            let elapsed = now.at.checked_duration_since(before.at);
            let elapsed = elapsed.map(|time| time.as_secs_f64());
            // Less than before means that it was started again.
            let used = now.cpu_time.checked_sub(before.cpu_time);
            self.cpu = used.map(|used| (rate(used, elapsed) / 1e7) as f32);
        }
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
                let memory = memory.or(listed.used.and_then(|used| used.memory));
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
                    running: listed.is_running(),
                    status: listed.status.clone(),
                    cpu: cpu.or(listed.cpu),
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
                            Ok(mut listed) => {
                                if !cfg!(target_os = "linux") {
                                    for one in listed.iter_mut().filter(|one| one.is_running()) {
                                        one.used = used(&socket, &one.id);
                                    }
                                }
                                answers.0.extend(listed);
                            }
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
            Ok((mut listed, missing)) => {
                for one in &mut listed {
                    one.compare(&self.listed);
                }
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

/// Containers run inside a virtual machine here, so their processes cannot be seen. The engine says
/// what they use.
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
    let answer = ask_engine(socket, "/containers/json?all=1")?;
    parse_answer(&answer).ok_or_else(|| std::io::ErrorKind::InvalidData.into())
}

/// `one-shot` is for an answer at once. Without it, the engine waits a second to compare.
fn used(socket: &str, id: &str) -> Option<Used> {
    // It becomes a part of the path.
    if !id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return None;
    }
    let path = format!("/containers/{id}/stats?stream=false&one-shot=true");
    parse_used(&ask_engine(socket, &path).ok()?)
}

fn ask_engine(socket: &str, path: &str) -> std::io::Result<Vec<u8>> {
    const LARGEST_ANSWER: u64 = 16 << 20;

    let mut stream = connect(socket)?;
    // With version 1.0 the answer comes in one piece and ends with the connection.
    stream.write_all(format!("GET {path} HTTP/1.0\r\nHost: localhost\r\n\r\n").as_bytes())?;
    let mut answer = Vec::new();
    stream.take(LARGEST_ANSWER).read_to_end(&mut answer)?;
    Ok(answer)
}

fn parse_answer<T: serde::de::DeserializeOwned>(answer: &[u8]) -> Option<T> {
    let body = answer.windows(4).position(|end| end == b"\r\n\r\n")? + 4;
    let status = answer.split(|byte| *byte == b' ').nth(1)?;
    (status == b"200").then(|| serde_json::from_slice(&answer[body..]).ok())?
}

/// The answer to `GET /containers/<id>/stats`.
fn parse_used(answer: &[u8]) -> Option<Used> {
    #[derive(serde::Deserialize)]
    struct Stats {
        cpu_stats: Cpu,
        #[serde(default)]
        memory_stats: Memory,
    }
    #[derive(serde::Deserialize)]
    struct Cpu {
        cpu_usage: CpuUsage,
    }
    #[derive(serde::Deserialize)]
    struct CpuUsage {
        total_usage: u64,
    }
    #[derive(Default, serde::Deserialize)]
    struct Memory {
        usage: Option<u64>,
        #[serde(default)]
        stats: Files,
        /// Only for containers of Windows.
        privateworkingset: Option<u64>,
    }
    #[derive(Default, serde::Deserialize)]
    struct Files {
        /// Files that are kept in memory until something else needs it.
        #[serde(alias = "total_inactive_file")]
        inactive_file: Option<u64>,
    }
    let stats: Stats = parse_answer(answer)?;
    let (time, memory) = (stats.cpu_stats.cpu_usage.total_usage, stats.memory_stats);
    let files = memory.stats.inactive_file.unwrap_or(0);
    Some(Used {
        // Those of Windows count in steps of 100 nanoseconds.
        cpu_time: time.saturating_mul(if memory.privateworkingset.is_some() {
            100
        } else {
            1
        }),
        memory: memory
            .privateworkingset
            .or(memory.usage.map(|usage| usage.saturating_sub(files))),
        at: Instant::now(),
    })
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
        let listed: Vec<Listed> = parse_answer(&answer()).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[1].name(), Some("web"));
        assert_eq!(listed[1].status, "Up 3 hours (healthy)");

        // Podman leaves names empty for a container that is just being made.
        let nameless = format!("HTTP/1.1 200 OK\r\n\r\n[{{\"Id\":\"{WEB}\",\"Names\":null}}]");
        let listed: Vec<Listed> = parse_answer(nameless.as_bytes()).unwrap();
        assert_eq!(listed[0].name(), None);
        assert_eq!(
            parse_answer::<Vec<Listed>>(b"HTTP/1.0 500 Oops\r\n\r\n[]"),
            None
        );
        assert_eq!(
            parse_answer::<Vec<Listed>>(b"HTTP/1.0 200 OK\r\n\r\n[{"),
            None
        );
        assert_eq!(parse_answer::<Vec<Listed>>(b""), None);
    }

    #[test]
    fn knows_what_a_container_uses_from_the_engine() {
        let used = |stats: &str| parse_used(format!("HTTP/1.0 200 OK\r\n\r\n{stats}").as_bytes());
        let linux = used(
            r#"{"cpu_stats": {"cpu_usage": {"total_usage": 5000000000}, "online_cpus": 8},
            "memory_stats": {"usage": 900, "stats": {"inactive_file": 300, "anon": 500}}}"#,
        );
        let linux = linux.unwrap();
        assert_eq!((linux.cpu_time, linux.memory), (5_000_000_000, Some(600)));
        let windows = used(
            r#"{"num_procs": 4, "cpu_stats": {"cpu_usage": {"total_usage": 7}},
            "memory_stats": {"commitbytes": 1, "privateworkingset": 4096}}"#,
        );
        let windows = windows.unwrap();
        assert_eq!((windows.cpu_time, windows.memory), (700, Some(4096)));
        // One that has just ended.
        assert_eq!(used(r#"{"cpu_stats": {}, "memory_stats": {}}"#), None);

        let mut listed: Vec<Listed> = parse_answer(&answer()).unwrap();
        let before = vec![Listed {
            used: Some(linux),
            ..listed[1].clone()
        }];
        let later = |cpu_time| Used {
            cpu_time,
            at: linux.at + Duration::from_secs(2),
            ..linux
        };
        listed[1].used = Some(later(6_000_000_000));
        listed[1].compare(&before);
        assert_eq!(listed[1].cpu, Some(50.0));
        listed[1].used = Some(later(1));
        listed[1].compare(&before);
        assert_eq!(listed[1].cpu, None);
    }

    #[test]
    #[ignore = "needs Docker with a container that runs"]
    fn an_engine_says_what_its_containers_use() {
        let sockets = if cfg!(windows) {
            vec![r"\\.\pipe\docker_engine".to_owned()]
        } else {
            vec!["/run/docker.sock".into(), "/var/run/docker.sock".into()]
        };
        let found = sockets
            .iter()
            .find_map(|socket| Some((socket, list(socket).ok()?)));
        let (socket, listed) = found.expect("Docker answers");
        // GitHub's machines have Docker, but nothing runs in it.
        let Some(running) = listed.iter().find(|one| one.is_running()) else {
            println!("no container runs, so there is nothing to check");
            return;
        };
        let started = Instant::now();
        let used = used(socket, &running.id).unwrap();
        println!("{used:?} in {:?}", started.elapsed());
        assert!(used.cpu_time > 0 && used.memory.is_some_and(|memory| memory > 100_000));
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
