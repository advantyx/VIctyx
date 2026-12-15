//! VIctyx: the screen stays on while the game is the window in front. A controller does not
//! count as input to Windows, so its screen saver and sleep timers run out in the middle of
//! play. `VICTYX_KEEP_AWAKE=0` leaves them running.

use std::time::Duration;

use windows_sys::Win32::System::Power::{ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Shorter than the shortest wait Windows offers for either timer (a minute).
const EVERY: Duration = Duration::from_secs(30);

/// Starts the timers again every [`EVERY`] while a window of this process is in front: nothing
/// stays set when the game loses the front or ends.
pub(crate) fn start() {
    if victyx_core::switch::asked("VICTYX_KEEP_AWAKE") == Some(false) {
        return;
    }
    let started = std::thread::Builder::new().name("keep awake".into()).stack_size(64 << 10).spawn(|| {
        loop {
            std::thread::sleep(EVERY);
            if in_front() {
                // SAFETY: takes flags only; without `ES_CONTINUOUS` it starts the timers again once.
                unsafe { SetThreadExecutionState(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
            }
        }
    });
    if let Err(error) = started {
        tracing::warn!(%error, "the screen may go to sleep during play with a controller");
    }
}

/// Whether the window in front is one of this process.
fn in_front() -> bool {
    let mut process = 0;
    // SAFETY: a window handle that went stale gives no process; `process` outlives the call.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}
