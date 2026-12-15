//! `VICTYX_STRICT=1`: one switch for the runs a benchmark tracker reads, in which the
//! engine does the whole of the work and shortcuts nothing it can do without.
//!
//! It is not read where the work is done. [`apply`] runs once at the start of a run and sets the
//! variables of [`IMPLIES`] that nobody set, so each reader keeps reading its own variable the
//! one way (`crate::switch`), a variable set by hand wins over the umbrella (`VICTYX_STRICT=1`
//! with `VICTYX_PRESENT_WAIT=0` waits for no present), and the shader and pipeline caches, which
//! key on the variables of the translation (`victyx_shader::SWITCHES`, `VICTYX_LOOP_GUARD`
//! among them), key on what a strict run really runs with.
//!
//! `VICTYX_DROP_UNBUILT_RT=0` too: a dispatch over a ray-tracing top level not built yet is
//! traced over the empty one, also on AMD cards, where that has lost the device before (it did
//! not happen once in a strict cold start of the opening); set it to `1` by hand to keep the guard.

use std::ffi::OsString;

/// The umbrella switch.
pub const NAME: &str = "VICTYX_STRICT";

/// What the umbrella sets, with the value, unless the variable is set already:
/// - `VICTYX_PIPELINE_WAIT_ALL`: a draw or dispatch waits for its pipeline, however long it takes
///   (nothing skipped for one not made).
/// - `VICTYX_PRESENT_WAIT`: a present waits for the waits of what its queue holds, and does
///   not run it past them before they are met (up to a limit, then counted).
/// - `VICTYX_FIRST_ENTRY_WALK_HOLD`: no hold of the ray-traced passes at a first world entry.
/// - `VICTYX_DROP_UNBUILT_RT`: no dispatch over a top level not built yet is left out.
/// - `VICTYX_LOOP_GUARD`: loops are translated with no iteration limit (and no code that
///   leaves them at it).
pub const IMPLIES: &[(&str, &str)] = &[
    ("VICTYX_PIPELINE_WAIT_ALL", "1"),
    ("VICTYX_PRESENT_WAIT", "1"),
    ("VICTYX_FIRST_ENTRY_WALK_HOLD", "0"),
    ("VICTYX_DROP_UNBUILT_RT", "0"),
    ("VICTYX_LOOP_GUARD", "0"),
];

/// The variables of [`IMPLIES`] `read` finds unset or empty, with their values.
pub fn implied(read: impl Fn(&str) -> Option<OsString>) -> Vec<(&'static str, &'static str)> {
    IMPLIES
        .iter()
        .copied()
        .filter(|(name, _)| read(name).is_none_or(|v| v.to_str().is_some_and(|s| s.trim().is_empty())))
        .collect()
}

/// Whether `VICTYX_STRICT` is on (read once).
pub fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::switch::on(NAME))
}

/// With `VICTYX_STRICT` on, puts [`IMPLIES`] in the environment (what was set is kept) and
/// says so in the log; whether it is on. Call at the start of a run, before any thread of ours
/// reads the environment and before a reader caches its answer.
pub fn apply() -> bool {
    if !on() {
        return false;
    }
    let set = implied(|name| std::env::var_os(name));
    for &(name, value) in &set {
        // SAFETY: at the start of a run, before any thread of ours reads the environment.
        unsafe { std::env::set_var(name, value) };
    }
    let kept: Vec<&str> = IMPLIES.iter().map(|&(n, _)| n).filter(|n| !set.iter().any(|&(s, _)| s == *n)).collect();
    tracing::info!(
        set = ?set.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>(),
        kept = ?kept,
        "strict: VICTYX_STRICT is on: the engine waits for pipelines and for presents' waits, holds no first-entry walk, leaves out no ray tracing over a top level not built yet, and translates loops with no iteration limit; the frame-rate line's strict counters say what was still left out"
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_variables_are_all_implied() {
        let all = implied(|_| None);
        assert_eq!(all.len(), IMPLIES.len());
        assert!(all.contains(&("VICTYX_LOOP_GUARD", "0")));
        assert!(all.contains(&("VICTYX_FIRST_ENTRY_WALK_HOLD", "0")));
    }

    #[test]
    fn a_variable_set_by_hand_is_kept_and_an_empty_one_is_not() {
        let found = implied(|name| match name {
            "VICTYX_PRESENT_WAIT" => Some(OsString::from("0")),
            "VICTYX_LOOP_GUARD" => Some(OsString::from(" ")),
            _ => None,
        });
        assert!(!found.iter().any(|&(n, _)| n == "VICTYX_PRESENT_WAIT"));
        assert!(found.iter().any(|&(n, _)| n == "VICTYX_LOOP_GUARD"));
        assert_eq!(found.len(), IMPLIES.len() - 1);
    }

    #[test]
    fn the_umbrella_is_not_one_of_its_own_variables() {
        assert!(IMPLIES.iter().all(|&(n, _)| n != NAME));
    }
}
