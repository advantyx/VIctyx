//! More of the title's batch contexts (`VICTYX_JOB_CONTEXTS`, 4: how many times the title's own count;
//! 1 leaves it).
//!
//! Every batch of a parallel loop in the title takes one context from a pool made at start, and the
//! last of its jobs gives it back. With the job workers short of processor time the pool can run dry,
//! and the title then stops at an assertion (title+0x8F67E7). The pool's maker asks the title's config
//! how many to make; that one question is answered with more, and no other pool changes.
//!
//! From larp-more-better's `jobpool.rs` (see `docs/credits.md`).

use std::sync::atomic::{AtomicUsize, Ordering};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
/// The pool maker's call of the title's pool size lookup, the lookup, and this pool's name in it.
const ASKED_AT: usize = 0x5AD_A160;
const CALL: [u8; 5] = [0xE8, 0xDB, 0x4D, 0x5F, 0xFF];
const LOOKUP: usize = 0x50C_EF40;
const POOL: u32 = 0x2B86_8553;
/// Bytes of one context, and the most contexts made (about 150 MiB of them).
const CONTEXT_BYTES: u64 = 0x9660;
const MOST: u32 = 4096;
const DEFAULT_TIMES: u32 = 4;

static LOOKUP_AT: AtomicUsize = AtomicUsize::new(0);
static TIMES: AtomicUsize = AtomicUsize::new(1);

/// The factor asked for; anything but 1 to 64 is the default.
fn times(value: Option<&str>) -> u32 {
    value
        .and_then(|v| v.trim().parse().ok())
        .filter(|n| (1..=64).contains(n))
        .unwrap_or(DEFAULT_TIMES)
}

/// `count` contexts made `times` over: at most [`MOST`], never fewer than the title's own.
fn more(count: u32, times: u32) -> u32 {
    count.saturating_mul(times).min(MOST).max(count)
}

/// In place of the pool maker's call of the lookup.
extern "system" fn asked(table: usize, buckets: u32, pool: u32, default: u32) -> u32 {
    // SAFETY: `install` stored the address of the title's lookup, which has this signature, before this can run.
    let lookup: extern "system" fn(usize, u32, u32, u32) -> u32 =
        unsafe { std::mem::transmute(LOOKUP_AT.load(Ordering::Acquire)) };
    let count = lookup(table, buckets, pool, default);
    if pool != POOL {
        return count;
    }
    let made = more(count, TIMES.load(Ordering::Relaxed) as u32);
    tracing::info!(
        title_count = count,
        made,
        mib = u64::from(made) * CONTEXT_BYTES >> 20,
        "job pool: the title's parallel loops have this many batch contexts (VICTYX_JOB_CONTEXTS)"
    );
    made
}

/// Aims the one call at [`asked`]. Called before any thread of the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    let times = times(std::env::var("VICTYX_JOB_CONTEXTS").ok().as_deref());
    if times == 1 || blake3_hex != BUILD {
        return;
    }
    LOOKUP_AT.store(base + LOOKUP, Ordering::Release);
    TIMES.store(times as usize, Ordering::Relaxed);
    // SAFETY: the mapped image of this very build, whose bytes `call_site` compares first; the stand-in has the
    // lookup's signature; no title thread runs yet.
    if let Err(e) = unsafe { victyx_loader::call_site(base + ASKED_AT, &CALL, asked as *const () as usize) } {
        tracing::warn!("job pool: left as the title makes it: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_factor_is_read_or_the_default() {
        assert_eq!(times(None), 4);
        assert_eq!(times(Some(" 8 ")), 8);
        assert_eq!(times(Some("1")), 1);
        for junk in ["", "0", "65", "many", "-2"] {
            assert_eq!(times(Some(junk)), 4, "{junk:?}");
        }
    }

    #[test]
    fn never_fewer_and_never_past_the_most() {
        assert_eq!(more(64, 4), 256);
        assert_eq!(more(2000, 4), MOST);
        assert_eq!(more(5000, 2), 5000);
        assert_eq!(more(u32::MAX, 64), u32::MAX);
        assert!(u64::from(MOST) * CONTEXT_BYTES < u64::from(u32::MAX));
    }

    /// The call's displacement is the lookup it names.
    #[test]
    fn the_call_names_the_lookup() {
        let to = i32::from_le_bytes([CALL[1], CALL[2], CALL[3], CALL[4]]);
        assert_eq!((ASKED_AT as i64 + 5 + i64::from(to)) as usize, LOOKUP);
    }
}
