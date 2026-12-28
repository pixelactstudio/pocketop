//! Files and folders of the system that are looked at again and again. They stay open, because the way
//! to a file in /proc or /sys costs many times as much as what is in it.

use std::borrow::Cow;
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// For something that most systems do not have, such as ZFS. It can come while this runs, so it is
/// looked for again after a minute.
#[derive(Default)]
pub(crate) struct Missing(Option<Instant>);

impl Missing {
    pub(crate) fn is_recent(&self) -> bool {
        const AGAIN: Duration = Duration::from_secs(60);
        self.0.is_some_and(|since| since.elapsed() < AGAIN)
    }

    pub(crate) fn set(&mut self, is_missing: bool) {
        if !is_missing {
            self.0 = None;
        } else if !self.is_recent() {
            self.0 = Some(Instant::now());
        }
    }
}

pub(crate) struct Kept {
    path: PathBuf,
    file: Option<File>,
}

impl Kept {
    pub(crate) fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            file: None,
        }
    }

    /// The content as it is now, for files that the kernel writes in one go, such as those in /sys.
    /// Nothing when it cannot be read.
    pub(crate) fn read<'a>(&mut self, buffer: &'a mut Vec<u8>) -> Option<&'a str> {
        self.fill(buffer, true)
    }

    /// The same for files that the kernel writes in parts, such as lists with a line for each disk.
    pub(crate) fn read_parts<'a>(&mut self, buffer: &'a mut Vec<u8>) -> Option<&'a str> {
        self.fill(buffer, false)
    }

    pub(crate) fn number<T: std::str::FromStr>(&mut self, buffer: &mut Vec<u8>) -> Option<T> {
        self.read(buffer)?.trim_ascii().parse().ok()
    }

    /// Whether the last look at it worked.
    pub(crate) fn is_open(&self) -> bool {
        self.file.is_some()
    }

    fn fill<'a>(&mut self, buffer: &'a mut Vec<u8>, in_one_go: bool) -> Option<&'a str> {
        let is_kept = self.file.is_some();
        let mut result = self.try_fill(buffer, in_one_go);
        if result.is_err() {
            self.file = None;
            // What it belongs to can have gone and come back since it was opened.
            if is_kept {
                result = self.try_fill(buffer, in_one_go);
            }
        }
        let mut length = result.ok()?;
        // A name in it can be cut, or have been written by anyone.
        if let Cow::Owned(text) = String::from_utf8_lossy(&buffer[..length]) {
            *buffer = text.into_bytes();
            length = buffer.len();
        }
        str::from_utf8(&buffer[..length]).ok()
    }

    fn try_fill(&mut self, buffer: &mut Vec<u8>, in_one_go: bool) -> io::Result<usize> {
        const SMALLEST: usize = 4096;

        let file = match &mut self.file {
            Some(file) => file,
            None => self.file.insert(File::open(&self.path)?),
        };
        if buffer.len() < SMALLEST {
            buffer.resize(SMALLEST, 0);
        }
        let mut length = 0;
        loop {
            let read = file.read_at(&mut buffer[length..], length as u64)?;
            length += read;
            if read == 0 || (in_one_go && length < buffer.len()) {
                return Ok(length);
            }
            if length == buffer.len() {
                buffer.resize(length * 2, 0);
            }
        }
    }

    /// Whether the kernel says that the content is another one than at the last call. Only a few
    /// files can say that, such as the list of mounts. True when nobody knows.
    pub(crate) fn has_changed(&mut self) -> bool {
        let Some(file) = &self.file else { return true };
        let mut question = libc::pollfd {
            fd: file.as_raw_fd(),
            events: libc::POLLPRI,
            revents: 0,
        };
        // SAFETY: it is one valid entry, and the call does not wait.
        let answer = unsafe { libc::poll(&mut question, 1, 0) };
        answer != 0
    }
}

/// The names in a folder, to notice when something comes or goes.
pub(crate) struct Folder {
    folder: Kept,
    /// As the kernel lists them, with their numbers.
    entries: Vec<u8>,
    /// When it was said last that something changed.
    told_at: Option<Instant>,
}

/// What is inside of the entries can change too, which the names do not show.
const FORGET: Duration = Duration::from_secs(600);

impl Folder {
    pub(crate) fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            folder: Kept::new(path),
            entries: Vec::new(),
            told_at: None,
        }
    }

    /// Whether whoever asks has to look at the entries, because there are others than at the last
    /// call. Now and then also without a reason, and always the first time.
    pub(crate) fn has_changed(&mut self, buffer: &mut Vec<u8>) -> bool {
        let is_kept = self.folder.file.is_some();
        let mut length = self.list(buffer);
        if length.is_err() {
            self.folder.file = None;
            if is_kept {
                length = self.list(buffer);
            }
        }
        let entries = &buffer[..length.unwrap_or(0)];
        let is_old = |at: Instant| at.elapsed() >= FORGET;
        let has_changed = entries != self.entries || self.told_at.is_none_or(is_old);
        if has_changed {
            self.entries = entries.to_vec();
            self.told_at = Some(Instant::now());
        }
        has_changed
    }

    fn list(&mut self, buffer: &mut Vec<u8>) -> io::Result<usize> {
        let folder = match &mut self.folder.file {
            Some(folder) => folder,
            None => self.folder.file.insert(File::open(&self.folder.path)?),
        };
        entries(folder, buffer)
    }
}

/// Fills the buffer with all entries of an open folder, for [`names`].
pub(crate) fn entries(folder: &File, buffer: &mut Vec<u8>) -> io::Result<usize> {
    /// The longest entry is shorter than this.
    const ROOM: usize = 512;

    let folder = folder.as_raw_fd();
    // SAFETY: only moves the position of an open file.
    if unsafe { libc::lseek(folder, 0, libc::SEEK_SET) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut length = 0;
    loop {
        if buffer.len() < length + ROOM {
            buffer.resize((buffer.len() * 2).max(4096), 0);
        }
        let free = &mut buffer[length..];
        // SAFETY: the kernel writes at most the given number of bytes into the buffer.
        let read = unsafe {
            let (start, size) = (free.as_mut_ptr(), free.len());
            libc::syscall(libc::SYS_getdents64, folder, start, size)
        };
        match read {
            0 => break,
            1.. => length += read as usize,
            _ => return Err(io::Error::last_os_error()),
        }
    }
    // The kernel leaves what was there before between the end of a name and the next entry.
    let mut rest = &mut buffer[..length];
    while let Some((entry, after)) = first(rest).and_then(|size| rest.split_at_mut_checked(size)) {
        if let Some(name) = entry.get_mut(NAME..)
            && let Some(end) = name.iter().position(|byte| *byte == 0)
        {
            name[end..].fill(0);
        }
        rest = after;
    }
    Ok(length)
}

/// Where the name begins in an entry: after two numbers of 8 bytes, the length of the entry in 2, and its
/// kind in one.
const NAME: usize = 19;

/// The length of the first entry.
fn first(entries: &[u8]) -> Option<usize> {
    let length = u16::from_ne_bytes(entries.get(16..18)?.try_into().ok()?);
    (length > 0).then_some(length.into())
}

/// The names in what [`entries`] has filled in, with those of the folder itself.
pub(crate) fn names(entries: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = entries;
    std::iter::from_fn(move || {
        let (entry, after) = rest.split_at_checked(first(rest)?)?;
        rest = after;
        entry.get(NAME..)?.split(|byte| *byte == 0).next()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_file_has_what_is_in_it_now() {
        let path = std::env::temp_dir().join(format!("pocketop-kept-{}", std::process::id()));
        let mut file = Kept::new(&path);
        let mut buffer = Vec::new();
        assert_eq!(file.read(&mut buffer), None);
        std::fs::write(&path, "12\n").unwrap();
        assert_eq!(file.number::<u32>(&mut buffer), Some(12));
        std::fs::write(&path, "7 \u{fffd}").unwrap();
        assert_eq!(file.read(&mut buffer), Some("7 \u{fffd}"));
        std::fs::write(&path, b"7 \xff").unwrap();
        assert_eq!(file.read(&mut buffer), Some("7 \u{fffd}"));
        let long = "0123456789".repeat(1_000);
        std::fs::write(&path, &long).unwrap();
        assert_eq!(file.read(&mut buffer), Some(&*long));
        assert_eq!(file.read_parts(&mut buffer), Some(&*long));
        std::fs::remove_file(&path).unwrap();

        // The kernel writes these again for each look.
        let mut uptime = Kept::new("/proc/uptime");
        let before = uptime.read(&mut buffer).unwrap().to_owned();
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_ne!(uptime.read(&mut buffer).unwrap(), before);
        let mut mounts = Kept::new("/proc/self/mountinfo");
        assert!(mounts.has_changed(), "nobody has looked");
        let whole = std::fs::read_to_string("/proc/self/mountinfo").unwrap();
        assert_eq!(mounts.read_parts(&mut buffer), Some(&*whole));
    }

    #[test]
    fn a_folder_says_when_something_came_or_went() {
        let path = std::env::temp_dir().join(format!("pocketop-folder-{}", std::process::id()));
        let mut folder = Folder::new(&path);
        let mut buffer = Vec::new();
        assert!(folder.has_changed(&mut buffer), "nobody has looked");
        assert!(!folder.has_changed(&mut buffer), "nothing there");
        std::fs::create_dir(&path).unwrap();
        assert!(folder.has_changed(&mut buffer));
        assert!(!folder.has_changed(&mut buffer));
        buffer.fill(7);
        assert!(
            !folder.has_changed(&mut buffer),
            "that was from something else"
        );
        for number in 0..300 {
            std::fs::write(path.join(format!("a rather long name {number}")), "").unwrap();
        }
        assert!(folder.has_changed(&mut buffer));
        let names = names(&folder.entries).filter(|name| name.starts_with(b"a rather"));
        assert_eq!(names.count(), 300);
        std::fs::remove_dir_all(&path).unwrap();
        assert!(folder.has_changed(&mut buffer), "it is gone");
        assert!(!folder.has_changed(&mut buffer));
    }
}
