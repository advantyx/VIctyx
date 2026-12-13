//! `VICTYX_FRAME_AHEAD` (VIctyx): the title's render thread and its wait at the end of a frame.
//!
//! At the end of render frame N the title's `Frame_WaitPrevFrameFence` (0x142474740) waits
//! for frame N-1's present fence value through `Gfx_FenceWaitTagged` (the call at
//! 0x1424747aa), which spins on the fence's memory. This layer sets that value when frame
//! N-1's work has landed: the card is done with it and what its shaders wrote is back in
//! title memory. So the render thread stands still while the card is behind it.
//!
//! - `report`: nothing changes; every five seconds the log says how long the render thread
//!   stood in that wait a frame, and how much of it came after the point where the wait
//!   could have ended (`victyx_gpu::frameahead`).
//! - `1`: the wait ends at that point: the render thread goes on into frame N+1 while the
//!   card still runs frame N-1, as a PC game's does. The fence itself is not touched, so
//!   every other reader of it sees the card's real state. If the point is not reached
//!   within [`GIVE_UP`], the title's own wait is run as before.
//!
//! Build 1.0.2.1 only (the call's bytes are checked). The place of the wait, where the
//! title keeps its present fence and the idea of ending the wait early are GIMZZY's
//! (`VICTYX_FRAME_AHEAD`, VIctyx 4.0.4, GPL-3.0-or-later); this is written anew for this
//! engine.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use victyx_gpu::frameahead::{Point, point};

/// `call Gfx_FenceWaitTagged` in the frame-end loop, its bytes, and the function.
const WAIT_CALL: usize = 0x0247_47aa;
const WAIT_CALL_BYTES: [u8; 5] = [0xe8, 0xa1, 0xc2, 0xb3, 0x02];
const WAIT: usize = 0x04fb_0a50;
/// `Frame_RenderEndOfFrame`'s call of `Frame_WaitPrevFrameFence` (0x1424848c0): the one
/// frame-end wait that may end early. The function's other caller, the drain, waits as it
/// always did.
const ARM_CALL: usize = 0x0248_48c0;
const FRAME_WAIT: usize = 0x0247_4740;
/// Where the title keeps its present fence's `ID3D12Fence*` (fence object 0x1475e0e98,
/// +0x10).
const PRESENT_FENCE: usize = 0x075e_0ea8;
/// How long the release point is waited for before the title's own wait is run.
const GIVE_UP: Duration = Duration::from_millis(250);

const OFF: u8 = 0;
const REPORT: u8 = 1;
const ONE: u8 = 2;

static MODE: AtomicU8 = AtomicU8::new(OFF);
static BASE: AtomicUsize = AtomicUsize::new(0);

/// Waits, their time, the time after the release point, waits that saw the point, waits
/// given up.
static N: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static SINCE: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// The render thread is in its frame-end call of `Frame_WaitPrevFrameFence`.
    static ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Before `Frame_RenderEndOfFrame` calls `Frame_WaitPrevFrameFence`.
unsafe extern "C" fn armed(_regs: *mut victyx_loader::callhook::Regs) {
    ARMED.set(true);
}

fn mode_of(value: Option<&str>) -> u8 {
    match value.map(str::trim) {
        Some("report") => REPORT,
        Some("1") => ONE,
        _ => OFF,
    }
}

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Places the hook when the switch is set and the image is build 1.0.2.1's.
///
/// # Safety
/// `base` is the mapped title image, and no title thread runs yet.
pub unsafe fn install(base: usize) {
    let mode = mode_of(std::env::var("VICTYX_FRAME_AHEAD").ok().as_deref());
    if mode == OFF {
        return;
    }
    BASE.store(base, Relaxed);
    let _ = epoch();
    // SAFETY: the caller's promise; `redirect_call` checks that the bytes are that call.
    if let Err(e) = unsafe { victyx_loader::callhook::redirect_call(base + ARM_CALL, base + FRAME_WAIT, armed) } {
        tracing::warn!("frame ahead: not build 1.0.2.1's frame end, nothing changed: {e}");
        return;
    }
    // SAFETY: the caller's promise; `call_site` checks the bytes and changes nothing otherwise.
    match unsafe { victyx_loader::call_site(base + WAIT_CALL, &WAIT_CALL_BYTES, frame_end_wait as *const () as usize) } {
        Ok(()) => {
            MODE.store(mode, Relaxed);
            victyx_gpu::frameahead::enable();
            tracing::info!(
                "frame ahead (VICTYX_FRAME_AHEAD={}): {}",
                if mode == ONE { "1" } else { "report" },
                if mode == ONE {
                    "the render thread's frame-end wait ends when the frame before can no longer change title memory"
                } else {
                    "measuring the render thread's frame-end wait; nothing changes"
                }
            );
        }
        Err(e) => tracing::warn!("frame ahead: not build 1.0.2.1's frame-end wait, nothing changed: {e}"),
    }
}

/// In place of `Gfx_FenceWaitTagged(value, flag)` at the frame end.
extern "system" fn frame_end_wait(value: u64, flag: u32) -> u64 {
    let base = BASE.load(Relaxed);
    // SAFETY: the title's function the call named (bytes checked at the install), called as
    // the title called it.
    let original: extern "system" fn(u64, u32) -> u64 = unsafe { std::mem::transmute(base + WAIT) };
    // SAFETY: a pointer-sized global of the mapped image.
    let fence = unsafe { ((base + PRESENT_FENCE) as *const usize).read_unaligned() };
    if !ARMED.replace(false) {
        return original(value, flag);
    }
    let take = MODE.load(Relaxed) == ONE;
    let start = Instant::now();
    let mut released_at = None;
    let mut early = false;
    // Spin as the title's wait does, on the release point, for a bounded time.
    loop {
        match point(fence, value, take) {
            Point::Landed => break,
            Point::Release => {
                released_at = Some(Instant::now());
                N[3].fetch_add(1, Relaxed);
                early = take;
                break;
            }
            Point::Wait => {}
        }
        if start.elapsed() >= GIVE_UP {
            N[4].fetch_add(1, Relaxed);
            break;
        }
        for _ in 0..32 {
            std::hint::spin_loop();
        }
        std::thread::yield_now();
    }
    let result = if early { 0 } else { original(value, flag) };
    let end = Instant::now();
    N[0].fetch_add(1, Relaxed);
    N[1].fetch_add(end.duration_since(start).as_nanos() as u64, Relaxed);
    if let Some(at) = released_at {
        N[2].fetch_add(end.duration_since(at).as_nanos() as u64, Relaxed);
    }
    let now = end.duration_since(epoch()).as_millis() as u64;
    let since = SINCE.load(Relaxed);
    if now.saturating_sub(since) >= 5000 && SINCE.compare_exchange(since, now, Relaxed, Relaxed).is_ok() {
        let take = |i: usize| N[i].swap(0, Relaxed);
        let (waits, ns, after, saw, gave_up) = (take(0).max(1), take(1), take(2), take(3), take(4));
        let held = victyx_gpu::frameahead::held();
        tracing::info!(
            "frame ahead: the render thread's frame-end wait, a frame over {waits} frames: {:.2} ms, {:.2} ms of it after the \
             release point; {saw} waits reached the point before the frame landed, {gave_up} given up; waits put on the card: \
             {} copy queue, {} host queue",
            ns as f64 / 1e6 / waits as f64,
            after as f64 / 1e6 / waits as f64,
            held[0],
            held[1],
        );
        let (f, s) = victyx_gpu::frameahead::census();
        let w = waits as f64;
        tracing::info!(
            "frame ahead: flights a frame {:.1}; landing into title memory: card compare {:.1}, shader writes {:.1}, closed ranges \
             {:.1}, read-back ranges {:.1}, lists' read-backs {:.1}. Title threads waiting for flights inside the frame: {:.2} ms a \
             frame in {:.1} waits (synchronous {:.2}, memory value {:.2}, changed under writes {:.2}, memory read {:.2}, a step of \
             ours {:.2}, lists in the air {:.2}, fence wait {:.2}, other {:.2})",
            f[0] as f64 / w, f[1] as f64 / w, f[2] as f64 / w, f[3] as f64 / w, f[4] as f64 / w, f[5] as f64 / w,
            s[..11].iter().sum::<u64>() as f64 / 1e3 / w,
            s[11] as f64 / w,
            s[2] as f64 / 1e3 / w, s[4] as f64 / 1e3 / w, s[5] as f64 / 1e3 / w, s[6] as f64 / 1e3 / w, s[7] as f64 / 1e3 / w,
            s[8] as f64 / 1e3 / w, s[10] as f64 / 1e3 / w,
            (s[0] + s[1] + s[3] + s[9]) as f64 / 1e3 / w,
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{OFF, ONE, REPORT, mode_of};

    #[test]
    fn the_switch_reads_report_and_one() {
        assert_eq!(mode_of(None), OFF);
        assert_eq!(mode_of(Some("0")), OFF);
        assert_eq!(mode_of(Some(" report ")), REPORT);
        assert_eq!(mode_of(Some("1")), ONE);
    }
}
