mod atomic_file;
pub mod image;
mod time;
pub(crate) use atomic_file::atomic_write;
pub use time::*;

/// Releases free heap pages back to the OS. glibc only trims the top of an
/// arena by default, so large transient decode buffers can otherwise keep
/// several arenas' worth of RSS resident after a page full of artwork unloads.
#[cfg(target_os = "linux")]
pub fn trim_memory() {
    // SAFETY: `malloc_trim` only walks the allocator's own free lists and is
    // safe to call from the UI thread while other threads allocate.
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn trim_memory() {}
