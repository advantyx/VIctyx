//! VIctyx: what a session was like, kept for the launcher (`VICTYX_SESSION_FILE=<path>`).
//!
//! The record and its JSON are VIctyx's own (`victyx_ui::session`). Here is the engine's side: the
//! frame line's figures of each second of play go into the record ([`second`]), and the file is
//! written every [`EVERY`] and so also shortly before the game is closed, however it is closed.
//! It is written beside itself and moved into place, so a reader never sees half of it.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use victyx_ui::session::Record;

/// How often the file is written.
const EVERY: Duration = Duration::from_secs(20);
/// A second with fewer frames than this is not play.
const PLAY_FROM: f64 = 5.0;

/// Where the file is written, if asked for.
fn path() -> Option<&'static PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("VICTYX_SESSION_FILE").filter(|p| !p.is_empty()).map(PathBuf::from)).as_ref()
}

/// The record, and when the file was last written.
static LOG: Mutex<Option<(Record, Instant)>> = Mutex::new(None);

/// The frame line's figures of the last second or so: the title's rate, the card's busy share
/// where it is known, the frame cap.
pub(crate) fn second(fps: f64, busy: Option<f64>, cap: f32) {
    let Some(path) = path() else { return };
    if fps < PLAY_FROM {
        return;
    }
    let side = busy.map(|busy| crate::overlay::perf::held_by(fps as f32, busy as f32, cap));
    let mut held = LOG.lock().unwrap_or_else(|e| e.into_inner());
    let (log, written) = held.get_or_insert_with(|| {
        (Record::new(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())), Instant::now())
    });
    log.add(fps, side, crate::adaptive::chosen());
    if written.elapsed() < EVERY {
        return;
    }
    *written = Instant::now();
    let text = log.json();
    drop(held);
    // Beside itself, then into place: a reader finds the last whole one.
    let beside = path.with_extension("json.new");
    let wrote = std::fs::write(&beside, text).and_then(|()| std::fs::rename(&beside, path));
    if let Err(e) = wrote {
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
            tracing::warn!(error = %e, file = %path.display(), "session file (VICTYX_SESSION_FILE): not written");
        }
    }
}
