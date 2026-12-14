//! VIctyx's medium performance panel: a card in the capsule's colours ([`crate::capsule`]), read from
//! the top down in the order a player asks. How fast (the rate, large, and the frame time); how
//! even (a graph of the last frames, then the slow tail: the 1 % and 0.1 % lows and the longest
//! frame, a tile each); why not faster (what holds the rate: the card, the processor or the frame
//! cap); and how much room is left (the card's busy share and its memory as meters, the target
//! the layer keeps under marked on the memory's).
//!
//! The rows of text it stands in for (the engine's `overlay::perf` `Sampler`, still there with
//! `VICTYX_PANEL_PLAIN=1`) gave the same figures as a table; here each kind of figure has its own
//! form, and what is wrong stands out without reading: a tall orange bar, a meter that is full.

use crate::held::Held;
use crate::canvas::{Align, Canvas, FIGURES};
use crate::capsule::{BRIGHT, LABEL, ORANGE, gradient, round_box};
use crate::kit;
use crate::snapshot::Snapshot;
use crate::small::scale;

/// The card's width and the room inside its edge, in reference units.
const WIDE: f32 = 352.0;
const PAD: f32 = 18.0;
/// The frames the graph has bars for: two units a bar across the graph's inside.
pub const GRAPH_FRAMES: usize = 146;

/// What the card shows beyond the capsule's figures, read when the snapshot is taken.
#[derive(Clone, Default)]
pub struct More {
    /// The last minute's slow tail, as frame times (ms): the slowest hundredth, the slowest
    /// thousandth, the longest.
    pub lows: Option<[f32; 3]>,
    /// What holds the rate, where the card's share is known.
    pub held: Option<Held>,
    /// The process's committed memory, bytes.
    pub commit: u64,
    /// The card's memory, bytes: in use, the layer's target, the budget.
    pub vram: Option<[u64; 3]>,
    /// Host pipelines made or loaded so far; and while any is being made, those being made and
    /// those queued behind them.
    pub pipelines: u64,
    pub compiling: Option<(u64, u64)>,
    /// The render size the engine chose, by its settings name, while it chooses (the engine's `adaptive`).
    pub auto_size: Option<&'static str>,
}

/// A text with its middle at `mid` (reference units): a figure (Bahnschrift, semibold) or a
/// label; returns its width in reference units.
pub fn write(c: &mut Canvas, x: f32, mid: f32, size: f32, figure: bool, colour: [u8; 3], text: &str) -> f32 {
    let k = c.k;
    // (A small figure is drawn larger than the size asked and sits a little lower in its cell:
    // `Canvas::text`.)
    let (drawn, lift, weight) = match figure {
        true if size <= 18.0 => (size * FIGURES, 1.5, 600),
        true => (size, 1.5, 600),
        false => (size, -0.5, 400),
    };
    c.text(x * k, (mid - lift - drawn * 0.62) * k, size * k, weight, colour, 1.0, Align::Left, text) / k
}

/// A text ending at `right`.
pub fn write_to(c: &mut Canvas, scratch: &mut Canvas, right: f32, mid: f32, size: f32, figure: bool, colour: [u8; 3], text: &str) -> f32 {
    let wide = write(scratch, 0.0, 24.0, size, figure, colour, text);
    write(c, right - wide, mid, size, figure, colour, text);
    wide
}

/// A figure and its unit after it, from `x`; returns the width of both.
fn figure_and_unit(c: &mut Canvas, x: f32, mid: f32, size: f32, colour: [u8; 3], figure: &str, unit: &str) -> f32 {
    let wide = write(c, x, mid, size, true, colour, figure);
    wide + 4.0 + write(c, x + wide + 4.0, mid + size * 0.08, size * 0.62, false, LABEL, unit)
}

/// A box of reference units.
pub fn area(c: &mut Canvas, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, alpha: f32, colour: impl Fn(f32, f32) -> [u8; 3]) {
    let k = c.k;
    round_box(c, (x0 * k, y0 * k, x1 * k, y1 * k), r * k, alpha, colour);
}

/// Bytes as gigabytes with one decimal.
fn gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1u64 << 30) as f64)
}

/// A frame time as the rate it is (a frame of no time has none).
pub fn rate(ms: f32) -> String {
    if ms > 0.0 { format!("{:.0}", 1000.0 / ms) } else { "--".to_owned() }
}

/// The card for a screen `height` high: a premultiplied picture with its own ground.
pub fn paint(s: &Snapshot, m: &More, height: u32) -> Canvas {
    let k = scale(height) * s.style.scale;
    let solid = (0.6 + 0.35 * s.style.opacity).min(0.95);
    let text = |key: &str| victyx_core::i18n::text(key).to_string();

    // The rows' places, top down.
    let graph_at = 72.0f32;
    let mut y = graph_at + 10.0 + 56.0 + 12.0;
    let held_at = m.held.map(|_| {
        y += 34.0;
        y - 34.0
    });
    let busy_at = s.busy.map(|_| {
        y += 30.0;
        y - 30.0
    });
    let vram_at = m.vram.map(|_| {
        y += 30.0;
        y - 30.0
    });
    let foot_at = y + 2.0;
    y += 24.0;
    let size_at = m.auto_size.map(|_| {
        y += 20.0;
        y - 20.0
    });
    let compiling_at = m.compiling.map(|_| {
        y += 20.0;
        y - 20.0
    });
    let tall = y + 12.0;

    let (w, h) = ((WIDE * k).ceil() as u32, (tall * k).ceil() as u32);
    let mut out = Canvas::new(w, h);
    out.k = k;
    let mut scratch = Canvas::new((460.0 * k).ceil() as u32, (48.0 * k).ceil() as u32);
    scratch.k = k;
    kit::ground(&mut out, 14.0, solid);

    // How fast and how even: the large panel's head and graph.
    crate::detail::head(&mut out, &mut scratch, s, m.lows, (PAD, WIDE - PAD));
    crate::detail::frame_graph(&mut out, &mut scratch, &s.recent, GRAPH_FRAMES, (PAD, WIDE - PAD), graph_at, 56.0);

    // Why not faster: the bottleneck as a tag.
    if let (Some(at), Some(held)) = (held_at, m.held) {
        let x = write(&mut out, PAD, at + 13.0, 10.5, false, LABEL, &text("perf.held_by")) + 10.0;
        let word = text(held.key());
        let wide = write(&mut scratch, 0.0, 24.0, 13.0, true, BRIGHT, &word) + 22.0 + kit::LEAN;
        kit::tag(&mut out, &mut scratch, PAD + x + wide, at + 13.0, "", &word, crate::detail::held_colour(Some(held)));
    }

    // How much room is left: the card's time and its memory.
    if let (Some(at), Some(busy)) = (busy_at, s.busy) {
        kit::meter(&mut out, &mut scratch, (PAD, WIDE - PAD), at, "GPU", &format!("{busy:.0}%"), busy / 100.0, None, gradient);
    }
    if let (Some(at), Some([used, target, budget])) = (vram_at, m.vram) {
        let of = |bytes: u64| if budget > 0 { bytes as f32 / budget as f32 } else { 0.0 };
        let over = used > target;
        kit::meter(
            &mut out,
            &mut scratch,
            (PAD, WIDE - PAD),
            at,
            "VRAM",
            &format!("{} / {} GB", gb(used), gb(budget)),
            of(used),
            (target < budget).then(|| of(target)),
            |across| if over { ORANGE } else { gradient(across * 0.55) },
        );
    }

    // Under them: the game's memory.
    let x = PAD + write(&mut out, PAD, foot_at + 10.0, 10.5, false, LABEL, "RAM") + 6.0;
    figure_and_unit(&mut out, x, foot_at + 10.0, 13.0, BRIGHT, &gb(m.commit), "GB");
    if let (Some(at), Some(size)) = (size_at, m.auto_size) {
        let x = PAD + write(&mut out, PAD, at + 10.0, 10.5, false, LABEL, &text("perf.render_size")) + 6.0;
        let x = x + write(&mut out, x, at + 10.0, 12.0, false, BRIGHT, size) + 5.0;
        write(&mut out, x, at + 10.0, 10.5, false, LABEL, &text("perf.auto"));
    }
    if let (Some(at), Some((making, queued))) = (compiling_at, m.compiling) {
        let detail = victyx_core::i18n::format("perf.compiling_detail", &[&making, &queued]);
        write(&mut out, PAD, at + 10.0, 11.0, false, ORANGE, &format!("{}: {detail}", text("perf.compiling")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot() -> Snapshot {
        Snapshot {
            fps: 41.0,
            frame_ms: 24.6,
            low1_fps: 26.0,
            generation: (0, false),
            screen_fps: 41.0,
            counted: true,
            height: 1440,
            recent: (0..200).map(|i| if i % 31 == 7 { 48.0 } else { 23.0 + (i % 4) as f32 }).collect(),
            busy: Some(99.0),
            more: None,
            detail: None,
            style: crate::Style::default(),
        }
    }

    fn more() -> More {
        More {
            lows: Some([38.0, 52.0, 61.5]),
            held: Some(Held::Card),
            commit: 10 << 30,
            vram: Some([9 << 30, 14 << 30, 16 << 30]),
            pipelines: 3518,
            compiling: None,
            auto_size: None,
        }
    }

    #[test]
    fn the_card_grows_by_the_rows_it_has() {
        let plain = paint(&shot(), &more(), 1440);
        let mut with = more();
        with.compiling = Some((8, 120));
        let taller = paint(&shot(), &with, 1440);
        assert_eq!(plain.w, taller.w);
        assert!(taller.h > plain.h);
        let mut without = more();
        without.held = None;
        without.vram = None;
        assert!(paint(&shot(), &without, 1440).h < plain.h);
    }

    #[test]
    fn the_card_has_clear_corners_and_a_solid_middle() {
        let c = paint(&shot(), &more(), 1080);
        assert_eq!(c.px[3], 0);
        let mid = ((c.h / 2 * c.w + c.w / 2) * 4 + 3) as usize;
        assert!(c.px[mid] > 128);
    }

    /// The card over a grey picture, written where `VICTYX_PANEL_PICTURES` says.
    #[test]
    fn picture() {
        let Some(dir) = std::env::var_os("VICTYX_PANEL_PICTURES") else {
            return;
        };
        let mut with = more();
        with.compiling = Some((8, 120));
        with.auto_size = Some("balanced");
        let generated = Snapshot { fps: 144.0, generation: (4, false), screen_fps: 576.0, ..shot() };
        for (name, s) in [("card", shot()), ("card-generated", generated)] {
        let c = paint(&s, &with, 1440);
        let mut px = vec![[70u8, 80, 90]; (c.w * c.h) as usize];
        for (d, p) in px.iter_mut().zip(c.px.chunks_exact(4)) {
            // (Premultiplied over the grey.)
            let a = u32::from(p[3]);
            for n in 0..3 {
                d[n] = (u32::from(p[n]) + u32::from(d[n]) * (255 - a) / 255).min(255) as u8;
            }
        }
        let mut out = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
        out.extend(px.iter().flatten());
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).expect("written");
        }
    }
}
