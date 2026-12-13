//! `VICTYX_PHASE_TIMES=1` (measuring only; off): when each of a row's render phases is recorded, and
//! for how long. `frame_run_render_phases` walks the phase list: it queues phases for the recording
//! threads until it comes to one that runs on the render thread, waits there until the last queued
//! one is done, runs that one, and goes on. So a row is batches of phases with a full stop after
//! each, and a batch is as long as its threads' turns. The report says, by the batch's place in the
//! row, its length, its longest phase, and how long the same phases would take on the same threads
//! taken in the queue's order and taken longest first (both leave out what phases wait for on each
//! other); and by phase, its time and how often it was the last of its batch to end.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The recording thread's call of `subrender_exec_task(task, context, async context)`, in the build
/// whose `frame_run_render_phases` is at [`RUN_PHASES`].
const EXEC_AT: usize = 0x43C_430F;
const EXEC_OLD: [u8; 5] = [0xE8, 0x5C, 0x00, 0x00, 0x00];
const EXEC_TASK: usize = 0x43C_4370;
const RUN_PHASES: usize = 0x43C_38A0;
/// A batch's tasks, [`TASK`] bytes each, in the order they are queued: each batch fills them anew.
pub(super) const TASKS: usize = 0x9C3_BE60;
pub(super) const TASK: usize = 48;

/// How often the report is written.
const EVERY: Duration = Duration::from_secs(5);
/// The phases the report names.
const NAMED: usize = 14;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Whether the report is asked for (the call is also replaced for [`super::order`], which learns from it).
static REPORT: AtomicBool = AtomicBool::new(false);

/// One phase recorded.
#[derive(Clone, Copy)]
struct Done {
    /// The phase's function, from the image's base, and its number.
    phase: (usize, u32),
    /// Whether it waits for another phase.
    waits: bool,
    /// Its place in its batch, as queued.
    place: usize,
    from: Instant,
    to: Instant,
}

static ROW: Mutex<Vec<Done>> = Mutex::new(Vec::new());

#[derive(Default)]
struct Phase {
    times: u32,
    ms: f64,
    longest: f64,
    waits: bool,
    /// Times it was the last of its batch to end, and when it began then (ms into the batch, summed).
    last: u32,
    last_from: f64,
}

/// The batches at one place in the row.
#[derive(Default, Clone)]
struct Batch {
    times: u32,
    tasks: usize,
    length: f64,
    work: f64,
    longest: f64,
    queued: f64,
    sorted: f64,
}

#[derive(Default)]
struct Sums {
    rows: u32,
    row: f64,
    batches: Vec<Batch>,
    phases: HashMap<(usize, u32), Phase>,
}

fn sums() -> &'static Mutex<(Instant, Sums)> {
    static SUMS: OnceLock<Mutex<(Instant, Sums)>> = OnceLock::new();
    SUMS.get_or_init(|| Mutex::new((Instant::now(), Sums::default())))
}

/// How long `work` takes on `threads` threads that each take the next when they are free.
fn taken_in_turn(work: &[f64], threads: usize) -> f64 {
    let mut free = vec![0.0f64; threads.max(1)];
    for w in work {
        if let Some(first) = free.iter_mut().min_by(|a, b| a.total_cmp(b)) {
            *first += w;
        }
    }
    free.into_iter().fold(0.0, f64::max)
}

/// In place of the recording thread's call of `subrender_exec_task`.
extern "system" fn exec_task(task: usize, context: usize, async_context: usize) -> u64 {
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: `task` is the live task the title's thread took; its first word is its phase, whose
    // first is what it waits on, +8 its function, +0x1c its number.
    let (waits, function, number) = unsafe {
        let phase = (task as *const usize).read();
        (
            (phase as *const usize).read() != 0,
            ((phase + 0x08) as *const usize).read(),
            ((phase + 0x1C) as *const u32).read(),
        )
    };
    let from = Instant::now();
    // SAFETY: the title's own function, of which this call was (checked at [`install`]).
    let exec: extern "system" fn(usize, usize, usize) -> u64 = unsafe { std::mem::transmute(base + EXEC_TASK) };
    let result = exec(task, context, async_context);
    let to = Instant::now();
    super::order::learn(number, u32::try_from((to - from).as_micros()).unwrap_or(u32::MAX / 2));
    if !REPORT.load(Ordering::Relaxed) {
        return result;
    }
    let place = task.wrapping_sub(base + TASKS) / TASK;
    let done = Done { phase: (function.wrapping_sub(base), number), waits, place, from, to };
    ROW.lock().unwrap_or_else(|e| e.into_inner()).push(done);
    result
}

/// `done`, in the order they began, parted into batches. A batch starts with its first task, or with
/// one another thread took beside it: a phase that ran at the time the first task began is of its
/// batch, as the batch before was over.
fn batches(done: &[Done]) -> Vec<&[Done]> {
    let mut starts = vec![0];
    for i in (1..done.len()).filter(|&i| done[i].place == 0) {
        let mut at = i;
        while at > 0 && done[at - 1].to > done[i].from {
            at -= 1;
        }
        starts.push(at);
    }
    starts.dedup();
    starts.iter().enumerate().map(|(k, &at)| &done[at..starts.get(k + 1).copied().unwrap_or(done.len())]).collect()
}

/// The row that ran from `from` until now on `threads` recording threads is over (the render thread).
pub(super) fn row(from: Instant, threads: usize) {
    if !REPORT.load(Ordering::Relaxed) {
        return;
    }
    let to = Instant::now();
    let mut done = std::mem::take(&mut *ROW.lock().unwrap_or_else(|e| e.into_inner()));
    if done.is_empty() {
        return;
    }
    done.sort_by_key(|d| d.from);
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let mut held = sums().lock().unwrap_or_else(|e| e.into_inner());
    let s = &mut held.1;
    s.rows += 1;
    s.row += ms(to - from);
    for (k, batch) in batches(&done).into_iter().enumerate() {
        let mut work: Vec<f64> = batch.iter().map(|d| ms(d.to - d.from)).collect();
        let began = batch[0].from;
        let Some(last) = batch.iter().max_by_key(|d| d.to) else { continue };
        if s.batches.len() <= k {
            s.batches.resize(k + 1, Batch::default());
        }
        let b = &mut s.batches[k];
        b.times += 1;
        b.tasks += batch.len();
        b.length += ms(last.to - began);
        b.work += work.iter().sum::<f64>();
        b.queued += taken_in_turn(&work, threads);
        for (d, w) in batch.iter().zip(&work) {
            let p = s.phases.entry(d.phase).or_default();
            p.times += 1;
            p.ms += w;
            p.longest = p.longest.max(*w);
            p.waits |= d.waits;
        }
        let p = s.phases.entry(last.phase).or_default();
        p.last += 1;
        p.last_from += ms(last.from - began);
        work.sort_by(|a, b| b.total_cmp(a));
        b.longest += work[0];
        b.sorted += taken_in_turn(&work, threads);
    }
    if held.0.elapsed() >= EVERY {
        let s = std::mem::take(&mut held.1);
        held.0 = Instant::now();
        drop(held);
        say(&s, threads);
    }
}

fn say(s: &Sums, threads: usize) {
    let rows = f64::from(s.rows.max(1));
    let mut phases: Vec<_> = s.phases.iter().collect();
    phases.sort_by(|a, b| b.1.ms.total_cmp(&a.1.ms));
    let named: Vec<String> = phases
        .iter()
        .take(NAMED)
        .map(|((function, number), p)| {
            let last = if p.last == 0 {
                String::new()
            } else {
                format!(", last {:.0}% from {:.1}", f64::from(p.last) / rows * 100.0, p.last_from / f64::from(p.last))
            };
            format!(
                "{function:#x}/{number}{} {:.2} a time, {:.2} a row, most {:.1}{last}",
                if p.waits { " (waits)" } else { "" },
                p.ms / f64::from(p.times.max(1)),
                p.ms / rows,
                p.longest
            )
        })
        .collect();
    let batches: Vec<String> = s
        .batches
        .iter()
        .enumerate()
        .map(|(k, b)| {
            let n = f64::from(b.times.max(1));
            format!(
                "{k}: {:.2} (in {:.0}% of rows, {:.0} phases, longest {:.2}, work {:.2}, queue's order {:.2}, longest \
                 first {:.2})",
                b.length / n,
                n / rows * 100.0,
                b.tasks as f64 / n,
                b.longest / n,
                b.work / n,
                b.queued / n,
                b.sorted / n
            )
        })
        .collect();
    let of = |f: fn(&Batch) -> f64| s.batches.iter().map(f).sum::<f64>() / rows;
    tracing::info!(
        "recording phases (VICTYX_PHASE_TIMES), {} rows on {threads} threads, ms a row: the row {:.2}, its batches {:.2}, \
         their longest phases {:.2}, taken in the queue's order {:.2}, longest first {:.2}; batches: {}; by phase \
         (function/number): {}",
        s.rows,
        s.row / rows,
        of(|b| b.length),
        of(|b| b.longest),
        of(|b| b.queued),
        of(|b| b.sorted),
        batches.join("; "),
        named.join("; ")
    );
}

/// Places the timing when `VICTYX_PHASE_TIMES` or [`super::order`] asks for it, in the build whose
/// `run_phases` this is, and then that order.
pub(super) fn install(run_phases: usize, base: usize) {
    let (report, order) = (victyx_core::switch::on("VICTYX_PHASE_TIMES"), super::order::asked());
    if !report && !order {
        return;
    }
    if run_phases != RUN_PHASES {
        tracing::warn!("VICTYX_PHASE_TIMES, VICTYX_PHASE_ORDER: not for this build");
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    // SAFETY: the mapped image before the title runs; the call's bytes are compared first.
    if let Err(e) = unsafe { victyx_loader::call_site(base + EXEC_AT, &EXEC_OLD, exec_task as *const () as usize) } {
        tracing::warn!("VICTYX_PHASE_TIMES, VICTYX_PHASE_ORDER: the recording threads' call not replaced: {e}");
        return;
    }
    REPORT.store(report, Ordering::Relaxed);
    if order {
        super::order::install(base);
    }
}

#[cfg(test)]
mod tests {
    use super::{Done, batches, taken_in_turn};
    use std::time::{Duration, Instant};

    #[test]
    fn a_batch_starts_with_what_ran_beside_its_first_task() {
        let zero = Instant::now();
        let task = |place, from, to| Done {
            phase: (0, 0),
            waits: false,
            place,
            from: zero + Duration::from_millis(from),
            to: zero + Duration::from_millis(to),
        };
        let done = [task(0, 0, 5), task(1, 1, 3), task(2, 6, 9), task(1, 10, 14), task(0, 11, 12), task(2, 13, 15)];
        let sizes: Vec<usize> = batches(&done).iter().map(|b| b.len()).collect();
        assert_eq!(sizes, [3, 3]);
    }

    #[test]
    fn a_long_phase_taken_last_lengthens_the_row() {
        assert_eq!(taken_in_turn(&[2.0, 2.0, 2.0, 2.0, 6.0], 2), 10.0);
        assert_eq!(taken_in_turn(&[6.0, 2.0, 2.0, 2.0, 2.0], 2), 8.0);
        assert_eq!(taken_in_turn(&[], 8), 0.0);
    }
}
