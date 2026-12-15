//! Which group barriers order the group's memory writes.
//!
//! The console's `s_barrier` waits for the group and nothing more; the program waits for its
//! own stores before it. On the host the barrier itself carries the fence that makes view
//! writes visible to the rest of the group, and on an RDNA card that fence throws away the
//! caches of both compute units of the pair. A barrier needs it only where a view was written
//! on some way to it and memory is read or written on some way from it: a group that meets to
//! hand over shared memory alone, before its first store or after its last access, does not.

use std::collections::HashSet;

use crate::gfx10::Fields;
use crate::ir::{Exit, Inst, Program};
use crate::resource::Site;

/// What an instruction does to memory outside the group's own: (writes, reads or writes).
fn touches(inst: &Inst) -> (bool, bool) {
    let name = inst.name();
    let stores = || name.contains("store") || name.contains("atomic");
    if super::sites::Synthetic::of(&inst.machine).is_some() {
        return (true, true);
    }
    match &inst.fields {
        Fields::Image { .. } | Fields::Buffer { .. } => (stores(), true),
        Fields::Flat { lds, .. } => (!lds && stores(), !lds),
        Fields::Smem { .. } => (stores(), true),
        _ => (false, false),
    }
}

fn is_barrier(inst: &Inst) -> bool {
    matches!(inst.fields, Fields::Sopp { .. }) && inst.name() == "s_barrier"
}

/// The `s_barrier`s of `p` (block, instruction) that a write reaches and an access follows.
/// All of them in a program that is left through an address in a register: where it goes on is
/// not known.
pub(super) fn needed(p: &Program) -> HashSet<Site> {
    let blocks = &p.blocks;
    let barriers = || {
        blocks.iter().enumerate().flat_map(|(b, block)| {
            block.insts.iter().enumerate().filter(|(_, inst)| is_barrier(inst)).map(move |(i, _)| (b, i))
        })
    };
    if blocks.iter().any(|b| matches!(b.exit, Exit::Indirect)) {
        return barriers().collect();
    }
    // Per block: a write lies in it or on a way to its end; an access in it or on a way from
    // its start. Both only ever turn true, so going round until nothing changes ends.
    let mut written: Vec<bool> = blocks.iter().map(|b| b.insts.iter().any(|i| touches(i).0)).collect();
    let mut accessed: Vec<bool> = blocks.iter().map(|b| b.insts.iter().any(|i| touches(i).1)).collect();
    let edges: Vec<(usize, usize)> =
        blocks.iter().enumerate().flat_map(|(b, block)| block.exit.successors().into_iter().map(move |s| (b, s))).collect();
    loop {
        let mut changed = false;
        for &(from, to) in &edges {
            if written[from] && !written[to] {
                written[to] = true;
                changed = true;
            }
            if accessed[to] && !accessed[from] {
                accessed[from] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    barriers()
        .filter(|&(b, i)| {
            let insts = &blocks[b].insts;
            let before = insts[..i].iter().any(|i| touches(i).0) || edges.iter().any(|&(from, to)| to == b && written[from]);
            let after = insts[i + 1..].iter().any(|i| touches(i).1) || edges.iter().any(|&(from, to)| from == b && accessed[to]);
            before && after
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const S_BARRIER: u32 = 0xBF8A_0000;
    const S_ENDPGM: u32 = 0xBF81_0000;
    /// `buffer_store_dword v0, off, s[8:11], 0` and `buffer_load_dword`.
    const STORE: [u32; 2] = [0xE070_0000, 0x8002_0000];
    const LOAD: [u32; 2] = [0xE030_0000, 0x8002_0000];
    /// `ds_write_b32 v0, v1`: the group's own memory.
    const SHARE: [u32; 2] = [0xD834_0000, 0x0000_0100];

    fn fenced(words: &[&[u32]]) -> Vec<Site> {
        let code: Vec<u8> = words.iter().flat_map(|w| w.iter()).flat_map(|w| w.to_le_bytes()).collect();
        let p = crate::ir::build(&code, false, 4).expect("builds");
        let mut sites: Vec<Site> = needed(&p).into_iter().collect();
        sites.sort_unstable();
        sites
    }

    #[test]
    fn a_barrier_between_a_write_and_an_access_keeps_its_fence() {
        assert_eq!(fenced(&[&STORE, &[S_BARRIER], &LOAD, &[S_ENDPGM]]), [(0, 1)]);
        assert_eq!(fenced(&[&STORE, &[S_BARRIER], &STORE, &[S_ENDPGM]]), [(0, 1)]);
    }

    #[test]
    fn a_barrier_before_the_first_write_or_after_the_last_access_has_none() {
        assert!(fenced(&[&LOAD, &SHARE, &[S_BARRIER], &STORE, &[S_ENDPGM]]).is_empty());
        assert!(fenced(&[&LOAD, &STORE, &[S_BARRIER], &SHARE, &[S_ENDPGM]]).is_empty());
        assert_eq!(fenced(&[&LOAD, &[S_BARRIER], &STORE, &[S_BARRIER], &LOAD, &[S_ENDPGM]]), [(0, 3)]);
    }

    #[test]
    fn a_write_comes_round_a_loop() {
        // the loop's barrier, then its store; back to the barrier while SCC is set
        let round = fenced(&[&[0xBE80_0380], &[S_BARRIER], &STORE, &[0xBF06_8080, 0xBF85_FFFB], &[S_ENDPGM]]);
        assert_eq!(round.len(), 1, "{round:?}");
    }
}
