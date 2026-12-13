//! VIctyx: watched ranges of title memory in order, to find those that a list of changed ranges
//! meets without looking at every one.
//!
//! The pass over the buffer views shaders pick by index (`crate::draw`, `heap_buffers`) keeps, for
//! every range of title memory whose host copies decide what a slot's view reads, the slots that
//! read it. Each frame it is told the ranges whose copies changed and must look again at the slots
//! of every watched range one of them meets. Asking each watched range in turn whether a change
//! meets it was the pass's largest single cost: some thousands of ranges every frame, on a
//! recording thread the frame waits for, a seventh of the frame's time in a sampled lap.
//!
//! Here the ranges are kept in order of their starts. A range no longer than [`LONG`] that meets
//! a change `[from, to)` starts before `to` and after `from - LONG`: those are found by one walk
//! of the order between the two. The few longer ones are kept apart and asked each in turn.

use std::collections::BTreeSet;

/// Ranges longer than this are kept apart ([`Watches::long`]).
const LONG: u64 = 1 << 20;

/// Ranges `[start, end)` of title memory, each once.
#[derive(Default)]
pub(crate) struct Watches {
    /// Those no longer than [`LONG`], in order of their starts.
    short: BTreeSet<(u64, u64)>,
    long: Vec<(u64, u64)>,
}

impl Watches {
    fn is_long((start, end): (u64, u64)) -> bool {
        end.saturating_sub(start) > LONG
    }

    /// `range` is watched from now on.
    pub(crate) fn insert(&mut self, range: (u64, u64)) {
        if Self::is_long(range) {
            if !self.long.contains(&range) {
                self.long.push(range);
            }
        } else {
            self.short.insert(range);
        }
    }

    /// `range` is watched no longer.
    pub(crate) fn remove(&mut self, range: (u64, u64)) {
        if Self::is_long(range) {
            if let Some(at) = self.long.iter().position(|r| *r == range) {
                self.long.swap_remove(at);
            }
        } else {
            self.short.remove(&range);
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.short.len() + self.long.len()
    }

    /// `found` for every watched range that one of `changes` meets (ranges `[start, end)` apart
    /// from one another and in order, as `crate::draw`'s `joined` gives them). A range is given
    /// once for each change that meets it.
    pub(crate) fn met(&self, changes: &[(u64, u64)], mut found: impl FnMut((u64, u64))) {
        for &(from, to) in changes {
            if from >= to {
                continue;
            }
            for &range in self.short.range((from.saturating_sub(LONG), 0)..(to, 0)) {
                if range.1 > from {
                    found(range);
                }
            }
        }
        for &range in &self.long {
            // The first change that ends past the range's start: the changes are apart, so in
            // order by their ends too.
            let k = changes.partition_point(|c| c.1 <= range.0);
            if changes.get(k).is_some_and(|c| c.0 < range.1) {
                found(range);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small generator of the same numbers every run.
    struct Dice(u64);

    impl Dice {
        fn next(&mut self, below: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % below.max(1)
        }
    }

    fn meets(changes: &[(u64, u64)], (start, end): (u64, u64)) -> bool {
        changes.iter().any(|c| c.1 > start && c.0 < end)
    }

    #[test]
    fn finds_what_asking_each_range_finds() {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        for round in 0..40 {
            let mut watches = Watches::default();
            let mut all = Vec::new();
            for _ in 0..300 {
                let start = dice.next(64 << 20);
                // Most short, some longer than LONG, some empty.
                let len = match dice.next(10) {
                    0 => LONG + 1 + dice.next(8 << 20),
                    1 => 0,
                    2 => LONG,
                    _ => 1 + dice.next(1 << 16),
                };
                watches.insert((start, start + len));
                all.push((start, start + len));
            }
            all.sort_unstable();
            all.dedup();
            assert_eq!(watches.len(), all.len());
            // Changes apart and in order.
            let mut changes = Vec::new();
            let mut at = dice.next(1 << 20);
            for _ in 0..(1 + round % 12) {
                let len = 1 + dice.next(1 << (10 + round % 12));
                changes.push((at, at + len));
                at += len + 1 + dice.next(8 << 20);
            }
            let mut found = Vec::new();
            watches.met(&changes, |r| found.push(r));
            found.sort_unstable();
            found.dedup();
            let wanted: Vec<_> = all.iter().copied().filter(|&r| meets(&changes, r)).collect();
            assert_eq!(found, wanted, "round {round}");
        }
    }

    #[test]
    fn a_removed_range_is_not_found_and_edges_do_not_meet() {
        let mut watches = Watches::default();
        watches.insert((100, 200));
        watches.insert((100, 200));
        watches.insert((0, 4 << 20));
        assert_eq!(watches.len(), 2);
        let found = |w: &Watches, changes: &[(u64, u64)]| {
            let mut found = Vec::new();
            w.met(changes, |r| found.push(r));
            found
        };
        // A change that ends where a range starts, or starts where it ends, does not meet it.
        assert_eq!(found(&watches, &[(50, 100)]), [(0, 4 << 20)]);
        assert_eq!(found(&watches, &[(200, 300)]), [(0, 4 << 20)]);
        assert_eq!(found(&watches, &[(199, 300)]), [(100, 200), (0, 4 << 20)]);
        assert!(found(&watches, &[(4 << 20, 5 << 20)]).is_empty());
        watches.remove((100, 200));
        watches.remove((0, 4 << 20));
        assert!(found(&watches, &[(0, 1 << 30)]).is_empty());
        assert_eq!(watches.len(), 0);
    }
}
