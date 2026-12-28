//! Small programs that run inside the Linux kernel (eBPF). They are written for the running kernel when
//! they are loaded, from its own description of its data types, so there is one program for all versions
//! and nothing to compile.
#![cfg(target_os = "linux")]

pub mod asm;
pub mod btf;
pub mod sys;

/// Whether this process may load programs at all. To find out by trying costs a look at all data types of
/// the kernel, which are several megabytes.
pub fn is_allowed() -> bool {
    const VERSION_3: u32 = 0x2008_0522;
    const SYS_ADMIN: u32 = 21;
    const PERFMON: u32 = 38;
    const BPF: u32 = 39;

    let mut header = [VERSION_3, 0];
    // Effective, permitted and inheritable rights, first those up to 31.
    let mut rights = [[0_u32; 3]; 2];
    // SAFETY: the kernel reads and writes two numbers and two times three, which are there.
    let result = unsafe {
        let (header, rights) = (header.as_mut_ptr(), rights.as_mut_ptr());
        libc::syscall(libc::SYS_capget, header, rights)
    };
    let has = |right: u32| rights[right as usize / 32][0] >> (right % 32) & 1 == 1;
    result == 0 && (has(SYS_ADMIN) || (has(PERFMON) && has(BPF)))
}
