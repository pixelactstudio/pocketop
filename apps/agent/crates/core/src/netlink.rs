//! Questions to the kernel over a socket. It answers with numbers, which costs a small part of what it
//! takes to write a text for a person and to read it again.
//! <https://docs.kernel.org/userspace-api/netlink/intro.html>

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub(crate) struct Socket(OwnedFd);

const HEADER: usize = 16;
/// The kernel makes parts of at most 8 KB, unless whoever asks has shown to have more room.
const ROOM: usize = 16 << 10;

impl Socket {
    /// `groups` are the kinds of news that the kernel sends without a question.
    pub(crate) fn open(protocol: i32, groups: u32) -> io::Result<Self> {
        let kind = libc::SOCK_RAW | libc::SOCK_CLOEXEC;
        // SAFETY: a new file descriptor belongs to nobody else, and what the pointers lead to
        // outlives the calls.
        unsafe {
            let socket = libc::socket(libc::AF_NETLINK, kind, protocol);
            if socket < 0 {
                return Err(io::Error::last_os_error());
            }
            let socket = OwnedFd::from_raw_fd(socket);
            // The kernel answers at once. This is only for one that does not.
            let patience = libc::timeval {
                tv_sec: 2,
                tv_usec: 0,
            };
            libc::setsockopt(
                socket.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                (&raw const patience).cast(),
                size_of_val(&patience) as u32,
            );
            let mut address: libc::sockaddr_nl = std::mem::zeroed();
            address.nl_family = libc::AF_NETLINK as u16;
            address.nl_groups = groups;
            let size = size_of_val(&address) as u32;
            match libc::bind(socket.as_raw_fd(), (&raw const address).cast(), size) {
                0 => Ok(Self(socket)),
                _ => Err(io::Error::last_os_error()),
            }
        }
    }

    /// Whether the kernel has sent news since the last call for which `matters` is true. It gets the kind
    /// and the content of each.
    pub(crate) fn has_news(
        &self,
        buffer: &mut Vec<u8>,
        mut matters: impl FnMut(u16, &[u8]) -> bool,
    ) -> bool {
        buffer.resize(buffer.len().max(ROOM), 0);
        let mut has_news = false;
        loop {
            // SAFETY: the kernel writes at most the given length. With the second flag it returns how
            // long the message was, also when it did not fit.
            let read = unsafe {
                let (start, length) = (buffer.as_mut_ptr().cast(), buffer.len());
                let flags = libc::MSG_DONTWAIT | libc::MSG_TRUNC;
                libc::recv(self.0.as_raw_fd(), start, length, flags)
            };
            let Ok(read) = usize::try_from(read) else {
                // Other errors say that there was more than the kernel could keep.
                let error = io::Error::last_os_error().kind();
                return has_news || error != io::ErrorKind::WouldBlock;
            };
            has_news |= match buffer.get(..read) {
                Some(part) => messages(part).any(|(kind, _, body)| matters(kind, body)),
                None => true,
            };
        }
    }

    /// Asks for a list, and passes on what comes for each entry. False when the list changed while
    /// the kernel wrote it, so that something can be missing.
    pub(crate) fn ask(
        &self,
        kind: u16,
        question: &[u8],
        buffer: &mut Vec<u8>,
        mut each: impl FnMut(&[u8]),
    ) -> io::Result<bool> {
        let length = HEADER + question.len();
        let flags = (libc::NLM_F_REQUEST | libc::NLM_F_DUMP) as u16;
        buffer.resize(buffer.len().max(ROOM), 0);
        buffer[..HEADER].fill(0);
        buffer[..4].copy_from_slice(&(length as u32).to_ne_bytes());
        buffer[4..6].copy_from_slice(&kind.to_ne_bytes());
        buffer[6..8].copy_from_slice(&flags.to_ne_bytes());
        buffer[HEADER..length].copy_from_slice(question);
        let socket = self.0.as_raw_fd();
        // SAFETY: the buffer has at least this length.
        if unsafe { libc::send(socket, buffer.as_ptr().cast(), length, 0) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut is_whole = true;
        loop {
            // SAFETY: the kernel writes at most the given length. With this flag it returns how
            // long the message was, also when it did not fit.
            let read = unsafe {
                let (start, length) = (buffer.as_mut_ptr().cast(), buffer.len());
                libc::recv(socket, start, length, libc::MSG_TRUNC)
            };
            let read = usize::try_from(read).map_err(|_| io::Error::last_os_error())?;
            let part = buffer.get(..read);
            let part = part.ok_or_else(|| io::Error::other("the answer is too long"))?;
            for (kind, flags, body) in messages(part) {
                is_whole &= flags & libc::NLM_F_DUMP_INTR as u16 == 0;
                match i32::from(kind) {
                    // Such as when the part of the kernel for it cannot be loaded.
                    libc::NLMSG_DONE if number(body, 0).is_some_and(|error| (error as i32) < 0) => {
                        return Err(io::Error::other("the kernel gave up"));
                    }
                    libc::NLMSG_DONE => return Ok(is_whole),
                    libc::NLMSG_ERROR => return Err(io::Error::other("the kernel refused it")),
                    _ => each(body),
                }
            }
        }
    }
}

/// The kind and the content of each attribute, which many messages end with.
pub(crate) fn attributes(mut rest: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    std::iter::from_fn(move || {
        let length = usize::from(u16::from_ne_bytes(rest.get(..2)?.try_into().ok()?));
        let kind = u16::from_ne_bytes(rest.get(2..4)?.try_into().ok()?);
        let content = rest.get(4..length)?;
        rest = rest.get(length.next_multiple_of(4)..).unwrap_or_default();
        // The highest bits say something about the content.
        Some((kind & 0x3fff, content))
    })
}

/// The kind, the flags and the content of each message.
fn messages(mut part: &[u8]) -> impl Iterator<Item = (u16, u16, &[u8])> {
    std::iter::from_fn(move || {
        let length = number(part, 0)? as usize;
        let kind = u16::from_ne_bytes(part.get(4..6)?.try_into().ok()?);
        let flags = u16::from_ne_bytes(part.get(6..8)?.try_into().ok()?);
        let body = part.get(HEADER..length)?;
        part = part.get(length.next_multiple_of(4)..).unwrap_or_default();
        Some((kind, flags, body))
    })
}

pub(crate) fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at + 4)?;
    Some(u32::from_ne_bytes(bytes.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_messages_end_the_answer() {
        assert_eq!(messages(&[]).count(), 0);
        assert_eq!(messages(&[9; 40]).count(), 0, "longer than what is there");
        assert_eq!(messages(&[0; 40]).count(), 0, "shorter than its own start");
        assert_eq!(attributes(&[9; 40]).count(), 0);
        assert_eq!(attributes(&[0; 40]).count(), 0);
    }

    #[test]
    fn a_question_that_the_kernel_does_not_know_is_an_error() {
        let socket = Socket::open(libc::NETLINK_ROUTE, 0).unwrap();
        let mut buffer = Vec::new();
        let answer = socket.ask(9_999, &[0; 12], &mut buffer, |_| panic!("an entry"));
        assert!(answer.is_err());
        // The next one works all the same.
        let mut found = 0;
        let addresses = socket.ask(libc::RTM_GETADDR, &[0; 8], &mut buffer, |_| found += 1);
        assert!(addresses.unwrap() && found > 0);
        assert!(
            !socket.has_news(&mut buffer, |_, _| true),
            "it did not ask for any"
        );
    }

    /// It says so only at the end of the list.
    #[test]
    fn a_missing_part_of_the_kernel_is_an_error() {
        const SOCK_DIAG_BY_FAMILY: u16 = 20;
        const NO_PROTOCOL: u8 = 253;

        let socket = Socket::open(libc::NETLINK_SOCK_DIAG, 0).unwrap();
        let mut question = [0; 56];
        (question[0], question[1]) = (libc::AF_INET as u8, NO_PROTOCOL);
        let answer = socket.ask(SOCK_DIAG_BY_FAMILY, &question, &mut Vec::new(), |_| {});
        assert!(answer.is_err());
    }
}
