//! The engine's side of VIctyx's benchmark card (`victyx_ui::benchmark` paints it): the seconds of
//! a lap counted by what held the rate, and the card shown when the lap ends.
//!
//! The shares come from the frame line's figures, a second at a time ([`second`]), counted from
//! [`lap_began`]. The card stays [`SHOWN_FOR`] and goes by itself, unless something else took its
//! place in the meantime (the settings menu).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use victyx_ui::benchmark::Lap;
use victyx_ui::benchmark::{json, paint, shares};

/// How long the card stays.
const SHOWN_FOR: Duration = Duration::from_secs(25);

/// The seconds of the lap so far by what held the rate: the card, the frame cap, the processor,
/// not known (no busy share from the card), in milliseconds.
static HELD_MS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// When the last second was counted.
static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// A lap begins: the shares are counted from here.
pub fn lap_began() {
    for v in &HELD_MS {
        v.store(0, Ordering::Relaxed);
    }
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
}

/// The frame line's figures of the last second or so (as `crate::sessionlog::second`).
pub(crate) fn second(fps: f64, busy: Option<f64>, cap: f32) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(then) = last.as_mut() else { return };
    let ms = then.elapsed().as_millis() as u64;
    *then = std::time::Instant::now();
    use super::super::perf::{Held, held_by};
    let side = match busy {
        Some(busy) => match held_by(fps as f32, busy as f32, cap) {
            Held::Card => 0,
            Held::Cap => 1,
            Held::Processor => 2,
        },
        None => 3,
    };
    HELD_MS[side].fetch_add(ms, Ordering::Relaxed);
}

/// The tuning laps ended (`VICTYX_TUNE`): their card is shown, as a lap's is, over the last
/// lap's.
pub fn tune_done(rows: Vec<victyx_ui::benchmark::Tuned>) {
    let painter: super::super::Painter = Arc::new(move |w, h| {
        let canvas = victyx_ui::benchmark::paint_tuned(&rows, w, h);
        Some((canvas.w, canvas.h, victyx_ui::straight(&canvas.px)))
    });
    let number = super::super::show_painted_numbered(painter);
    let gone = std::thread::Builder::new().name("tuning card".into()).spawn(move || {
        std::thread::sleep(SHOWN_FOR * 2);
        super::super::hide_if(number);
    });
    if gone.is_err() {
        super::super::hide_if(number);
    }
}

/// A lap ended: its card is shown, its figures written to `benchmark.json` in the folder
/// `VICTYX_BENCHMARK_DIR` names (unset: not written), and the shares are counted anew.
pub fn lap_done(lap: Lap) {
    let held = [0, 1, 2, 3].map(|i| HELD_MS[i].load(Ordering::Relaxed));
    let shares = shares(held);
    if let Some(dir) = std::env::var_os("VICTYX_BENCHMARK_DIR").filter(|d| !d.is_empty()) {
        let path = std::path::Path::new(&dir).join("benchmark.json");
        if let Err(e) = std::fs::write(&path, json(&lap, shares)) {
            tracing::warn!(path = %path.display(), "benchmark: the result was not written: {e}");
        }
    }
    let painter: super::super::Painter = Arc::new(move |w, h| {
        let canvas = paint(&lap, shares, w, h);
        Some((canvas.w, canvas.h, victyx_ui::straight(&canvas.px)))
    });
    let number = super::super::show_painted_numbered(painter);
    let gone = std::thread::Builder::new().name("benchmark card".into()).spawn(move || {
        std::thread::sleep(SHOWN_FOR);
        super::super::hide_if(number);
    });
    if gone.is_err() {
        super::super::hide_if(number);
    }
    lap_began();
}
