//! What a signal says about the program that crashed.

/// Signals that the kernel sends for a mistake of the program, or that it sends to itself for one, and
/// what the program did.
pub(crate) const CRASHES: [(i32, &str); 7] = [
    (
        libc::SIGSEGV,
        "it used memory that is not its own (SIGSEGV)",
    ),
    (libc::SIGABRT, "it gave up after an error (SIGABRT)"),
    (libc::SIGBUS, "it used memory that is not there (SIGBUS)"),
    (libc::SIGILL, "it ran an invalid instruction (SIGILL)"),
    (libc::SIGFPE, "it made an impossible calculation (SIGFPE)"),
    (libc::SIGSYS, "it made a forbidden system call (SIGSYS)"),
    (
        libc::SIGTRAP,
        "it stopped at a trap, often after an error (SIGTRAP)",
    ),
];

/// Nothing for what the kernel killed because memory ran out.
#[cfg(target_os = "linux")]
pub(crate) fn reason(signal: i32) -> Option<&'static str> {
    let found = CRASHES.iter().find(|(crash, _)| *crash == signal);
    found.map(|(_, reason)| *reason)
}

/// By the name of the signal, such as `SIGSEGV`.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn reason_by_name(signal: &str) -> Option<&'static str> {
    let end = format!("({signal})");
    let found = CRASHES.iter().find(|(_, reason)| reason.ends_with(&end));
    found.map(|(_, reason)| *reason)
}
