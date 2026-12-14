//! The game's priority among the PC's programs (`VICTYX_PRIORITY`).
//!
//! The title waits for its threads many times a frame. Beside a program that keeps every
//! processor busy, each wait may last a turn of that program's, and a frame is many waits long.
//! Above normal, the game's threads go first. It is raised once the world runs and not before:
//! shaders are prepared on every processor, and the desktop goes ahead of that.

use std::sync::Once;

/// The world runs.
pub(crate) fn world() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let word = victyx_core::switch::word("VICTYX_PRIORITY", &["normal", "above", "high"]).unwrap_or("above");
        if word != "normal" {
            let raised = raise(word == "high");
            tracing::info!(priority = word, raised, "process: priority among the PC's programs (VICTYX_PRIORITY)");
        }
    });
}

#[cfg(windows)]
fn raise(high: bool) -> bool {
    use windows_sys::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, HIGH_PRIORITY_CLASS, SetPriorityClass,
    };
    let class = if high { HIGH_PRIORITY_CLASS } else { ABOVE_NORMAL_PRIORITY_CLASS };
    // SAFETY: this process's pseudo handle.
    unsafe { SetPriorityClass(GetCurrentProcess(), class) != 0 }
}

#[cfg(not(windows))]
fn raise(_high: bool) -> bool {
    false
}
