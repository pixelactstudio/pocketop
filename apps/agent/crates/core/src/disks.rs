//! Space and traffic of every disk.
//!
//! The question how much space is left can take forever: the program behind a mount hangs, or a
//! server is gone. So another thread asks it, and the collector goes on without the answer.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
#[cfg(target_os = "linux")]
use std::sync::mpsc::{Sender, TryRecvError};
use std::time::{Duration, Instant};

use crate::Disk;
use crate::processes::{elapsed, rate};

/// How long one answer may take.
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Disks {
    source: Source,
    /// Total bytes read and written per disk at the last reading.
    totals: HashMap<String, (u64, u64)>,
    read_at: Option<Instant>,
}

#[derive(Clone)]
struct Found {
    mount: String,
    /// The same for everything that is on one disk.
    disk: String,
    size: Size,
    /// Bytes read and written since the system started.
    traffic: (u64, u64),
}

/// Bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Size {
    total: u64,
    free: u64,
}

impl Disks {
    pub(crate) fn read(&mut self) -> Vec<Disk> {
        let mut found = self.source.read();
        let elapsed = elapsed(&mut self.read_at);
        found.sort_by(|a, b| a.mount.cmp(&b.mount));
        let mut totals = HashMap::new();
        let mut disks = Vec::new();
        for found in found {
            // One disk can be mounted many times, such as btrfs subvolumes.
            if found.size.total == 0 || totals.contains_key(&found.disk) {
                continue;
            }
            let now = found.traffic;
            // A disk that was just attached reports everything since boot, so it starts at zero.
            let before = self.totals.get(&found.disk).copied().unwrap_or(now);
            disks.push(Disk {
                mount: found.mount,
                total: found.size.total,
                used: found.size.total.saturating_sub(found.size.free),
                read_rate: rate(now.0.saturating_sub(before.0), elapsed),
                write_rate: rate(now.1.saturating_sub(before.1), elapsed),
            });
            totals.insert(found.disk, now);
        }
        self.totals = totals;
        disks
    }
}

/// sysinfo asks for the sizes of all mounts in one go, so on Linux this reads the list itself.
#[cfg(target_os = "linux")]
struct Source {
    sizes: Sizes,
}

#[cfg(target_os = "linux")]
impl Default for Source {
    fn default() -> Self {
        Self {
            sizes: Sizes::new(size_of_mount),
        }
    }
}

#[cfg(target_os = "linux")]
impl Source {
    fn read(&mut self) -> Vec<Found> {
        let text =
            |path| String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()).into_owned();
        let mounts = parse_mounts(&text("/proc/mounts"));
        let counters = text("/proc/diskstats");
        let traffic = parse_traffic(&counters);
        self.sizes
            .refresh(mounts.iter().map(|mount| &*mount.path).collect());
        let found = mounts.into_iter().filter_map(|mount| {
            let size = *self.sizes.known.get(&mount.path)?;
            let is_device = mount.device.starts_with("/dev/");
            // Links such as `/dev/mapper/root` lead to `/dev/dm-0`.
            let device = is_device
                .then(|| std::fs::canonicalize(&mount.device).ok())
                .flatten();
            let device = device.as_ref().and_then(|path| path.file_name()?.to_str());
            Some(Found {
                size,
                traffic: device
                    .and_then(|device| traffic.get(device))
                    .copied()
                    .unwrap_or_default(),
                // Anything else has a name that others can have too, such as `mergerfs`.
                disk: if is_device {
                    mount.device
                } else {
                    mount.path.clone()
                },
                mount: mount.path,
            })
        });
        found.collect()
    }
}

/// Asks for the size of one mount after the other, on a thread that is replaced when it is stuck.
#[cfg(target_os = "linux")]
struct Sizes {
    ask: fn(&str) -> Option<Size>,
    known: HashMap<String, Size>,
    helper: Option<Helper>,
    /// Mounts that have not answered yet. Each one keeps a thread, and is not asked again until
    /// it has.
    stuck: HashMap<String, Receiver<Option<Size>>>,
}

#[cfg(target_os = "linux")]
type Helper = (Sender<String>, Receiver<Option<Size>>);

#[cfg(target_os = "linux")]
impl Sizes {
    fn new(ask: fn(&str) -> Option<Size>) -> Self {
        Self {
            ask,
            known: HashMap::new(),
            helper: None,
            stuck: HashMap::new(),
        }
    }

    fn refresh(&mut self, mounts: Vec<&str>) {
        /// More than this many dead mounts are only possible when something goes very wrong.
        const MOST_STUCK: usize = 16;

        self.known.retain(|mount, _| mounts.contains(&&**mount));
        for mount in mounts {
            let answer = match self.stuck.get(mount).map(Receiver::try_recv) {
                Some(Err(TryRecvError::Empty)) => continue,
                // Slow, but it works. The next question can take as long, so use this answer.
                Some(Ok(size)) => Some(size),
                Some(Err(TryRecvError::Disconnected)) | None => None,
            };
            self.stuck.remove(mount);
            let answer = match answer {
                Some(size) => size,
                None if self.stuck.len() < MOST_STUCK => match self.wait_for(mount) {
                    Some(size) => size,
                    // Keeps the last size that is known.
                    None => continue,
                },
                None => continue,
            };
            match answer {
                Some(size) => self.known.insert(mount.to_owned(), size),
                None => self.known.remove(mount),
            };
        }
    }

    /// Nothing when there is no answer in time.
    fn wait_for(&mut self, mount: &str) -> Option<Option<Size>> {
        let (questions, answers) = match self.helper.take() {
            Some(helper) => helper,
            None => start_helper(self.ask)?,
        };
        questions.send(mount.to_owned()).ok()?;
        match answers.recv_timeout(PATIENCE) {
            Ok(size) => {
                self.helper = Some((questions, answers));
                Some(size)
            }
            // `questions` ends here, so the thread stops after this answer.
            Err(_) => {
                self.stuck.insert(mount.to_owned(), answers);
                None
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn start_helper(ask: fn(&str) -> Option<Size>) -> Option<Helper> {
    let (questions, asked) = channel::<String>();
    let (send, answers) = channel();
    let work = move || {
        for mount in asked {
            if send.send(ask(&mount)).is_err() {
                break;
            }
        }
    };
    let thread = std::thread::Builder::new().name("disks".into());
    thread.spawn(work).ok()?;
    Some((questions, answers))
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
    })
}

#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq)]
struct Mount {
    device: String,
    path: String,
}

/// Lines of `<device> <path> <type> <options> 0 0`. Leaves out everything that is not a disk.
#[cfg(target_os = "linux")]
fn parse_mounts(text: &str) -> Vec<Mount> {
    let mounts = text.lines().filter_map(|line| {
        let mut fields = line.split(' ');
        let device = crate::cgroup::unescape(fields.next()?, "\\", 3, 8);
        let path = crate::cgroup::unescape(fields.next()?, "\\", 3, 8);
        is_disk(fields.next()?, &path).then_some(Mount { device, path })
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

/// Bytes read and written by the name of the device, from `/proc/diskstats`.
#[cfg(target_os = "linux")]
fn parse_traffic(text: &str) -> HashMap<&str, (u64, u64)> {
    /// The kernel counts in these, whatever the disk itself uses.
    const SECTOR: u64 = 512;

    let lines = text.lines().filter_map(|line| {
        let mut fields = line.split_ascii_whitespace().skip(2);
        let name = fields.next()?;
        let read: u64 = fields.nth(2)?.parse().ok()?;
        let written: u64 = fields.nth(3)?.parse().ok()?;
        Some((name, (read * SECTOR, written * SECTOR)))
    });
    lines.collect()
}

/// Refreshes all disks at once. While one of them does not answer, all keep their last values.
#[cfg(not(target_os = "linux"))]
#[derive(Default)]
struct Source {
    disks: Option<sysinfo::Disks>,
    asked: Option<Receiver<sysinfo::Disks>>,
    last: Vec<Found>,
}

#[cfg(not(target_os = "linux"))]
impl Source {
    fn read(&mut self) -> Vec<Found> {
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
                    // Nobody listens any more when the collector is gone.
                    let _ = send.send(disks);
                };
                let thread = std::thread::Builder::new().name("disks".into());
                if thread.spawn(work).is_err() {
                    return self.last.clone();
                }
                (answer, PATIENCE)
            }
        };
        match answer.recv_timeout(patience) {
            Ok(disks) => {
                self.last = disks.iter().map(found).collect();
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
    Found {
        // Windows names are volume labels, which are often empty, so there the drive letter
        // tells disks apart.
        disk: if cfg!(windows) {
            mount.clone()
        } else {
            disk.name().to_string_lossy().into_owned()
        },
        size: Size {
            total: disk.total_space(),
            free: disk.available_space(),
        },
        traffic: (usage.total_read_bytes, usage.total_written_bytes),
        mount,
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
            Size { total, free: 1 }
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
        let mut sizes = Sizes::new(ask);
        // An answer from the time before it hung.
        sizes.known.insert("/dead".into(), size(5));
        for _ in 0..20 {
            sizes.known.remove("/home");
            sizes.refresh(all());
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
        while sizes.known["/dead"] != size(7) {
            assert!(Instant::now() < deadline);
            sizes.refresh(all());
        }
        assert!(sizes.stuck.is_empty());
        // Forgets what is gone.
        sizes.refresh(vec!["/"]);
        assert_eq!(sizes.known.len(), 1);
    }

    #[test]
    fn finds_disks_among_all_mounts() {
        let text = "\
proc /proc proc rw,nosuid 0 0
/dev/nvme0n1p2 / btrfs ro,noatime,subvol=/@ 0 0
tmpfs /tmp tmpfs rw 0 0
/dev/mapper/my\\040disk /mnt/my\\040disk\\134x ext4 rw 0 0
/dev/sdb1 /run/media/dev/USB vfat rw 0 0
/dev/sdc1 /running ext4 rw 0 0
gvfsd-fuse /run/user/1000/gvfs fuse.gvfsd-fuse rw 0 0
mergerfs /pool fuse.mergerfs ro,relatime 0 0
dev@host:/data /mnt/ssh fuse.sshfs ro 0 0
/dev/loop1 /snap/core/1 squashfs ro 0 0
/dev/sr0 /mnt/cd iso9660 ro 0 0
squashfuse /mnt/image fuse.squashfuse_ll ro 0 0
Tool-x86_64.AppImage /tmp/.mount_ToolXYZ fuse.Tool-x86_64.AppImage ro,nosuid 0 0
tool /tmp/.mount_toolAB fuse.tool ro,nosuid 0 0
overlay /var/lib/docker/rootfs/overlayfs/56afe6 overlay rw,lowerdir=/a:/b 0 0
host:/export /mnt/nfs nfs4 rw 0 0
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
        assert_eq!(parse_mounts("overlay / overlay rw 0 0").len(), 1);
    }

    #[test]
    fn parses_traffic_of_disks() {
        let text = " 259       2 nvme0n1p2 571695 101559 38943220 165643 9824246 1076193 462375378 4140037 0 1038904 4740493 254020 0 1436922320 68519 306875 366293\n 7 0 loop0\n";
        assert_eq!(
            parse_traffic(text),
            HashMap::from([("nvme0n1p2", (38_943_220 * 512, 462_375_378 * 512))])
        );
    }
}
