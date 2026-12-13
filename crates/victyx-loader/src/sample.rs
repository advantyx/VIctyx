//! `VICTYX_SAMPLE=<start s>,<length s>[,<period ms>]` (VIctyx): a sampling profile of the
//! busiest threads, to say where a frame's processor time goes when the card is not the
//! only limit.
//!
//! `start` seconds after [`sample_on_schedule`] the threads' processor times are read
//! twice, half a second apart, and the [`THREADS`] that used the most are taken. For
//! `length` seconds each of them is then stopped every `period` (2 ms unless given), its
//! stack copied and walked (`crate::stacks`), and let go. At the end one block is logged
//! per thread: its share of a processor, where the innermost frame was (the title's code,
//! this layer, the graphics driver, the system, waiting), the layer's functions that were
//! on the stack most (the innermost of the layer's in each sample), and the title's places
//! that called into the layer most. Another block is logged per render phase ([`by_phase`]):
//! which of its passes ran, and in whose code. Names come from the debug file beside the exe
//! (`victyx.pdb`); without it addresses are given as `module+offset`.
//!
//! A measuring tool: each sample stops a thread for some tens of microseconds, so the
//! frame rate of a sampled stretch is a little lower than without.

use std::collections::HashMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    IMAGEHLP_LINE64, SYMBOL_INFO, SymFromAddr, SymGetLineFromAddr64, SymInitialize, SymSetOptions,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetThreadTimes, OpenThread, THREAD_GET_CONTEXT,
    THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

use crate::crash::locate;
use crate::stacks::{frames_of, name_of};

/// The threads sampled: those that used the most processor time before the sampling.
const THREADS: usize = 24;
/// The title's image is taken to be this long from its base.
const TITLE_SPAN: usize = 0x0900_0000;

/// What the switch asks for: start, length, period.
fn parse(value: &str) -> Option<(Duration, Duration, Duration)> {
    let mut parts = value.split(',').map(|p| p.trim().parse::<f64>().ok());
    let start = parts.next()??;
    let length = parts.next()??;
    let period = parts.next().flatten().unwrap_or(2.0);
    let ok = |v: f64| v.is_finite() && v >= 0.0 && v < 1e6;
    (ok(start) && ok(length) && length > 0.0 && ok(period) && period >= 0.2).then(|| {
        (Duration::from_secs_f64(start), Duration::from_secs_f64(length), Duration::from_secs_f64(period / 1e3))
    })
}

/// Reads `VICTYX_SAMPLE` and, if set, starts the thread that samples. `title`: the base of
/// the title's image.
pub fn sample_on_schedule(title: usize) {
    let Ok(value) = std::env::var("VICTYX_SAMPLE") else { return };
    let Some((start, length, period)) = parse(&value) else {
        tracing::warn!("VICTYX_SAMPLE={value}: not <start s>,<length s>[,<period ms>]; nothing sampled");
        return;
    };
    let _ = std::thread::Builder::new().name("victyx-sample".into()).spawn(move || {
        std::thread::sleep(start);
        run(title, length, period);
    });
}

fn ids() -> Vec<u32> {
    let mut ids = Vec::new();
    // SAFETY: plain queries and a snapshot of this process's threads.
    let (me, process, snapshot) = unsafe { (GetCurrentThreadId(), GetCurrentProcessId(), CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)) };
    if snapshot == INVALID_HANDLE_VALUE {
        return ids;
    }
    // SAFETY: zeroed is a valid THREADENTRY32; its size is set before use.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: `snapshot` is open; `entry` is sized.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process && entry.th32ThreadID != me {
            ids.push(entry.th32ThreadID);
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(snapshot) };
    ids
}

/// The processor time `thread` has used, in 100 ns.
fn used(thread: HANDLE) -> u64 {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut made, mut left, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: writes four FILETIMEs.
    if unsafe { GetThreadTimes(thread, &mut made, &mut left, &mut kernel, &mut user) } == 0 {
        return 0;
    }
    let of = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    of(kernel) + of(user)
}

/// Where a sample's innermost frame was.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Place {
    Title,
    Layer,
    Driver,
    Waiting,
    System,
    Other,
}

const PLACES: [(Place, &str); 6] = [
    (Place::Title, "the title's code"),
    (Place::Layer, "this layer"),
    (Place::Driver, "the graphics driver and D3D12"),
    (Place::Waiting, "waiting"),
    (Place::System, "the system"),
    (Place::Other, "elsewhere"),
];

struct Names {
    title: usize,
    known: HashMap<u64, (String, Place)>,
    symbols: bool,
}

impl Names {
    /// The name of what is at `pc` and the kind of place it is.
    fn of(&mut self, pc: u64) -> &(String, Place) {
        let (title, symbols) = (self.title, self.symbols);
        self.known.entry(pc).or_insert_with(|| {
            let at = pc as usize;
            if at >= title && at < title + TITLE_SPAN {
                return (format!("title+{:#x}", at - title), Place::Title);
            }
            let located = locate(at);
            let module = located.split('+').next().unwrap_or("").to_ascii_lowercase();
            let symbol = if symbols { symbol(pc) } else { None };
            let place = if module.starts_with("victyx") {
                Place::Layer
            } else if ["amdxc", "atidxx", "amdxx", "d3d12", "dxgi", "nvwgf", "nvoglv", "igd", "dxcore", "amd_"].iter().any(|d| module.starts_with(d)) {
                Place::Driver
            } else if module.starts_with("ntdll") || module.starts_with("win32u") || module.starts_with("kernel") {
                match symbol.as_deref() {
                    Some(s) if s.contains("Wait") || s.contains("Delay") || s.contains("Yield") || s.contains("RemoveIoCompletion") => {
                        Place::Waiting
                    }
                    _ => Place::System,
                }
            } else if located.starts_with("0x") {
                Place::Other
            } else {
                Place::System
            };
            (symbol.map_or(located.clone(), |s| format!("{} {s}", located.split('+').next().unwrap_or(""))), place)
        })
    }
}

/// The symbol at `pc`, by the system's symbol handler.
fn symbol(pc: u64) -> Option<String> {
    #[repr(C)]
    struct Info {
        info: SYMBOL_INFO,
        name: [u8; 512],
    }
    // SAFETY: zeroed is a valid SYMBOL_INFO with its name buffer behind it.
    let mut info: Info = unsafe { std::mem::zeroed() };
    info.info.SizeOfStruct = size_of::<SYMBOL_INFO>() as u32;
    info.info.MaxNameLen = 500;
    let mut displacement = 0u64;
    // SAFETY: the handler was initialised for this process; the buffer is sized as said.
    if unsafe { SymFromAddr(GetCurrentProcess(), pc, &mut displacement, &mut info.info) } == 0 {
        return None;
    }
    // SAFETY: the handler wrote `NameLen` bytes of the name (at most `MaxNameLen`) from `Name`.
    let name = unsafe { std::slice::from_raw_parts((&raw const info.info.Name).cast::<u8>(), (info.info.NameLen as usize).min(500)) };
    let mut name = String::from_utf8_lossy(name).into_owned();
    // (A generic function's hash suffix says nothing.)
    if let Some(at) = name.rfind("::h")
        && name.len() - at == 19
    {
        name.truncate(at);
    }
    Some(name)
}

/// The source line at `pc` (`file:line`, the file's last two parts), by the symbol handler.
fn line(pc: u64) -> Option<String> {
    // SAFETY: zeroed is a valid IMAGEHLP_LINE64.
    let mut line: IMAGEHLP_LINE64 = unsafe { std::mem::zeroed() };
    line.SizeOfStruct = size_of::<IMAGEHLP_LINE64>() as u32;
    let mut displacement = 0u32;
    // SAFETY: the handler was initialised for this process; it writes `line`.
    if unsafe { SymGetLineFromAddr64(GetCurrentProcess(), pc, &mut displacement, &mut line) } == 0 || line.FileName.is_null() {
        return None;
    }
    // SAFETY: the handler's NUL-terminated file name, valid until its next call.
    let file = unsafe { std::ffi::CStr::from_ptr(line.FileName.cast()) }.to_string_lossy().into_owned();
    let parts: Vec<&str> = file.rsplit(['\\', '/']).take(2).collect();
    Some(format!("{}:{}", parts.into_iter().rev().collect::<Vec<_>>().join("/"), line.LineNumber))
}

#[derive(Default)]
struct Thread {
    id: u32,
    name: String,
    samples: u64,
    /// By the innermost frame's program counter.
    leaves: HashMap<u64, u64>,
    /// By the innermost frame of this layer's on the stack.
    layer: HashMap<u64, u64>,
    /// By the title's frame that called into the layer (the innermost title frame under a
    /// layer frame).
    callers: HashMap<u64, u64>,
    /// For samples whose innermost frame is in neither the title nor the layer: by that
    /// frame and the innermost frame under it that is the title's or the layer's.
    outer: HashMap<(u64, u64, u64), u64>,
    busy_before: u64,
}

/// Where the title's phase runner comes back to from a render phase's function, by offset in its
/// image: the call's end (build 1.0.2.1).
const PHASE_RETURNS: usize = 0x43c_4591;

/// Where in a phase a sample was: the place in the phase's own function (its call into a pass,
/// or where it stood itself), the innermost frame, and the innermost of the layer's (0: none).
type InPhase = (u64, u64, u64);

/// Finds the render phase in `frames` (innermost first).
fn phase_of(frames: &[u64], title: usize, is_layer: impl Fn(u64) -> bool) -> Option<InPhase> {
    let at = frames.iter().position(|&pc| pc as usize == title + PHASE_RETURNS)?;
    let &inside = frames[..at].last()?;
    let layer = frames[..at].iter().copied().find(|&pc| is_layer(pc)).unwrap_or(0);
    Some((inside, frames[0], layer))
}

/// The start of the title's function `pc` is in, by the image's function table.
fn function_start(title: usize, pc: u64) -> Option<usize> {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;
    let mut base = 0u64;
    // SAFETY: a lookup by address; it writes `base`.
    let mut entry = unsafe { RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut()) }.cast::<u32>().cast_const();
    if entry.is_null() || base as usize != title {
        return None;
    }
    // A long function is listed in parts, each naming the one before it in its unwind data.
    for _ in 0..32 {
        // SAFETY: an entry is three offsets into the image (start, end, unwind data), and the
        // unwind data is four bytes, `codes` pairs of bytes rounded up to even, then, with the
        // chain flag, the entry of the part before.
        unsafe {
            let unwind = (title + entry.add(2).read_unaligned() as usize) as *const u8;
            if unwind.read() >> 3 & 4 == 0 {
                return Some(entry.read_unaligned() as usize);
            }
            let codes = usize::from(unwind.add(2).read());
            entry = unwind.add(4 + 2 * codes.next_multiple_of(2)).cast();
        }
    }
    None
}

/// One block per render phase, the longest first: how much of the time it was being recorded,
/// in whose code, and its passes in the order they stand in the phase's function.
fn by_phase(names: &mut Names, phases: &HashMap<InPhase, u64>, rounds: u64) {
    #[derive(Default)]
    struct Phase {
        samples: u64,
        places: HashMap<Place, u64>,
        passes: std::collections::BTreeMap<u64, (u64, HashMap<Place, u64>)>,
        layer: HashMap<String, u64>,
    }
    let mut by: HashMap<usize, Phase> = HashMap::new();
    for (&(inside, leaf, layer), &count) in phases {
        let start = function_start(names.title, inside).unwrap_or(inside as usize - names.title);
        let place = names.of(leaf).1;
        let phase = by.entry(start).or_default();
        phase.samples += count;
        *phase.places.entry(place).or_default() += count;
        let pass = phase.passes.entry(inside).or_default();
        pass.0 += count;
        *pass.1.entry(place).or_default() += count;
        if layer != 0 {
            *phase.layer.entry(names.of(layer).0.clone()).or_default() += count;
        }
    }
    let shares = |places: &HashMap<Place, u64>, of: u64| {
        let part = |(place, name): &(Place, &str)| places.get(place).map(|&c| format!("{name} {:.0}%", c as f64 * 100.0 / of as f64));
        PLACES.iter().filter_map(part).collect::<Vec<_>>().join(", ")
    };
    let mut by: Vec<(usize, Phase)> = by.into_iter().collect();
    by.sort_by_key(|(start, phase)| (std::cmp::Reverse(phase.samples), *start));
    for (start, phase) in by.iter().take(8) {
        let n = phase.samples;
        let passes: Vec<String> = phase
            .passes
            .iter()
            .filter(|(_, pass)| pass.0 * 100 >= n)
            .map(|(&at, (count, places))| format!("{:.1}% {:#x} ({})", *count as f64 * 100.0 / n as f64, at as usize - names.title, shares(places, *count)))
            .collect();
        let mut layer: Vec<(&String, &u64)> = phase.layer.iter().collect();
        layer.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let layer: Vec<String> = layer.iter().take(16).map(|(name, count)| format!("{:.1}% {name}", **count as f64 * 100.0 / n as f64)).collect();
        tracing::info!(
            "sample: phase {start:#x}: recorded in {:.1}% of the rounds, {n} samples: {}. Its passes, in the order of its code: {}. \
             The layer's innermost functions: {}",
            n as f64 * 100.0 / rounds.max(1) as f64,
            shares(&phase.places, n),
            passes.join("; "),
            layer.join("; ")
        );
    }
}

fn run(title: usize, length: Duration, period: Duration) {
    // The busiest threads over half a second.
    let open = |id: u32| {
        // SAFETY: opens a thread of our own process.
        unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, id) }
    };
    let mut handles: Vec<(u32, HANDLE, u64)> =
        ids().into_iter().map(|id| (id, open(id))).filter(|(_, h)| !h.is_null()).map(|(id, h)| (id, h, used(h))).collect();
    std::thread::sleep(Duration::from_millis(500));
    for h in &mut handles {
        h.2 = used(h.1).saturating_sub(h.2);
    }
    handles.sort_by_key(|h| std::cmp::Reverse(h.2));
    for (_, handle, _) in handles.iter().skip(THREADS) {
        // SAFETY: we opened it.
        unsafe { CloseHandle(*handle) };
    }
    handles.truncate(THREADS);
    let mut threads: Vec<Thread> =
        handles.iter().map(|&(id, h, busy)| Thread { id, name: name_of(h), busy_before: busy, ..Thread::default() }).collect();
    let before: Vec<u64> = handles.iter().map(|h| used(h.1)).collect();
    tracing::info!(
        "sample (VICTYX_SAMPLE): {} threads for {:.0} s every {:.1} ms",
        threads.len(),
        length.as_secs_f64(),
        period.as_secs_f64() * 1e3
    );
    let (layer_lo, layer_hi) = module_range(run as *const () as usize);
    let start = Instant::now();
    let mut rounds = 0u64;
    // Each round's innermost frames, a thread each (0: none taken), and beside each the innermost
    // frame of the title's or the layer's under it: for what runs together ([`together`]).
    let mut log: Vec<Vec<(u64, u64)>> = Vec::new();
    let mut phases: HashMap<InPhase, u64> = HashMap::new();
    while start.elapsed() < length {
        let round = Instant::now();
        let mut row = vec![(0u64, 0u64); threads.len()];
        for (n, (thread, &(_, handle, _))) in threads.iter_mut().zip(&handles).enumerate() {
            let (frames, _) = frames_of(handle);
            let Some(&leaf) = frames.first() else { continue };
            row[n] = (leaf, frames.iter().copied().find(|&pc| (pc as usize) >= layer_lo && (pc as usize) < layer_hi || (pc as usize) >= title && (pc as usize) < title + TITLE_SPAN).unwrap_or(0));
            thread.samples += 1;
            *thread.leaves.entry(leaf).or_default() += 1;
            let is_layer = |pc: u64| (pc as usize) >= layer_lo && (pc as usize) < layer_hi;
            let is_title = |pc: u64| (pc as usize) >= title && (pc as usize) < title + TITLE_SPAN;
            if let Some(place) = phase_of(&frames, title, is_layer) {
                *phases.entry(place).or_default() += 1;
            }
            if !is_layer(leaf) && !is_title(leaf) {
                let at = frames.iter().position(|&pc| is_layer(pc) || is_title(pc));
                let outer = at.map_or(0, |at| frames[at]);
                // (From the layer two frames further out, past the lock's own slow path; from the
                // title its caller, which says whose wait a shared wait routine is in.)
                let step = if is_layer(outer) { 2 } else { 1 };
                let above = at.and_then(|at| frames.get(at + step)).copied().unwrap_or(0);
                *thread.outer.entry((leaf, outer, above)).or_default() += 1;
            }
            if let Some(at) = frames.iter().position(|&pc| is_layer(pc)) {
                *thread.layer.entry(frames[at]).or_default() += 1;
                if let Some(&caller) = frames[at..].iter().find(|&&pc| is_title(pc)) {
                    *thread.callers.entry(caller).or_default() += 1;
                }
            }
        }
        log.push(row);
        rounds += 1;
        std::thread::sleep(period.saturating_sub(round.elapsed()));
    }
    let took = start.elapsed().as_secs_f64();
    let after: Vec<u64> = handles.iter().map(|h| used(h.1)).collect();
    for (_, handle, _) in &handles {
        // SAFETY: we opened it.
        unsafe { CloseHandle(*handle) };
    }
    // Names, now that no thread is stopped.
    // SAFETY: the symbol handler for this process, its modules listed by it.
    let symbols = unsafe {
        SymSetOptions(0x2 | 0x4 | 0x10); // undecorated names, deferred loads, lines
        SymInitialize(GetCurrentProcess(), std::ptr::null(), 1) != 0
    };
    let mut names = Names { title, known: HashMap::new(), symbols };
    tracing::info!(
        "sample: {rounds} rounds in {took:.1} s ({:.2} ms a round); names from the debug file: {}",
        took * 1e3 / rounds.max(1) as f64,
        if symbols { "yes" } else { "no" }
    );
    for (i, thread) in threads.iter().enumerate() {
        let n = thread.samples.max(1) as f64;
        let share = after[i].saturating_sub(before[i]) as f64 / 1e7 / took;
        // By place, and by name (samples at different addresses of one function added up).
        let mut places: HashMap<Place, u64> = HashMap::new();
        let mut leaves: HashMap<String, u64> = HashMap::new();
        for (&pc, &count) in &thread.leaves {
            let (name, place) = names.of(pc).clone();
            *places.entry(place).or_default() += count;
            *leaves.entry(name).or_default() += count;
        }
        let top = |map: HashMap<String, u64>, most: usize| {
            let mut all: Vec<(String, u64)> = map.into_iter().collect();
            all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            all.into_iter().take(most).map(|(name, count)| format!("{:.1}% {name}", count as f64 * 100.0 / n)).collect::<Vec<_>>().join("; ")
        };
        let by_name = |names: &mut Names, map: &HashMap<u64, u64>| {
            let mut out: HashMap<String, u64> = HashMap::new();
            for (&pc, &count) in map {
                *out.entry(names.of(pc).0.clone()).or_default() += count;
            }
            out
        };
        let in_layer: u64 = thread.layer.values().sum();
        let layer_names = by_name(&mut names, &thread.layer);
        let caller_names = by_name(&mut names, &thread.callers);
        let mut waits: HashMap<String, u64> = HashMap::new();
        for (&(leaf, outer, above), &count) in &thread.outer {
            if names.of(leaf).1 == Place::Waiting {
                let name = if outer == 0 {
                    "(no title or layer frame)".to_string()
                } else if above != 0 {
                    format!("{} <- {}", names.of(outer).0.clone(), names.of(above).0.clone())
                } else {
                    names.of(outer).0.clone()
                };
                *waits.entry(name).or_default() += count;
            }
        }
        let places: Vec<String> = PLACES
            .iter()
            .filter_map(|(place, name)| places.get(place).map(|&c| format!("{name} {:.1}%", c as f64 * 100.0 / n)))
            .collect();
        tracing::info!(
            "sample: thread {} \"{}\": {:.0}% of a processor ({:.0}% before); {} samples, innermost frame in: {}. Innermost \
             frames: {}. The layer was on the stack in {:.1}% of samples; its innermost function there: {}. The title's \
             calls into the layer: {}. Waiting, by the title's or the layer's frame that waits: {}",
            thread.id,
            thread.name,
            share * 100.0,
            thread.busy_before as f64 / 1e7 / 0.5 * 100.0,
            thread.samples,
            places.join(", "),
            top(leaves, 10),
            in_layer as f64 * 100.0 / n,
            top(layer_names, 14),
            top(caller_names, 8),
            top(waits, 10),
        );
    }
    together(&mut names, &threads, &log);
    by_phase(&mut names, &phases, rounds);
    // The layer's own lines the threads stood on most, all threads together.
    if symbols {
        let mut lines: HashMap<String, u64> = HashMap::new();
        let mut all = 0u64;
        for thread in &threads {
            all += thread.samples;
            for (&pc, &count) in &thread.leaves {
                if (pc as usize) >= layer_lo && (pc as usize) < layer_hi {
                    let function = names.of(pc).0.clone();
                    let function = function.strip_prefix("victyx-engine.exe ").unwrap_or(&function).to_string();
                    let at = line(pc).unwrap_or_else(|| "?".into());
                    *lines.entry(format!("{at} ({function})")).or_default() += count;
                }
            }
        }
        let mut lines: Vec<(String, u64)> = lines.into_iter().collect();
        lines.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let total: u64 = lines.iter().map(|l| l.1).sum();
        tracing::info!(
            "sample: the layer's own code was the innermost frame in {:.1}% of all {all} samples; its lines, as a share of those: {}",
            total as f64 * 100.0 / all.max(1) as f64,
            lines.iter().take(40).map(|(name, count)| format!("{:.1}% {name}", *count as f64 * 100.0 / total.max(1) as f64)).collect::<Vec<_>>().join("; ")
        );
    }
}

/// How many of the sampled threads ran at once, as shares of the rounds, and what ran when few
/// did. No thread near a whole processor does not say the frame is not held by the processor:
/// a frame made in turns (one thread, then eight, then one) is as long as its turns together.
/// The rounds where one or two threads ran alone name the turns that nothing else shortens.
/// (The threads are stopped one after another within a round, so "at once" is within that.)
fn together(names: &mut Names, threads: &[Thread], log: &[Vec<(u64, u64)>]) {
    let rounds = log.len().max(1) as f64;
    let mut by_count = vec![0u64; threads.len() + 1];
    // With one, two or three running: by the thread and what it was in.
    let mut alone: [HashMap<String, u64>; 3] = Default::default();
    let mut ran = vec![0u64; threads.len()];
    for row in log {
        let running: Vec<usize> = (0..row.len()).filter(|&n| row[n].0 != 0 && names.of(row[n].0).1 != Place::Waiting).collect();
        by_count[running.len()] += 1;
        for &n in &running {
            ran[n] += 1;
        }
        if (1..=3).contains(&running.len()) {
            for &n in &running {
                let (leaf, owner) = row[n];
                let (name, place) = names.of(leaf).clone();
                // The driver's and the system's code by who called it.
                let what = if matches!(place, Place::Title | Place::Layer) || owner == 0 {
                    name
                } else {
                    format!("{} <- {}", name.split(' ').next().unwrap_or(""), names.of(owner).0)
                };
                *alone[running.len() - 1].entry(format!("T{} {}", threads[n].id, what.strip_prefix("victyx-engine.exe ").unwrap_or(&what))).or_default() += 1;
            }
        }
    }
    let shares: Vec<String> = by_count
        .iter()
        .enumerate()
        .filter(|&(_, &c)| c > 0)
        .map(|(n, &c)| format!("{n}: {:.1}%", c as f64 * 100.0 / rounds))
        .collect();
    let mean = by_count.iter().enumerate().map(|(n, &c)| n as f64 * c as f64).sum::<f64>() / rounds;
    tracing::info!("sample: threads running at once (of the {} sampled), as shares of the rounds: {}; {mean:.2} on average", threads.len(), shares.join(", "));
    for (n, found) in alone.into_iter().enumerate() {
        let among = by_count[n + 1].max(1) as f64 * (n + 1) as f64;
        let mut found: Vec<(String, u64)> = found.into_iter().collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        tracing::info!(
            "sample: with {} running ({:.1}% of the rounds), what ran: {}",
            n + 1,
            by_count[n + 1] as f64 * 100.0 / rounds,
            found.iter().take(28).map(|(name, c)| format!("{:.1}% {name}", *c as f64 * 100.0 / among)).collect::<Vec<_>>().join("; ")
        );
    }
    let per: Vec<String> = threads.iter().zip(&ran).map(|(t, &r)| format!("T{} {:.0}%", t.id, r as f64 * 100.0 / rounds)).collect();
    tracing::info!("sample: share of the rounds each thread ran in: {}", per.join(", "));
}

/// The bounds of the module `address` is in.
fn module_range(address: usize) -> (usize, usize) {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid; the call reads bookkeeping only.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { VirtualQuery(address as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
        return (0, 0);
    }
    let base = info.AllocationBase as usize;
    let mut end = base;
    loop {
        // SAFETY: as above.
        if unsafe { VirtualQuery(end as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0
            || info.AllocationBase as usize != base
        {
            break;
        }
        end = info.BaseAddress as usize + info.RegionSize;
    }
    (base, end)
}

#[cfg(test)]
mod tests {
    use super::{PHASE_RETURNS, parse, phase_of};
    use std::time::Duration;

    #[test]
    fn a_phase_is_the_frame_under_the_runners_call() {
        let title = 0x1_4000_0000;
        let runner = (title + PHASE_RETURNS) as u64;
        let is_layer = |pc: u64| pc < 100;
        // The driver under the layer under a pass under the phase.
        assert_eq!(phase_of(&[900, 7, 8, 500, 600, runner, 1], title, is_layer), Some((600, 900, 7)));
        // In the phase's own code.
        assert_eq!(phase_of(&[600, runner, 1], title, is_layer), Some((600, 600, 0)));
        // The layer under the runner's caller is not the phase's.
        assert_eq!(phase_of(&[500, 600, runner, 8], title, is_layer), Some((600, 500, 0)));
        assert_eq!(phase_of(&[7, 500, 600], title, is_layer), None);
        assert_eq!(phase_of(&[runner, 1], title, is_layer), None);
    }

    #[test]
    fn the_switch_is_start_length_and_an_optional_period() {
        assert_eq!(parse("60,20"), Some((Duration::from_secs(60), Duration::from_secs(20), Duration::from_millis(2))));
        assert_eq!(parse("0, 5, 1"), Some((Duration::ZERO, Duration::from_secs(5), Duration::from_millis(1))));
        assert_eq!(parse("60"), None);
        assert_eq!(parse("60,0"), None);
        assert_eq!(parse("a,b"), None);
    }
}
