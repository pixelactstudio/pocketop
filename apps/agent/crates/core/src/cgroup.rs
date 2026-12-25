//! Which service and container a process belongs to, from the path of its cgroup.

/// ID and cgroup path of a container.
pub(crate) type ContainerGroup = (String, String);

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Group {
    pub service: Option<String>,
    pub container: Option<ContainerGroup>,
}

/// Takes the text of `/proc/<pid>/cgroup`: one line `0::/path`, or on older systems one line
/// per controller, such as `4:memory:/path`.
pub(crate) fn parse(text: &str) -> Group {
    let mut group = Group::default();
    for path in text.lines().filter_map(|line| line.splitn(3, ':').nth(2)) {
        group.container = group.container.or_else(|| container(path));
        group.service = group.service.or_else(|| service(path));
    }
    group
}

/// The group itself, or nothing for one that is in none. Older systems have several, and systemd
/// keeps its own there.
#[cfg(target_os = "linux")]
pub(crate) fn path(text: &str) -> Option<String> {
    let of = |start: &str| text.lines().find_map(|line| line.strip_prefix(start));
    let is_group = |path: &&str| !path.is_empty() && *path != "/";
    let unified = of("0::").filter(is_group);
    let path = unified.or_else(|| {
        let line = text.lines().find(|line| line.contains(":name=systemd:"))?;
        line.splitn(3, ':').nth(2).filter(is_group)
    });
    path.map(str::to_owned)
}

/// Docker, Podman, containerd and Kubernetes all name the cgroup after the ID, with something
/// different around it. The outermost one is the container that this machine knows about.
fn container(path: &str) -> Option<ContainerGroup> {
    let id = path.split('/').find_map(container_id)?;
    let start = path.find(id)?;
    let end = path[start..]
        .find('/')
        .map_or(path.len(), |slash| start + slash);
    Some((id.to_owned(), path[..end].to_owned()))
}

fn container_id(unit: &str) -> Option<&str> {
    let name = unit.strip_suffix(".scope").unwrap_or(unit);
    let id = name.rsplit(['-', ':']).next()?;
    let is_id = id.len() == 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
    // `conmon` watches a container from the outside.
    (is_id && !name.contains("conmon")).then_some(id)
}

/// The unit of a system service as systemd calls it, and a readable name for everything that a
/// user runs, such as `firefox` or `pipewire`. So the two never look the same.
fn service(path: &str) -> Option<String> {
    let mut units = path.split('/');
    let system = units.find(|unit| unit.ends_with(".service"))?;
    if !system.starts_with("user@") {
        return Some(system.to_owned());
    }
    match units.find(|unit| unit.ends_with(".service") || unit.ends_with(".scope")) {
        None | Some("init.scope") => Some(system.to_owned()),
        Some(unit) if container_id(unit).is_some() => None,
        Some(unit) => Some(readable(unit)),
    }
}

/// Desktops name the unit of an app `app-<launcher>-<app>-<random>.scope` or
/// `app-<launcher>-<app>@<random>.service`, and not all of them have a launcher.
fn readable(unit: &str) -> String {
    let (mut name, kind) = unit.rsplit_once('.').unwrap_or((unit, ""));
    if kind == "scope" {
        name = without_random_end(name);
    }
    if let Some(app) = name.strip_prefix("app-") {
        name = app.split('@').next().unwrap_or(app);
        for launcher in ["gnome-", "flatpak-"] {
            name = name.strip_prefix(launcher).unwrap_or(name);
        }
    } else if let Some((_, app)) = name
        .strip_prefix("dbus-:")
        .and_then(|name| name.split_once('-'))
    {
        name = app.split('@').next().unwrap_or(app);
    } else if name.starts_with("run-") {
        name = "systemd-run";
    }
    // systemd writes a `-` inside a name as `\x2d`.
    unescape(name, "\\x", 2, 16)
}

fn without_random_end(name: &str) -> &str {
    let is_hex = |text: &str| text.bytes().all(|byte| byte.is_ascii_hexdigit());
    if let Some((start, uuid)) = name
        .len()
        .checked_sub(37)
        .and_then(|at| name.split_at_checked(at))
        && uuid.split('-').map(str::len).eq([0, 8, 4, 4, 4, 12])
        && uuid.split('-').all(is_hex)
    {
        return start;
    }
    match name.rsplit_once('-') {
        Some((start, end))
            if end.bytes().all(|byte| byte.is_ascii_digit()) || (end.len() >= 8 && is_hex(end)) =>
        {
            start
        }
        _ => name,
    }
}

/// Puts back bytes that are written as a mark and a number with this many digits in this base.
pub(crate) fn unescape(text: &str, mark: &str, digits: usize, base: u32) -> String {
    let mut parts = text.split(mark);
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        match part
            .get(..digits)
            .map(|number| u8::from_str_radix(number, base))
        {
            Some(Ok(byte)) => {
                bytes.push(byte);
                bytes.extend_from_slice(&part.as_bytes()[digits..]);
            }
            _ => {
                bytes.extend_from_slice(mark.as_bytes());
                bytes.extend_from_slice(part.as_bytes());
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Bytes that a group uses, without the file cache that the system takes back when it needs
/// memory. `docker stats` counts the same way.
#[cfg(target_os = "linux")]
pub(crate) fn memory(path: &str) -> Option<u64> {
    let used: u64 = file(path, "memory.current")?.trim().parse().ok()?;
    Some(used.saturating_sub(field(&file(path, "memory.stat")?, "inactive_file")?))
}

/// Nanoseconds of CPU time that a group has used.
#[cfg(target_os = "linux")]
pub(crate) fn cpu_time(path: &str) -> Option<u64> {
    Some(field(&file(path, "cpu.stat")?, "usage_usec")? * 1000)
}

#[cfg(target_os = "linux")]
fn file(path: &str, name: &str) -> Option<String> {
    std::fs::read_to_string(format!("/sys/fs/cgroup{path}/{name}")).ok()
}

/// The number after a name, in a file with one name and number per line.
#[cfg(target_os = "linux")]
fn field(text: &str, name: &str) -> Option<u64> {
    text.lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "5b731fb000d00faaa0bde1ccc387dfd39392716df4853a74449ec0a94365f025";

    #[test]
    fn finds_containers_of_every_engine() {
        for (path, group) in [
            (
                "/system.slice/docker-ID.scope",
                "/system.slice/docker-ID.scope",
            ),
            ("/docker/ID", "/docker/ID"),
            ("/docker/ID/init.scope", "/docker/ID"),
            (
                "/machine.slice/libpod-ID.scope/container",
                "/machine.slice/libpod-ID.scope",
            ),
            (
                "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-ID.scope/container",
                "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-ID.scope",
            ),
            (
                "/kubepods.slice/kubepods-burstable.slice/kubepods-burstable-pod1d2c.slice/cri-containerd-ID.scope",
                "/kubepods.slice/kubepods-burstable.slice/kubepods-burstable-pod1d2c.slice/cri-containerd-ID.scope",
            ),
            (
                "/kubepods/besteffort/pod1d2c/ID",
                "/kubepods/besteffort/pod1d2c/ID",
            ),
            (
                "/system.slice/nerdctl-ID.scope",
                "/system.slice/nerdctl-ID.scope",
            ),
        ] {
            let full = |text: &str| text.replace("ID", ID);
            let found = parse(&format!("0::{}\n", full(path)));
            assert_eq!(
                found.container,
                Some((ID.to_owned(), full(group))),
                "{path}"
            );
            assert_eq!(found.service, None, "{path}");
        }
        let watcher = format!("0::/machine.slice/libpod-conmon-{ID}.scope\n");
        assert_eq!(parse(&watcher), Group::default());
    }

    #[test]
    fn reads_older_systems_and_containers_inside_services() {
        let old = format!(
            "12:pids:/system.slice/web.service\n4:memory:/docker/{ID}\n\
             1:name=systemd:/system.slice/web.service\n0::/\n"
        );
        let group = parse(&old);
        assert_eq!(group.service.as_deref(), Some("web.service"));
        assert_eq!(group.container.unwrap().1, format!("/docker/{ID}"));

        let quadlet = format!("0::/system.slice/web.service/libpod-payload-{ID}\n");
        let group = parse(&quadlet);
        assert_eq!(group.service.as_deref(), Some("web.service"));
        assert_eq!(group.container.unwrap().0, ID);

        let broken = format!(
            "0::/system.slice/containerd.service/kubepods-pod1.slice:cri-containerd:{ID}\n"
        );
        assert_eq!(parse(&broken).container.unwrap().0, ID);
    }

    #[test]
    fn names_services_and_apps() {
        let user = "/user.slice/user-1000.slice/user@1000.service";
        for (path, name) in [
            ("/", None),
            ("/init.scope", None),
            ("/user.slice/user-1000.slice/session-3.scope", None),
            ("/system.slice/nginx.service", Some("nginx.service")),
            (
                "/system.slice/systemd-udevd.service/udev",
                Some("systemd-udevd.service"),
            ),
            (
                "/system.slice/system-getty.slice/getty@tty1.service",
                Some("getty@tty1.service"),
            ),
            ("USER/init.scope", Some("user@1000.service")),
            ("USER/session.slice/pipewire.service", Some("pipewire")),
            (
                "USER/app.slice/syncthing@work.service",
                Some("syncthing@work"),
            ),
            (
                "USER/app.slice/app-zen@ea2ad43928524fa68c86fedb1b083cc2.service",
                Some("zen"),
            ),
            (
                r"USER/app.slice/app-spotify\x2dlauncher@02aae65659a64249.service",
                Some("spotify-launcher"),
            ),
            (
                "USER/app.slice/app-org.kde.discover.notifier@autostart.service",
                Some("org.kde.discover.notifier"),
            ),
            (
                "USER/app.slice/app-gnome-org.gnome.Terminal-20114.scope",
                Some("org.gnome.Terminal"),
            ),
            (
                "USER/app.slice/app-flatpak-com.spotify.Client-99.scope",
                Some("com.spotify.Client"),
            ),
            (
                "USER/app.slice/app-ghostty-surface-transient-434833.scope",
                Some("ghostty-surface-transient"),
            ),
            (
                "USER/app.slice/app-t3code.slice/t3code-claude-059aca1a.scope",
                Some("t3code-claude"),
            ),
            (
                "USER/app.slice/vte-spawn-2f1b1c3e-abcd-4bcd-8bcd-1234567890ab.scope",
                Some("vte-spawn"),
            ),
            (
                r"USER/app.slice/app-dbus\x2d:1.2.slice/dbus-:1.2-org.kde.kwalletd6@0.service",
                Some("org.kde.kwalletd6"),
            ),
            ("USER/app.slice/run-r0c5b.scope", Some("systemd-run")),
        ] {
            let text = format!("0::{}\n", path.replace("USER", user));
            assert_eq!(parse(&text).service.as_deref(), name, "{path}");
        }
        let unescape = |text| unescape(text, "\\x", 2, 16);
        assert_eq!(unescape(r"a\x2db\xzz\x"), r"a-b\xzz\x");
        assert_eq!(unescape("é\\xé"), "é\\xé");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_the_path_of_the_group() {
        for (text, expected) in [
            (
                "0::/system.slice/web.service\n",
                Some("/system.slice/web.service"),
            ),
            (
                "4:memory:/docker/1\n1:name=systemd:/system.slice/web.service\n0::/\n",
                Some("/system.slice/web.service"),
            ),
            ("0::/\n", None),
            ("", None),
        ] {
            assert_eq!(path(text).as_deref(), expected, "{text}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_whole_names_only() {
        let text = "inactive_file_other 1\ninactive_file 4096\n";
        assert_eq!(field(text, "inactive_file"), Some(4096));
        assert_eq!(field(text, "file"), None);
    }
}
