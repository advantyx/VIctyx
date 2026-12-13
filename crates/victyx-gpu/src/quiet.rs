//! VIctyx: the title's quiet lists folded into the lists around them (`VICTYX_QUIET_FOLD`).
//!
//! About half the lists the title sends a frame hold no draw, dispatch or copy: only
//! barriers (its buffer barriers, its texture barrier groups). Each still costs the card a
//! list boundary (microseconds in which it starts no work), whatever it holds. With the fold on, a title list keeps its barriers aside
//! ([`OnList::hold`]) until its first other command, which records them first
//! (`crate::list::host_list` calls [`OnList::end`]); a list that closes with nothing but
//! held barriers is quiet ([`OnList::close_quiet`]) and is not sent.
//!
//! Most quiet lists stand alone between two lists with work. So a title list that drew or
//! dispatched stays open past the title's `Close` ([`OnList::leave_open`]) and the submitting
//! thread closes it (`HostList::finish_close`): the barriers of quiet lists right behind it
//! are recorded at its end. Where none is open before them (a submission's start, behind a
//! list of the layer's, behind a scope cut), a run of quiet lists has its barriers recorded,
//! in order, into one small glue list put where the run's first list stood (`crate::host`,
//! [`Glue`]). The texture-layout bookkeeping and the scope cuts are kept for a quiet list as
//! if it had run. A list left open keeps its command allocator from the thread's next list,
//! which takes another (`crate::allocators`).
//!
//! Off by default until measured on other cards, and off with `VICTYX_CARD_TIMES`, whose per-list zones
//! follow the lists sent.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Direct3D12::{ID3D12GraphicsCommandList, ID3D12GraphicsCommandList7};

use crate::barriers::{Global, Texture};

/// Whether quiet title lists are folded (`VICTYX_QUIET_FOLD=1`; not with `VICTYX_CARD_TIMES`).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = victyx_core::switch::on("VICTYX_QUIET_FOLD");
        if on && crate::cardzones::on() {
            tracing::info!("VICTYX_QUIET_FOLD: off under VICTYX_CARD_TIMES (its zones follow the lists sent)");
            return false;
        }
        if on {
            tracing::info!("lists: the title's lists of barriers alone are folded into the lists around them (VICTYX_QUIET_FOLD)");
        }
        on
    })
}

/// A barrier call held aside, as it would have been recorded.
#[derive(Clone)]
pub(crate) enum Held {
    /// A legacy `ResourceBarrier` call (`crate::list` barriers, the host's layout).
    Legacy(Vec<crate::list::Barrier>),
    /// One enhanced `Barrier` call of global and texture barriers (`crate::barriers`).
    Groups(Vec<Global>, Vec<Texture>),
}

/// What a host list holds aside, and whether it has recorded anything else since it was
/// opened.
#[derive(Default)]
pub(crate) struct OnList {
    held: Mutex<Vec<Held>>,
    /// Something other than a held barrier was (or may have been) recorded: holding ends.
    touched: AtomicBool,
    /// The list closed with only held barriers: not sent, its barriers go to a glue list.
    quiet: AtomicBool,
    /// The title closed the list and the host list is still open ([`OnList::leave_open`]). Cleared
    /// only where it is closed: a reset does not.
    open: AtomicBool,
    /// Barriers of other lists were recorded at its end: run again with no reset, it would
    /// record them again.
    took: AtomicBool,
}

impl OnList {
    /// The title's close leaves the host list open, for its submission to close.
    pub(crate) fn leave_open(&self) {
        self.open.store(true, Ordering::Release);
    }

    /// Whether the list waits for its close.
    pub(crate) fn left_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }

    /// Takes the close that waits, if one does: the caller closes the host list.
    pub(crate) fn take_open(&self) -> bool {
        self.open.load(Ordering::Acquire) && self.open.swap(false, Ordering::AcqRel)
    }

    /// Records `held`, the barriers of a quiet list right behind this one, at its end.
    pub(crate) fn append(&self, list: &ID3D12GraphicsCommandList, list7: &ID3D12GraphicsCommandList7, held: &[Held]) {
        debug_assert!(self.left_open());
        self.took.store(true, Ordering::Relaxed);
        record(list, list7, held);
    }

    /// Whether the list ends with other lists' barriers.
    pub(crate) fn took(&self) -> bool {
        self.took.load(Ordering::Relaxed)
    }

    /// Whether a barrier call now is held aside: the fold is on, the list is the title's,
    /// and nothing else was recorded on it yet.
    pub(crate) fn holding(&self, title: bool) -> bool {
        title && on() && !self.touched.load(Ordering::Relaxed)
    }

    /// Holds barrier call `held` aside ([`OnList::holding`] was true).
    pub(crate) fn hold(&self, held: Held) {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).push(held);
    }

    /// Something other than a barrier is about to be recorded on the list: the barriers
    /// held so far are recorded first, and nothing more is held until the list is reset.
    pub(crate) fn end(&self, list: &ID3D12GraphicsCommandList, list7: &ID3D12GraphicsCommandList7) {
        if self.touched.load(Ordering::Relaxed) || self.touched.swap(true, Ordering::Relaxed) {
            return;
        }
        let held = std::mem::take(&mut *self.held.lock().unwrap_or_else(|e| e.into_inner()));
        if !held.is_empty() {
            record(list, list7, &held);
        }
    }

    /// At the list's close: quiet if `may` (nothing else waits to be recorded at the close:
    /// no fills, queries or PIX events) and it holds barriers and nothing else was recorded.
    /// Otherwise the held barriers are recorded now ([`OnList::end`]).
    pub(crate) fn close_quiet(&self, may: bool, list: &ID3D12GraphicsCommandList, list7: &ID3D12GraphicsCommandList7) -> bool {
        let quiet = may
            && !self.touched.load(Ordering::Relaxed)
            && !self.held.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
        if quiet {
            self.touched.store(true, Ordering::Relaxed);
            self.quiet.store(true, Ordering::Relaxed);
        } else {
            self.end(list, list7);
        }
        quiet
    }

    /// The barriers of a quiet list, for its glue list (kept: a list submitted again with
    /// no reset is folded again).
    pub(crate) fn quiet_barriers(&self) -> Option<Vec<Held>> {
        self.quiet
            .load(Ordering::Relaxed)
            .then(|| self.held.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    /// The list is opened afresh: nothing held, nothing recorded.
    pub(crate) fn reset(&self) {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.touched.store(false, Ordering::Relaxed);
        self.quiet.store(false, Ordering::Relaxed);
        self.took.store(false, Ordering::Relaxed);
    }
}

/// Records `held` in order on an open list.
pub(crate) fn record(list: &ID3D12GraphicsCommandList, list7: &ID3D12GraphicsCommandList7, held: &[Held]) {
    for h in held {
        match h {
            Held::Legacy(barriers) => crate::list::record_legacy(list, barriers),
            Held::Groups(globals, textures) => crate::barriers::record_groups(list7, globals, textures),
        }
    }
}

/// A submission's glue lists under construction: the run of quiet lists being gathered,
/// where its list goes in the submission's lists, and the allocator kind of its lists.
#[derive(Default)]
pub(crate) struct Glue {
    run: Option<Run>,
    /// Glue lists made and quiet lists folded in this submission (for the counts).
    pub(crate) made: u32,
    pub(crate) folded: u32,
    /// Quiet lists whose barriers went to the end of the list before them.
    pub(crate) joined: u32,
}

pub(crate) struct Run {
    pub(crate) slot: usize,
    pub(crate) kind: usize,
    pub(crate) held: Vec<Held>,
}

impl Glue {
    /// Quiet list of allocator kind `kind` holding `held` comes next; `at` is where the next
    /// list would go. Returns a run the caller must record first (one of another kind), and
    /// whether a slot must be reserved at `at` for a new run.
    pub(crate) fn add(&mut self, kind: usize, at: usize, held: Vec<Held>) -> (Option<Run>, bool) {
        self.folded += 1;
        match &mut self.run {
            Some(run) if run.kind == kind => {
                run.held.extend(held);
                (None, false)
            }
            _ => {
                let done = self.run.replace(Run { slot: at, kind, held });
                self.made += 1;
                (done, true)
            }
        }
    }

    /// The run under way ends (a list with work, a cut, the submission's end): the caller
    /// records it into its slot.
    pub(crate) fn finish(&mut self) -> Option<Run> {
        self.run.take()
    }
}

/// Counts since the last line: glue lists made, quiet lists folded into them, quiet lists
/// joined to the list before them.
static COUNTS: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// A submission's counts ([`Glue`]).
pub(crate) fn counted(made: u32, folded: u32, joined: u32) {
    COUNTS[2].fetch_add(u64::from(joined), Ordering::Relaxed);
    COUNTS[0].fetch_add(u64::from(made), Ordering::Relaxed);
    COUNTS[1].fetch_add(u64::from(folded), Ordering::Relaxed);
}

/// The once-a-second line, per frame over `frames`.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let [made, folded, joined] = [0, 1, 2].map(|i| COUNTS[i].swap(0, Ordering::Relaxed) as f64 / frames);
    tracing::info!(
        "lists folded (VICTYX_QUIET_FOLD), per frame: {folded:.1} title lists of barriers alone sent as {made:.1} glue lists, \
         {joined:.1} more at the end of the list before them ({:.1} list boundaries fewer)",
        folded - made + joined
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_of_one_kind_shares_one_glue_list_and_another_kind_starts_a_new_one() {
        let mut glue = Glue::default();
        let (done, slot) = glue.add(0, 3, vec![Held::Groups(Vec::new(), Vec::new())]);
        assert!(done.is_none() && slot);
        let (done, slot) = glue.add(0, 3, vec![Held::Groups(Vec::new(), Vec::new())]);
        assert!(done.is_none() && !slot);
        let (done, slot) = glue.add(1, 4, vec![Held::Groups(Vec::new(), Vec::new())]);
        let done = done.expect("the kind-0 run ends");
        assert_eq!((done.slot, done.kind, done.held.len()), (3, 0, 2));
        assert!(slot);
        let last = glue.finish().expect("the kind-1 run");
        assert_eq!((last.slot, last.kind, last.held.len()), (4, 1, 1));
        assert!(glue.finish().is_none());
        assert_eq!((glue.made, glue.folded), (2, 3));
    }

    #[test]
    fn holding_ends_at_the_first_other_command_and_a_list_that_did_not_hold_is_not_quiet() {
        let on = OnList::default();
        assert!(on.quiet_barriers().is_none());
        on.touched.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(!on.holding(true));
        on.reset();
        assert!(!on.touched.load(std::sync::atomic::Ordering::Relaxed));
        assert!(on.quiet_barriers().is_none());
    }

    #[test]
    fn a_list_left_open_is_closed_once_and_a_reset_does_not_lose_its_close() {
        let on = OnList::default();
        assert!(!on.left_open() && !on.take_open());
        on.leave_open();
        on.reset();
        assert!(on.left_open());
        assert!(on.take_open());
        assert!(!on.left_open() && !on.take_open());
    }
}
