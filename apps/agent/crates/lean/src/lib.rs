//! What keeps the programs of Pocketop small. The faces use it too, so it knows nothing about them.

mod output;

pub use output::Output;

/// Without this, glibc keeps the most that was ever used. Measured for the agent after some large
/// answers: 19 MB, and 4 MB with it. It has to come before the first thread.
pub fn keep_heap_small() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: only changes options of the allocator.
    unsafe {
        // Large blocks go back to the system at once. A fixed value stops glibc from raising it.
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 << 10);
        libc::mallopt(libc::M_ARENA_MAX, 1);
    }
}

/// Gives free parts of the heap back to the system, which the allocator keeps otherwise.
pub fn give_back_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: only touches memory that nobody uses.
    unsafe {
        libc::malloc_trim(0);
    }
}
