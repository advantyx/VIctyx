//! Refreshes of host copies that pass over title memory nothing was noted
//! written in (`VICTYX_COLD_SKIP=0` turns it off, `VICTYX_COLD_SKIP=alt`
//! alternates every 20 s for an A/B in one run; on by default). After
//! MrEikka/jaxe v2026.12.1x.1 (`shadow/cold_skip.rs`), with the journal's
//! marks read as below.
//!
//! A refresh walks every 64 KiB page of its range and compares the asking
//! the copy last took the page at with the asking that last found it
//! written ([`crate::shadow::Shadow`]'s `copy_stale`). A large copy that
//! many submissions refresh is walked whole each time, mostly to find
//! nothing.
//!
//! The journal keeps, per 2 MiB chunk ([`CHUNK_PAGES`] pages, aligned to
//! the address space), the number of its last write note
//! (`crate::watch`). A copy keeps per chunk that mark plus one, taken when
//! a walk of the copy's whole part of the chunk left every page fresh.
//! While the mark is below it nothing was noted written in the chunk since,
//! and a copy's pages only get fresher otherwise (taken at a later asking),
//! so the chunk has no stale page and is passed over in O(1).
//!
//! The marks are read from the journal after the walk's answer (the
//! writes by page) was taken, and a write may be noted between the two. A
//! mark above the walk's own asking can only be such a write (or one the
//! answer did hold but the walk's asking does not reach), so a chunk with
//! one is not recorded: [`verified_at`].

/// Pages of a chunk: 2 MiB of 64 KiB pages.
pub(crate) const CHUNK_PAGES: usize = 32;

/// `VICTYX_COLD_SKIP`: 0 off, 1 on (default), 2 alternating (`alt`).
pub(crate) fn mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        let val = std::env::var("VICTYX_COLD_SKIP").ok();
        let mode = parse_mode(val.as_deref());
        tracing::info!(
            "refreshes: {} (VICTYX_COLD_SKIP)",
            match mode {
                0 => "every page looked at",
                1 => "2 MiB chunks with no write since their last look passed over",
                _ => "passing over unwritten chunks alternates on and off every 20 s",
            }
        );
        mode
    })
}

fn parse_mode(val: Option<&str>) -> u8 {
    match val.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("0" | "false" | "off" | "no") => 0,
        Some("alt") => 2,
        _ => 1,
    }
}

/// Whether a chunk can be passed over: the refresh holds all of it
/// (`whole`), the copy recorded it as left fresh (`verified`, 0: never),
/// and the journal's `mark` for it (0: never written) is below that record.
pub(crate) fn passes(whole: bool, verified: u64, mark: u64) -> bool {
    whole && verified != 0 && mark < verified
}

/// The record to keep for a chunk a walk at asking `now` left with every
/// page fresh, when the journal's mark for it was `mark`: `None` if the
/// mark is above `now`, a write the walk's answer may not have held.
pub(crate) fn verified_at(mark: u64, now: u64) -> Option<u64> {
    (mark <= now).then_some(mark + 1)
}

/// The journal's mark for `chunk` in `marks` (`(chunk, asking)` in chunk
/// order, taken up to `chunk`: earlier ones are dropped); 0 if none.
pub(crate) fn mark_of(marks: &mut std::iter::Peekable<std::slice::Iter<'_, (usize, u64)>>, chunk: usize) -> u64 {
    while marks.next_if(|m| m.0 < chunk).is_some() {}
    marks.next_if(|m| m.0 == chunk).map_or(0, |m| m.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes() {
        assert_eq!(parse_mode(None), 1);
        assert_eq!(parse_mode(Some("1")), 1);
        assert_eq!(parse_mode(Some("0")), 0);
        assert_eq!(parse_mode(Some(" OFF ")), 0);
        assert_eq!(parse_mode(Some("false")), 0);
        assert_eq!(parse_mode(Some("Alt")), 2);
        assert_eq!(parse_mode(Some("whatever")), 1);
    }

    #[test]
    fn a_chunk_never_walked_is_never_passed_over() {
        assert!(!passes(true, 0, 0));
        assert!(!passes(true, 0, 5));
    }

    #[test]
    fn a_chunk_is_passed_over_until_a_write_is_noted_in_it() {
        // Left fresh with mark 4: recorded 5.
        assert!(passes(true, 5, 4));
        // A write noted at asking 7 in the chunk.
        assert!(!passes(true, 5, 7));
        // Never written: mark 0, recorded 1.
        assert!(passes(true, 1, 0));
    }

    #[test]
    fn a_partial_chunk_is_never_passed_over() {
        assert!(!passes(false, 5, 4));
    }

    #[test]
    fn a_mark_above_the_walks_asking_is_not_recorded() {
        assert_eq!(verified_at(4, 4), Some(5));
        assert_eq!(verified_at(0, 4), Some(1));
        assert_eq!(verified_at(5, 4), None);
    }

    #[test]
    fn marks_are_taken_in_chunk_order() {
        let marks = [(3, 10), (5, 12), (6, 13)];
        let mut it = marks.iter().peekable();
        assert_eq!(mark_of(&mut it, 2), 0);
        assert_eq!(mark_of(&mut it, 3), 10);
        assert_eq!(mark_of(&mut it, 4), 0);
        // A chunk skipped over in the walk's order drops the marks below it.
        assert_eq!(mark_of(&mut it, 6), 13);
        assert_eq!(mark_of(&mut it, 7), 0);
    }
}
