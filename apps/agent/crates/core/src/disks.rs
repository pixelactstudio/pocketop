//! Space and traffic of every disk.
//!
//! The question how much space is left can take forever: the program behind a mount hangs, or a
//! server is gone. So another thread asks it, and the collector goes on without the answer.

use std::collections::HashMap;
#[cfg(not(target_os = "linux"))]
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use crate::Disk;
#[cfg(target_os = "linux")]
use crate::aside::{Answers, Many, PATIENCE};
use crate::health::Health;
#[cfg(target_os = "linux")]
use crate::kept::Kept;
use crate::processes::{elapsed, rate};

/// How long one answer may take.
#[cfg(not(target_os = "linux"))]
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Disks {
    source: Source,
    /// The counters of each disk at the last reading.
    totals: HashMap<String, Counters>,
    read_at: Option<Instant>,
    health: Health,
}

#[derive(Clone)]
struct Found {
    mount: String,
    /// The same for everything that is on one disk.
    disk: String,
    /// Where [`Health`] looks for its drives. Empty when that cannot be found out.
    devices: Vec<String>,
    size: Size,
    counters: Counters,
}

/// Since the system started.
#[derive(Debug, Clone, Default, PartialEq)]
struct Counters {
    /// Bytes read and written.
    read: u64,
    written: u64,
    /// For each device that the file system uses, the milliseconds in which it had something to
    /// do. Empty where the system does not count them.
    busy: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Size {
    /// Bytes.
    total: u64,
    free: u64,
    /// Percent of the files that the file system can hold that exist.
    inodes: Option<f32>,
}

impl Disks {
    /// Without `every_size`, how full a disk is can be from up to half a minute before.
    pub(crate) fn read(&mut self, every_size: bool, buffer: &mut Vec<u8>) -> Vec<Disk> {
        // Before, because the counters are read first and a slow disk can make the rest wait.
        let elapsed = elapsed(&mut self.read_at);
        let mut found = self.source.read(every_size, buffer);
        // On Windows, drive letters go before folders, so that a disk with both shows its letter.
        let is_folder = |found: &Found| cfg!(windows) && found.mount.len() > r"C:\".len();
        found.sort_by(|a, b| (is_folder(a), &a.mount).cmp(&(is_folder(b), &b.mount)));
        self.health
            .refresh(found.iter().map(|found| &found.devices));
        let mut totals = HashMap::new();
        let mut disks = Vec::new();
        for found in found {
            // One disk can be mounted many times, such as btrfs subvolumes.
            if found.size.total == 0 || totals.contains_key(&found.disk) {
                continue;
            }
            let now = found.counters;
            // A disk that was just attached reports everything since boot, so it starts at zero.
            let last = self.totals.get(&found.disk);
            let before = last.unwrap_or(&now);
            disks.push(Disk {
                mount: found.mount,
                total: found.size.total,
                used: found.size.total.saturating_sub(found.size.free),
                read_rate: rate(now.read.saturating_sub(before.read), elapsed),
                write_rate: rate(now.written.saturating_sub(before.written), elapsed),
                busy: last.and_then(|last| busiest(&last.busy, &now.busy, elapsed)),
                inodes_used_percent: found.size.inodes,
                health: self.health.of(&found.devices),
            });
            totals.insert(found.disk, now);
        }
        self.totals = totals;
        disks
    }
}

/// How much of the time the busiest device of a file system had something to do, in percent.
/// `None` on the first reading, and for drivers that do not count the time.
fn busiest(before: &[u64], now: &[u64], seconds: Option<f64>) -> Option<f32> {
    let seconds = seconds.filter(|seconds| *seconds > 0.0)?;
    if before.len() != now.len() {
        return None;
    }
    let most = before
        .iter()
        .zip(now)
        // A driver that does not count stays at zero.
        .filter(|(_, now)| **now > 0)
        // The kernel starts the count again after 49 days of work.
        .filter_map(|(before, now)| {
            let busy = now.checked_sub(*before);
            // Windows counts the idle time, and adds some of it a moment too late.
            busy.or(cfg!(windows).then_some(0))
        })
        .max()?;
    // Milliseconds in each second, divided by ten, are percent.
    Some((most as f64 / seconds / 10.0).min(100.0) as f32)
}

/// sysinfo asks for the sizes of all mounts in one go, so on Linux this reads the list itself.
#[cfg(target_os = "linux")]
struct Source {
    list: Kept,
    mounts: Vec<Mount>,
    /// When the devices of the mounts were found.
    found_at: Option<Instant>,
    traffic: Kept,
    sizes: Sizes,
    sizes_read_at: Option<Instant>,
}

#[cfg(target_os = "linux")]
impl Default for Source {
    fn default() -> Self {
        Self {
            list: Kept::new("/proc/self/mountinfo"),
            mounts: Vec::new(),
            found_at: None,
            traffic: Kept::new("/proc/diskstats"),
            sizes: Sizes::new(|| Box::new(|mount: String| size_of_mount(&mount))),
            sizes_read_at: None,
        }
    }
}

#[cfg(target_os = "linux")]
impl Source {
    fn read(&mut self, every_size: bool, buffer: &mut Vec<u8>) -> Vec<Found> {
        /// Btrfs can get another disk while it is mounted, and nothing tells that.
        const LOOK_AGAIN: Duration = Duration::from_secs(60);
        /// Disks fill slowly, and asking wakes another thread. A bit less than every third reading.
        const SIZES: Duration = Duration::from_secs(25);

        let is_older = |at: Option<Instant>, than| at.is_none_or(|at| at.elapsed() >= than);
        let has_changed = self.list.has_changed();
        if has_changed || is_older(self.found_at, LOOK_AGAIN) {
            self.mounts = parse_mounts(self.list.read_parts(buffer).unwrap_or_default());
            self.found_at = Some(Instant::now());
            for mount in &mut self.mounts {
                mount.devices = devices_of(mount);
            }
        }
        let traffic = parse_traffic(self.traffic.read_parts(buffer).unwrap_or_default());
        if every_size || has_changed || is_older(self.sizes_read_at, SIZES) {
            let mounts = self.mounts.iter().map(|mount| &*mount.path).collect();
            let is_whole = self.sizes.refresh(mounts);
            self.sizes_read_at = is_whole.then(Instant::now);
        }
        let datasets = match self.mounts.iter().any(|mount| mount.kind == "zfs") {
            true => traffic_of_datasets("/proc/spl/kstat/zfs".as_ref()),
            false => HashMap::new(),
        };
        let found = self.mounts.iter().filter_map(|mount| {
            let size = *self.sizes.known.get(&mount.path)?;
            let is_device = mount.device.starts_with("/dev/");
            let is_zfs = mount.kind == "zfs";
            let counters = if is_device {
                counters_of(&mount.devices, &traffic)
            } else if is_zfs {
                datasets.get(&mount.device).cloned().unwrap_or_default()
            } else {
                Counters::default()
            };
            Some(Found {
                size,
                counters,
                // Anything else has a name that others can have too, such as `mergerfs`.
                disk: if is_device {
                    // With one more, the sum jumps. So it counts as another disk, and starts at
                    // zero.
                    format!("{} {}", mount.device, mount.devices.len())
                } else if is_zfs {
                    mount.device.clone()
                } else {
                    mount.path.clone()
                },
                devices: mount.devices.clone(),
                mount: mount.path.clone(),
            })
        });
        found.collect()
    }
}

/// How much is free on each mount, as far as they answer.
#[cfg(target_os = "linux")]
struct Sizes {
    ask: Many<String, String, Option<Size>>,
    /// By the mount.
    known: HashMap<String, Size>,
}

#[cfg(target_os = "linux")]
impl Sizes {
    fn new(ask: fn() -> Answers<String, Option<Size>>) -> Self {
        Self {
            ask: Many::new("disks", ask),
            known: HashMap::new(),
        }
    }

    /// False when a mount was slow. Its answer comes with the next call, which must be soon then.
    fn refresh(&mut self, mounts: Vec<&str>) -> bool {
        self.known.retain(|mount, _| mounts.contains(&&**mount));
        let questions = mounts
            .iter()
            .map(|mount| ((*mount).to_owned(), (*mount).to_owned()));
        let answers = self.ask.ask(&questions.collect::<Vec<_>>());
        let is_fast = |answer: &Option<(_, Duration)>| {
            answer.as_ref().is_some_and(|(_, took)| *took < PATIENCE)
        };
        let is_whole = answers.iter().all(is_fast);
        for (mount, answer) in mounts.into_iter().zip(answers) {
            match answer {
                Some((Some(size), _)) => self.known.insert(mount.to_owned(), size),
                Some((None, _)) => self.known.remove(mount),
                // Keeps the last size that is known.
                None => None,
            };
        }
        is_whole
    }
}

#[cfg(target_os = "linux")]
fn size_of_mount(mount: &str) -> Option<Size> {
    let path = std::ffi::CString::new(mount).ok()?;
    let mut space = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: both pointers are valid for the whole call, which fills `space` when it succeeds.
    let space = unsafe {
        if libc::statvfs(path.as_ptr(), space.as_mut_ptr()) != 0 {
            return None;
        }
        space.assume_init()
    };
    let bytes = |blocks| (space.f_frsize as u64).saturating_mul(blocks);
    Some(Size {
        total: bytes(space.f_blocks),
        // Some of the free space is only for the administrator.
        free: bytes(space.f_bavail),
        inodes: inodes_used(space.f_files as u64, space.f_favail as u64),
    })
}

/// Btrfs and others have no fixed number of files, and say that the total is 0.
#[cfg(target_os = "linux")]
fn inodes_used(total: u64, free: u64) -> Option<f32> {
    (total > 0).then(|| (total.saturating_sub(free) as f64 / total as f64 * 100.0) as f32)
}

#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq)]
struct Mount {
    device: String,
    /// Such as `259:2`. Btrfs makes one up, because it can use several disks.
    number: String,
    path: String,
    kind: String,
    /// See [`devices_of`].
    devices: Vec<String>,
}

/// Lines of `<id> <parent> <number> <root> <path> <options> <tags> - <type> <device> <options>`,
/// where there can be any number of tags. Leaves out everything that is not a disk.
#[cfg(target_os = "linux")]
fn parse_mounts(text: &str) -> Vec<Mount> {
    let mounts = text.lines().filter_map(|line| {
        let (mount, disk) = line.split_once(" - ")?;
        let mut mount = mount.split(' ').skip(2);
        let mut disk = disk.split(' ');
        let unescape = |text| crate::cgroup::unescape(text, "\\", 3, 8);
        let mount = Mount {
            number: mount.next()?.to_owned(),
            path: unescape(mount.nth(1)?),
            kind: disk.next()?.to_owned(),
            device: unescape(disk.next()?),
            devices: Vec::new(),
        };
        is_disk(&mount.kind, &mount.path).then_some(mount)
    });
    mounts.collect()
}

#[cfg(target_os = "linux")]
fn is_disk(kind: &str, path: &str) -> bool {
    let of_the_system = ["/sys", "/proc", "/dev", "/run"]
        .iter()
        .any(|folder| std::path::Path::new(path).starts_with(folder))
        && !path.starts_with("/run/media/");
    let is_disk = match kind {
        "autofs" | "binfmt_misc" | "bpf" | "cgroup" | "cgroup2" | "configfs" | "debugfs"
        | "devpts" | "devtmpfs" | "efivarfs" | "fusectl" | "hugetlbfs" | "mqueue" | "nsfs"
        | "proc" | "pstore" | "ramfs" | "rootfs" | "rpc_pipefs" | "securityfs" | "sysfs"
        | "tmpfs" | "tracefs" => false,
        // The disk of another machine.
        "cifs" | "nfs" | "nfs4" | "smb3" => false,
        // Images are always 100% full. A read-only mount alone says nothing: the service of the
        // agent sees every disk that way.
        "erofs" | "iso9660" | "squashfs" | "fuse.dwarfs" | "fuse.snapfuse" | "fuse.squashfuse"
        | "fuse.squashfuse_ll" => false,
        // Containers use the disk below. Inside of one, it is the only thing to see.
        "overlay" | "fuse.fuse-overlayfs" => path == "/",
        // An AppImage has its own name as the type.
        _ => {
            !(kind.starts_with("fuse.")
                && (kind.ends_with(".AppImage") || path.starts_with("/tmp/.mount_")))
        }
    };
    is_disk && !of_the_system
}

/// The names of the devices that a file system uses, such as `sda1`. Nothing for what is no device.
#[cfg(target_os = "linux")]
fn devices_of(mount: &Mount) -> Vec<String> {
    if !mount.device.starts_with("/dev/") {
        return Vec::new();
    }
    let name = |path: &str| {
        let path = std::fs::canonicalize(path).ok()?;
        Some(path.file_name()?.to_str()?.to_owned())
    };
    // Links such as `/dev/mapper/root` lead to `/dev/dm-0`. `/dev/root`, which cloud servers
    // have, does not exist at all.
    let exists = |name: &String| std::path::Path::new("/sys/class/block").join(name).exists();
    let device = name(&mount.device).filter(exists);
    let device = device.or_else(|| name(&format!("/sys/dev/block/{}", mount.number)));
    let Some(device) = device else {
        return Vec::new();
    };
    let mut devices = Vec::new();
    if mount.kind == "btrfs" {
        let systems = std::fs::read_dir("/sys/fs/btrfs").into_iter().flatten();
        let mut systems = systems
            .flatten()
            .map(|system| system.path().join("devices"));
        let all = systems.find(|devices| devices.join(&device).exists());
        let all = all.and_then(|devices| std::fs::read_dir(devices).ok());
        let names = all.into_iter().flatten().flatten();
        devices.extend(names.filter_map(|device| device.file_name().into_string().ok()));
    }
    if devices.is_empty() {
        devices.push(device);
    }
    // The same order every time, so each device is compared with itself.
    devices.sort_unstable();
    devices
}

/// The counters of all devices of a file system.
#[cfg(target_os = "linux")]
fn counters_of(devices: &[String], traffic: &HashMap<&str, [u64; 3]>) -> Counters {
    let mut counters = Counters::default();
    let found = devices.iter().filter_map(|device| traffic.get(&**device));
    for [read, written, busy] in found {
        counters.read += read;
        counters.written += written;
        counters.busy.push(*busy);
    }
    counters
}

/// Bytes that programs read and wrote by the name of the dataset. ZFS has a folder for each pool, with
/// a file for each dataset that is mounted.
#[cfg(target_os = "linux")]
fn traffic_of_datasets(pools: &std::path::Path) -> HashMap<String, Counters> {
    let entries = |path: &std::path::Path| std::fs::read_dir(path).into_iter().flatten().flatten();
    let files = entries(pools).flat_map(|pool| entries(&pool.path()));
    let datasets = files
        .filter(|file| file.file_name().to_string_lossy().starts_with("objset-"))
        .filter_map(|file| {
            let text = std::fs::read_to_string(file.path()).ok()?;
            // Lines of `<name> <type> <value>`. A name can have spaces.
            let value = |name: &str| {
                let mut lines = text.lines();
                let line = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))?;
                Some(line.trim_start().split_once(' ')?.1.trim())
            };
            let bytes = |name| value(name)?.parse().ok();
            let dataset = value("dataset_name")?.to_owned();
            let counters = Counters {
                read: bytes("nread")?,
                written: bytes("nwritten")?,
                busy: Vec::new(),
            };
            Some((dataset, counters))
        });
    datasets.collect()
}

/// Bytes read, bytes written and milliseconds of work by the name of the device, from
/// `/proc/diskstats`.
#[cfg(target_os = "linux")]
fn parse_traffic(text: &str) -> HashMap<&str, [u64; 3]> {
    /// The kernel counts in these, whatever the disk itself uses.
    const SECTOR: u64 = 512;

    let lines = text.lines().filter_map(|line| {
        let mut fields = line.split_ascii_whitespace().skip(2);
        let name = fields.next()?;
        let read: u64 = fields.nth(2)?.parse().ok()?;
        let written: u64 = fields.nth(3)?.parse().ok()?;
        let busy: u64 = fields.nth(2)?.parse().ok()?;
        Some((name, [read * SECTOR, written * SECTOR, busy]))
    });
    lines.collect()
}

/// Refreshes all disks at once. While one of them does not answer, all keep their last values.
#[cfg(not(target_os = "linux"))]
#[derive(Default)]
struct Source {
    disks: Option<sysinfo::Disks>,
    asked: Option<Receiver<(sysinfo::Disks, Vec<Found>)>>,
    last: Vec<Found>,
}

#[cfg(not(target_os = "linux"))]
impl Source {
    fn read(&mut self, _: bool, _: &mut Vec<u8>) -> Vec<Found> {
        use std::sync::mpsc::RecvTimeoutError;

        let (answer, patience) = match self.asked.take() {
            // One question at a time, so a disk that hangs does not collect threads.
            Some(answer) => (answer, Duration::ZERO),
            None => {
                let disks = self.disks.take().or_else(|| sysinfo::Disks::new().ok());
                let Some(mut disks) = disks else {
                    return Vec::new();
                };
                let (send, answer) = channel();
                let work = move || {
                    disks.refresh(true);
                    let found = disks.iter().map(found).collect();
                    // Nobody listens any more when the collector is gone.
                    let _ = send.send((disks, found));
                };
                let thread = std::thread::Builder::new().name("disks".into());
                if thread.spawn(work).is_err() {
                    return self.last.clone();
                }
                (answer, PATIENCE)
            }
        };
        match answer.recv_timeout(patience) {
            Ok((disks, found)) => {
                self.last = found;
                self.disks = Some(disks);
            }
            Err(RecvTimeoutError::Timeout) => self.asked = Some(answer),
            Err(RecvTimeoutError::Disconnected) => {}
        }
        self.last.clone()
    }
}

#[cfg(not(target_os = "linux"))]
fn found(disk: &sysinfo::Disk) -> Found {
    let mount = disk.mount_point().to_string_lossy().into_owned();
    let usage = disk.usage();
    #[cfg(windows)]
    let volume = volume(&mount);
    #[cfg(windows)]
    let devices: Vec<String> = volume.iter().cloned().collect();
    #[cfg(not(windows))]
    let devices: Vec<String> = Vec::new();
    Found {
        devices: devices.clone(),
        #[cfg(windows)]
        disk: volume.unwrap_or_else(|| mount.clone()),
        #[cfg(not(windows))]
        disk: disk.name().to_string_lossy().into_owned(),
        size: Size {
            total: disk.total_space(),
            free: disk.available_space(),
            inodes: None,
        },
        counters: Counters {
            read: usage.total_read_bytes,
            written: usage.total_written_bytes,
            #[cfg(windows)]
            busy: devices.iter().filter_map(|volume| busy(volume)).collect(),
            #[cfg(not(windows))]
            busy: Vec::new(),
        },
        mount,
    }
}

/// Milliseconds in which a volume had something to do. Windows counts the others.
#[cfg(windows)]
fn busy(volume: &str) -> Option<u64> {
    use crate::health::windows::{control, open};

    const IOCTL_DISK_PERFORMANCE: u32 = 0x7_0020;
    /// Where the two times are, as numbers of 64 bits. Both are in units of 100 ns.
    const IDLE: usize = 4;
    const NOW: usize = 7;

    let mut answer = [0; 22];
    let device = open(volume.trim_end_matches('\\'))?;
    let length = control(&device, IOCTL_DISK_PERFORMANCE, &[], &mut answer)?;
    let number = |at: usize| u64::from(answer[at * 2]) | u64::from(answer[at * 2 + 1]) << 32;
    let is_whole = length >= (NOW + 1) * 8;
    is_whole.then(|| number(NOW).saturating_sub(number(IDLE)) / 10_000)
}

/// The name that Windows gave to a volume, which is the same wherever it is mounted. Its label would
/// not do: it is often empty.
#[cfg(windows)]
fn volume(mount: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
    use windows::core::HSTRING;

    // Windows says that 50 characters are enough for `\\?\Volume{GUID}\`.
    let mut name = [0; 50];
    // SAFETY: the text and the buffer outlive the call, which gets the length of the buffer.
    unsafe { GetVolumeNameForVolumeMountPointW(&HSTRING::from(mount), &mut name) }.ok()?;
    let end = name.iter().position(|letter| *letter == 0)?;
    Some(String::from_utf16_lossy(&name[..end]))
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn a_volume_has_a_name_of_its_own() {
        let name = super::volume(r"C:\").unwrap();
        assert!(
            name.starts_with(r"\\?\Volume{") && name.ends_with(r"}\"),
            "{name}"
        );
        assert_eq!(super::volume(r"C:\Windows\"), None);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn a_dead_mount_does_not_stop_the_others() {
        static HANGS: AtomicBool = AtomicBool::new(true);
        static ASKED: AtomicUsize = AtomicUsize::new(0);

        fn size(total: u64) -> Size {
            Size {
                total,
                free: 1,
                inodes: None,
            }
        }
        fn ask(mount: &str) -> Option<Size> {
            if mount == "/dead" {
                ASKED.fetch_add(1, Ordering::SeqCst);
                while HANGS.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                return Some(size(7));
            }
            (mount != "/private").then(|| size(mount.len() as u64))
        }

        let all = || vec!["/", "/dead", "/home", "/private"];
        let mut sizes = Sizes::new(|| Box::new(|mount: String| ask(&mount)));
        // An answer from the time before it hung.
        sizes.known.insert("/dead".into(), size(5));
        for _ in 0..20 {
            sizes.known.remove("/home");
            assert!(!sizes.refresh(all()), "asks again soon");
            assert_eq!(sizes.known["/"], size(1));
            assert_eq!(sizes.known["/dead"], size(5));
            assert_eq!(sizes.known["/home"], size(5));
            assert!(!sizes.known.contains_key("/private"));
        }
        assert_eq!(
            ASKED.load(Ordering::SeqCst),
            1,
            "one thread is stuck, not more"
        );

        HANGS.store(false, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(10);
        // The late answer, and then one that comes in time again.
        for _ in 0..2 {
            sizes.known.insert("/dead".into(), size(5));
            while sizes.known["/dead"] != size(7) {
                assert!(Instant::now() < deadline);
                sizes.refresh(all());
            }
        }
        // Forgets what is gone.
        assert!(sizes.refresh(vec!["/"]));
        assert_eq!(sizes.known.len(), 1);
    }

    #[test]
    fn finds_disks_among_all_mounts() {
        let text = "\
20 1 0:0 / /proc rw,nosuid - proc proc rw
21 1 0:1 / / ro,noatime,subvol=/@ shared:1 - btrfs /dev/nvme0n1p2 rw
22 1 0:2 / /tmp rw shared:2 master:1 - tmpfs tmpfs rw
23 1 0:3 / /mnt/my\\040disk\\134x rw - ext4 /dev/mapper/my\\040disk rw
24 1 0:4 / /run/media/dev/USB rw shared:1 - vfat /dev/sdb1 rw
25 1 0:5 / /running rw shared:2 master:1 - ext4 /dev/sdc1 rw
26 1 0:6 / /run/user/1000/gvfs rw - fuse.gvfsd-fuse gvfsd-fuse rw
27 1 0:7 / /pool ro,relatime shared:1 - fuse.mergerfs mergerfs rw
28 1 0:8 / /mnt/ssh ro shared:2 master:1 - fuse.sshfs dev@host:/data rw
29 1 0:9 / /snap/core/1 ro - squashfs /dev/loop1 rw
30 1 0:10 / /mnt/cd ro shared:1 - iso9660 /dev/sr0 rw
31 1 0:11 / /mnt/image ro shared:2 master:1 - fuse.squashfuse_ll squashfuse rw
32 1 0:12 / /tmp/.mount_ToolXYZ ro,nosuid - fuse.Tool-x86_64.AppImage Tool-x86_64.AppImage rw
33 1 0:13 / /tmp/.mount_toolAB ro,nosuid shared:1 - fuse.tool tool rw
34 1 0:14 / /var/lib/docker/rootfs/overlayfs/56afe6 rw,lowerdir=/a:/b shared:2 master:1 - overlay overlay rw
35 1 0:15 / /mnt/nfs rw - nfs4 host:/export rw
broken
";
        let paths: Vec<_> = parse_mounts(text)
            .into_iter()
            .map(|mount| (mount.device, mount.path))
            .collect();
        let expected = [
            ("/dev/nvme0n1p2", "/"),
            ("/dev/mapper/my disk", r"/mnt/my disk\x"),
            ("/dev/sdb1", "/run/media/dev/USB"),
            ("/dev/sdc1", "/running"),
            ("mergerfs", "/pool"),
            ("dev@host:/data", "/mnt/ssh"),
        ];
        assert_eq!(
            paths,
            expected.map(|(device, path)| (device.to_owned(), path.to_owned()))
        );
        // All there is inside of a container.
        assert_eq!(parse_mounts("9 1 0:9 / / rw - overlay overlay rw").len(), 1);
    }

    #[test]
    fn parses_traffic_of_disks() {
        let text = " 259       2 nvme0n1p2 571695 101559 38943220 165643 9824246 1076193 462375378 4140037 0 1038904 4740493 254020 0 1436922320 68519 306875 366293\n 7 0 loop0\n";
        assert_eq!(
            parse_traffic(text),
            HashMap::from([(
                "nvme0n1p2",
                [38_943_220 * 512, 462_375_378 * 512, 1_038_904]
            )])
        );
    }

    #[test]
    fn reads_the_traffic_of_zfs() {
        let pools = std::env::temp_dir().join(format!("pocketop-zfs-{}", std::process::id()));
        std::fs::create_dir_all(pools.join("tank")).unwrap();
        let text = "28 1 0x01 7 2160 5214787391 73405468037\n\
            name                            type data\n\
            dataset_name                    7    tank/my files\n\
            writes                          4    3\n\
            nwritten                        4    7340032\n\
            reads                           4    2\n\
            nread                           4    4096\n";
        std::fs::write(pools.join("tank/objset-0x36"), text).unwrap();
        std::fs::write(pools.join("tank/iostats"), "name type data\n").unwrap();
        std::fs::write(pools.join("arcstats"), "size 4 1\n").unwrap();
        let traffic = traffic_of_datasets(&pools);
        std::fs::remove_dir_all(&pools).unwrap();
        let counters = &traffic["tank/my files"];
        assert_eq!((counters.read, counters.written), (4096, 7_340_032));
        assert_eq!(traffic.len(), 1);
    }

    #[test]
    fn says_how_busy_the_busiest_device_was() {
        let second = Some(2.0);
        assert_eq!(busiest(&[100, 5000], &[600, 5100], second), Some(25.0));
        assert_eq!(busiest(&[100], &[100], second), Some(0.0));
        assert_eq!(busiest(&[0], &[9000], second), Some(100.0), "never more");
        assert_eq!(
            busiest(&[0], &[0], second),
            None,
            "a driver that does not count"
        );
        assert_eq!(
            busiest(&[500], &[3], second),
            None,
            "the count started again"
        );
        assert_eq!(busiest(&[1], &[2, 3], second), None, "a device was added");
        assert_eq!(busiest(&[1], &[2], None), None);
    }

    #[test]
    fn inodes_are_only_counted_where_there_is_a_fixed_number() {
        assert_eq!(inodes_used(1000, 150), Some(85.0));
        assert_eq!(inodes_used(0, 0), None);
    }
}
