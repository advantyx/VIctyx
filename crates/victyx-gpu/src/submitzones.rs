//! The submit path's zones in the profiler (builds that are its client,
//! `victyx_tracy::ON`; nothing otherwise): the title's queue calls and
//! present, the frame event wait, the layer's places around a submission
//! ([`enter`]), the stages of a submission one after another inside it
//! ([`submission`], [`to`]), and the waits and host calls inside those
//! ([`within`], [`host`]).
//!
//! A place entered is a zone until its guard goes; a stage is a zone from
//! its [`to`] until the next one or the end of the place it is in. A place
//! entered inside a stage is a zone inside the stage's, its own stages end
//! with it, and the stage goes on after it: zones end in the order they
//! began.
//! A reader of the trace finds the frames by "the title's present".
//!
//! VIctyx: `VICTYX_SUBMIT_TIMES=1` sums the same places and stages by the
//! clock in any build (each its own time, without what it interrupted) and
//! logs them as ms a frame every 600 presents: where the title's queue calls
//! spend their time without a profiler attached.

use std::cell::RefCell;
use victyx_tracy::Zone;

/// A place or stage that has a zone.
#[derive(Clone, Copy)]
pub(crate) enum Place {
    // `Host::submit`, stage by stage.
    /// Waiting for the submission lock.
    Lock,
    /// `plan_card_order`.
    Plan,
    /// `late_blocked` and the settle or wait it asks for.
    Blocked,
    /// The sweep, with the settle made for it.
    Sweep,
    /// `make_waiting`, `shadow::preparing`.
    Begin,
    /// The one write-watch asking, its rechecks and the settles they ask for.
    AskOnce,
    /// `run_deferred` of each list (with its planned fills' wait).
    Steps,
    /// `prelude` of each list.
    Preludes,
    /// `Batch::flush`.
    Flush,
    /// `ask_once_end`, `take_snapshots`, the settle for card results.
    Snapshots,
    PiecesSend,
    TextureSend,
    SmallSend,
    CardBefore,
    /// The host's `ExecuteCommandLists` of the lists, its `Signal`, the
    /// card clock's signal.
    Execute,
    /// After the send: the ranges the flight declares, until the return.
    After,
    /// A submission that is waited for: from its execute to the return.
    Sync,
    // Outside `Host::submit`.
    /// The title's `ExecuteCommandLists`, outside what is below.
    Queue,
    /// `execute_late` around its submission: joining the line of flights.
    Join,
    /// `execute_late` after the join: the settle or wait it asks for
    /// (fewer than 256 lists in the air; bottom-of-pipe writes).
    Most,
    /// `land`: landed flights' lists reset and kept.
    Land,
    /// `queue::release_held`, outside the submissions it makes.
    Release,
    /// The title's present, outside the above.
    Present,
    /// The title's queue `Signal`.
    Signal,
    /// The title's queue `Wait`.
    Wait,
    /// The frame event wait (`frame::wait`, sleeping to the tick).
    FrameWait,
}

/// A wait or host call inside a place ([`within`]).
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Waiting for flights to land, or for the card.
    Landings,
    /// Waiting for the submission lock outside a submission.
    Lock,
    /// A host call of the layer's own: list resets and closes,
    /// `ExecuteCommandLists`, `UpdateTileMappings`, signals.
    Host,
}

thread_local! {
    /// The zone of the stage this thread is in.
    static STAGE: RefCell<Option<Zone>> = const { RefCell::new(None) };
}

fn of(place: Place) -> Zone {
    use victyx_tracy::location as at;
    if !victyx_tracy::connected() {
        return Zone::off();
    }
    Zone::at(match place {
        Place::Lock => at!("submit: the submission lock"),
        Place::Plan => at!("submit: plan_card_order"),
        Place::Blocked => at!("submit: late_blocked"),
        Place::Sweep => at!("submit: sweep"),
        Place::Begin => at!("submit: make_waiting"),
        Place::AskOnce => at!("submit: the write-watch asking"),
        Place::Steps => at!("submit: steps (copies, refreshes, fills)"),
        Place::Preludes => at!("submit: preludes"),
        Place::Flush => at!("submit: flushes"),
        Place::Snapshots => at!("submit: snapshots"),
        Place::PiecesSend => at!("submit: pieces_send"),
        Place::TextureSend => at!("submit: texture_send"),
        Place::SmallSend => at!("submit: small_send"),
        Place::CardBefore => at!("submit: card_before"),
        Place::Execute => at!("submit: execute and signal"),
        Place::After => at!("submit: after the send"),
        Place::Sync => at!("submit: waited-for submission"),
        Place::Queue => at!("the title's ExecuteCommandLists"),
        Place::Join => at!("execute_late: join the line"),
        Place::Most => at!("execute_late: the wait under 256 lists"),
        Place::Land => at!("land: lists reset"),
        Place::Release => at!("release_held"),
        Place::Present => at!("the title's present"),
        Place::Signal => at!("the title's queue Signal"),
        Place::Wait => at!("the title's queue Wait"),
        Place::FrameWait => at!("frame event wait"),
    })
}

/// A place's zone and the stage it interrupts, until the guard goes.
#[must_use]
pub(crate) struct Opened {
    zone: Option<Zone>,
    outer: Option<Zone>,
}

/// In `place` until the guard goes.
pub(crate) fn enter(place: Place) -> Opened {
    if times_on() {
        clock::push(place);
    }
    if !victyx_tracy::ON {
        return Opened { zone: None, outer: None };
    }
    let zone = of(place);
    let outer = STAGE.with(|s| s.take());
    Opened { zone: Some(zone), outer }
}

/// `Host::submit` until the guard goes: its first stage is the lock.
pub(crate) fn submission() -> Opened {
    if times_on() {
        clock::push(Place::Lock);
    }
    if !victyx_tracy::ON {
        return Opened { zone: None, outer: None };
    }
    let zone = victyx_tracy::zone!("submission");
    let outer = STAGE.with(|s| s.replace(Some(of(Place::Lock))));
    Opened { zone: Some(zone), outer }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if times_on() {
            clock::pop();
        }
        if !victyx_tracy::ON {
            return;
        }
        // Its last stage, then itself, then the stage it interrupted
        // goes on: zones end in the order they began.
        drop(STAGE.with(|s| s.take()));
        drop(self.zone.take());
        let outer = self.outer.take();
        STAGE.with(|s| *s.borrow_mut() = outer);
    }
}

/// The next stage of a submission (or the next part of a place).
pub(crate) fn to(place: Place) {
    if times_on() {
        clock::to(place);
    }
    if !victyx_tracy::ON {
        return;
    }
    drop(STAGE.with(|s| s.take()));
    let next = of(place);
    STAGE.with(|s| *s.borrow_mut() = Some(next));
}

/// A wait or host call, a zone until it goes.
pub(crate) fn within(kind: Kind) -> Zone {
    use victyx_tracy::location as at;
    if !victyx_tracy::connected() {
        return Zone::off();
    }
    Zone::at(match kind {
        Kind::Landings => at!("wait: landings or the card"),
        Kind::Lock => at!("wait: the submission lock"),
        Kind::Host => at!("host call"),
    })
}

/// `f`, a host call of the layer's own ([`Kind::Host`]).
pub(crate) fn host<R>(f: impl FnOnce() -> R) -> R {
    let _host = within(Kind::Host);
    f()
}

/// `VICTYX_SUBMIT_TIMES=1`: the places and stages summed by the clock ([`clock`]).
fn times_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTYX_SUBMIT_TIMES").is_ok_and(|v| v.trim() == "1"))
}

/// VIctyx: the places' and stages' own times by the clock, for `VICTYX_SUBMIT_TIMES`.
mod clock {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Instant;

    use super::Place;

    const N: usize = Place::FrameWait as usize + 1;
    const NAMES: [&str; N] = [
        "submit: lock", "submit: plan", "submit: late_blocked", "submit: sweep", "submit: make_waiting",
        "submit: write-watch asking", "submit: steps", "submit: preludes", "submit: flushes", "submit: snapshots",
        "submit: pieces_send", "submit: texture_send", "submit: small_send", "submit: card_before",
        "submit: execute and signal", "submit: after the send", "submit: waited-for submission",
        "title ExecuteCommandLists (outside)", "execute_late: join", "execute_late: wait under 256 lists",
        "land: lists reset", "release_held", "title present (outside)", "title queue Signal", "title queue Wait",
        "frame event wait",
    ];
    static NANOS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
    static ENTRIES: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
    static PRESENTS: AtomicU64 = AtomicU64::new(0);

    thread_local! {
        /// The places this thread is in, innermost last, and since when each runs.
        static STACK: RefCell<Vec<(Place, Instant)>> = const { RefCell::new(Vec::new()) };
    }

    fn charge(place: Place, since: Instant, now: Instant) {
        NANOS[place as usize].fetch_add(now.duration_since(since).as_nanos() as u64, Ordering::Relaxed);
    }

    pub(super) fn push(place: Place) {
        let now = Instant::now();
        STACK.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(top) = s.last_mut() {
                charge(top.0, top.1, now);
                top.1 = now;
            }
            s.push((place, now));
        });
        ENTRIES[place as usize].fetch_add(1, Ordering::Relaxed);
        if matches!(place, Place::Present) {
            let presents = PRESENTS.fetch_add(1, Ordering::Relaxed) + 1;
            if presents % 600 == 0 {
                report(600);
            }
        }
    }

    pub(super) fn to(place: Place) {
        let now = Instant::now();
        STACK.with(|s| {
            if let Some(top) = s.borrow_mut().last_mut() {
                charge(top.0, top.1, now);
                *top = (place, now);
            }
        });
        ENTRIES[place as usize].fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn pop() {
        let now = Instant::now();
        STACK.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(top) = s.pop() {
                charge(top.0, top.1, now);
            }
            if let Some(outer) = s.last_mut() {
                outer.1 = now;
            }
        });
    }

    fn report(frames: u64) {
        let mut rows: Vec<(f64, f64, &str)> = (0..N)
            .map(|i| {
                let ms = NANOS[i].swap(0, Ordering::Relaxed) as f64 / 1e6 / frames as f64;
                let n = ENTRIES[i].swap(0, Ordering::Relaxed) as f64 / frames as f64;
                (ms, n, NAMES[i])
            })
            .filter(|r| r.1 > 0.0)
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        let text: Vec<String> = rows.iter().map(|(ms, n, name)| format!("{name} {ms:.3} ({n:.1})")).collect();
        tracing::info!(
            "submit times (VICTYX_SUBMIT_TIMES), ms a frame over {frames} presents, each its own time on the threads that ran it (entries a frame): {}",
            text.join("; ")
        );
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn every_place_has_a_name() {
            assert_eq!(super::NAMES.len(), super::N);
            assert_eq!(super::Place::Lock as usize, 0);
        }
    }
}
