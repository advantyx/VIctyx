//! VIctyx: the title's executes that follow one another on a queue go to the card as one
//! host submission (`VICTYX_EXEC_TOGETHER`).
//!
//! The title calls ExecuteCommandLists some eighteen times a frame, each followed by a
//! Signal of its queue. Sent ahead ([`crate::host::late`]) every one of them is a host
//! submission of its own: the stages a submission runs once (the uploads ahead of it, the
//! waits put on the queue, the queue's own call) are run eighteen times, and the card
//! starts eighteen times.
//!
//! With this on, an execute whose lists are whole (none is cut at a wait), on a queue
//! that holds nothing, leaves its lists here and returns. The lists of the executes after
//! it on the same queue join them, and so do that queue's Signals, which are made behind
//! the lists once they are sent. What is kept is sent, in its order, before anything that
//! could tell the difference: an execute that cannot join or is for another queue, a
//! Signal of another queue, any Wait, the present, a settle; when it has grown to
//! [`MOST`] lists; and by a thread of its own [`AFTER`] after the last execute joined, so
//! that a title thread watching a fence is never kept longer than that.
//!
//! The idea is the fork bandaid's (dsvk, `VICTYX_EXEC_BATCH`); this is written for this
//! engine's queue and is not its code.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::object::This;

/// The most lists kept before they are sent.
const MOST: usize = 128;
/// How long after the last execute joined the kept lists are sent at the latest.
const AFTER: Duration = Duration::from_micros(500);

/// Why the kept lists were sent.
#[derive(Clone, Copy)]
pub(crate) enum Why {
    Execute,
    Signal,
    Wait,
    Present,
    Settle,
    Size,
    Time,
}

const WHYS: usize = 7;
const JOINED: usize = WHYS;
const SENT: usize = WHYS + 1;
const LISTS: usize = WHYS + 2;
const SIGNALS: usize = WHYS + 3;
static COUNTS: [AtomicU64; WHYS + 4] = [const { AtomicU64::new(0) }; WHYS + 4];

struct Kept {
    /// The title's queue the lists were given to, and its kind.
    queue: usize,
    kind: u32,
    taken: Vec<crate::list::Detached>,
    order: Vec<usize>,
    lists: usize,
    /// The queue's Signals made after the lists, in their order.
    signals: Vec<(crate::fence::FenceRef, u64)>,
    last: Option<Instant>,
}

// SAFETY: the host lists and fences are free-threaded objects, and what is kept is only
// touched under the lock, by the thread that sends it.
unsafe impl Send for Kept {}

static KEPT: Mutex<Kept> =
    Mutex::new(Kept { queue: 0, kind: 0, taken: Vec::new(), order: Vec::new(), lists: 0, signals: Vec::new(), last: None });
static PENDING: AtomicBool = AtomicBool::new(false);
static WAKE: Condvar = Condvar::new();
/// Executes since the last present.
static EXECUTES: AtomicU64 = AtomicU64::new(0);

fn kept() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// `VICTYX_EXEC_TOGETHER`'s value as the first execute of a frame that may be kept (0: off;
/// `1` or `on`: the first; a number: that one).
fn from_of(value: Option<&str>) -> u64 {
    match value.map(str::trim) {
        None | Some("" | "0" | "off") => 0,
        Some("on") => 1,
        Some(n) => n.parse::<u64>().map_or(0, |n| n.clamp(1, 64)),
    }
}

/// The first execute of a frame that may be kept (0: off).
fn from() -> u64 {
    static FROM: OnceLock<u64> = OnceLock::new();
    *FROM.get_or_init(|| {
        let from = from_of(std::env::var("VICTYX_EXEC_TOGETHER").ok().as_deref());
        if from == 0 {
            return 0;
        }
        if !crate::host::late() {
            tracing::warn!("VICTYX_EXEC_TOGETHER needs submissions sent ahead: off");
            return 0;
        }
        match std::thread::Builder::new().name("victyx-together".into()).spawn(timer) {
            Ok(_) => {
                tracing::info!(from, "queues: executes that follow one another on a queue are sent as one host submission (VICTYX_EXEC_TOGETHER)");
                from
            }
            Err(error) => {
                tracing::warn!(%error, "VICTYX_EXEC_TOGETHER: its thread did not start: off");
                0
            }
        }
    })
}

pub(crate) fn on() -> bool {
    from() != 0
}

/// An execute begins (any queue): counted for the frame.
pub(crate) fn execute_begins() -> u64 {
    EXECUTES.fetch_add(1, Ordering::Relaxed) + 1
}

/// The execute numbered `number` in its frame, of `lists` on the title's queue `queue` of
/// kind `kind`, all of them whole and the queue holding nothing: the lists are kept if
/// they may be (true). Otherwise what is kept is sent and the caller goes on as without
/// this.
pub(crate) fn take(queue: This, kind: u32, number: u64, lists: &[This]) -> bool {
    let first = from();
    if first == 0 {
        return false;
    }
    let mut kept = kept();
    let other = PENDING.load(Ordering::Acquire) && kept.queue != queue as usize;
    if number < first || other {
        send(&mut kept, Why::Execute);
        return false;
    }
    let (taken, order) = crate::list::detach(lists);
    let base = kept.taken.len();
    kept.order.extend(order.into_iter().map(|i| i + base));
    kept.taken.extend(taken);
    kept.queue = queue as usize;
    kept.kind = kind;
    kept.lists += lists.len();
    kept.last = Some(Instant::now());
    COUNTS[JOINED].fetch_add(1, Ordering::Relaxed);
    PENDING.store(true, Ordering::Release);
    if kept.lists >= MOST {
        send(&mut kept, Why::Size);
    } else {
        WAKE.notify_one();
    }
    true
}

/// A Signal of `fence` to `value` on the title's queue `queue`: kept behind the lists if
/// lists of that queue are kept (true); otherwise what is kept is sent and the caller
/// signals.
pub(crate) fn signal(queue: This, fence: This, value: u64) -> bool {
    if !PENDING.load(Ordering::Acquire) {
        return false;
    }
    let mut kept = kept();
    if !PENDING.load(Ordering::Acquire) {
        return false;
    }
    if !queue.is_null() && kept.queue == queue as usize {
        kept.signals.push((crate::fence::FenceRef::retain(fence), value));
        COUNTS[SIGNALS].fetch_add(1, Ordering::Relaxed);
        return true;
    }
    send(&mut kept, Why::Signal);
    false
}

/// Sends what is kept, if anything is.
pub(crate) fn flush(why: Why) {
    if !PENDING.load(Ordering::Acquire) {
        return;
    }
    let mut kept = kept();
    send(&mut kept, why);
}

/// The present: what is kept is sent, and the frame's count of executes starts again.
pub(crate) fn present() {
    flush(Why::Present);
    EXECUTES.store(0, Ordering::Relaxed);
}

/// Sends what is kept (under its lock: one at a time, in order), then makes its Signals.
fn send(kept: &mut Kept, why: Why) {
    if !PENDING.swap(false, Ordering::AcqRel) {
        return;
    }
    COUNTS[why as usize].fetch_add(1, Ordering::Relaxed);
    COUNTS[SENT].fetch_add(1, Ordering::Relaxed);
    COUNTS[LISTS].fetch_add(kept.lists as u64, Ordering::Relaxed);
    let room = (kept.taken.capacity(), kept.order.capacity());
    let taken = std::mem::replace(&mut kept.taken, Vec::with_capacity(room.0));
    let order = std::mem::replace(&mut kept.order, Vec::with_capacity(room.1));
    let signals = std::mem::take(&mut kept.signals);
    kept.lists = 0;
    kept.last = None;
    if let Some(host) = crate::host::host() {
        host.execute_late(taken, order, crate::queues::for_kind(kept.kind), [0; 2]);
    }
    for (fence, value) in signals {
        if !crate::host::late_signal(fence.as_this(), value) {
            crate::fence::signal(fence.as_this(), value);
        }
    }
    crate::queue::released_by_queue();
}

/// The thread that sends what is kept [`AFTER`] after the last execute joined.
fn timer() {
    let mut kept = kept();
    loop {
        match kept.last {
            None => kept = WAKE.wait(kept).unwrap_or_else(|e| e.into_inner()),
            Some(last) => {
                let age = last.elapsed();
                if age >= AFTER {
                    send(&mut kept, Why::Time);
                } else {
                    kept = WAKE.wait_timeout(kept, AFTER - age).unwrap_or_else(|e| e.into_inner()).0;
                }
            }
        }
    }
}

/// The line with the frame's line, over `frames` frames.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let c: Vec<f64> = COUNTS.iter().map(|a| a.swap(0, Ordering::Relaxed) as f64 / frames).collect();
    tracing::info!(
        "executes sent together (VICTYX_EXEC_TOGETHER), a frame: {:.2} executes kept, sent as {:.2} host submissions of {:.1} \
         lists in all, {:.2} Signals behind them; sent because of: an execute that could not join {:.2}, a Signal of another \
         queue {:.2}, a Wait {:.2}, the present {:.2}, a settle {:.2}, the size {:.2}, the time {:.2}",
        c[JOINED],
        c[SENT],
        c[LISTS],
        c[SIGNALS],
        c[Why::Execute as usize],
        c[Why::Signal as usize],
        c[Why::Wait as usize],
        c[Why::Present as usize],
        c[Why::Settle as usize],
        c[Why::Size as usize],
        c[Why::Time as usize]
    );
}

#[cfg(test)]
mod tests {
    use super::from_of;

    #[test]
    fn the_switch_names_the_first_execute_kept() {
        assert_eq!(from_of(None), 0);
        assert_eq!(from_of(Some("0")), 0);
        assert_eq!(from_of(Some("off")), 0);
        assert_eq!(from_of(Some("1")), 1);
        assert_eq!(from_of(Some("on")), 1);
        assert_eq!(from_of(Some(" 4 ")), 4);
        assert_eq!(from_of(Some("900")), 64);
        assert_eq!(from_of(Some("x")), 0);
    }
}
