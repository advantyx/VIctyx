//! Keep the title's dependent culling pipeline chain available before its draws.
//!
//! The title builds a depth pyramid, resets culling counters, and then fills
//! those counters with visibility results consumed by indirect mesh dispatches.
//! If one of those pipelines is skipped or its first draw returns before the
//! host pipeline exists, later draws can consume stale counters from another
//! frame and make trees or objects flicker. Culling-chain pipelines therefore
//! bypass the diagnostic skip lists (`VICTYX_SKIP_PIPELINES` and `VICTYX_LEAVE_OUT`)
//! and wait for creation on first use. A matching skip hash is reported once;
//! the AMD glass-prepass compiler-crash workaround remains authoritative.
//!
//! VICTYX_CULL_FIRST=0 (or off/false/no) disables this guard for diagnostics.

use std::ffi::OsStr;
use std::sync::OnceLock;

/// The program name embedded in a shader container, without its group or
/// wrapper suffix.
pub(crate) fn program_name(container: &[u8]) -> Option<&str> {
    let name = crate::pipeline::entry_name(container)?.strip_suffix("_Wrapped")?;
    (name.len() >= 4).then_some(name)
}

/// Remove an optional eight-digit hash suffix.
fn bare(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((head, tail))
            if tail.len() == 8 && tail.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
        {
            head
        }
        _ => name,
    }
}

/// Whether a program builds the depth pyramid, resets culling counts, or
/// produces the visibility results consumed by indirect mesh dispatches.
pub(crate) fn in_chain(name: &str) -> bool {
    let name = bare(name);
    let has = |part: &str| name.contains(part);
    has("DepthPyramid")
        || has("DownsampleMinDepth")
        || has("HiZ")
        || has("Hiz")
        || has("BatchCull")
        || has("CullMeshlets")
        || has("CulledMeshlet")
        || has("BatchCSCull")
        || has("BatchNoCull")
        || has("CullMaskPass")
        || name == "CS_Visibility"
}

/// Only compute and pixel shaders in the original console container participate.
pub(crate) fn of_container(stage: &str, container: &[u8]) -> bool {
    matches!(stage, "compute" | "pixel") && program_name(container).is_some_and(in_chain)
}

/// Whether a program draws the title's shadows (cascaded, kept, local or tiled), by its name.
pub(crate) fn of_shadows(container: &[u8]) -> bool {
    program_name(container).is_some_and(|name| name.contains("Shadow"))
}

/// `VICTYX_SHADOW_WAIT=0`: a shadow draw whose pipeline is still being made is dropped like any
/// other. Kept cascades are not drawn again soon, so its shadow would be missing for a while and
/// flicker in.
pub(crate) fn shadow_wait() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| victyx_core::switch::on("VICTYX_SHADOW_WAIT"))
}

fn enabled_by_default(value: Option<&OsStr>) -> bool {
    victyx_core::switch::asked_in("VICTYX_CULL_FIRST", value).unwrap_or(true)
}

/// Whether the culling-chain guard is active (on by default).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let value = std::env::var_os("VICTYX_CULL_FIRST");
        let on = enabled_by_default(value.as_deref());
        tracing::info!(
            on,
            "culling: dependent title pipelines cannot be skipped and wait for creation (VICTYX_CULL_FIRST)"
        );
        on
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_program_names_from_wrapped_containers() {
        assert_eq!(
            program_name(b"\0\x01billboard_nobump:CS_RaytracingResolve_a56bfb9c_Wrapped\0"),
            Some("CS_RaytracingResolve_a56bfb9c")
        );
        assert_eq!(program_name(b"not a shader container"), None);
        assert_eq!(program_name(b"abc_Wrapped"), None);
    }

    #[test]
    fn recognizes_only_the_dependent_culling_chain() {
        for name in [
            "g:CS_InitDepthPyramid3x3_0123abcd",
            "CS_DepthPyramid4",
            "PS_DownsampleMinDepth",
            "CS_InitBatchCullDispatchArgs",
            "CS_BatchCullInitArgs",
            "CS_InitTotalCulledMeshlets",
            "CS_ClearCulledMeshletOffsets",
            "CS_AllocBatchCSCullOutput",
            "x:CS_BatchCullMeshlets_Prev_deadbeef",
            "CS_Tree_BatchCull",
            "CS_Visibility",
            "CS_CullMaskPass",
        ] {
            assert!(in_chain(name), "{name}");
        }
        for name in [
            "CS_LodBlend",
            "CS_RaytracingResolve",
            "PS_Visibility2",
            "CS_Tonemap_0123abcd",
        ] {
            assert!(!in_chain(name), "{name}");
        }
    }

    #[test]
    fn shadow_programs_are_known_by_name() {
        assert!(of_shadows(b"a:MS_CascadeShadow_0123abcd_Wrapped"));
        assert!(!of_shadows(b"a:PS_DeferredLighting_0123abcd_Wrapped"));
        assert!(!of_shadows(b"no name in here: Shadow"));
    }

    #[test]
    fn guards_only_compute_and_pixel_containers() {
        let bytes = b"a:CS_Tree_BatchCull_0123abcd_Wrapped";
        assert!(of_container("compute", bytes));
        assert!(of_container("pixel", bytes));
        assert!(!of_container("vertex", bytes));
        assert!(!of_container("mesh", bytes));
    }

    #[test]
    fn guard_is_enabled_unless_explicitly_disabled() {
        for value in [
            None,
            Some(""),
            Some("1"),
            Some("true"),
            Some("yes"),
            Some("on"),
            Some("unknown"),
        ] {
            assert!(enabled_by_default(value.map(OsStr::new)), "{value:?}");
        }
        for value in [
            Some("0"),
            Some("off"),
            Some("false"),
            Some("no"),
            Some(" OFF "),
            Some("\"0\""),
        ] {
            assert!(!enabled_by_default(value.map(OsStr::new)), "{value:?}");
        }
    }
}
