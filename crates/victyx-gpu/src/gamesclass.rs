//! Windows' "Games" scheduling class for the threads that hand frames to the card.
//!
//! `VICTYX_GAMES_CLASS=1`: a thread that submits the title's lists or presents joins the class
//! at its first call, with high priority in it. The threads that only record stay out: the
//! class holds back threads that run without a pause, so that the rest of the system is served.
//! Nothing is done where Windows refuses, or off Windows.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// The most threads that may join. The title submits from one thread and frame generation
/// presents from another; a title that went round many threads would take every place in it.
const MOST: u32 = 4;

static JOINED: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| victyx_core::switch::on("VICTYX_GAMES_CLASS"))
}

/// The calling thread submits or presents: it joins the class, once.
#[inline]
pub(crate) fn join() {
    if !ASKED.replace(true) && on() && JOINED.fetch_add(1, Relaxed) < MOST {
        let joined = join_class();
        tracing::info!(thread = std::thread::current().name().unwrap_or("(the title's)"), joined, "Games scheduling class: a thread that submits or presents");
    }
}

/// The class ends with the thread: Windows takes the place back, and nothing has to run at the
/// thread's end (where the loader's lock is held).
#[cfg(windows)]
fn join_class() -> bool {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows_sys::core::w;
    type Join = unsafe extern "system" fn(*const u16, *mut u32) -> HANDLE;
    type Priority = unsafe extern "system" fn(HANDLE, i32) -> i32;
    /// `AVRT_PRIORITY_HIGH`.
    const HIGH: i32 = 1;
    /// The group the process's threads share, as the first one to join was given it.
    static GROUP: AtomicU32 = AtomicU32::new(0);
    // SAFETY: a NUL-terminated name, looked up in System32 alone; the library is never freed.
    let avrt = unsafe { LoadLibraryExW(w!("avrt.dll"), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if avrt.is_null() {
        return false;
    }
    // SAFETY: a loaded library and NUL-terminated names.
    let (join, priority) = unsafe {
        (
            GetProcAddress(avrt, c"AvSetMmThreadCharacteristicsW".as_ptr().cast()),
            GetProcAddress(avrt, c"AvSetMmThreadPriority".as_ptr().cast()),
        )
    };
    let Some(join) = join else { return false };
    // SAFETY: avrt's export, with this signature.
    let join: Join = unsafe { std::mem::transmute(join) };
    let mut group = GROUP.load(Relaxed);
    // SAFETY: a NUL-terminated class name and an index to read and write.
    let class = unsafe { join(w!("Games"), &mut group) };
    if class.is_null() {
        return false;
    }
    GROUP.store(group, Relaxed);
    if let Some(priority) = priority {
        // SAFETY: avrt's export, with this signature, and the handle it just gave.
        unsafe { std::mem::transmute::<_, Priority>(priority)(class, HIGH) };
    }
    true
}

#[cfg(not(windows))]
fn join_class() -> bool {
    false
}

#[cfg(test)]
mod tests {
    /// The class exists on every Windows this runs on, and a thread may ask for it twice.
    #[cfg(windows)]
    #[test]
    fn a_thread_may_join_the_games_class() {
        let joined = std::thread::spawn(|| (super::join_class(), super::join_class())).join();
        assert!(joined.is_ok_and(|(first, _)| first));
    }
}
