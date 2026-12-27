//! Who runs the processes that belong to others, on Windows.
//!
//! The agent may not read that: a token has an access list of its own, and `SeDebugPrivilege` does
//! not pass it. It may read the environment, so it goes by what is in there.
//!
//! shortcut: a program can start another one with a wrong environment, and a process can change its
//! own. Ask the helper when the name has to be more than a label.

use std::collections::HashMap;
use std::ffi::OsString;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// Seconds in which a process may not have its environment yet.
const NEW: u64 = 60;

/// By PID and start time. Empty when the environment does not tell.
#[derive(Default)]
pub(super) struct Accounts(HashMap<(u32, u64), String>);

impl Accounts {
    /// Looks at each process only once.
    pub(super) fn refresh(&mut self, system: &System) {
        let now = crate::now() as u64 / 1000;
        let mut known = HashMap::new();
        let mut unknown = Vec::new();
        for (pid, process) in system.processes() {
            if process.user_id().is_some() || pid.as_u32() == 0 {
                continue;
            }
            let key = (pid.as_u32(), process.start_time());
            match self.0.remove(&key) {
                Some(name) if !name.is_empty() || now.saturating_sub(key.1) > NEW => {
                    known.insert(key, name);
                }
                _ => unknown.push(*pid),
            }
        }
        // One of its own, because an environment can hold secrets and should not stay in memory.
        if let Some(mut other) = System::new().ok().filter(|_| !unknown.is_empty()) {
            let what = ProcessRefreshKind::nothing()
                .without_tasks()
                .with_environ(UpdateKind::Always);
            other.refresh_processes_specifics(ProcessesToUpdate::Some(&unknown), false, what);
            for pid in unknown {
                if let Some(process) = other.process(pid) {
                    let name = name_in(process.environ()).unwrap_or_default();
                    known.insert((pid.as_u32(), process.start_time()), name);
                }
            }
        }
        self.0 = known;
    }

    pub(super) fn name(&self, pid: Pid, started: u64) -> Option<String> {
        self.0.get(&(pid.as_u32(), started)).cloned()
    }
}

/// Names the accounts of Windows itself like `processes::system_account`.
fn name_in(environment: &[OsString]) -> Option<String> {
    let value = |name: &str| {
        environment.iter().find_map(|entry| {
            let (key, value) = entry.to_str()?.split_once('=')?;
            key.eq_ignore_ascii_case(name).then_some(value)
        })
    };
    // Services have the name of the computer as theirs, so the folder says more.
    if let Some(folder) = value("USERPROFILE") {
        let mut parts = folder.trim_end_matches('\\').rsplit('\\');
        let (last, parent) = (parts.next()?, parts.next().unwrap_or_default());
        if last.eq_ignore_ascii_case("systemprofile") {
            return Some("SYSTEM".into());
        }
        if parent.eq_ignore_ascii_case("ServiceProfiles") {
            return Some(match last.to_ascii_lowercase().as_str() {
                "localservice" => "LOCAL SERVICE".into(),
                "networkservice" => "NETWORK SERVICE".into(),
                _ => last.into(),
            });
        }
    }
    let Some(name) = value("USERNAME").filter(|name| !name.is_empty()) else {
        // Browsers leave little more than this to the processes that show pages.
        let (home, _) = value("LOCALAPPDATA")?.split_once(r"\AppData\")?;
        return Some(home.rsplit('\\').next()?.into());
    };
    let computer = value("COMPUTERNAME").unwrap_or_default();
    if name.strip_suffix('$') == Some(computer) {
        return Some("SYSTEM".into());
    }
    Some(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_account_in_the_environment() {
        let name = |entries: &[&str]| {
            let entries: Vec<_> = entries.iter().map(OsString::from).collect();
            name_in(&entries)
        };
        let services = r"USERPROFILE=C:\Windows\ServiceProfiles";
        let own = [r"=C:=C:\", r"UserProfile=C:\Users\anna.PC", "USERNAME=anna"];
        assert_eq!(name(&own).as_deref(), Some("anna"));
        let system = r"USERPROFILE=C:\WINDOWS\system32\config\systemprofile";
        assert_eq!(name(&["USERNAME=PC$", system]).as_deref(), Some("SYSTEM"));
        let computer = ["COMPUTERNAME=PC", "USERNAME=PC$"];
        assert_eq!(name(&computer).as_deref(), Some("SYSTEM"));
        for (folder, account) in [
            ("LocalService", "LOCAL SERVICE"),
            ("NetworkService", "NETWORK SERVICE"),
            ("pocketop", "pocketop"),
        ] {
            let folder = format!(r"{services}\{folder}");
            assert_eq!(name(&[&folder, "USERNAME=PC$"]).as_deref(), Some(account));
        }
        let page = r"LOCALAPPDATA=C:\Users\Jürgen Müller\AppData\Local";
        assert_eq!(name(&[page]).as_deref(), Some("Jürgen Müller"));
        assert_eq!(name(&[]), None);
    }

    #[test]
    fn reads_the_environment_of_another_process() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .env("USERPROFILE", r"C:\Users\anna")
            .env("USERNAME", "anna")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut system = System::new().unwrap();
        // Without asking for users, so nobody has one.
        let what = ProcessRefreshKind::nothing().without_tasks();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
        let mut accounts = Accounts::default();
        accounts.refresh(&system);
        let pid = Pid::from_u32(child.id());
        let name = accounts.name(pid, system.process(pid).unwrap().start_time());
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(name.as_deref(), Some("anna"));
    }
}
