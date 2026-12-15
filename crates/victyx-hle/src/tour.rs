//! `VICTYX_TOUR=1` (VIctyx): a moving benchmark. Once the world is up the player is carried
//! round a fixed loop of the city at a steady speed, a few metres above the road, so every
//! run streams the same 4.7 km of world in the same time and two builds can be compared
//! where a standing camera says nothing: on the move.
//!
//! How: the one call of the title's per-frame update in its frame state machine is led
//! through a routine of ours ([`victyx_loader::callhook::redirect_call`]), which runs on the
//! title's main thread before each frame's update. There the player entity's matrix is set
//! through the title's own setter, to the point of the loop that the time since the start
//! gives, facing along the leg. Gravity and collisions never get a say (the position is
//! set again every frame), and nobody drives: it is a load, not a game.
//!
//! - `VICTYX_TOUR_AFTER=<s>` (20): how long the player must have stood in the world first.
//! - `VICTYX_TOUR_SPEED=<m/s>` (20), `VICTYX_TOUR_UP=<m>` (6), `VICTYX_TOUR_LAPS=<n>` (1).
//! - `VICTYX_TUNE=<switch>,...`: the laps measure switches against each other in this one
//!   session (`victyx_core::tune`): a lap to warm up, then off, on, on, off for each; at
//!   least that many laps are flown, and the verdicts go to the log and `tune.json`.
//!
//! The log says when the tour starts and, for each lap, its time, frames and frames a
//! second; a run's own frame lines go on as always.
//!
//! Build 1.0.2.1 only: the call site's bytes are checked and another build is left alone.
//! The entity's setter is called only while the entity's table still names one of the
//! three setters known. There is no guard around the title's code: a fault in it is the
//! title's fault, which is why this is a measuring tool and off unless asked for.
//!
//! The idea of flying the player along a route by the title's own setter, the route and
//! the title's addresses are GIMZZY's (`LARP_DRIVE_BENCH`, larp 4.0.4, GPL-3.0-or-later);
//! this is written anew and far smaller (no warp, clock, reports or exit handling).

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use victyx_loader::callhook::{self, Regs};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The call of the per-frame update in the frame state machine, and the update.
const UPDATE_SITE: usize = 0x053e_c03b;
const UPDATE: usize = 0x0081_2620;
/// The global that holds the local player's entity.
const PLAYER: usize = 0x0ab5_6e38;
/// The entity's matrix setter, the two overrides of it known, and its slot in the table.
const SET_MATRIX: usize = 0x0527_0110;
const SETTERS: [usize; 3] = [SET_MATRIX, 0x001a_5f20, 0x0506_e300];
const SETTER_SLOT: usize = 0x170;
/// An entity's transform: three rows of 16 bytes from here (right, forward, up), then the
/// position: local x, y, z as `f32` and the cell of 32 m in x and y as `i16`.
const TRANSFORM: usize = 0x40;
const CELL: f64 = 32.0;

/// The loop, at road level: north through the city, round a block and back (4,698.6 m).
const ROUTE: [[f32; 3]; 6] = [
    [-690.2, 170.8, 3.7],
    [-709.2, 514.6, 4.1],
    [-747.0, 1199.0, 4.0],
    [-150.0, 1200.0, 4.0],
    [-150.0, -600.0, 4.0],
    [-650.0, -600.0, 4.0],
];

struct Tour {
    base: usize,
    after: Duration,
    speed: f32,
    up: f32,
    laps: u32,
    length: f32,
}

enum Phase {
    /// The player has been seen in the world since.
    Waiting(Option<Instant>),
    /// Started then; the lap being flown, when it began and at which frame.
    Flying { start: Instant, lap: u32, lap_start: Instant, lap_frame: u64 },
    Done,
}

struct State {
    phase: Phase,
    frames: u64,
    /// When the update before this one began, and the updates' lengths this lap (ms).
    last: Option<Instant>,
    times: Vec<f32>,
    /// What the process had used as the update before this one began.
    used: Option<Used>,
}

/// A frame of a lap longer than this is said in the log, with what the process used in it.
const SLOW_MS: f32 = 40.0;

/// What the process has used so far.
#[derive(Clone, Copy)]
struct Used {
    /// Processor time of all threads, and of the title's main thread (ms).
    all: f64,
    main: f64,
    /// Pages brought in.
    faults: u32,
    /// Bytes read from files.
    read: u64,
    /// Pipelines made, and how long title threads waited for one (ms).
    pipelines: u64,
    waited: f64,
    /// The longest waits for the card and for the submissions before it that ended in the last
    /// frame (ms), not a sum.
    longest: [f64; 2],
}

impl Used {
    /// Now, on the title's main thread.
    fn now() -> Self {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows_sys::Win32::System::Threading::{GetCurrentThread, GetProcessIoCounters, GetProcessTimes, GetThreadTimes, IO_COUNTERS};
        let ms = |t: [FILETIME; 2]| {
            t.iter().map(|t| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)).sum::<u64>() as f64 / 1e4
        };
        // SAFETY: zeroed is valid for these plain structures; each call writes the one it is
        // given, whole, and the handles are the process's and the thread's own.
        unsafe {
            let (mut at, mut left): (FILETIME, FILETIME) = std::mem::zeroed();
            let (mut all, mut main): ([FILETIME; 2], [FILETIME; 2]) = std::mem::zeroed();
            let mut io: IO_COUNTERS = std::mem::zeroed();
            let mut memory: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            memory.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let process = GetCurrentProcess();
            let [kernel, user] = &mut all;
            GetProcessTimes(process, &mut at, &mut left, kernel, user);
            let [kernel, user] = &mut main;
            GetThreadTimes(GetCurrentThread(), &mut at, &mut left, kernel, user);
            GetProcessIoCounters(process, &mut io);
            K32GetProcessMemoryInfo(process, &mut memory, memory.cb);
            let (pipelines, waited) = victyx_gpu::pipeline::made_and_waited();
            Self { all: ms(all), main: ms(main), faults: memory.PageFaultCount, read: io.ReadTransferCount, pipelines, waited, longest: victyx_gpu::longest_waits() }
        }
    }
}

static TOUR: OnceLock<Tour> = OnceLock::new();
static STATE: Mutex<State> = Mutex::new(State { phase: Phase::Waiting(None), frames: 0, last: None, times: Vec::new(), used: None });

/// The tuning laps' figures so far: the switch measured, its side, and the lap's figures.
static TUNED: Mutex<Vec<(usize, bool, victyx_core::tune::Measured)>> = Mutex::new(Vec::new());

/// Lap `lap` (from 0) has begun: the switches set for it, and what it measures said.
fn tune_lap_begins(lap: u32) {
    let plan = victyx_core::tune::plan();
    if plan.is_empty() {
        return;
    }
    match victyx_core::tune::begin_lap(plan, lap) {
        Some((i, on)) => tracing::info!(lap = lap + 1, switch = victyx_core::tune::LIVE[i].0, on, "tune: this lap measures"),
        None if lap == 0 => tracing::info!("tune: the first lap warms up, every switch as set"),
        None => {}
    }
}

/// How long the last lap's card stays up before `VICTYX_TOUR_QUIT` ends the game.
const QUIT_AFTER: std::time::Duration = std::time::Duration::from_secs(8);

/// `VICTYX_TOUR_QUIT=1` (VIctyx): once the last lap is done (its `benchmark.json` and any `tune.json` are written
/// by then), the game ends itself a few seconds later as a closed window ends it: the title suspended as the
/// console does, then the process. For sessions nobody plays (the launcher's tuning across restarts).
fn quit_after_tour() {
    if !victyx_core::switch::on("VICTYX_TOUR_QUIT") {
        return;
    }
    tracing::info!(seconds = QUIT_AFTER.as_secs(), "tour: the game ends after the last lap (VICTYX_TOUR_QUIT)");
    std::thread::spawn(|| {
        std::thread::sleep(QUIT_AFTER);
        crate::modules::lifecycle::end_title("the tour ended (VICTYX_TOUR_QUIT)", Box::new(|| {}));
    });
}

/// Lap `lap` (from 0) ended with these figures: kept for its switch.
fn tune_lap_done(lap: u32, fps: f32, ms_99: f32) {
    let plan = victyx_core::tune::plan();
    if let Some((i, on)) = victyx_core::tune::lap_side(plan, lap)
        && let Ok(mut tuned) = TUNED.lock()
    {
        tuned.push((i, on, victyx_core::tune::Measured { fps, ms_99 }));
    }
}

/// The tour ended: each switch's verdict said and written (`tune.json` in
/// `VICTYX_BENCHMARK_DIR`), and every switch back as the environment set it.
fn tune_finished() {
    let plan = victyx_core::tune::plan();
    if plan.is_empty() {
        return;
    }
    victyx_core::tune::begin_lap(plan, u32::MAX);
    let tuned = TUNED.lock().map(|t| t.clone()).unwrap_or_default();
    let verdicts: Vec<_> = plan
        .iter()
        .filter_map(|&i| {
            let laps: Vec<_> = tuned.iter().filter(|t| t.0 == i).map(|t| (t.1, t.2)).collect();
            victyx_core::tune::verdict(i, &laps)
        })
        .collect();
    for v in &verdicts {
        tracing::info!(
            switch = v.name,
            off_fps = v.off.fps,
            on_fps = v.on.fps,
            off_ms_99 = v.off.ms_99,
            on_ms_99 = v.on.ms_99,
            gain_percent = v.gain,
            agrees = v.agrees,
            says = v.says(),
            "tune: verdict ({})",
            match v.says() {
                1 => "faster on",
                -1 => "faster off",
                _ => "no clear difference",
            }
        );
    }
    // The card: each switch by its name in the player's words.
    let rows = verdicts
        .iter()
        .map(|v| {
            let (key, english) = match v.name {
                "VICTYX_SEND_SPLIT" => ("panel.tune_send_split", "Split heavy submissions"),
                "VICTYX_HEAP_COALESCE" => ("panel.tune_heap_coalesce", "Gathered small uploads"),
                other => ("", other),
            };
            victyx_gpu::overlay::painted_tuned(key, english, v.off.fps, v.on.fps, v.gain, v.says())
        })
        .collect();
    victyx_gpu::overlay::tune_done(rows);
    if let Some(dir) = std::env::var_os("VICTYX_BENCHMARK_DIR").filter(|d| !d.is_empty()) {
        let path = std::path::Path::new(&dir).join("tune.json");
        if let Err(e) = std::fs::write(&path, victyx_core::tune::json(&verdicts)) {
            tracing::warn!(path = %path.display(), "tune: the verdicts were not written: {e}");
        }
    }
}

fn number(name: &str, default: f32, least: f32, most: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map_or(default, |v| v.clamp(least, most))
}

/// Whether the switch is set.
pub fn on() -> bool {
    std::env::var("VICTYX_TOUR").is_ok_and(|v| v.trim() == "1")
}

/// Places the hook when the switch is set and the image is build 1.0.2.1's.
///
/// # Safety
/// `base` is the mapped title image, and no title thread runs yet.
pub unsafe fn install(base: usize) {
    if !on() {
        return;
    }
    let length = (0..ROUTE.len()).map(|i| leg(i).1).sum();
    let tour = Tour {
        base,
        after: Duration::from_secs_f32(number("VICTYX_TOUR_AFTER", 20.0, 0.0, 3600.0)),
        speed: number("VICTYX_TOUR_SPEED", 20.0, 0.1, 200.0),
        up: number("VICTYX_TOUR_UP", 6.0, 0.0, 500.0),
        laps: (number("VICTYX_TOUR_LAPS", 1.0, 1.0, 1000.0) as u32).max(victyx_core::tune::laps_for(victyx_core::tune::plan().len())),
        length,
    };
    // SAFETY: the caller's promise; `redirect_call` checks that the bytes are that call.
    match unsafe { callhook::redirect_call(base + UPDATE_SITE, base + UPDATE, before_update) } {
        Ok(()) => {
            tracing::info!(
                speed = tour.speed,
                up = tour.up,
                laps = tour.laps,
                metres = tour.length,
                after_s = tour.after.as_secs_f32(),
                "tour: the player will be carried round the loop once the world is up (VICTYX_TOUR)"
            );
            let _ = TOUR.set(tour);
        }
        Err(e) => tracing::warn!("tour: not build 1.0.2.1's frame update, nothing changed: {e:#}"),
    }
}

/// Leg `i` of the loop: its unit direction in the plane and its length.
fn leg(i: usize) -> ([f32; 2], f32) {
    let (a, b) = (ROUTE[i], ROUTE[(i + 1) % ROUTE.len()]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    ([dx / len, dy / len], len)
}

/// The point `metres` along the loop (road level) and the direction of its leg.
fn along(mut metres: f32) -> ([f32; 3], [f32; 2]) {
    for i in 0..ROUTE.len() {
        let (dir, len) = leg(i);
        if metres <= len || i + 1 == ROUTE.len() {
            let (a, b) = (ROUTE[i], ROUTE[(i + 1) % ROUTE.len()]);
            let t = (metres / len).clamp(0.0, 1.0);
            return ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t], dir);
        }
        metres -= len;
    }
    unreachable!("the loop has legs")
}

/// The position's 16 bytes as the title packs them: the cell is the whole 32 m, the
/// local part the rest.
fn pack(world: [f32; 3]) -> [u8; 16] {
    let split = |w: f32| {
        let cell = (f64::from(w) / CELL).trunc();
        ((f64::from(w) - CELL * cell) as f32, cell as i16)
    };
    let ((lx, cx), (ly, cy)) = (split(world[0]), split(world[1]));
    let mut bytes = [0u8; 16];
    bytes[0..4].copy_from_slice(&lx.to_le_bytes());
    bytes[4..8].copy_from_slice(&ly.to_le_bytes());
    bytes[8..12].copy_from_slice(&world[2].to_le_bytes());
    bytes[12..14].copy_from_slice(&cx.to_le_bytes());
    bytes[14..16].copy_from_slice(&cy.to_le_bytes());
    bytes
}

/// The `N` bytes at `at`, or None where they cannot be read.
///
/// Read through the kernel, which fails where a page is missing. Not `VirtualQuery` and a plain
/// read: it walks the pages of the region to say how long it is, and for the region the title's
/// entities are in that took milliseconds of the main thread's frame.
fn bytes_at<const N: usize>(at: usize) -> Option<[u8; N]> {
    let mut out = [0u8; N];
    let mut done = 0usize;
    // SAFETY: the kernel checks the source; `out` holds `N` bytes.
    let read = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const c_void, out.as_mut_ptr().cast(), N, &mut done) };
    (read != 0 && done == N).then_some(out)
}

/// The player's entity, when the global names one whose transform is a rotation: its
/// address and the 64 bytes of the transform.
fn player(base: usize) -> Option<(usize, [u8; 64])> {
    // SAFETY: the global lies in the title's mapped image.
    let entity = unsafe { ((base + PLAYER) as *const u64).read_unaligned() } as usize;
    if entity == 0 || entity % 8 != 0 || entity >= 0x8000_0000_0000 {
        return None;
    }
    let raw: [u8; 64] = bytes_at(entity + TRANSFORM)?;
    let row = |r: usize| -> [f32; 3] {
        std::array::from_fn(|k| f32::from_le_bytes([raw[r * 16 + k * 4], raw[r * 16 + k * 4 + 1], raw[r * 16 + k * 4 + 2], raw[r * 16 + k * 4 + 3]]))
    };
    let unit = |v: [f32; 3]| ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() - 1.0).abs() <= 0.1;
    (unit(row(0)) && unit(row(1)) && unit(row(2))).then_some((entity, raw))
}

/// Whether the entity's table still names one of the setters known.
fn setter_known(base: usize, entity: usize) -> bool {
    let word = |at: usize| bytes_at::<8>(at).map(|b| u64::from_le_bytes(b) as usize);
    // (The entity's first word is its table.)
    let function = word(entity).and_then(|table| word(table.wrapping_add(SETTER_SLOT)));
    function.is_some_and(|f| SETTERS.iter().any(|&s| f == base + s))
}

#[repr(C, align(16))]
struct Matrix([u8; 64]);

/// Sets the entity at `at` on the loop, facing along `dir`.
///
/// # Safety
/// On the title's main thread at a frame boundary, `entity` its player with a known setter.
unsafe fn set(tour: &Tour, entity: usize, raw: &[u8; 64], at: [f32; 3], dir: [f32; 2]) {
    let mut m = Matrix(*raw);
    // right, forward, up for a heading along `dir` (forward = the leg, up = z)
    let rows = [[dir[1], -dir[0], 0.0], [dir[0], dir[1], 0.0], [0.0, 0.0, 1.0f32]];
    for (r, row) in rows.iter().enumerate() {
        for (k, c) in row.iter().enumerate() {
            m.0[r * 16 + k * 4..][..4].copy_from_slice(&c.to_le_bytes());
        }
    }
    m.0[48..].copy_from_slice(&pack([at[0], at[1], at[2] + tour.up]));
    // SAFETY: the title's `Entity_SetMatrix(entity, &matrix, notify, physics, warp)`, as its
    // own callers call it; the matrix is 64 bytes aligned to 16 and lives over the call.
    let setter = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(u64, u64, u64, u64, u64) -> u64>(tour.base + SET_MATRIX) };
    let _ = unsafe { setter(entity as u64, std::ptr::from_ref(&m) as u64, 1, 1, 1) };
}

/// Before each frame's update, on the title's main thread.
unsafe extern "C" fn before_update(_regs: *mut Regs) {
    let Some(tour) = TOUR.get() else { return };
    let Ok(mut state) = STATE.lock() else { return };
    state.frames += 1;
    let frames = state.frames;
    if matches!(state.phase, Phase::Done) {
        return;
    }
    let Some((entity, raw)) = player(tour.base) else {
        if let Phase::Waiting(seen) = &mut state.phase {
            *seen = None;
        }
        return;
    };
    let now = Instant::now();
    let since_last = state.last.replace(now).map(|last| now.duration_since(last).as_secs_f32() * 1e3);
    let State { phase, times, used, .. } = &mut *state;
    match phase {
        Phase::Waiting(seen) => {
            let since = *seen.get_or_insert(now);
            // Never while the first entry's hold leaves the ray-traced passes out
            // (`victyx_gpu::pipeline::first_entry_walks_held`): a lap must measure the whole frame.
            if now.duration_since(since) >= tour.after && victyx_gpu::pipeline::first_entry_walks_held() {
                static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    tracing::info!("tour: waits until the ray-traced passes run (the first entry's hold)");
                }
            } else if now.duration_since(since) >= tour.after {
                if setter_known(tour.base, entity) {
                    tracing::info!(laps = tour.laps, "tour: started");
                    victyx_gpu::overlay::lap_began();
                    tune_lap_begins(0);
                    *phase = Phase::Flying { start: now, lap: 0, lap_start: now, lap_frame: frames };
                } else {
                    tracing::warn!("tour: the player's table names no setter known, nothing done");
                    *phase = Phase::Done;
                }
            }
        }
        Phase::Flying { start, lap, lap_start, lap_frame } => {
            if let Some(ms) = since_last {
                times.push(ms);
            }
            let metres = tour.speed * now.duration_since(*start).as_secs_f32();
            let on_lap = (metres / tour.length) as u32;
            let so_far = Used::now();
            if let (Some(ms), Some(was)) = (since_last.filter(|ms| *ms > SLOW_MS), used.replace(so_far)) {
                tracing::info!(
                    ms = format_args!("{ms:.0}"),
                    metres = format_args!("{:.0}", metres % tour.length),
                    processor_ms = format_args!("{:.0}", so_far.all - was.all),
                    main_thread_ms = format_args!("{:.0}", so_far.main - was.main),
                    pages_in = so_far.faults.wrapping_sub(was.faults),
                    read_kib = (so_far.read - was.read) >> 10,
                    pipelines_made = so_far.pipelines - was.pipelines,
                    pipelines_waited_ms = format_args!("{:.1}", so_far.waited - was.waited),
                    card_wait_ms = format_args!("{:.0}", so_far.longest[0]),
                    line_wait_ms = format_args!("{:.0}", so_far.longest[1]),
                    "tour: slow frame"
                );
            }
            if on_lap > *lap {
                let (secs, n) = (now.duration_since(*lap_start).as_secs_f32(), frames - *lap_frame);
                let over_50_ms = times.iter().filter(|&&ms| ms > 50.0).count();
                let figures = victyx_gpu::overlay::Lap::of(secs, n as u64, times);
                tracing::info!(
                    lap = *lap + 1,
                    of = tour.laps,
                    seconds = secs,
                    frames = n,
                    fps = figures.fps,
                    ms_half = figures.ms_half,
                    ms_99 = figures.ms_99,
                    ms_999 = figures.ms_999,
                    ms_worst = figures.ms_worst,
                    over_50_ms,
                    "tour: lap done"
                );
                tune_lap_done(*lap, figures.fps, figures.ms_99);
                // The lap's card, in the middle of the screen for a while (VIctyx).
                victyx_gpu::overlay::lap_done(figures);
                times.clear();
                (*lap, *lap_start, *lap_frame) = (on_lap, now, frames);
                if on_lap < tour.laps {
                    tune_lap_begins(on_lap);
                }
            }
            if on_lap >= tour.laps {
                tracing::info!("tour: finished, the player is left where the loop ends");
                tune_finished();
                quit_after_tour();
                *phase = Phase::Done;
                return;
            }
            // (the table is looked at again once a second or so)
            if frames % 64 == 0 && !setter_known(tour.base, entity) {
                tracing::warn!("tour: the player's table changed, stopped");
                *phase = Phase::Done;
                return;
            }
            let (at, dir) = along(metres % tour.length);
            // SAFETY: the main thread at a frame boundary; the entity and its setter checked.
            unsafe { set(tour, entity, &raw, at, dir) };
        }
        Phase::Done => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{ROUTE, along, bytes_at, leg, pack};

    #[test]
    fn bytes_are_read_where_there_are_any() {
        let here = 0x1122_3344_5566_7788u64;
        assert_eq!(bytes_at::<8>(&raw const here as usize), Some(here.to_le_bytes()));
        assert_eq!(bytes_at::<8>(8), None);
    }

    #[test]
    fn the_loop_closes_and_a_position_packs_into_cells_of_32_m() {
        let length: f32 = (0..ROUTE.len()).map(|i| leg(i).1).sum();
        assert!((length - 4698.6).abs() < 1.0, "{length}");
        let (start, _) = along(0.0);
        let (end, _) = along(length);
        assert!((start[0] - end[0]).abs() < 0.01 && (start[1] - end[1]).abs() < 0.01);
        let (mid, dir) = along(leg(0).1 + 10.0);
        assert!((dir[0] * dir[0] + dir[1] * dir[1] - 1.0).abs() < 1e-4);
        assert!(mid[1] > ROUTE[1][1]);

        let bytes = pack([-690.2, 170.8, 3.7]);
        let local = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
        let cell = |o: usize| i16::from_le_bytes([bytes[o], bytes[o + 1]]);
        assert_eq!((cell(12), cell(14)), (-21, 5));
        assert!((local(0) - 32.0 * 21.0 + 690.2).abs() < 1e-3 && (local(4) + 32.0 * 5.0 - 170.8).abs() < 1e-3);
        assert_eq!(local(8), 3.7);
    }
}
