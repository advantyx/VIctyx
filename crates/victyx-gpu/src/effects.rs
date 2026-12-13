//! VIctyx effect switches: whole effects of the title left out by the names
//! of their programs, for cards that cannot afford them.
//!
//! Every program the title ships carries its own name (`<name>_Wrapped` in
//! the container). A pipeline is put in the groups its programs' names
//! belong to once, when it is made ([`groups_of`]); a draw or dispatch of a
//! pipeline in a group that is off is left out ([`off`]: one load and a
//! mask). Groups are switched with `VICTYX_EFFECTS_OFF=<group>,<group>` at the
//! start, and [`set_off`] changes them live.
//!
//! The groups match distinctive name families only, never generic names a
//! pass shares with others (copies, mip builders, composites): leaving out
//! an effect must not leave out what another effect needs. Which effects can
//! go at all, and what each costs on a small card, was charted by Old Wolf
//! (bymsec/victory-rx580, its `rx580/skip` lists by shader hash, after
//! Dathinel/victory-4gb and vix0e0e/VIctory-LITE); the groups here are
//! VIctyx's own, by name, so they survive a title update that changes the
//! hashes. Their cost on this tree is measured with `VICTYX_CARD_TIMES_ALL`.
//!
//! Never in a group: the screen probes' temporal resolve
//! (`CS_ScreenProbes_TemporalResolve*`): the ambient light hangs on it, and
//! the picture goes black in daylight without it (Old Wolf's notes).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// A group: its name in the switch, what it is in the player's words, and
/// the name prefixes of its programs (without the stage's `CS_`/`PS_`...).
pub(crate) struct Group {
    pub(crate) key: &'static str,
    pub(crate) what: &'static str,
    prefixes: &'static [&'static str],
}

/// The groups, in bit order (at most 32).
pub(crate) const GROUPS: &[Group] = &[
    Group {
        key: "fogvol",
        what: "volumetric fog and light shafts near the ground",
        prefixes: &[
            "AccumulateLocalLightInscatteringVolume",
            "ApplyDiffusionInScattering",
            "IndirectApplyDiffusionInScattering",
            "ClearFogVolumeGridTexture",
            "ClearScatteringTransmittanceVolumes",
            "FogVolumeMixer",
            "GatherDiffusion",
            "GenerateDiffusionHierarchy",
            "GenerateDiffusionMask",
            "GenerateLightImportanceSampleVolume",
            "IntegrateDiffusion",
        ],
    },
    Group {
        key: "cloudshadow",
        what: "cloud shadows on the ground (clouds still drawn)",
        prefixes: &["DensityShadowMap", "DensityShadowBlur", "DensityShadowUpscale"],
    },
    Group {
        key: "ao",
        what: "ambient occlusion: soft dark in corners and under things",
        prefixes: &["AmbientMap", "ScreenSpaceBentCones"],
    },
    Group {
        key: "farshadow",
        what: "ray-traced shadows far away",
        prefixes: &["RTDistantShadow", "RTDistantLODLightShadow", "LODLightShadowUpsample"],
    },
    Group {
        key: "skin",
        what: "light through skin (subsurface scattering)",
        prefixes: &["SSSCopyHistory", "SSSDilate", "SSSPrefilter", "SSSResolve", "SSSTileClassification", "SSSHistoryClear"],
    },
    Group {
        key: "dof",
        what: "depth-of-field blur",
        prefixes: &["DOF2", "MainBlur", "SimpleMainBlur", "CellGridBinning", "ComputeCellGridBinningIndirectArgs"],
    },
];

/// The groups that are off, one bit each.
static OFF: AtomicU32 = AtomicU32::new(0);

/// Reads `VICTYX_EFFECTS_OFF` once (names from [`GROUPS`], comma-separated).
fn init() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let value = std::env::var("VICTYX_EFFECTS_OFF").unwrap_or_default();
        let (mask, unknown) = parse(&value);
        for name in unknown {
            tracing::warn!(name, "VICTYX_EFFECTS_OFF: no such effect group, ignored");
        }
        if mask != 0 {
            let names: Vec<String> =
                GROUPS.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, g)| format!("{} ({})", g.key, g.what)).collect();
            tracing::info!(groups = %names.join("; "), "effects: left out (VICTYX_EFFECTS_OFF)");
        }
        OFF.store(mask, Ordering::Relaxed);
    });
}

/// The mask of `value`'s groups, and the names that are none.
fn parse(value: &str) -> (u32, Vec<&str>) {
    let mut mask = 0;
    let mut unknown = Vec::new();
    for name in value.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        match GROUPS.iter().position(|g| g.key.eq_ignore_ascii_case(name)) {
            Some(i) => mask |= 1 << i,
            None => unknown.push(name),
        }
    }
    (mask, unknown)
}

/// Switches groups live (a menu): `mask`'s bits off, the rest on.
#[allow(dead_code)]
pub(crate) fn set_off(mask: u32) {
    init();
    OFF.store(mask, Ordering::Relaxed);
}

/// Whether a pipeline of `groups` ([`groups_of`]) is left out now.
#[inline]
pub(crate) fn off(groups: u32) -> bool {
    groups != 0 && OFF.load(Ordering::Relaxed) & groups != 0
}

/// The title's name of a program, from its container (`<name>_Wrapped`).
pub(crate) fn title_name(container: &[u8]) -> Option<&str> {
    const END: &[u8] = b"_Wrapped";
    let end = container.windows(END.len()).position(|w| w == END)?;
    let start = container[..end].iter().rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_')).map_or(0, |i| i + 1);
    std::str::from_utf8(&container[start..end]).ok().filter(|n| n.len() >= 4)
}

/// The groups a program named `name` belongs to.
fn groups_of_name(name: &str) -> u32 {
    // Without the stage (`CS_`, `PS_`, `MS_`...) and the hash at the end.
    let bare = name.split_once('_').map_or(name, |(_, rest)| rest);
    if bare.starts_with("ScreenProbes_TemporalResolve") {
        return 0;
    }
    let mut mask = 0;
    for (i, g) in GROUPS.iter().enumerate() {
        if g.prefixes.iter().any(|p| bare.starts_with(p)) {
            mask |= 1 << i;
        }
    }
    mask
}

/// The groups of a pipeline of these programs' containers: those of any of
/// its programs. Read once when the pipeline is made.
pub(crate) fn groups_of<'a>(containers: impl IntoIterator<Item = &'a [u8]>) -> u32 {
    init();
    containers.into_iter().filter_map(title_name).map(groups_of_name).fold(0, |a, b| a | b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bit(key: &str) -> u32 {
        1 << GROUPS.iter().position(|g| g.key == key).unwrap()
    }

    #[test]
    fn programs_fall_in_their_groups_by_name() {
        assert_eq!(groups_of_name("CS_IntegrateDiffusion_12ab34cd"), bit("fogvol"));
        assert_eq!(groups_of_name("CS_DensityShadowMapTimeSlice4x4_00000000"), bit("cloudshadow"));
        assert_eq!(groups_of_name("CS_AmbientMapSkyBlur_V_9f9f9f9f"), bit("ao"));
        assert_eq!(groups_of_name("CS_RTDistantShadowTrace32_Tiled_1"), bit("farshadow"));
        assert_eq!(groups_of_name("CS_SSSResolve_MaterialClassification_2"), bit("skin"));
        // Generic names and the screen probes' resolve are in none.
        assert_eq!(groups_of_name("CS_Copy_12345678"), 0);
        assert_eq!(groups_of_name("CS_Composite_12345678"), 0);
        assert_eq!(groups_of_name("CS_GeneratePowerOfTwoMips_1"), 0);
        assert_eq!(groups_of_name("CS_ScreenProbes_TemporalResolve_ReflectiveCaustics_a911b49c"), 0);
        // The cloud fields themselves are drawn: only their shadow goes.
        assert_eq!(groups_of_name("CS_CloudDensityField_1"), 0);
    }

    #[test]
    fn the_switch_names_groups_and_reports_the_rest() {
        assert_eq!(parse("fogvol, AO"), (bit("fogvol") | bit("ao"), vec![]));
        assert_eq!(parse("fog,,dof"), (bit("dof"), vec!["fog"]));
        assert_eq!(parse(""), (0, vec![]));
    }

    #[test]
    fn a_name_is_read_from_the_container() {
        let mut c = b"\x00\x01DXBC....CS_AmbientMapSky32_0a0b0c0d_Wrapped\x00rest".to_vec();
        assert_eq!(title_name(&c), Some("CS_AmbientMapSky32_0a0b0c0d"));
        c.truncate(4);
        assert_eq!(title_name(&c), None);
    }

    #[test]
    fn a_group_that_is_off_leaves_its_pipelines_out() {
        assert!(!off(0));
        OFF.store(bit("ao"), Ordering::Relaxed);
        assert!(off(bit("ao") | bit("dof")));
        assert!(!off(bit("dof")));
        OFF.store(0, Ordering::Relaxed);
    }
}
