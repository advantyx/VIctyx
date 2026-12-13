//! VIctyx: the render size chosen by the engine (`upscaler_mode = auto`, `VICTYX_UPSCALER_SCALE=auto`).
//!
//! The choice itself is VIctyx's walk (`victyx_ui::pace`: down a size when the card is the reason
//! the frame cap is missed, up one when the cap is held with room for the next). Here is the
//! engine's side: the walk is fed the frame line's figures once a second ([`second`]), and a
//! step asks the upscaler for its size, which the title takes at its frame reset
//! (`crate::dlss`). It takes no lock on the submission path.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use victyx_ui::pace::{Move, SIZES, Walk, floor, name};

/// A second with fewer frames than this is not play (a load, the pause menu's hold).
const PLAY_FROM: f64 = 5.0;

static ON: AtomicBool = AtomicBool::new(false);

static WALK: Mutex<(Walk, Option<Instant>)> = Mutex::new((Walk::new(), None));

/// Turns the engine's choice of the render size on or off (the settings: `auto` or a size of the
/// player's). Turned on it starts at `performance`; turned off the caller asks for its own size.
pub fn set(on: bool) {
    if ON.swap(on, Ordering::Relaxed) == on {
        return;
    }
    if on {
        let mut held = WALK.lock().unwrap_or_else(|e| e.into_inner());
        *held = (Walk::new(), None);
        crate::dlss::ask_scale(SIZES[held.0.step]);
        tracing::info!(
            "render size: auto. It starts at {} and steps by the rate against the frame cap and the card's busy share",
            name(held.0.step)
        );
    }
}

/// Whether the engine chooses the render size.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// For the settings menu and the panels: the size in force by its settings name, while the
/// engine chooses it.
pub fn chosen() -> Option<&'static str> {
    on().then(|| name(WALK.lock().unwrap_or_else(|e| e.into_inner()).0.step))
}

/// The frame line's figures of the last second or so: the title's rate, the card's busy share
/// where it is known, the frame cap.
pub(crate) fn second(fps: f64, busy: Option<f64>, cap: f32) {
    if !on() {
        return;
    }
    let mut held = WALK.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let secs = held.1.replace(now).map_or(0.0, |last| now.duration_since(last).as_secs_f64());
    // Only play is judged, with an upscaler answering whose size can change in this run; a gap
    // (a load, a hold) starts the evidence anew.
    let Some(busy) = busy.filter(|_| fps >= PLAY_FROM && secs > 0.0 && secs < 5.0 && crate::dlss::on() && crate::dlss::live())
    else {
        held.0.gap();
        return;
    };
    let target = if (20.0..=240.0).contains(&cap) { f64::from(cap) } else { 60.0 };
    let before = held.0.step;
    let moved = held.0.judge(secs, fps, busy, target, floor(crate::dlss::output_height()));
    if moved != Move::Stay {
        let step = held.0.step;
        crate::dlss::ask_scale(SIZES[step]);
        tracing::info!(
            "render size (auto): {} -> {} at {fps:.0} fps of {target:.0}, the card {busy:.0}% busy{}",
            name(before),
            name(step),
            if moved == Move::Down && held.0.left_for_good() { "; the size left is not tried again in this run" } else { "" }
        );
    }
}
