//! VIctyx: the threads that make the title's sound join Windows' "Pro Audio"
//! scheduling class (MMCSS, `VICTYX_SOUND_THREADS=1`): the title's mixer
//! thread at its first call into the audio decoder or DSP, and the layer's
//! own audio threads (the XMA decoder, the audio workers of
//! `VICTYX_AUDIO_ASYNC`) as each starts.
//!
//! The class keeps a thread's time slices when every core is busy (pipeline
//! compiles, streaming): after larpcity/larp #2022 (written anew), which
//! counted 130 to 190 gaps of 10 ms or more in the output each 10 s on a
//! 6-core PC under load. A thread joins once and stays in the class.

use std::cell::Cell;
use std::sync::OnceLock;

/// `VICTYX_SOUND_THREADS=1`.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTYX_SOUND_THREADS").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!("sound threads join the Pro Audio scheduling class (VICTYX_SOUND_THREADS)");
        }
        on
    })
}

thread_local! {
    static JOINED: Cell<bool> = const { Cell::new(false) };
}

/// The calling thread joins the class, once (nothing without the switch).
#[inline]
pub(crate) fn join() {
    if !on() || JOINED.with(Cell::get) {
        return;
    }
    JOINED.with(|j| j.set(true));
    type Join = unsafe extern "system" fn(*const u16, *mut u32) -> *mut std::ffi::c_void;
    static FUNCTION: OnceLock<Option<usize>> = OnceLock::new();
    let Some(address) = *FUNCTION.get_or_init(|| crate::host::function("avrt.dll", "AvSetMmThreadCharacteristicsW")) else {
        return;
    };
    // SAFETY: avrt's export, with this signature.
    let join: Join = unsafe { std::mem::transmute::<usize, Join>(address) };
    let name: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
    let mut task = 0u32;
    // SAFETY: a NUL-terminated task name and an index to write.
    let handle = unsafe { join(name.as_ptr(), &mut task) };
    static SAID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if SAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 8 {
        let thread = std::thread::current();
        tracing::info!(thread = thread.name().unwrap_or("(the title's)"), joined = !handle.is_null(), "a sound thread and the Pro Audio class");
    }
}
