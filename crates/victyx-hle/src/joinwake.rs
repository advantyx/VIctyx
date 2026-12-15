//! `VICTYX_JOIN_WAKE`: the title's job workers are awake when its main thread waits for them.
//!
//! The title's main thread runs its frame as task graphs and waits for each at a join
//! (`TaskGraph_WaitAndReset`, title+0x5098940). Jobs wait in a pool's queues for workers
//! that sleep on an event each. The title wakes workers when jobs are queued
//! (`Job_PoolWakeWorkers`, title+0x4da4240), and counts a worker it has signalled as busy
//! from that moment, before Windows has run it; nothing looks again while the main thread
//! waits. So jobs can stand queued at a join while other workers sleep.
//!
//! With `1` the main thread, on its way into a join whose graph is not done, asks the
//! title's own wake function for a worker per job queued in pools 0 and 1 (the graphs' nodes
//! and their children run there), and passes what pool 0 has above its workers to the pool
//! linked to it, as the title's own signal does. The same jobs run on the same workers in
//! an order the title allows: no job, dependency or worker is added. `report` wakes nobody
//! and counts. Every other thread's joins are left alone.
//!
//! Build 1.0.2.1 only: every function named here is compared before anything is placed.
//! The finding, the places and the pools' layout are jaxe's (MrEikka, `JAXE_JOIN_WAKE`) and
//! GIMZZY's (`LARP_JOIN_WAKE`, with the spill to the linked pool), both GPL-3.0-or-later;
//! this is written anew for this engine.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize};
use std::time::Duration;

use victyx_loader::callhook::{self, Regs};

/// `TaskGraph_WaitAndReset` and its first instructions (`push rsi; sub rsp, 20h`).
const JOIN: usize = 0x0509_8940;
const JOIN_ENTRY: [u8; 5] = [0x56, 0x48, 0x83, 0xec, 0x20];
/// `Job_PoolWakeWorkers(pool, workers asked for, those busy included)`.
const WAKE: usize = 0x04da_4240;
/// Functions the pools' layout is read from, by their first bytes: the wake function, the
/// pools' maker and the test for an empty queue.
const KNOWN: [(&str, usize, &[u8]); 3] = [
    ("the wake function", WAKE, &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x20]),
    ("the pools' maker", 0x0582_cab0, &[0x89, 0xc8, 0x49, 0x89, 0xd0, 0x89, 0xca]),
    ("the empty queue's test", 0x04d9_da50, &[0x8b, 0x01, 0x8b, 0x49, 0x04, 0x39, 0xc8]),
];
/// Where the main thread's own join returns to (`World_JoinGraphUpdate`): how it is known.
const MAIN_RETURN: u64 = 0x0067_b779;
/// The pools, one after the other, and how many there are.
const POOLS: usize = 0x071b_fd00;
const POOL_BYTES: usize = 0x40;
const POOL_COUNT: usize = 4;
/// In a pool: its workers' records and its queues, its own index, its workers' count, its
/// last priority level, and the pool its excess goes to.
const WORKERS: usize = 0x00;
const QUEUES: usize = 0x08;
const INDEX: usize = 0x10;
const COUNT: usize = 0x14;
const LAST_LEVEL: usize = 0x18;
const LINKED: usize = 0x28;
/// A worker's record, and its busy flag in it.
const WORKER_BYTES: usize = 0x40;
const WORKER_BUSY: usize = 0x10;
/// A level's queue: a ring of this many jobs behind its two cursors (queued, taken).
const QUEUE_BYTES: usize = 0x6008;
const QUEUE_JOBS: u32 = 2048;
/// In a graph: whether it runs, and its nodes not done.
const GRAPH_RUNS: u64 = 0x48;
const GRAPH_LEFT: u64 = 0xb0;

static BASE: AtomicUsize = AtomicUsize::new(0);
static MAIN: AtomicU32 = AtomicU32::new(0);
static WAKES: AtomicBool = AtomicBool::new(false);
/// Joins of the main thread with the graph not done, those of them with a job queued and a
/// worker asleep, and the workers asked awake.
static JOINS: AtomicU64 = AtomicU64::new(0);
static HELPED: AtomicU64 = AtomicU64::new(0);
static WOKEN: AtomicU64 = AtomicU64::new(0);

/// What a pool is doing, as read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pool {
    workers: u32,
    busy: u32,
    queued: u32,
}

/// The workers to ask each pool for, those busy included (0: none to wake), by pool:
/// one a queued job in pools 0 and 1, and pool 0's jobs above its workers from the pool
/// `linked` to it.
fn asks(pools: [Option<Pool>; POOL_COUNT], linked: Option<usize>) -> [u32; POOL_COUNT] {
    let mut more = [0u32; POOL_COUNT];
    for i in 0..2 {
        more[i] = pools[i].map_or(0, |p| p.queued);
    }
    if let (Some(p), Some(to)) = (pools[0], linked.filter(|&to| to != 0 && to < POOL_COUNT)) {
        more[to] = more[to].max((p.busy + p.queued).saturating_sub(p.workers));
    }
    std::array::from_fn(|i| {
        let Some(p) = pools[i] else { return 0 };
        let ask = (p.busy + more[i]).min(p.workers);
        if ask > p.busy { ask } else { 0 }
    })
}

/// The jobs between a queue's two cursors. They are read one after the other while the
/// workers move them: a distance no ring holds counts nothing.
fn between(queued: u32, taken: u32) -> u32 {
    let jobs = queued.wrapping_sub(taken);
    if jobs <= QUEUE_JOBS { jobs } else { 0 }
}

/// Pool `i` as it stands, where it has been made and reads as the title makes it.
fn pool(base: usize, i: usize) -> Option<Pool> {
    let at = base + POOLS + i * POOL_BYTES;
    // SAFETY: the pools are in the mapped image's data (their maker compared at the install);
    // the arrays they point to are made once, at the title's start, and never freed. Other
    // threads write the words meanwhile: each is read whole, once, and only judged.
    unsafe {
        let word = |at: usize| (at as *const u32).read_volatile();
        let (records, queues) =
            (((at + WORKERS) as *const usize).read_volatile(), ((at + QUEUES) as *const usize).read_volatile());
        let (workers, last) = (word(at + COUNT), word(at + LAST_LEVEL));
        if records == 0 || queues == 0 || word(at + INDEX) as usize != i || !(1..=64).contains(&workers) || last >= 16 {
            return None;
        }
        let busy = (0..workers as usize).filter(|w| word(records + w * WORKER_BYTES + WORKER_BUSY) != 0).count() as u32;
        let queued = (0..=last as usize)
            .map(|level| queues + level * QUEUE_BYTES)
            .map(|queue| between(word(queue), word(queue + 4)))
            .sum();
        Some(Pool { workers, busy, queued })
    }
}

/// Whether workers are woken now: as the switch says, or as a tuning lap does.
fn wakes() -> bool {
    victyx_core::tune::live(victyx_core::tune::JOIN_WAKE, WAKES.load(Relaxed))
}

/// On the way into `TaskGraph_WaitAndReset(graph)`.
unsafe extern "C" fn joining(regs: *mut Regs) {
    // SAFETY: the registers the thunk saved.
    let (graph, back) = unsafe { ((*regs).rcx, (*regs).ret) };
    if graph == 0 {
        return;
    }
    let base = BASE.load(Relaxed);
    // SAFETY: no arguments, no effects.
    let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    match MAIN.load(Relaxed) {
        0 if back.wrapping_sub(base as u64) == MAIN_RETURN => MAIN.store(thread, Relaxed),
        main if main == thread => {}
        _ => return,
    }
    // SAFETY: the graph the title reads the same fields of next.
    let (runs, left) =
        unsafe { (((graph + GRAPH_RUNS) as *const u32).read_volatile(), ((graph + GRAPH_LEFT) as *const u32).read_volatile()) };
    if runs == 0 || left == 0 {
        return;
    }
    JOINS.fetch_add(1, Relaxed);
    let pools: [Option<Pool>; POOL_COUNT] = std::array::from_fn(|i| pool(base, i));
    // SAFETY: a word of pool 0, in the image's data.
    let linked = unsafe { ((base + POOLS + LINKED) as *const usize).read_volatile() };
    let linked = (0..POOL_COUNT).find(|i| base + POOLS + i * POOL_BYTES == linked);
    let mut helped = false;
    let wakes = wakes();
    for (i, ask) in asks(pools, linked).into_iter().enumerate().filter(|&(_, ask)| ask != 0) {
        helped = true;
        WOKEN.fetch_add(u64::from(ask - pools[i].map_or(0, |p| p.busy)), Relaxed);
        if wakes {
            // SAFETY: the title's function (compared at the install), on a pool just read as made;
            // the title calls it from any thread, with no lock held.
            unsafe {
                let wake: unsafe extern "C" fn(usize, u32) = std::mem::transmute(base + WAKE);
                wake(base + POOLS + i * POOL_BYTES, ask);
            }
        }
    }
    if helped {
        HELPED.fetch_add(1, Relaxed);
    }
}

/// What the switch asks for: nothing placed, counting, or waking. `None` for another word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Off,
    Report,
    Wake,
}

fn mode_of(value: Option<&str>) -> Option<Mode> {
    match value.map(str::trim) {
        None | Some("") => Some(DEFAULT),
        Some(v) if v.eq_ignore_ascii_case("report") => Some(Mode::Report),
        Some(v) => victyx_core::switch::on_off(v).map(|on| if on { Mode::Wake } else { Mode::Off }),
    }
}

const DEFAULT: Mode = Mode::Off;

/// Places the hook at the join, where the switch asks for it and the image is the known build.
///
/// # Safety
/// `base` is the mapped title image, and no title thread runs yet.
pub unsafe fn install(base: usize) {
    let value = std::env::var("VICTYX_JOIN_WAKE").ok();
    let mode = mode_of(value.as_deref()).unwrap_or_else(|| {
        tracing::warn!("VICTYX_JOIN_WAKE={}: not 0, 1 or report; the default stands", value.as_deref().unwrap_or_default());
        DEFAULT
    });
    // (A tuning run turns it on and off at the hook, which it needs in place.)
    if mode == Mode::Off && !victyx_core::tune::plan().contains(&victyx_core::tune::JOIN_WAKE) {
        return;
    }
    for (what, at, entry) in KNOWN {
        // SAFETY: inside the mapped image, the caller's promise.
        if unsafe { std::slice::from_raw_parts((base + at) as *const u8, entry.len()) } != entry {
            tracing::warn!("job workers at a join: {what} is not build 1.0.2.1's, nothing changed");
            return;
        }
    }
    BASE.store(base, Relaxed);
    WAKES.store(mode == Mode::Wake, Relaxed);
    // SAFETY: the caller's promise; `hook_entry` compares the bytes, which are whole
    // instructions no jump leads into.
    if let Err(e) = unsafe { callhook::hook_entry(base + JOIN, &JOIN_ENTRY, joining) } {
        tracing::warn!("job workers at a join: not build 1.0.2.1's join, nothing changed: {e}");
        return;
    }
    tracing::info!(
        "job workers (VICTYX_JOIN_WAKE): {}",
        if mode == Mode::Wake { "woken for the jobs queued when the main thread starts to wait for them" } else { "counting only" }
    );
    report();
}

/// Says every half a minute what the joins found.
fn report() {
    let said = std::thread::Builder::new().name("victyx-join-wake".into()).spawn(|| {
        const EVERY: Duration = Duration::from_secs(30);
        let mut before = [0u64; 3];
        loop {
            std::thread::sleep(EVERY);
            let now = [&JOINS, &HELPED, &WOKEN].map(|n| n.load(Relaxed));
            let [joins, helped, woken] = std::array::from_fn(|i| now[i] - before[i]);
            before = now;
            tracing::info!(
                "job workers: {joins} waits of the main thread for jobs in 30 s, {helped} with a job queued and a worker \
                 asleep; {woken} workers {}",
                if wakes() { "woken" } else { "could be woken" }
            );
        }
    });
    if let Err(e) = said {
        tracing::warn!("job workers: no report ({e})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(workers: u32, busy: u32, queued: u32) -> Option<Pool> {
        Some(Pool { workers, busy, queued })
    }

    #[test]
    fn a_worker_is_asked_for_each_queued_job_and_never_more_than_there_are() {
        // Two jobs, five workers asleep: the three busy and two more.
        assert_eq!(asks([pool(8, 3, 2), pool(5, 0, 0), None, None], None), [5, 0, 0, 0]);
        // More jobs than workers: all of them.
        assert_eq!(asks([pool(8, 3, 40), None, None, None], None), [8, 0, 0, 0]);
        // Nothing queued, or nobody asleep: nobody is asked.
        assert_eq!(asks([pool(8, 3, 0), pool(5, 5, 9), None, None], None), [0; 4]);
        // Pools 2 and 3 are not the graphs'.
        assert_eq!(asks([None, None, pool(4, 0, 4), pool(4, 0, 4)], None), [0; 4]);
    }

    #[test]
    fn pool_0_s_jobs_above_its_workers_go_to_its_linked_pool() {
        // 8 workers, 6 busy, 5 jobs: 3 above.
        assert_eq!(asks([pool(8, 6, 5), pool(5, 1, 0), None, None], Some(1)), [8, 4, 0, 0]);
        // The linked pool's own jobs need more.
        assert_eq!(asks([pool(8, 6, 5), pool(5, 0, 4), None, None], Some(1)), [8, 4, 0, 0]);
        // Linked to itself, or to no pool of the title's: kept.
        assert_eq!(asks([pool(8, 6, 5), pool(5, 1, 0), None, None], Some(0)), [8, 0, 0, 0]);
        assert_eq!(asks([pool(8, 6, 5), None, None, None], Some(9)), [8, 0, 0, 0]);
    }

    #[test]
    fn a_queue_s_cursors_wrap_and_a_torn_pair_counts_nothing() {
        assert_eq!(between(7, 7), 0);
        assert_eq!(between(9, 7), 2);
        assert_eq!(between(1, u32::MAX), 2);
        assert_eq!(between(2048, 0), 2048);
        assert_eq!(between(7, 9), 0);
    }

    #[test]
    fn the_switch_s_words() {
        assert_eq!(mode_of(None), Some(DEFAULT));
        assert_eq!(mode_of(Some("report")), Some(Mode::Report));
        assert_eq!(mode_of(Some(" 1 ")), Some(Mode::Wake));
        assert_eq!(mode_of(Some("off")), Some(Mode::Off));
        assert_eq!(mode_of(Some("all")), None);
    }
}
