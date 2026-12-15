//! Results of plain zlib requests kept in memory for a while.
//!
//! The title asks for the same compressed blocks again and again as the camera turns, aims or
//! drives on, and the file's bytes being in the system's cache saves the read, not the inflate.
//! The store (`store.rs`) keeps decoded results on disk and is for BCPack, and for zlib on small
//! CPUs; this holds the last results of requests the store does not serve.
//!
//! A result is found by the store's key (the file's path, size and time, the offset and both
//! sizes), so it can only be the bytes the request would decode again. Memory sources are never
//! kept: the title overwrites them.
//!
//! The room is a share of the PC's memory, none on a small one. An entry that was asked for
//! again since it was last passed over stays for another round, so a run of blocks read once
//! pushes out others read once, not the ones in use.

use super::store::Key;
use super::{BCPACK, MEMORY_SOURCE, Request, ZLIB, store};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

/// Locks the entries are spread over: the storage workers ask side by side.
const SHARDS: usize = 16;
/// Sizes worth an entry: a smaller one inflates in less time than its bookkeeping takes, a
/// larger one pushes out too many.
const SMALLEST: usize = 4 << 10;
const LARGEST: usize = 4 << 20;

static HITS: AtomicU64 = AtomicU64::new(0);
static HIT_BYTES: AtomicU64 = AtomicU64::new(0);
static ASKED: AtomicU64 = AtomicU64::new(0);
/// The counts are said at this many requests and each time they have doubled.
const SAID_FROM: u64 = 1 << 12;

struct Entry {
    bytes: Arc<[u8]>,
    /// Asked for since it was kept or last passed over.
    used: bool,
}

#[derive(Default)]
struct Shard {
    entries: HashMap<Key, Entry>,
    /// Every key of `entries` once, the next to go first.
    order: VecDeque<Key>,
    bytes: usize,
}

impl Shard {
    fn get(&mut self, key: &Key) -> Option<Arc<[u8]>> {
        let entry = self.entries.get_mut(key)?;
        entry.used = true;
        Some(entry.bytes.clone())
    }

    fn put(&mut self, key: Key, bytes: Arc<[u8]>, room: usize) {
        if bytes.len() > room || self.entries.contains_key(&key) {
            return;
        }
        // Ends: a pass over `order` leaves no entry marked as used.
        while self.bytes + bytes.len() > room {
            let Some(oldest) = self.order.pop_front() else { return };
            let Some(entry) = self.entries.get_mut(&oldest) else { continue };
            if std::mem::take(&mut entry.used) {
                self.order.push_back(oldest);
            } else if let Some(gone) = self.entries.remove(&oldest) {
                self.bytes -= gone.bytes.len();
            }
        }
        self.bytes += bytes.len();
        self.order.push_back(key);
        self.entries.insert(key, Entry { bytes, used: false });
    }
}

static KEPT: LazyLock<[Mutex<Shard>; SHARDS]> = LazyLock::new(Default::default);

/// The room for a PC with `gib` GiB of memory, in MiB.
fn room_mib(gib: u64) -> usize {
    match gib {
        48.. => 768,
        24.. => 384,
        15.. => 128,
        _ => 0,
    }
}

/// One shard's room in bytes.
fn room() -> usize {
    static ROOM: OnceLock<usize> = OnceLock::new();
    *ROOM.get_or_init(|| {
        let mib = room_mib(victyx_gpu::hwinfo::ram_gb());
        tracing::info!(mib, "dstorage: room for zlib results asked for again");
        (mib << 20) / SHARDS
    })
}

/// A request whose result may be kept: zlib alone, from a file, of a size worth it.
pub(super) struct Wanted(Key);

pub(super) fn wanted(request: &Request, file: Option<&store::FileId>) -> Option<Wanted> {
    let plain_zlib = request.options & (ZLIB | BCPACK | MEMORY_SOURCE) == ZLIB;
    let size = request.destination_size as usize;
    if !plain_zlib || !(SMALLEST..=LARGEST).contains(&size) || size > room() {
        return None;
    }
    file.map(|file| Wanted(Key::of(file, request)))
}

impl Wanted {
    fn shard(&self) -> &'static Mutex<Shard> {
        &KEPT[self.0.spread() % SHARDS]
    }

    pub(super) fn get(&self) -> Option<Arc<[u8]>> {
        let found = self.shard().lock().unwrap_or_else(|e| e.into_inner()).get(&self.0);
        if let Some(bytes) = &found {
            HITS.fetch_add(1, Relaxed);
            HIT_BYTES.fetch_add(bytes.len() as u64, Relaxed);
        }
        let asked = ASKED.fetch_add(1, Relaxed) + 1;
        if asked >= SAID_FROM && asked.is_power_of_two() {
            tracing::info!(
                asked,
                served = HITS.load(Relaxed),
                served_mb = HIT_BYTES.load(Relaxed) >> 20,
                "dstorage: zlib results asked for again"
            );
        }
        found
    }

    pub(super) fn put(self, bytes: Arc<[u8]>) {
        self.shard().lock().unwrap_or_else(|e| e.into_inner()).put(self.0, bytes, room());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(offset: u64) -> Key {
        Key::for_test(offset)
    }

    fn bytes(fill: u8, len: usize) -> Arc<[u8]> {
        vec![fill; len].into()
    }

    #[test]
    fn a_result_is_found_by_its_own_key_only() {
        let mut shard = Shard::default();
        shard.put(key(1), bytes(7, 10), 100);
        assert_eq!(shard.get(&key(1)).as_deref(), Some(&[7u8; 10][..]));
        assert!(shard.get(&key(2)).is_none());
    }

    #[test]
    fn the_room_is_never_exceeded_and_the_oldest_goes_first() {
        let mut shard = Shard::default();
        for n in 0..5 {
            shard.put(key(n), bytes(n as u8, 40), 100);
            assert!(shard.bytes <= 100);
            assert_eq!(shard.order.len(), shard.entries.len());
        }
        assert!(shard.get(&key(2)).is_none());
        assert!(shard.get(&key(3)).is_some() && shard.get(&key(4)).is_some());
        // One larger than the room is not kept, and pushes nothing out.
        shard.put(key(9), bytes(9, 101), 100);
        assert!(shard.get(&key(9)).is_none());
        assert!(shard.get(&key(3)).is_some());
    }

    #[test]
    fn one_in_use_outlives_those_read_once() {
        let mut shard = Shard::default();
        shard.put(key(0), bytes(0, 40), 100);
        for n in 1..20 {
            assert!(shard.get(&key(0)).is_some(), "pushed out by {n}");
            shard.put(key(n), bytes(1, 40), 100);
        }
        // Not asked for any more, it goes like the others.
        for n in 20..23 {
            shard.put(key(n), bytes(1, 40), 100);
        }
        assert!(shard.get(&key(0)).is_none());
    }

    #[test]
    fn a_small_pc_keeps_none() {
        assert_eq!(room_mib(8), 0);
        assert!(room_mib(16) < room_mib(32) && room_mib(32) < room_mib(64));
    }
}
