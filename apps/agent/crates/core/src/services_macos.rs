//! What launchd runs: the daemons of the system, and the agents of this user while somebody is
//! logged in at the desktop. Those of Apple are left out, which are more than four hundred and mostly
//! run for a moment when something needs them. So are the apps that the user has opened.

#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};

use crate::{Process, Service, ServiceState};

#[derive(Default)]
pub(crate) struct Services {}

/// One line of the list of a domain.
#[derive(Debug, PartialEq)]
struct Job<'a> {
    label: &'a str,
    pid: Option<u32>,
    state: ServiceState,
    enabled: bool,
}

#[cfg(target_os = "macos")]
impl Services {
    pub(crate) fn read(&mut self, processes: &[Process], _: bool) -> Vec<Service> {
        let mut services: Vec<Service> = Vec::new();
        for domain in domains() {
            let list = launchctl(&["print", &domain]).unwrap_or_default();
            for job in jobs(&list) {
                if services.iter().all(|known| known.name != job.label) {
                    services.push(service(&job, processes));
                }
            }
        }
        services.sort_by_cached_key(|service| service.name.to_lowercase());
        services
    }
}

/// Where launchd keeps its jobs. Any user may ask for both.
#[cfg(target_os = "macos")]
fn domains() -> [String; 2] {
    // SAFETY: takes no pointers and cannot fail.
    let user = unsafe { libc::getuid() };
    ["system".into(), format!("gui/{user}")]
}

/// The text that it prints, or why it did not work.
#[cfg(target_os = "macos")]
fn launchctl(arguments: &[&str]) -> Result<String, String> {
    let output = Command::new("/bin/launchctl")
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("launchctl does not start: {error}"))?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if output.status.success() {
        Ok(text(&output.stdout))
    } else {
        Err(text(&output.stderr))
    }
}

fn service(job: &Job, processes: &[Process]) -> Service {
    let process = job
        .pid
        .and_then(|pid| processes.iter().find(|process| process.pid == pid));
    Service {
        name: job.label.to_owned(),
        // launchd has none, but the program often says more than the label.
        description: process.map_or_else(String::new, |process| process.name.to_string()),
        state: job.state,
        pid: job.pid,
        enabled: Some(job.enabled),
        // macOS says neither about processes of other users, which then have 0.
        memory: process
            .map(|process| process.memory)
            .filter(|memory| *memory > 0),
        restarts: None,
        since: process
            .filter(|process| process.started > 0)
            .map(|process| process.started as i64 * 1000),
    }
}

/// From what `launchctl print` says about a domain. Its lists look like this:
///
/// ```text
///     services = {
///                253      -      com.example.server
///                  0      78     com.example.broken
///     }
///     disabled services = {
///         "com.example.other" => disabled
///     }
/// ```
fn jobs(text: &str) -> Vec<Job<'_>> {
    let block = |name: &'static str| {
        text.lines()
            .skip_while(move |line| line.trim() != name)
            .skip(1)
            .take_while(|line| line.trim() != "}")
    };
    let disabled: Vec<_> = block("disabled services = {")
        .filter_map(|line| line.trim().strip_suffix("=> disabled"))
        .map(|label| label.trim().trim_matches('"'))
        .collect();
    let jobs = block("services = {").filter_map(|line| {
        let mut words = line.split_whitespace();
        let pid = words.next()?.parse().ok()?;
        let code = words.next()?;
        let label = words.next()?;
        if ["com.apple.", "application."]
            .iter()
            .any(|start| label.starts_with(start))
        {
            return None;
        }
        Some(Job {
            label,
            pid: (pid != 0).then_some(pid),
            state: state(pid, code),
            enabled: !disabled.contains(&label),
        })
    });
    jobs.collect()
}

/// `code` is what the last process ended with: `-` before the first one, and a signal as a negative
/// number.
fn state(pid: u32, code: &str) -> ServiceState {
    /// How launchd itself stops something.
    const STOPPED: [i32; 2] = [-15, -9];

    if pid != 0 {
        return ServiceState::Running;
    }
    match code.parse::<i32>() {
        Ok(code) if code != 0 && !STOPPED.contains(&code) => ServiceState::Failed,
        _ => ServiceState::Stopped,
    }
}

/// Starts it again, also when it does not run.
#[cfg(target_os = "macos")]
pub(crate) fn restart(name: &str) -> Result<(), String> {
    for domain in domains() {
        let list = launchctl(&["print", &domain]).unwrap_or_default();
        if jobs(&list).iter().all(|job| job.label != name) {
            continue;
        }
        // One argument, and the name has been checked for slashes.
        let target = format!("{domain}/{name}");
        return match launchctl(&["kickstart", "-k", &target]) {
            Ok(_) => Ok(()),
            Err(error) => Err(explain(&target, name, &error)),
        };
    }
    Err(format!("There is no service {name}."))
}

/// The name of the program that a job runs, as the log calls it. Nothing when there is no such job.
#[cfg(target_os = "macos")]
pub(crate) fn program(name: &str) -> Option<String> {
    let jobs = domains()
        .into_iter()
        .map(|domain| format!("{domain}/{name}"));
    jobs.filter_map(|job| launchctl(&["print", &job]).ok())
        .find_map(|text| program_of(&text).map(str::to_owned))
}

/// From a line such as `program = /usr/libexec/sshd-keygen-wrapper`. Nothing for a name that could
/// end the text it is put into.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn program_of(text: &str) -> Option<&str> {
    let path = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("program = "))?;
    path.rsplit('/')
        .next()
        .filter(|name| !name.is_empty() && !name.contains(['"', '\\']))
}

fn explain(target: &str, name: &str, error: &str) -> String {
    if error.contains("not permitted") || error.contains("not privileged") {
        format!(
            "You do not have permission to restart {name}. Run `sudo launchctl kickstart -k {target}`."
        )
    } else {
        let reason = error.lines().next().unwrap_or("launchctl gave no reason");
        format!("{name} did not restart: {reason}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_jobs_of_a_domain() {
        let text = "system = {\n\ttype = system\n\tservices = {\n\
            \t\t       0      - \tcom.apple.rpmuxd\n\
            \t\t     253      - \tcom.example.server\n\
            \t\t       0     78 \tcom.example.broken\n\
            \t\t       0    -15 \tcom.openssh.sshd\n\
            \t\t       0   (pe) \tcom.example.waits\n\
            \t\t     300      0 \tapplication.com.example.app.123.456\n\
            \t}\n\n\tattractive services = {\n\t\tcom.example.none\n\t}\n\n\
            \tdisabled services = {\n\t\t\"com.openssh.sshd\" => disabled\n\
            \t\t\"com.example.server\" => enabled\n\t}\n}\n";
        let found = jobs(text);
        let found: Vec<_> = found
            .iter()
            .map(|job| (job.label, job.pid, job.state, job.enabled))
            .collect();
        assert_eq!(
            found,
            [
                ("com.example.server", Some(253), ServiceState::Running, true),
                ("com.example.broken", None, ServiceState::Failed, true),
                ("com.openssh.sshd", None, ServiceState::Stopped, false),
                ("com.example.waits", None, ServiceState::Stopped, true),
            ]
        );
        assert!(jobs("").is_empty());

        let job = "a = {\n\tstate = running\n\n\tprogram = /opt/some app/bin/server\n}";
        assert_eq!(program_of(job), Some("server"));
        assert_eq!(program_of("\tprogram = /a\" OR \"b"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn launchd_has_services() {
        let services = Services::default().read(&[], false);
        for service in &services {
            println!("{service:?}");
        }
        assert!(
            services
                .iter()
                .any(|service| service.name == "com.openssh.sshd")
        );
        assert!(restart("com.example.none").is_err());
    }
}
