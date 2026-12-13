//! `VICTYX_FRAME_AHEAD` (VIctyx), the graphics layer's side: when the title's render thread
//! may stop waiting for the frame before (`victyx_hle::ahead` has the hook and the switch).
//!
//! The title's present fence is signalled behind a frame's submissions; here that signal
//! stands in the line of what waits for the card (`crate::host` `late_signal`) and the
//! fence is set when the flights ahead of it have landed. The release point is earlier:
//! the signal is in the line and no flight ahead of it still has anything to put into
//! title memory (shader writes, read-backs, a compare on the card). From there the title
//! cannot see anything of that frame that is not in its memory yet. The fence itself is
//! not set early, so every other reader of it sees the card's real state.
//!
//! What may still run on the card after a release are flights with nothing to land. They
//! read copies in the card's memory, and the title, now a frame further, may send new
//! bytes for those. So after a release the first send on the copy queue, and the first
//! send on each host queue, waits on the card for the released frame's work
//! ([`copy_barrier`], [`queue_barrier`]): a wait on the card, none on the processor.
//!
//! At most one frame is released and not landed.
//!
//! The release point and the two waits are GIMZZY's design (`LARP_FRAME_AHEAD`, larp
//! 4.0.4, GPL-3.0-or-later, `queue/ahead.rs`); written anew for this engine.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

use crate::object::This;

static ON: AtomicBool = AtomicBool::new(false);
const NONE: u64 = u64::MAX;

/// The released value not known to have landed, its fence, and the host queues' fence
/// values its frame's work ends at.
static RELEASED: AtomicU64 = AtomicU64::new(NONE);
static RELEASED_FENCE: AtomicUsize = AtomicUsize::new(0);
static TARGETS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The released value the copy queue, and each host queue, was last put behind.
static COPY_FOR: AtomicU64 = AtomicU64::new(NONE);
static QUEUE_FOR: [AtomicU64; 2] = [const { AtomicU64::new(NONE) }; 2];
/// Waits put on the card: the copy queue's, the host queues'.
static HELD: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The last signals that went into the line: fence, value, the host queues' fence values
/// signalled by then.
static PUSHED: Mutex<([(usize, u64, [u64; 2]); 8], usize)> = Mutex::new(([(0, 0, [0; 2]); 8], 0));

/// Flights sent since the last report, and those of them that land into title memory by
/// kind: a compare on the card, declared shader writes, closed ranges, read-back ranges,
/// texture or buffer read-backs of their lists.
static FLIGHTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// Microseconds the title's threads stood waiting for flights to land inside a frame, by
/// reason (`crate::host` `WHY_*`), and the waits.
static SETTLED: [AtomicU64; 12] = [const { AtomicU64::new(0) }; 12];

/// (`crate::host` `flight_effects`) A flight and what it lands.
pub(crate) fn flight(kinds: [bool; 5]) {
    FLIGHTS[0].fetch_add(1, Relaxed);
    for (count, kind) in FLIGHTS[1..].iter().zip(kinds) {
        count.fetch_add(u64::from(kind), Relaxed);
    }
}

/// (`crate::host`) A title thread stood `us` microseconds waiting for flights to land.
pub(crate) fn settled(why: usize, us: u64) {
    if on() {
        SETTLED[why.min(10)].fetch_add(us, Relaxed);
        SETTLED[11].fetch_add(1, Relaxed);
    }
}

/// Since the last call: [`FLIGHTS`] and [`SETTLED`].
pub fn census() -> ([u64; 6], [u64; 12]) {
    (FLIGHTS.each_ref().map(|c| c.swap(0, Relaxed)), SETTLED.each_ref().map(|c| c.swap(0, Relaxed)))
}

/// The switch asks for the release point (`victyx_hle::ahead`, before the title runs).
pub fn enable() {
    ON.store(true, Relaxed);
}

pub(crate) fn on() -> bool {
    ON.load(Relaxed)
}

/// Whether `value` has reached `target` as the title compares fence values (56 bits,
/// wrapping).
pub(crate) fn reached(value: u64, target: u64) -> bool {
    value.wrapping_sub(target) & (1u64 << 55) == 0
}

/// (`crate::host` `late_signal`) A fence signal went into the line.
pub(crate) fn pushed(fence: usize, value: u64, targets: [u64; 2]) {
    let mut pushed = PUSHED.lock().unwrap_or_else(|e| e.into_inner());
    let at = pushed.1 % 8;
    pushed.0[at] = (fence, value, targets);
    pushed.1 += 1;
}

/// The host queues' values behind which `fence`'s signal of `value` (or the first later
/// one) went into the line.
fn targets_of(fence: usize, value: u64) -> Option<[u64; 2]> {
    let pushed = PUSHED.lock().unwrap_or_else(|e| e.into_inner());
    pushed.0.iter().filter(|p| p.0 == fence && reached(p.1, value)).min_by_key(|p| p.1.wrapping_sub(value)).map(|p| p.2)
}

/// The released frame that has not landed, with its targets.
fn outstanding() -> Option<(u64, [u64; 2])> {
    let value = RELEASED.load(Relaxed);
    if value == NONE {
        return None;
    }
    let fence = RELEASED_FENCE.load(Relaxed);
    if reached(crate::fence::value(fence as This), value) {
        let _ = RELEASED.compare_exchange(value, NONE, Relaxed, Relaxed);
        return None;
    }
    Some((value, [TARGETS[0].load(Relaxed), TARGETS[1].load(Relaxed)]))
}

/// Where the wait for `value` of the title's fence `fence` stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Point {
    /// The fence has the value: the title's own wait returns at once.
    Landed,
    /// The release point: the wait may end.
    Release,
    /// Neither yet.
    Wait,
}

/// Where the render thread's wait for `value` of `fence` (the title's `ID3D12Fence`, an
/// object of this layer) stands. `take`: a [`Point::Release`] is acted on by the caller,
/// and the waits on the card are owed.
pub fn point(fence: usize, value: u64, take: bool) -> Point {
    if fence == 0 || value >> 56 != 0 {
        return Point::Wait;
    }
    if reached(crate::fence::value(fence as This), value) {
        return Point::Landed;
    }
    if crate::host::ahead_strict(fence as This, value) != Some(true) {
        return Point::Wait;
    }
    if outstanding().is_some_and(|(other, _)| other != value) {
        return Point::Wait;
    }
    let Some(targets) = targets_of(fence, value) else { return Point::Wait };
    if take {
        TARGETS[0].store(targets[0], Relaxed);
        TARGETS[1].store(targets[1], Relaxed);
        RELEASED_FENCE.store(fence, Relaxed);
        RELEASED.store(value, Relaxed);
    }
    Point::Release
}

/// (`crate::host` `copy_send_refs`, `completed` the host queues' fence values) A send to
/// the copy queue: the host queues' values it waits for first, once per release.
pub(crate) fn copy_barrier(completed: [u64; 2]) -> Option<[u64; 2]> {
    let (value, targets) = outstanding()?;
    if COPY_FOR.swap(value, Relaxed) == value {
        return None;
    }
    if completed.iter().zip(targets).all(|(&c, t)| c >= t) {
        return None;
    }
    HELD[0].fetch_add(1, Relaxed);
    Some(targets)
}

/// (`crate::host` `behind_copies`) A send to host queue `queue`: the other queue's value
/// it waits for first, once per release.
pub(crate) fn queue_barrier(queue: usize, completed: [u64; 2]) -> Option<u64> {
    let (value, targets) = outstanding()?;
    if QUEUE_FOR.get(queue)?.swap(value, Relaxed) == value {
        return None;
    }
    let other = crate::queues::other(queue);
    if completed[other] >= targets[other] {
        return None;
    }
    HELD[1].fetch_add(1, Relaxed);
    Some(targets[other])
}

/// The waits put on the card since the last call: the copy queue's, the host queues'.
pub fn held() -> [u64; 2] {
    [HELD[0].swap(0, Relaxed), HELD[1].swap(0, Relaxed)]
}

#[cfg(test)]
mod tests {
    use super::reached;

    #[test]
    fn fence_values_compare_in_56_bits() {
        assert!(reached(5, 5));
        assert!(reached(6, 5));
        assert!(!reached(4, 5));
        assert!(reached(1, (1 << 56) - 1));
    }
}
