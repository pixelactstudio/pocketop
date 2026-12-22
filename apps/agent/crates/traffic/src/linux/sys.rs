//! The system call `bpf`. `libc` has only its number.
//! <https://man7.org/linux/man-pages/man2/bpf.2.html>

use super::asm::Instruction;
use super::programs::{Bytes, Key};
use std::ffi::CStr;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::ptr;

/// Kinds of maps.
pub const HASH: u32 = 1;
/// Throws away the entry that was not used for the longest time when it is full.
pub const LRU_HASH: u32 = 9;
pub const ARRAY_OF_MAPS: u32 = 12;

/// Commands of `bpf`, each with its part of `union bpf_attr`.
const MAP_CREATE: libc::c_int = 0;
const MAP_UPDATE_ELEM: libc::c_int = 2;
const PROG_LOAD: libc::c_int = 5;
const RAW_TRACEPOINT_OPEN: libc::c_int = 17;
const MAP_LOOKUP_AND_DELETE_BATCH: libc::c_int = 25;

#[repr(C)]
struct MapCreate {
    kind: u32,
    key_size: u32,
    value_size: u32,
    max_entries: u32,
    flags: u32,
    inner_map: RawFd,
}

pub fn create_map(
    kind: u32,
    key_size: u32,
    value_size: u32,
    max_entries: u32,
    inner: Option<BorrowedFd>,
) -> io::Result<OwnedFd> {
    let mut attributes = MapCreate {
        kind,
        key_size,
        value_size,
        max_entries,
        flags: 0,
        inner_map: inner.map_or(0, |map| map.as_raw_fd()),
    };
    // SAFETY: the attributes hold no pointers.
    new_fd(unsafe { bpf(MAP_CREATE, &mut attributes) })
}

#[repr(C)]
struct MapUpdate {
    map: RawFd,
    _padding: u32,
    key: *const u32,
    value: *const RawFd,
    flags: u64,
}

/// Puts a map into a place of an array of maps. Waits until no program uses the previous one: see
/// `maybe_wait_bpf_programs` in the kernel.
pub fn use_map(array: BorrowedFd, index: u32, map: BorrowedFd) -> io::Result<()> {
    let map = map.as_raw_fd();
    let mut attributes = MapUpdate {
        map: array.as_raw_fd(),
        _padding: 0,
        key: &index,
        value: &map,
        flags: 0,
    };
    // SAFETY: key and value have the 4 bytes that `create_map` was told and outlive the call.
    check(unsafe { bpf(MAP_UPDATE_ELEM, &mut attributes) })?;
    Ok(())
}

#[repr(C)]
struct MapBatch {
    start: *const u32,
    next: *mut u32,
    keys: *mut Key,
    values: *mut Bytes,
    count: u32,
    map: RawFd,
    element_flags: u64,
    flags: u64,
}

/// Takes all entries out of a map of at most `capacity` entries that no program uses.
pub fn empty_map(map: BorrowedFd, capacity: usize, found: &mut impl FnMut(Key, Bytes)) {
    let mut keys = vec![Key::default(); capacity];
    let mut values = vec![Bytes::default(); capacity];
    let mut next = 0;
    let mut attributes = MapBatch {
        start: ptr::null(),
        next: &mut next,
        keys: keys.as_mut_ptr(),
        values: values.as_mut_ptr(),
        count: capacity as u32,
        map: map.as_raw_fd(),
        element_flags: 0,
        flags: 0,
    };
    // The end of the map is reported as an error. After any other error the kernel has still
    // written the entries that it removed. The rest stays in the map for the next time.
    // SAFETY: both buffers have room for `count` entries, and Key and Bytes may have any content.
    let _ = unsafe { bpf(MAP_LOOKUP_AND_DELETE_BATCH, &mut attributes) };
    // Without an answer from the kernel these are all zero, which counts nothing.
    let count = (attributes.count as usize).min(capacity);
    for (key, bytes) in keys.into_iter().zip(values).take(count) {
        if bytes != Bytes::default() {
            found(key, bytes);
        }
    }
}

#[derive(Clone, Copy)]
pub enum Place<'a> {
    Tracepoint(&'a CStr),
    /// Where a function returns, by its number in the description of the kernel.
    Return(u32),
}

#[repr(C)]
struct ProgramLoad {
    kind: u32,
    instruction_count: u32,
    instructions: *const Instruction,
    license: *const libc::c_char,
    log_level: u32,
    log_size: u32,
    log: *mut u8,
    kernel_version: u32,
    flags: u32,
    name: [u8; 16],
    interface: u32,
    attach_kind: u32,
    /// Descriptions of the types and lines of the program, which it does not have.
    _debug: [u32; 9],
    attach_function: u32,
}

const PROG_TYPE_RAW_TRACEPOINT: u32 = 17;
const PROG_TYPE_TRACING: u32 = 26;
const TRACE_FEXIT: u32 = 25;

/// On failure also returns what the verifier of the kernel says about the program. Without that
/// text the program was not looked at.
pub fn load_program(
    name: &str,
    place: Place,
    code: &[Instruction],
) -> Result<OwnedFd, (io::Error, Option<String>)> {
    let (kind, attach_kind, attach_function) = match place {
        Place::Tracepoint(_) => (PROG_TYPE_RAW_TRACEPOINT, 0, 0),
        Place::Return(function) => (PROG_TYPE_TRACING, TRACE_FEXIT, function),
    };
    let mut attributes = ProgramLoad {
        kind,
        instruction_count: code.len() as u32,
        instructions: code.as_ptr(),
        license: c"GPL".as_ptr(),
        log_level: 0,
        log_size: 0,
        log: ptr::null_mut(),
        kernel_version: 0,
        flags: 0,
        name: [0; 16],
        interface: 0,
        attach_kind,
        _debug: [0; 9],
        attach_function,
    };
    // The last byte must stay zero.
    for (to, from) in attributes.name[..15].iter_mut().zip(name.bytes()) {
        *to = from;
    }
    // SAFETY: the pointers are valid during the call, and the log is written only with a size.
    let error = match new_fd(unsafe { bpf(PROG_LOAD, &mut attributes) }) {
        Err(e) if e.raw_os_error() != Some(libc::EPERM) => e,
        result => return result.map_err(|e| (e, None)),
    };
    let mut log = vec![0; 256 * 1024];
    attributes.log_level = 1;
    attributes.log_size = log.len() as u32;
    attributes.log = log.as_mut_ptr();
    // SAFETY: as above, and the log has the given size.
    if let Ok(program) = new_fd(unsafe { bpf(PROG_LOAD, &mut attributes) }) {
        return Ok(program);
    }
    let text = log.split(|&byte| byte == 0).next().unwrap_or_default();
    let text = String::from_utf8_lossy(text).trim().to_string();
    Err((error, (!text.is_empty()).then_some(text)))
}

#[repr(C)]
struct TracepointOpen {
    name: *const libc::c_char,
    program: RawFd,
    _padding: u32,
}

/// The program runs until the returned file is closed.
pub fn attach(program: BorrowedFd, place: Place) -> io::Result<OwnedFd> {
    let mut attributes = TracepointOpen {
        name: match place {
            Place::Tracepoint(name) => name.as_ptr(),
            Place::Return(_) => ptr::null(),
        },
        program: program.as_raw_fd(),
        _padding: 0,
    };
    // SAFETY: the name outlives the call.
    new_fd(unsafe { bpf(RAW_TRACEPOINT_OPEN, &mut attributes) })
}

/// # Safety
/// Pointers in the attributes must be valid for what the command does with them.
unsafe fn bpf<T>(command: libc::c_int, attributes: &mut T) -> libc::c_long {
    // SAFETY: the kernel reads and writes at most the given size.
    unsafe { libc::syscall(libc::SYS_bpf, command, attributes, size_of::<T>()) }
}

fn check(result: libc::c_long) -> io::Result<libc::c_long> {
    match result {
        -1 => Err(io::Error::last_os_error()),
        result => Ok(result),
    }
}

/// These file descriptors are always closed on exec.
fn new_fd(result: libc::c_long) -> io::Result<OwnedFd> {
    // SAFETY: the kernel just made this file descriptor for us.
    check(result).map(|fd| unsafe { OwnedFd::from_raw_fd(fd as RawFd) })
}
