//! The small performance panel, VIctyx's medium one ([`card`]) and its large one ([`detail`]), painted: the frame thread only records frame times ([`frame`]); a
//! thread of its own paints the panel twice a second (GDI, Windows' own fonts) into a picture the
//! overlay blends over the output. The drawing is the author's own, ported from his panels for
//! VIctory and Darner (`painted/*`).

pub(super) mod result;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use victyx_ui::{Snapshot, canvas, capsule as hud, card, detail, small, straight};

/// The output's size the panel was last asked for, as `width << 32 | height` (0: not yet).
static OUTPUT: AtomicU64 = AtomicU64::new(0);

/// The frames recorded while the panel shows: VIctyx's meter (`victyx_ui::meter`), with the clock
/// it is told the time by and the thread its pictures are painted on.
struct Recorder {
    start: Instant,
    meter: victyx_ui::meter::Meter,
    /// The presents' count at the last paint, and all counted since the record began (a count
    /// that began anew between two paints adds none).
    presents: super::perf::PresentCount,
    presented: u64,
    /// What held the rate at each picture of the last minute, for the large panel.
    course: detail::Course,
    /// The threads' processor times, read about once a second while the large panel shows.
    threads: victyx_ui::threads::Watch,
    /// The size the record was last painted for: at another it is painted at once.
    size: super::perf::Size,
    to_paint: Sender<Snapshot>,
}

/// Whether the panel at `size` is one painted here: the small one and the large one, and the
/// medium one unless the plain panels are asked for (`VICTYX_PANEL_PLAIN=1`: the rows of text).
pub(super) fn paints(size: super::perf::Size) -> bool {
    use super::perf::Size;
    matches!(size, Size::Small | Size::Large) || (size == Size::Medium && !plain())
}

static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);

/// The processor time each of this process's threads has used so far (100 ns), for
/// `victyx_ui::threads`: a snapshot of the threads and a query of each, about a tenth of a
/// millisecond for the title's hundred, asked once a second and only with the large panel on.
#[cfg(windows)]
fn threads_used() -> Vec<victyx_ui::threads::Used> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
    use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    let mut used = Vec::new();
    // SAFETY: a plain query and a snapshot of the system's threads, closed below.
    let (process, snapshot) = unsafe { (GetCurrentProcessId(), CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)) };
    if snapshot == INVALID_HANDLE_VALUE {
        return used;
    }
    // SAFETY: zeroed is a valid THREADENTRY32; its size is set before use.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: `snapshot` is open and `entry` sized.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process {
            // SAFETY: opens a thread of ours by its id for a query; closed right after.
            let thread = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, entry.th32ThreadID) };
            if !thread.is_null() {
                let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
                let (mut made, mut left, mut kernel, mut user) = (zero, zero, zero, zero);
                // SAFETY: writes four FILETIMEs; the handle is ours.
                if unsafe { GetThreadTimes(thread, &mut made, &mut left, &mut kernel, &mut user) } != 0 {
                    let of = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
                    used.push((entry.th32ThreadID, of(kernel) + of(user)));
                }
                // SAFETY: we opened it.
                unsafe { CloseHandle(thread) };
            }
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(snapshot) };
    used
}

#[cfg(not(windows))]
fn threads_used() -> Vec<victyx_ui::threads::Used> {
    Vec::new()
}

/// One of the title's frames reached the host's present, while a painted panel shows.
pub(super) fn frame(presents: super::perf::PresentCount) {
    let mut held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    // The size is read again under the lock that hiding the panel takes: a present that read it
    // before F9 turned the panel off must not make a record (and a thread) anew.
    let size = super::perf::size();
    if !paints(size) {
        return;
    }
    let r = held.get_or_insert_with(|| Recorder {
        start: Instant::now(),
        meter: victyx_ui::meter::Meter::new(0),
        presents,
        presented: 0,
        course: detail::Course::default(),
        threads: victyx_ui::threads::Watch::default(),
        size,
        to_paint: painter(),
    });
    if r.size != size {
        r.size = size;
        r.meter.due_now();
    }
    let now = r.start.elapsed().as_secs_f64() * 1000.0;
    if !r.meter.frame(now) {
        return;
    }
    let snapshot = r.snapshot(now, presents);
    let _ = r.to_paint.send(snapshot);
}

/// F9 or the menu changed the panel's size to `size`: the record goes with the panel.
pub(super) fn sized(size: super::perf::Size) {
    // Under the record's lock, with the painting thread's showing the picture: what it paints for
    // the size left is not shown after this.
    let mut held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
    if !paints(size) {
        *held = None;
    }
    if size == super::perf::Size::Off {
        super::hide_corner();
    }
}

impl Recorder {
    fn snapshot(&mut self, now: f64, presents: super::perf::PresentCount) -> Snapshot {
        // Rates over the last paint's while.
        let since = presents.since(self.presents);
        self.presents = presents;
        self.presented += since.unwrap_or(0);
        let rates = self.meter.read(now, self.presented);
        let (title, screen) = (rates.title, since.map(|_| rates.presented));
        let lows = super::perf::frame_lows(self.meter.times());
        let (times, _, amd) = super::perf::generation();
        let (_, height) = output();
        let busy = super::perf::busy();
        let medium = self.size == super::perf::Size::Medium;
        let large = self.size == super::perf::Size::Large;
        let graph = if large {
            detail::GRAPH_FRAMES
        } else if medium {
            card::GRAPH_FRAMES
        } else {
            hud::GRAPH_FRAMES
        };
        // (Kept at every size: the large panel opened later shows the minute before it.)
        self.course.add(busy.filter(|_| title > 0.0).map(|busy| super::perf::held_by(title as f32, busy, crate::frame::cap())));
        Snapshot {
            fps: title,
            frame_ms: if title > 0.0 { 1000.0 / title } else { 0.0 },
            low1_fps: lows.map_or(0.0, |[ms, _, _]| 1000.0 / f64::from(ms)),
            generation: (times, amd),
            // `PRESENTS` tracks NGX and Streamline; AMD's proxy uses DXGI's `GetLastPresentCount()`.
            screen_fps: if times > 1 { screen.unwrap_or(title) } else { title },
            counted: lows.is_some(),
            height,
            recent: self.meter.recent(graph),
            busy,
            more: medium.then(|| more_now(title, busy, lows)),
            detail: large.then(|| {
                let at = Instant::now();
                if self.threads.due(at) {
                    self.threads.read(at, threads_used());
                }
                detail::Detail {
                    lows,
                    falls: detail::falls(self.meter.times()),
                    course: self.course.all(),
                    busiest: self.threads.load().map(|l| l.busiest),
                }
            }),
            style: victyx_ui::Style {
                scale: super::panels::scale(),
                opacity: super::panels::opacity(),
                small_detail: super::panels::shows(super::panels::Part::SmallDetail),
            },
        }
    }
}

/// The medium panel's further figures of the moment, for a rate of `fps` with the card busy
/// `busy` percent and the slow tail `lows`: gathered here, painted by `victyx_ui::card`.
fn more_now(fps: f64, busy: Option<f32>, lows: Option<[f32; 3]>) -> card::More {
    let vram = crate::host::host().and_then(|h| h.video_memory_groups()).map(|g| {
        let target = crate::cardmem::figures().map_or(g[0][0], |f| f.target());
        [g[0][1], target, g[0][0]]
    });
    let [made, loaded, making, waiting] = crate::pipeline::host_counts();
    card::More {
        lows,
        held: busy.filter(|_| fps > 0.0).map(|busy| super::perf::held_by(fps as f32, busy, crate::frame::cap())),
        commit: crate::host::private_bytes(),
        vram,
        pipelines: made + loaded,
        compiling: (waiting > 0).then(|| (making, waiting.saturating_sub(making))),
        auto_size: crate::adaptive::chosen(),
    }
}

fn output() -> (u32, u32) {
    match OUTPUT.load(Ordering::Relaxed) {
        0 => (1920, 1080),
        v => ((v >> 32) as u32, v as u32),
    }
}

/// A painted picture: its size and straight-alpha pixels.
type Strip = Arc<(u32, u32, Vec<[u8; 4]>)>;

/// Starts the painting thread; it ends when the recorder (the sender) goes.
fn painter() -> Sender<Snapshot> {
    let (to, from) = std::sync::mpsc::channel::<Snapshot>();
    let _ = std::thread::Builder::new()
        .name("victyx-perf-panel".into())
        .spawn(move || paint_loop(from));
    to
}

fn paint_loop(from: Receiver<Snapshot>) {
    while let Ok(mut s) = from.recv() {
        // Only the newest.
        while let Ok(newer) = from.try_recv() {
            s = newer;
        }
        if RECORDER.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            continue;
        }
        let canvas = picture(&s);
        let strip = Arc::new((canvas.w, canvas.h, straight(&canvas.px)));
        // Under the record's lock, which a change of size takes: a picture made as the panel is
        // hidden is not shown after.
        let held = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
        let size = super::perf::size();
        // (And one made for the size left is not shown at the next.)
        let made_for = match (&s.more, &s.detail) {
            (_, Some(_)) => super::perf::Size::Large,
            (Some(_), None) => super::perf::Size::Medium,
            (None, None) => super::perf::Size::Small,
        };
        if held.is_some() && paints(size) && made_for == size {
            super::show_painted_in_corner(shows(strip));
        }
    }
}

/// Whether the small panel is the plain line of before (`VICTYX_PANEL_PLAIN=1`), not VIctyx's capsule.
pub(super) fn plain() -> bool {
    static PLAIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PLAIN.get_or_init(|| std::env::var_os("VICTYX_PANEL_PLAIN").is_some_and(|v| v == "1"))
}

/// The small panel's picture of `s`: VIctyx's capsule on its own ground, or the plain line over
/// the menu's shade.
fn picture(s: &Snapshot) -> canvas::Canvas {
    if let Some(d) = &s.detail {
        detail::paint(s, d, s.height)
    } else if let Some(more) = &s.more {
        card::paint(s, more, s.height)
    } else if plain() {
        let mut canvas = small::paint(s, s.height);
        shade(&mut canvas.px, canvas.w, |_| 0.9 * super::panels::opacity());
        canvas
    } else {
        hud::paint(s, s.height)
    }
}

/// The background's colour gradient under a premultiplied picture `w` wide, `strength(row)` (0 to
/// 1) at each row.
fn shade(px: &mut [u8], w: u32, strength: impl Fn(usize) -> f32) {
    // The colour chosen in the menu, at the picture's corners (top left, top right, bottom left,
    // bottom right).
    let colour = super::panels::background();
    let rows = px.len() / (w as usize * 4).max(1);
    for (y, row) in px.chunks_exact_mut((w * 4) as usize).enumerate() {
        let s = strength(y).clamp(0.0, 1.0);
        if s <= 0.0 {
            continue;
        }
        let fy = y as f32 / rows.max(2).saturating_sub(1) as f32;
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let fx = x as f32 / w.max(2).saturating_sub(1) as f32;
            let a = f32::from(p[3]) / 255.0;
            let under = s * (1.0 - a);
            for i in 0..3 {
                let top = colour[0][i] + (colour[1][i] - colour[0][i]) * fx;
                let bottom = colour[2][i] + (colour[3][i] - colour[2][i]) * fx;
                let at = top + (bottom - top) * fy;
                p[i] = (f32::from(p[i]) + under * at).round().min(255.0) as u8;
            }
            p[3] = ((a + under) * 255.0).round() as u8;
        }
    }
}

/// A painter for the overlay giving `strip`, if it was painted for that output.
fn shows(strip: Strip) -> super::Painter {
    let painted_for = output();
    Arc::new(move |w, h| {
        OUTPUT.store((u64::from(w) << 32) | u64::from(h), Ordering::Relaxed);
        // (Whether it fits is the overlay's to say, once squeezed as the picture is.)
        ((w, h) == painted_for && strip.1 > 0).then(|| (strip.0, strip.1, strip.2.clone()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorder with `frames` counted frames in its last minute, as 10 ms ones.
    fn recorder_with(frames: usize) -> Recorder {
        let (to_paint, _) = std::sync::mpsc::channel();
        let mut meter = victyx_ui::meter::Meter::new(0);
        for i in 0..frames {
            meter.put(i as f64, 10.0);
        }
        Recorder { start: Instant::now(), meter, presents: super::super::perf::PresentCount::Layer(0), presented: 0, course: detail::Course::default(), threads: victyx_ui::threads::Watch::default(), size: super::super::perf::Size::Small, to_paint }
    }

    /// The 1 % low is shown from 100 frames and includes the whole slow tail.
    #[test]
    fn low_needs_enough_frames() {
        let zero = super::super::perf::PresentCount::Layer(0);
        assert!(!recorder_with(0).snapshot(1000.0, zero).counted);
        assert!(!recorder_with(1).snapshot(1000.0, zero).counted);
        assert!(!recorder_with(99).snapshot(1000.0, zero).counted);
        assert!(recorder_with(100).snapshot(1000.0, zero).counted);
        let mut r = recorder_with(200);
        r.meter.set(0, 90.0);
        assert_eq!(r.snapshot(2000.0, zero).low1_fps, 20.0);
    }

    /// The panel over a grey picture, at several screens' sizes, written where
    /// `VICTYX_PANEL_PICTURES` says (nothing is written without it).
    #[test]
    fn pictures() {
        let Some(dir) = std::env::var_os("VICTYX_PANEL_PICTURES") else {
            return;
        };
        for (w, h) in [
            (1280u32, 720u32),
            (1920, 1080),
            (2560, 1440),
            (3840, 2160),
            (2560, 1600),
        ] {
            let s = Snapshot {
                fps: 60.0,
                frame_ms: 16.7,
                low1_fps: 56.0,
                generation: (2, false),
                screen_fps: 120.0,
                counted: true,
                height: h,
                recent: (0..60).map(|i| if i % 17 == 3 { 31.0 } else { 16.0 + (i % 5) as f32 }).collect(),
                busy: Some(97.0),
                more: None,
                detail: None,
                style: victyx_ui::Style::default(),
            };
            let canvas = hud::paint(&s, h);
            let shown = straight(&canvas.px);
            let mut px = vec![[70u8, 80, 90]; (w * h) as usize];
            let (x0, y0) =
                super::super::panels::place((canvas.w, canvas.h), (w, h), super::super::Drawing { left: 0, top: 0, width: w, height: h }, (14 * h).div_ceil(941));
            for y in 0..canvas.h.min(h.saturating_sub(y0)) {
                for x in 0..canvas.w.min(w.saturating_sub(x0)) {
                    let [r, g, b, a] = shown[(y * canvas.w + x) as usize];
                    let d = &mut px[((y0 + y) * w + x0 + x) as usize];
                    let mix = |o: u8, c: u8| {
                        ((u32::from(c) * u32::from(a) + u32::from(o) * (255 - u32::from(a))) / 255)
                            as u8
                    };
                    *d = [mix(d[0], r), mix(d[1], g), mix(d[2], b)];
                }
            }
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            out.extend(px.iter().flatten());
            std::fs::write(
                std::path::Path::new(&dir).join(format!("small-{w}x{h}.ppm")),
                out,
            )
            .expect("written");
        }
    }
}
