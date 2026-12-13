//! List marks (VIctyx): which host command list the card stood in when it
//! stopped answering, without the device-removed data (`VICTYX_D3D12_DRED`).
//!
//! The device-removed data records a breadcrumb for every command, which
//! costs a tenth of the frame rate and moves the timing: on a Radeon the
//! hang that takes the device about once in four runs of five minutes was
//! not seen once in eighteen runs with it on. The marks are a few words a
//! list: the card itself writes a number into a read-back buffer when it
//! begins a list (`WriteBufferImmediate`, marker-in) and when everything
//! in the list has gone through its pipeline (marker-out), and with
//! `VICTYX_LIST_MARKS=2` at every change of pipeline. At a removal the
//! report of the flights ([`crate::host`]'s `say_flights`) reads them back
//! and says, for each list, whether the card had begun it, had finished
//! it, and which pipeline it had bound last.
//!
//! `VICTYX_LIST_MARKS`: unset or `0` off, `1` lists (their preludes and the
//! lists behind them too), `2` pipelines as well, `3` every draw and
//! dispatch as well: an indirect one with where its record is in title
//! memory and the record's first words as they were when it was recorded,
//! which the report sets beside what is there after the removal.
//!
//! `VICTYX_LIST_MARKS_RECORDS=<from>-<to>` (hex addresses in title memory),
//! `low:<from>-<to>` (the same of an address's low 20 bits: the title's
//! memory moves by whole megabytes between builds) or `all`, with level 3: the card also copies each indirect record in that
//! range, as it is on the card just before its execution, into a ring of
//! cells the report reads: the counts the card was given. (A record the
//! title's shaders write is not in title memory.)

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

/// Words a list has in the buffer: a begun and an ended word for each of
/// its three sides (the list, its prelude, its list behind), the count of
/// pipelines bound, the count of draws and dispatches.
const WORDS: u64 = 8;
/// Lists that can have a slot. Host lists are pooled and live as long as
/// the host; the ones made after the slots ran out go unmarked.
const SLOTS: u32 = 16384;
/// Pipelines' names kept for one recording of a list (level 2).
const NAMES: usize = 4096;
/// Draws and dispatches kept for one recording of a list (level 3).
const OPS: usize = 16384;
/// Words of an indirect record kept and read back (five are an indexed
/// draw's; a mesh record has three).
const RECORD: usize = 5;
/// Cells of the ring of records' copies (`VICTYX_LIST_MARKS_RECORDS`), of
/// [`CELL`] bytes each: three words are a dispatch's or a mesh dispatch's,
/// four a draw's.
const CELLS: u32 = 1 << 16;
const CELL: u64 = 16;

/// A list of this many draws and dispatches is a long one, and the long
/// list said whole ([`OnList::closing`]) is this one of them.
const LONG: usize = 1000;
const DUMPED: u32 = 20000;
/// Draws and dispatches said before the one the card began last.
const BEFORE: usize = 12;

/// The sides of a list, as `crate::host`'s leases number them.
pub(crate) const LIST: usize = 0;

/// What `VICTYX_LIST_MARKS` asks for: 0 nothing, 1 lists, 2 pipelines too,
/// 3 draws and dispatches too.
pub(crate) fn level() -> u8 {
    static LEVEL: OnceLock<u8> = OnceLock::new();
    *LEVEL.get_or_init(|| {
        let level = parse(std::env::var("VICTYX_LIST_MARKS").ok().as_deref());
        if level != 0 {
            tracing::info!(level, "list marks: the card notes the lists it begins and ends (VICTYX_LIST_MARKS)");
        }
        level
    })
}

fn parse(value: Option<&str>) -> u8 {
    match value.map(str::trim) {
        Some("1") | Some("on") | Some("lists") => 1,
        Some("2") | Some("pipelines") => 2,
        Some("3") | Some("draws") => 3,
        _ => 0,
    }
}

/// The buffer the card writes the marks into, mapped for the whole run.
struct Buffer {
    _buffer: ID3D12Resource,
    /// Where the card sees it.
    at: u64,
    /// Where we do. Read only through the kernel ([`read`]): after a
    /// removal the driver may have taken the pages away.
    mapped: usize,
}

// SAFETY: the buffer is only named (its address on the card) and its mapped
// memory only read through the kernel.
unsafe impl Send for Buffer {}
unsafe impl Sync for Buffer {}

fn buffer() -> Option<&'static Buffer> {
    static BUFFER: OnceLock<Option<Buffer>> = OnceLock::new();
    BUFFER
        .get_or_init(|| {
            let made = make();
            if made.is_none() {
                tracing::warn!("list marks: no read-back buffer for them; none are written");
            }
            made
        })
        .as_ref()
}

fn make() -> Option<Buffer> {
    make_of(u64::from(SLOTS) * WORDS * 4, "list marks")
}

/// The ring of records' copies.
fn cells() -> Option<&'static Buffer> {
    static CELLS_BUFFER: OnceLock<Option<Buffer>> = OnceLock::new();
    CELLS_BUFFER.get_or_init(|| make_of(u64::from(CELLS) * CELL, "list marks: records")).as_ref()
}

/// Has the card read `len` bytes (16 at most) of an indirect record where
/// its execution will, just ahead of it: a copy into a few bytes of a
/// read-back buffer nobody reads (`HostList::read_record`,
/// `VICTYX_INDIRECT_ORDER` 3 and 4). Whether it was recorded.
pub(crate) fn touch(list: &ID3D12GraphicsCommandList, from: &ID3D12Resource, offset: u64, len: u32) -> bool {
    static TOUCHED: OnceLock<Option<Buffer>> = OnceLock::new();
    let Some(to) = TOUCHED.get_or_init(|| make_of(4096, "indirect records read ahead")).as_ref() else {
        return false;
    };
    // SAFETY: an open list; the destination is a read-back buffer (always a
    // copy's destination) and the bytes are inside it; the source is the
    // live buffer the execution reads, the record inside it.
    unsafe { list.CopyBufferRegion(&to._buffer, 0, from, offset, u64::from(len).min(CELL)) };
    true
}

/// An immediate write of a word into the read-back buffer of [`touch`],
/// which nobody reads: something of ours between two indirect draws
/// (`VICTYX_INDIRECT_ORDER=5`).
pub(crate) fn tick(list: &ID3D12GraphicsCommandList) {
    static TICKED: OnceLock<Option<Buffer>> = OnceLock::new();
    static N: AtomicU32 = AtomicU32::new(0);
    let Some(to) = TICKED.get_or_init(|| make_of(4096, "indirect draws ticked")).as_ref() else {
        return;
    };
    write(list, to.at, N.fetch_add(1, Relaxed), D3D12_WRITEBUFFERIMMEDIATE_MODE_DEFAULT);
}

/// The addresses in title memory whose indirect records the card copies
/// (`VICTYX_LIST_MARKS_RECORDS`): none unless asked for.
fn copied(at: usize) -> bool {
    static RANGE: OnceLock<Option<(usize, usize, usize)>> = OnceLock::new();
    RANGE
        .get_or_init(|| parse_range(std::env::var("VICTYX_LIST_MARKS_RECORDS").ok().as_deref()))
        .is_some_and(|(from, to, mask)| (from..to).contains(&(at & mask)))
}

/// The range and the mask an address is cut with before it is looked for there.
fn parse_range(value: Option<&str>) -> Option<(usize, usize, usize)> {
    let value = value?.trim();
    if value == "all" {
        return Some((0, usize::MAX, usize::MAX));
    }
    let (value, mask) = match value.strip_prefix("low:") {
        Some(low) => (low, 0xf_ffff),
        None => (value, usize::MAX),
    };
    let hex = |s: &str| usize::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok();
    let (from, to) = value.split_once('-')?;
    Some((hex(from)?, hex(to)?, mask))
}

/// The number of the next copy in the ring.
static COPIES: AtomicU32 = AtomicU32::new(0);

/// The words of the ring's copy numbered `copy`, unless the ring has come
/// round over it since.
fn copy_words(copy: u32) -> Option<[u32; 4]> {
    if COPIES.load(Relaxed).wrapping_sub(copy) > CELLS {
        return None;
    }
    let mut words = [0u32; 4];
    let from = cells()?.mapped + (copy % CELLS) as usize * CELL as usize;
    read_bytes(from, words.as_mut_ptr().cast(), size_of_val(&words)).then_some(words)
}

/// VIctyx, measuring (`VICTYX_RECORD_CENSUS=1`, with `VICTYX_LIST_MARKS=3` and
/// `VICTYX_LIST_MARKS_RECORDS=all`): what the ring of records' copies holds,
/// said with the frame lines. A record is three words for a dispatch or a
/// mesh dispatch (the groups a side) and four for a draw. Counted by the
/// size of the first word, with how many have a second or third word that
/// is not 1, how many pass what D3D12 lets a mesh dispatch ask for (65,535
/// a side, 2^22 in all), and the largest few as they stand.
pub(crate) fn records_census() {
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var("VICTYX_RECORD_CENSUS").is_ok_and(|v| v.trim() == "1")) {
        return;
    }
    let Some(cells) = cells() else { return };
    let made = COPIES.load(Relaxed);
    let count = made.min(CELLS) as usize;
    if count == 0 {
        return;
    }
    let mut words = vec![0u32; count * 4];
    if !read_bytes(cells.mapped, words.as_mut_ptr().cast(), count * CELL as usize) {
        return;
    }
    let (text, _) = census_of(&words);
    tracing::info!(
        "record census: {made} copies so far, {count} in the ring: {text}; indirect mesh draws since the last line: {} with the record in a card buffer of the layer's own, {} in a copy of title memory",
        HOMES[1].swap(0, Relaxed),
        HOMES[0].swap(0, Relaxed)
    );
}

/// Where indirect mesh draws' records lie, for the census: in a card buffer
/// of the layer's own (`held`), or in a copy of title memory brought up to
/// date from it at submission.
static HOMES: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

pub(crate) fn record_home(held: bool) {
    HOMES[usize::from(held)].fetch_add(1, Relaxed);
}

/// The census of `words` (four a record) in words, and how many records
/// pass a mesh dispatch's limits.
fn census_of(words: &[u32]) -> (String, usize) {
    let mut sizes = [0usize; 8];
    let (mut sides, mut past) = (0usize, 0usize);
    let mut largest: Vec<[u32; 4]> = Vec::new();
    for record in words.as_chunks::<4>().0 {
        let [x, y, z, _] = *record;
        let size = match x {
            0 => 0,
            1 => 1,
            2..=15 => 2,
            16..=255 => 3,
            256..=4095 => 4,
            4096..=65535 => 5,
            65536..=0x3f_ffff => 6,
            _ => 7,
        };
        sizes[size] += 1;
        sides += usize::from(y != 1 || z != 1);
        past += usize::from(x > 65535 || y > 65535 || z > 65535 || u64::from(x) * u64::from(y) * u64::from(z) > 1 << 22);
        if largest.len() < 4 || largest.last().is_some_and(|l| l[0] < x) {
            largest.push(*record);
            largest.sort_unstable_by(|a, b| b[0].cmp(&a[0]));
            largest.truncate(4);
        }
    }
    let text = format!(
        "first word 0: {}, 1: {}, 2-15: {}, 16-255: {}, 256-4095: {}, 4096-65535: {}, to 2^22: {}, above: {}; second or third word not 1: {sides}; past a mesh dispatch's limits: {past}; the largest: {largest:x?}",
        sizes[0], sizes[1], sizes[2], sizes[3], sizes[4], sizes[5], sizes[6], sizes[7]
    );
    (text, past)
}

fn make_of(bytes: u64, called: &'static str) -> Option<Buffer> {
    let device = &crate::host::host()?.device;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a read-back buffer, in the only state one has.
    unsafe {
        device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut buffer)
            .ok()?;
    }
    let buffer = buffer?;
    crate::host::name(&buffer, || called.to_owned());
    let mut mapped = std::ptr::null_mut();
    // SAFETY: a live read-back buffer; it stays mapped while it lives.
    unsafe { buffer.Map(0, None, Some(&mut mapped)).ok()? };
    // SAFETY: a live buffer.
    let at = unsafe { buffer.GetGPUVirtualAddress() };
    Some(Buffer { _buffer: buffer, at, mapped: mapped as usize })
}

/// A list's marks: its slot in the buffer, the numbers of its sides' last
/// recordings, and (level 2) the pipelines of the list's last recording in
/// the order bound.
#[derive(Default)]
pub(crate) struct OnList {
    slot: OnceLock<Option<u32>>,
    recording: [AtomicU32; 3],
    bound: AtomicU32,
    names: Mutex<Vec<String>>,
    ops: Mutex<Vec<Op>>,
    /// What was recorded since the last draw or dispatch that is not one
    /// (barriers): said with the next ([`OnList::aside`]).
    asides: Mutex<String>,
}

/// A draw or dispatch of a list's recording (level 3).
struct Op {
    what: String,
    /// An indirect one's record: where it is in title memory, and its
    /// first words there when the execution was recorded (`None` if they
    /// could not be read).
    record: Option<(usize, Option<[u32; RECORD]>)>,
    /// The number of the card's copy of the record in the ring, if one
    /// was recorded ([`copy_words`]).
    copy: Option<u32>,
}

/// The number of a recording: never 0, which is what an unwritten word holds.
fn fresh() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    loop {
        let n = NEXT.fetch_add(1, Relaxed);
        if n != 0 {
            return n;
        }
    }
}

impl OnList {
    /// Where this list's words are on the card, with the buffer, if it has
    /// a slot.
    fn words(&self) -> Option<(&'static Buffer, u64)> {
        let buffer = buffer()?;
        static TAKEN: AtomicU32 = AtomicU32::new(0);
        let slot = (*self.slot.get_or_init(|| {
            let slot = TAKEN.fetch_add(1, Relaxed);
            (slot < SLOTS).then_some(slot)
        }))?;
        Some((buffer, u64::from(slot) * WORDS * 4))
    }

    /// `list` was opened as the side `side` of this list: the card notes
    /// that it begins it.
    pub(crate) fn begin(&self, list: &ID3D12GraphicsCommandList, side: usize) {
        if level() == 0 {
            return;
        }
        let Some((buffer, at)) = self.words() else { return };
        if side == LIST {
            // The list's last recording has run, or was never sent: counted
            // for a while, as the check that the card writes the marks.
            check(buffer, at, self.recording[LIST].load(Relaxed));
            self.bound.store(0, Relaxed);
            self.names.lock().unwrap_or_else(|e| e.into_inner()).clear();
            self.ops.lock().unwrap_or_else(|e| e.into_inner()).clear();
            self.asides.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        let number = fresh();
        self.recording[side].store(number, Relaxed);
        write(list, buffer.at + at + side as u64 * 8, number, D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_IN);
        if side == LIST && level() >= 2 {
            // The count of an older recording is not this one's.
            write(list, buffer.at + at + 24, 0, D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_IN);
            write(list, buffer.at + at + 28, 0, D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_IN);
        }
    }

    /// `list`, the side `side` of this list, is about to be closed: the
    /// card notes that everything in it has run.
    pub(crate) fn end(&self, list: &ID3D12GraphicsCommandList, side: usize) {
        if level() == 0 {
            return;
        }
        let Some((buffer, at)) = self.words() else { return };
        let number = self.recording[side].load(Relaxed);
        if number != 0 {
            write(list, buffer.at + at + side as u64 * 8 + 4, number, D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_OUT);
        }
    }

    /// The list binds the pipeline `name` (level 2): the card notes how
    /// many it has bound.
    pub(crate) fn bind(&self, list: &ID3D12GraphicsCommandList, name: &str) {
        if level() < 2 {
            return;
        }
        let Some((buffer, at)) = self.words() else { return };
        let count = {
            let mut names = self.names.lock().unwrap_or_else(|e| e.into_inner());
            if names.len() < NAMES {
                names.push(name.to_owned());
            }
            self.bound.fetch_add(1, Relaxed) + 1
        };
        write(list, buffer.at + at + 24, count, D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_IN);
    }

    /// The list is about to close (level 3): once in a run, the whole of a
    /// long list's draws, dispatches and what stood between them is said,
    /// to read the order the title records them in (the [`DUMPED`]th list
    /// of [`LONG`] or more of them, well into the world).
    pub(crate) fn closing(&self) {
        if level() < 3 {
            return;
        }
        static LONGS: AtomicU32 = AtomicU32::new(0);
        let ops = self.ops.lock().unwrap_or_else(|e| e.into_inner());
        if ops.len() < LONG || LONGS.fetch_add(1, Relaxed) + 1 != DUMPED {
            return;
        }
        tracing::info!("list marks: a list of {} draws and dispatches, in the order recorded:", ops.len());
        for (n, op) in ops.iter().enumerate() {
            tracing::info!("list marks: op {}: {}", n + 1, op.what);
        }
    }

    /// Something recorded between draws (a barrier), level 3: kept for the
    /// next draw's or dispatch's words.
    pub(crate) fn aside(&self, what: &str) {
        if level() < 3 {
            return;
        }
        let mut asides = self.asides.lock().unwrap_or_else(|e| e.into_inner());
        if asides.len() < 400 {
            if !asides.is_empty() {
                asides.push_str(", ");
            }
            asides.push_str(what);
        }
    }

    /// The list records a draw or dispatch, `what` (level 3): the card
    /// notes how many it has begun. `record` is where an indirect one's
    /// record is in title memory.
    pub(crate) fn op(
        &self,
        list: &ID3D12GraphicsCommandList,
        what: impl FnOnce() -> String,
        record: Option<usize>,
        source: Option<(&ID3D12Resource, u64, u32)>,
    ) {
        if level() < 3 {
            return;
        }
        let Some((buffer, at)) = self.words() else { return };
        let count = {
            let mut ops = self.ops.lock().unwrap_or_else(|e| e.into_inner());
            if ops.len() >= OPS {
                return;
            }
            let mut what = what();
            let asides = std::mem::take(&mut *self.asides.lock().unwrap_or_else(|e| e.into_inner()));
            if !asides.is_empty() {
                what = format!("[before it: {asides}] {what}");
            }
            // The record as the card has it now, ahead of its execution:
            // `source` is the buffer the execution reads, the record's
            // place in it and its length.
            let copy = match (record, source, cells()) {
                (Some(at), Some((from, offset, len)), Some(cells)) if copied(at) => {
                    let copy = COPIES.fetch_add(1, Relaxed);
                    let len = u64::from(len).min(CELL);
                    // SAFETY: an open list; the ring is a read-back buffer
                    // (always a copy's destination) and the cell is inside
                    // it; the source is the live buffer the execution reads.
                    unsafe { list.CopyBufferRegion(&cells._buffer, u64::from(copy % CELLS) * CELL, from, offset, len) };
                    Some(copy)
                }
                _ => None,
            };
            ops.push(Op { what, record: record.map(|at| (at, record_at(at))), copy });
            ops.len() as u32
        };
        write(list, buffer.at + at + 28, count, D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_IN);
    }

    /// What the card wrote of this list's last recordings, in words, for
    /// the report of a removal. `None` with the marks off or no slot.
    pub(crate) fn said(&self) -> Option<String> {
        if level() == 0 {
            return None;
        }
        let (buffer, at) = self.words()?;
        let mut words = [0u32; WORDS as usize];
        if !read(buffer.mapped + at as usize, &mut words) {
            return Some("marks: not readable after the removal".to_owned());
        }
        let recording: [u32; 3] = std::array::from_fn(|side| self.recording[side].load(Relaxed));
        let names = self.names.lock().unwrap_or_else(|e| e.into_inner());
        let mut said = say(&words, &recording, self.bound.load(Relaxed), &names);
        if came(recording[LIST], words[0], words[1]) == Came::Begun {
            let ops = self.ops.lock().unwrap_or_else(|e| e.into_inner());
            said.push_str(&say_ops(words[7], &ops, record_at, copy_words));
        }
        Some(said)
    }
}

/// Recordings checked when their list was opened again ([`check`]).
const CHECKED: u32 = 20000;

/// Counts, for the first [`CHECKED`] lists opened again, how far the card
/// came in the recording before (a list is opened again only once its
/// last submission has run): all of them ended, or not begun for the ones
/// that were never sent. Said once, so that a run with the marks on shows
/// that the card writes them and that they can be read.
fn check(buffer: &Buffer, at: u64, last: u32) {
    static DONE: AtomicU32 = AtomicU32::new(0);
    static SEEN: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
    if last == 0 || DONE.load(Relaxed) >= CHECKED {
        return;
    }
    let mut words = [0u32; WORDS as usize];
    let seen = if read(buffer.mapped + at as usize, &mut words) {
        match came(last, words[0], words[1]) {
            Came::Ended => 0,
            Came::NotBegun | Came::None => 1,
            Came::Begun => 2,
        }
    } else {
        3
    };
    SEEN[seen].fetch_add(1, Relaxed);
    if DONE.fetch_add(1, Relaxed) + 1 == CHECKED {
        let [ended, not_begun, begun, unread] = std::array::from_fn(|i| SEEN[i].load(Relaxed));
        tracing::info!(
            "list marks: of the first {CHECKED} lists opened again, the card had run {ended} to their end and not begun {not_begun} (never sent); begun and not ended {begun}, not readable {unread} (both should be 0)"
        );
    }
}

/// How far the card came in one side: its recording's number, the begun
/// and the ended word.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Came {
    /// The side was not recorded.
    None,
    NotBegun,
    Begun,
    Ended,
}

fn came(recording: u32, begun: u32, ended: u32) -> Came {
    if recording == 0 {
        Came::None
    } else if ended == recording {
        Came::Ended
    } else if begun == recording {
        Came::Begun
    } else {
        Came::NotBegun
    }
}

/// [`OnList::said`]'s words from the buffer's.
fn say(words: &[u32; WORDS as usize], recording: &[u32; 3], bound: u32, names: &[String]) -> String {
    let side = |side: usize| came(recording[side], words[side * 2], words[side * 2 + 1]);
    let mut said = match side(LIST) {
        Came::None => "marks: the list was not recorded with them".to_owned(),
        Came::NotBegun => "marks: NOT BEGUN by the card".to_owned(),
        Came::Ended => "marks: run to its end".to_owned(),
        Came::Begun => {
            let mut said = "marks: BEGUN AND NOT ENDED".to_owned();
            if bound != 0 {
                let at = words[6].min(bound);
                let name = |n: u32| names.get(n as usize - 1).map_or("(name not kept)", String::as_str);
                if at == 0 {
                    said.push_str(&format!(", before the first of its {bound} pipelines ({})", name(1)));
                } else {
                    said.push_str(&format!(", the card last began pipeline {at} of {bound}: {}", name(at)));
                    if at < bound {
                        said.push_str(&format!("; the next: {}", name(at + 1)));
                    }
                }
            }
            said
        }
    };
    for (n, what) in [(1, "its prelude"), (2, "the list behind it")] {
        match side(n) {
            Came::None | Came::Ended => {}
            Came::NotBegun => said.push_str(&format!("; {what} not begun")),
            Came::Begun => said.push_str(&format!("; {what} BEGUN AND NOT ENDED")),
        }
    }
    said
}

/// The draws and dispatches around the one the card began last (`begun`
/// of them), for a list begun and not ended: the [`BEFORE`] before, that one and
/// the next, each indirect one with its record's words then and now
/// (`now` reads them).
fn say_ops(
    begun: u32,
    ops: &[Op],
    now: impl Fn(usize) -> Option<[u32; RECORD]>,
    card: impl Fn(u32) -> Option<[u32; 4]>,
) -> String {
    if ops.is_empty() {
        return String::new();
    }
    let begun = (begun as usize).min(ops.len());
    let mut said = format!("; of its {} draws and dispatches the card began {begun}", ops.len());
    let words = |w: Option<[u32; RECORD]>| w.map_or("not readable".to_owned(), |w| format!("{w:x?}"));
    for n in begun.saturating_sub(BEFORE).max(1)..=(begun + 1).min(ops.len()) {
        let op = &ops[n - 1];
        let which = if n == begun { "THE LAST BEGUN, " } else if n > begun { "the next, " } else { "" };
        said.push_str(&format!("; {which}{n}: {}", op.what));
        if let Some((at, then)) = op.record {
            said.push_str(&format!(" (record at {at:#x}: when recorded {}, now {})", words(then), words(now(at))));
        }
        if let Some(copy) = op.copy {
            match card(copy) {
                Some(w) => said.push_str(&format!(" (ON THE CARD before it ran: {w:x?})")),
                None => said.push_str(" (the card's copy is gone from the ring)"),
            }
        }
    }
    said
}

/// The first words of an indirect record at `at` in title memory, as they
/// are now.
fn record_at(at: usize) -> Option<[u32; RECORD]> {
    let mut words = [0u32; RECORD];
    read_bytes(at, words.as_mut_ptr().cast(), size_of_val(&words)).then_some(words)
}

/// One word written by the card when it comes to this place in `list`.
fn write(list: &ID3D12GraphicsCommandList, at: u64, value: u32, mode: D3D12_WRITEBUFFERIMMEDIATE_MODE) {
    let Ok(list2) = list.cast::<ID3D12GraphicsCommandList2>() else { return };
    let write = D3D12_WRITEBUFFERIMMEDIATE_PARAMETER { Dest: at, Value: value };
    // SAFETY: an open list; the destination is four bytes inside the
    // marks' buffer, which lives as long as the host and is in the state a
    // read-back buffer always has.
    unsafe { list2.WriteBufferImmediate(1, &write, Some(&mode)) };
}

/// The buffer's words at `from`, through the kernel: whether they were read.
fn read(from: usize, words: &mut [u32; WORDS as usize]) -> bool {
    read_bytes(from, words.as_mut_ptr().cast(), size_of_val(words))
}

/// `len` bytes at `from` into `to`, through the kernel, which says so when
/// a page is not there: whether all were read.
fn read_bytes(from: usize, to: *mut u8, len: usize) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut done = 0;
    // SAFETY: the caller's destination is its own and of `len` bytes; the
    // kernel checks the source.
    let read = unsafe { ReadProcessMemory(GetCurrentProcess(), from as _, to.cast(), len, &mut done) };
    read != 0 && done == len
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn census_counts_records_past_the_limits() {
        let words = [3, 1, 1, 0, 0, 1, 1, 0, 70000, 1, 1, 0, 4096, 2048, 1, 0, 12, 1, 1, 9];
        let (text, past) = census_of(&words);
        assert_eq!(past, 2);
        assert!(text.contains("first word 0: 1, 1: 0, 2-15: 2"), "{text}");
        assert!(text.contains("second or third word not 1: 1"), "{text}");
    }

    #[test]
    fn the_switch_is_off_unless_asked_for() {
        assert_eq!(parse(None), 0);
        assert_eq!(parse(Some("0")), 0);
        assert_eq!(parse(Some("yes please")), 0);
        assert_eq!(parse(Some(" 1 ")), 1);
        assert_eq!(parse(Some("lists")), 1);
        assert_eq!(parse(Some("2")), 2);
        assert_eq!(parse(Some("pipelines")), 2);
        assert_eq!(parse(Some("3")), 3);
    }

    #[test]
    fn a_side_is_judged_by_its_own_recording_only() {
        // Words left by an older recording of the list are not this one's.
        assert_eq!(came(0, 7, 7), Came::None);
        assert_eq!(came(9, 7, 7), Came::NotBegun);
        assert_eq!(came(9, 9, 7), Came::Begun);
        assert_eq!(came(9, 9, 9), Came::Ended);
        // The ended word alone settles it: marker-out comes after marker-in.
        assert_eq!(came(9, 7, 9), Came::Ended);
    }

    #[test]
    fn the_report_names_the_pipeline_the_card_stood_in() {
        let names = vec!["[compute a]".to_owned(), "[compute b]".to_owned(), "[mesh c]".to_owned()];
        let mut words = [0u32; WORDS as usize];
        (words[0], words[6]) = (5, 2);
        let said = say(&words, &[5, 0, 0], 3, &names);
        assert!(said.contains("BEGUN AND NOT ENDED"), "{said}");
        assert!(said.contains("pipeline 2 of 3: [compute b]"), "{said}");
        assert!(said.contains("the next: [mesh c]"), "{said}");
        // Before any pipeline.
        words[6] = 0;
        let said = say(&words, &[5, 0, 0], 3, &names);
        assert!(said.contains("before the first of its 3 pipelines ([compute a])"), "{said}");
        // A count left by an older recording that bound more is cut to this one's.
        words[6] = 40;
        let said = say(&words, &[5, 0, 0], 3, &names);
        assert!(said.contains("pipeline 3 of 3: [mesh c]"), "{said}");
        assert!(!said.contains("the next"), "{said}");
    }

    #[test]
    fn the_report_shows_the_draw_the_card_stood_in_with_its_record() {
        let op = |what: &str, record| Op { what: what.to_owned(), record, copy: None };
        let mut ops: Vec<Op> = (0..20).map(|n| op(&format!("early {n}"), None)).collect();
        ops.extend([
            op("draw a", None),
            op("draw b", None),
            op("draw c", None),
            op("indirect d", Some((0x1000, Some([3, 1, 1, 0, 0])))),
            op("draw e", None),
            op("draw f", None),
        ]);
        let now = |at: usize| (at == 0x1000).then_some([0xffff_ffff, 1, 1, 0, 0]);
        let said = say_ops(24, &ops, now, |_| None);
        assert!(said.contains("of its 26 draws and dispatches the card began 24"), "{said}");
        assert!(!said.contains("early 10;"), "{said}");
        assert!(said.contains("; 12: early 11;"), "{said}");
        assert!(said.contains("; 22: draw b; 23: draw c; THE LAST BEGUN, 24: indirect d (record at 0x1000: when recorded [3, 1, 1, 0, 0], now [ffffffff, 1, 1, 0, 0]); the next, 25: draw e"), "{said}");
        assert!(!said.contains("draw f"), "{said}");
        // None begun yet: the first is the next. A count past the list's is cut.
        assert!(say_ops(0, &ops, now, |_| None).contains("began 0; the next, 1: early 0"));
        assert!(say_ops(99, &ops, now, |_| None).ends_with("THE LAST BEGUN, 26: draw f"));
        assert_eq!(say_ops(3, &[], now, |_| None), "");
        // The card's copy of a record is said with it.
        let copied = [Op { what: "indirect g".to_owned(), record: None, copy: Some(7) }];
        let said = say_ops(1, &copied, now, |copy| (copy == 7).then_some([0xffff_ffff, 1, 1, 0]));
        assert!(said.ends_with("THE LAST BEGUN, 1: indirect g (ON THE CARD before it ran: [ffffffff, 1, 1, 0])"), "{said}");
        assert_eq!(parse_range(Some("948a02000-0x948a03000")), Some((0x9_48a0_2000, 0x9_48a0_3000, usize::MAX)));
        assert_eq!(parse_range(Some("low:02000-04000")), Some((0x2000, 0x4000, 0xf_ffff)));
        assert_eq!(parse_range(Some("all")), Some((0, usize::MAX, usize::MAX)));
        assert_eq!(parse_range(Some("12")), None);
        assert_eq!(parse_range(None), None);
    }

    #[test]
    fn the_report_says_the_other_sides_only_when_they_did_not_end() {
        let mut words = [0u32; WORDS as usize];
        (words[0], words[1]) = (5, 5);
        (words[2], words[3]) = (6, 6);
        assert_eq!(say(&words, &[5, 6, 0], 0, &[]), "marks: run to its end");
        words[3] = 0;
        assert_eq!(say(&words, &[5, 6, 0], 0, &[]), "marks: run to its end; its prelude BEGUN AND NOT ENDED");
        assert_eq!(
            say(&words, &[5, 6, 8], 0, &[]),
            "marks: run to its end; its prelude BEGUN AND NOT ENDED; the list behind it not begun"
        );
        assert_eq!(say(&[0; WORDS as usize], &[5, 0, 0], 0, &[]), "marks: NOT BEGUN by the card");
    }
}
