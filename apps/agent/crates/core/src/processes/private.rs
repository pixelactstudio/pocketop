//! The memory of each process that no other one shares, which is what Task Manager shows. The whole
//! of it, as sysinfo says, has the libraries of Windows in every process, and is often several times
//! as much.

use std::collections::HashMap;
use std::mem::size_of;

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::STATUS_INFO_LENGTH_MISMATCH;
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

/// Bytes by PID. Empty when Windows does not say it.
pub(super) fn memory() -> HashMap<u32, u64> {
    let mut found = HashMap::new();
    // Numbers of eight bytes, so that the structures in there are aligned.
    let mut buffer = vec![0u64; 64 * 1024];
    let filled = loop {
        let size = buffer.len() * size_of::<u64>();
        let mut filled = 0;
        // SAFETY: the buffer is as large as said, and both outlive the call.
        let status = unsafe {
            let start = buffer.as_mut_ptr().cast();
            NtQuerySystemInformation(SystemProcessInformation, start, size as u32, &mut filled)
        };
        if status.is_ok() {
            break (filled as usize).min(size);
        }
        // Programs start all the time, so not only what was asked for. 64 MB is far too much.
        if status != STATUS_INFO_LENGTH_MISMATCH || size > 64 << 20 {
            return found;
        }
        buffer.resize(buffer.len() * 2, 0);
    };
    let mut at = 0;
    while at + size_of::<SYSTEM_PROCESS_INFORMATION>() <= filled {
        // SAFETY: a whole entry fits in what Windows has filled. It has no invalid values.
        let entry = unsafe {
            let start = buffer.as_ptr().cast::<u8>().add(at);
            start.cast::<SYSTEM_PROCESS_INFORMATION>().read_unaligned()
        };
        // The headers do not name it: `WorkingSetPrivateSize`, since Windows Vista.
        let private = entry
            .Reserved1
            .first_chunk()
            .map(|size| u64::from_ne_bytes(*size));
        found.insert(
            entry.UniqueProcessId.0 as usize as u32,
            private.unwrap_or(0),
        );
        if entry.NextEntryOffset == 0 {
            break;
        }
        at += entry.NextEntryOffset as usize;
    }
    found
}

#[cfg(test)]
mod tests {
    #[test]
    fn tells_what_a_process_keeps_for_itself() {
        let own = || super::memory()[&std::process::id()];
        let before = own();
        assert!(before > 0);
        let kept = std::hint::black_box(vec![1u8; 50 << 20]);
        let more = own() - before;
        assert!((45 << 20..80 << 20).contains(&more), "{more}");
        drop(kept);
    }
}
