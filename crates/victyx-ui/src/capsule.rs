//! VIctyx's small performance panel: one line in the launcher's and the settings menu's
//! colours. From the left: the frame rate (and with frame generation the rate shown), a graph
//! of the last frames' times, then unless hidden the frame time and the 1 % low, and how busy
//! the card is.
//!
//! The graph and the card's share are what the plain line did not have: a bar a frame, grey,
//! with the long ones going to orange, says at a glance whether the rate is even; the card's
//! share says which side holds the rate (near 100 % the card does, well under it the processor
//! or a frame cap).

use crate::canvas::{Align, Canvas};
use crate::snapshot::Snapshot;
use crate::small::scale;

/// The ground and the inks, shared by every panel, the menu (`crate::menu`) and the launcher:
/// near-black violet grounds, and VIctyx's violet, magenta and orange.
pub const GROUND: [u8; 3] = [0x15, 0x0F, 0x22];
pub const LINE: [u8; 3] = [0x3F, 0x2F, 0x5E];
pub const TRACK: [u8; 3] = [0x2A, 0x1E, 0x42];
pub const BRIGHT: [u8; 3] = [0xFF, 0xFF, 0xFF];
pub const LABEL: [u8; 3] = [0xB7, 0xA9, 0xD1];
pub const VIOLET: [u8; 3] = [0x8B, 0x45, 0xFF];
pub const MAGENTA: [u8; 3] = [0xD4, 0x40, 0x9C];
pub const ORANGE: [u8; 3] = [0xFF, 0x8A, 0x3C];
/// The ranked parts of a whole (rates from the best, the bottlenecks): violet, plum (between
/// violet and magenta), magenta; orange is kept for what needs a look.
pub const SHADE_HI: [u8; 3] = VIOLET;
pub const SHADE_MID: [u8; 3] = [0xB0, 0x42, 0xCE];
pub const SHADE_LO: [u8; 3] = MAGENTA;
/// What is picked, filled or current, and what needs a look: orange, the gradient's end.
pub const ACCENT: [u8; 3] = ORANGE;
pub const ALERT: [u8; 3] = ORANGE;
/// The panels' corner radius.
pub const ROUND: f32 = 12.0;

/// The frames the graph has bars for.
pub const GRAPH_FRAMES: usize = 44;

/// The gradient's colour `at` of its way: violet, magenta at 55 %, orange.
pub fn gradient(at: f32) -> [u8; 3] {
    let at = at.clamp(0.0, 1.0);
    let (a, b, t) = if at < 0.55 { (VIOLET, MAGENTA, at / 0.55) } else { (MAGENTA, ORANGE, (at - 0.55) / 0.45) };
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

/// A frame bar's colour from its height in a graph scaled to twice the median ([`bars`]): an even
/// rate (half the graph) violet, through magenta, to orange for a frame twice the median.
pub fn bar_colour(t: f32) -> [u8; 3] {
    gradient(((t - 0.5) * 2.0).clamp(0.0, 1.0))
}

/// `colour` at `alpha` over one premultiplied pixel.
pub(crate) fn put(c: &mut Canvas, x: i32, y: i32, colour: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= c.w as i32 || y >= c.h as i32 || alpha <= 0.0 {
        return;
    }
    let a = alpha.min(1.0);
    let i = ((y as u32 * c.w + x as u32) * 4) as usize;
    let p = &mut c.px[i..i + 4];
    for n in 0..3 {
        p[n] = (f32::from(colour[n]) * a + f32::from(p[n]) * (1.0 - a) + 0.5) as u8;
    }
    p[3] = (255.0 * a + f32::from(p[3]) * (1.0 - a) + 0.5) as u8;
}

/// A convex shape through `points` (pixels, either way round), filled with what `colour`
/// gives for each pixel's place across and down its bounds (0 to 1), smoothed at its edges.
/// The panels' slanted, cut-cornered pieces are all this.
pub fn shape(c: &mut Canvas, points: &[(f32, f32)], alpha: f32, colour: impl Fn(f32, f32) -> [u8; 3]) {
    let n = points.len();
    if n < 3 || alpha <= 0.0 {
        return;
    }
    let twice: f32 = (0..n).map(|i| points[i].0 * points[(i + 1) % n].1 - points[(i + 1) % n].0 * points[i].1).sum();
    let turn = if twice >= 0.0 { 1.0 } else { -1.0 };
    // Each edge as (nx, ny, d): nx * x + ny * y + d is how far a point is inside it.
    let edges: Vec<(f32, f32, f32)> = (0..n)
        .filter_map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            (len > 1e-4).then(|| {
                let (nx, ny) = (-dy * turn / len, dx * turn / len);
                (nx, ny, -(nx * a.0 + ny * a.1))
            })
        })
        .collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in points {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let (wide, tall) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let xa = (x0.floor() as i32).max(0);
    let xb = (x1.ceil() as i32).min(c.w as i32 - 1);
    for y in (y0.floor() as i32).max(0)..=(y1.ceil() as i32).min(c.h as i32 - 1) {
        let fy = y as f32 + 0.5;
        let down = (fy - y0) / tall;
        // The span of this row whole inside every edge: no distances to work out there.
        let (mut lo, mut hi) = (f32::MIN, f32::MAX);
        for &(nx, ny, d) in &edges {
            if nx.abs() < 1e-6 {
                if ny * fy + d < 0.5 {
                    hi = f32::MIN;
                }
            } else if nx > 0.0 {
                lo = lo.max((0.5 - d - ny * fy) / nx);
            } else {
                hi = hi.min((0.5 - d - ny * fy) / nx);
            }
        }
        for x in xa..=xb {
            let fx = x as f32 + 0.5;
            let cover = if fx >= lo && fx <= hi {
                1.0
            } else {
                let inside = edges.iter().map(|&(nx, ny, d)| nx * fx + ny * fy + d).fold(f32::MAX, f32::min);
                (inside + 0.5).clamp(0.0, 1.0)
            };
            if cover > 0.0 {
                put(c, x, y, colour((fx - x0) / wide, down), alpha * cover);
            }
        }
    }
}

/// A box (pixels) with its top-left and bottom-right corners cut at 45 degrees by `cut`.
pub fn plate((x0, y0, x1, y1): (f32, f32, f32, f32), cut: f32) -> [(f32, f32); 6] {
    [(x0 + cut, y0), (x1, y0), (x1, y1 - cut), (x1 - cut, y1), (x0, y1), (x0, y0 + cut)]
}

/// A box of reference units leaning right by `lean` at its top: its left and right edges
/// slant, so pieces of one bar laid end to end fit together.
pub fn slant(c: &mut Canvas, (x0, y0, x1, y1): (f32, f32, f32, f32), lean: f32, alpha: f32, colour: impl Fn(f32, f32) -> [u8; 3]) {
    let k = c.k;
    shape(c, &[((x0 + lean) * k, y0 * k), ((x1 + lean) * k, y0 * k), (x1 * k, y1 * k), (x0 * k, y1 * k)], alpha, colour);
}

/// The ink that reads on a piece of `colour`: dark on orange, white on the rest.
pub fn ink_on(colour: [u8; 3]) -> [u8; 3] {
    if colour == ORANGE { GROUND } else { BRIGHT }
}

/// A box with corners of radius `r`, filled with what `colour` gives for each pixel's place
/// across and down it (0 to 1), smoothed at its edge.
pub fn round_box(c: &mut Canvas, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, alpha: f32, colour: impl Fn(f32, f32) -> [u8; 3]) {
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hw, hh) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    // Between these columns a row that is whole inside the box is covered whole: no distance
    // to work out there, and nothing to mix when the box is opaque (most of a panel's pixels:
    // its ground was 2 of every 3 ms of its painting).
    let lim = hw - r + (r - 0.5).min(0.0);
    let (ia, ib) = ((cx - lim - 0.5).ceil() as i32, (cx + lim - 0.5).floor() as i32);
    let across = |fx: f32| (fx - x0) / (x1 - x0).max(1.0);
    for y in (y0.floor() as i32 - 1)..(y1.ceil() as i32 + 1) {
        let fy = y as f32 + 0.5;
        let whole = (fy - cy).abs() - (hh - r) <= r - 0.5 && ia <= ib && y >= 0 && y < c.h as i32;
        if whole {
            let down = (fy - y0) / (y1 - y0).max(1.0);
            let (a, b) = (ia.max(0), ib.min(c.w as i32 - 1));
            if alpha >= 1.0 {
                for x in a..=b {
                    let [cr, cg, cb] = colour(across(x as f32 + 0.5), down);
                    let i = ((y as u32 * c.w + x as u32) * 4) as usize;
                    c.px[i..i + 4].copy_from_slice(&[cr, cg, cb, 255]);
                }
            } else {
                for x in a..=b {
                    put(c, x, y, colour(across(x as f32 + 0.5), down), alpha);
                }
            }
        }
        for x in (x0.floor() as i32 - 1)..(x1.ceil() as i32 + 1) {
            if whole && x >= ia && x <= ib {
                continue;
            }
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (qx, qy) = ((fx - cx).abs() - ((x1 - x0) / 2.0 - r), (fy - cy).abs() - ((y1 - y0) / 2.0 - r));
            let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover > 0.0 {
                put(c, x, y, colour((fx - x0) / (x1 - x0).max(1.0), (fy - y0) / (y1 - y0).max(1.0)), alpha * cover);
            }
        }
    }
}

/// The height each of `times` (ms) has in the graph, 0 to 1: against twice the median, so an
/// even rate stands at half the graph's height whatever the rate is, and a frame twice as long
/// fills it.
pub fn bars(times: &[f32]) -> Vec<f32> {
    if times.is_empty() {
        return Vec::new();
    }
    let mut sorted = times.to_vec();
    sorted.sort_unstable_by(f32::total_cmp);
    let full = (2.0 * sorted[sorted.len() / 2]).max(0.001);
    times.iter().map(|&ms| (ms / full).clamp(0.04, 1.0)).collect()
}

/// A piece of the line: a figure (drawn larger, white or the colour given) or its label.
struct Piece {
    text: String,
    figure: bool,
    colour: [u8; 3],
    /// The room before it, in reference units.
    gap: f32,
}

fn figure(text: String, colour: [u8; 3], gap: f32) -> Piece {
    Piece { text, figure: true, colour, gap }
}

fn label(text: &str) -> Piece {
    Piece { text: text.into(), figure: false, colour: LABEL, gap: 5.0 }
}

/// The panel for a screen `height` high: a premultiplied picture with its own ground.
pub fn paint(s: &Snapshot, height: u32) -> Canvas {
    let k = scale(height) * s.style.scale;
    // (Its own ground stays readable at the menu's lightest shade: from a little over half solid.)
    let solid = (0.55 + 0.4 * s.style.opacity).min(0.95);
    let (tall, pad, size) = (40.0f32, 16.0f32, 18.0f32);
    let detail = s.style.small_detail;

    let mut before = vec![figure(format!("{:.0}", s.fps), BRIGHT, 0.0), label("FPS")];
    if s.generation.0 > 1 {
        before.push(figure(format!("{:.0}", s.screen_fps), ORANGE, 12.0));
        before.push(label("with FG"));
    }
    let mut after = Vec::new();
    if detail {
        after.push(figure(format!("{:.1}", s.frame_ms), BRIGHT, 0.0));
        after.push(label("ms"));
        if s.counted {
            after.push(figure(format!("{:.0}", s.low1_fps), BRIGHT, 12.0));
            after.push(label("1% low"));
        }
    }
    if let Some(busy) = s.busy {
        after.push(figure(format!("{busy:.0}%"), BRIGHT, if after.is_empty() { 0.0 } else { 12.0 }));
        after.push(label("GPU"));
    }

    // The texts on a wide picture of their own first: their widths are known once drawn.
    let h = (tall * k).ceil() as u32;
    let mut texts = Canvas::new((1500.0 * k).ceil() as u32, h);
    texts.k = k;
    let mid = tall / 2.0;
    let write = |texts: &mut Canvas, x: &mut f32, pieces: &[Piece]| {
        for p in pieces {
            *x += p.gap;
            // (A figure is drawn larger than the size asked and sits a little lower in its cell.)
            let (drawn, lift, weight) = if p.figure { (size * crate::canvas::FIGURES, 1.5, 600) } else { (size * 0.86, -0.5, 400) };
            let ask = if p.figure { size } else { size * 0.86 };
            *x += texts.text(*x * k, (mid - lift - drawn * 0.62) * k, ask * k, weight, p.colour, 1.0, Align::Left, &p.text) / k;
        }
    };
    // The mark, the rate, the graph, the rest.
    let mut x = pad + 4.0 + 10.0;
    write(&mut texts, &mut x, &before);
    let graph_at = x + 14.0;
    let graph_wide = GRAPH_FRAMES as f32 * 2.0;
    x = graph_at + graph_wide + if after.is_empty() { 0.0 } else { 14.0 };
    write(&mut texts, &mut x, &after);
    let wide = x + pad;

    let w = ((wide * k).ceil() as u32).min(texts.w);
    let mut out = Canvas::new(w, h);
    out.k = k;
    // The ground: the HUD plate, its corners cut small.
    crate::kit::ground(&mut out, 9.0, solid);
    // The mark: the gradient, top to bottom, upright.
    round_box(&mut out, (pad * k, 10.0 * k, (pad + 4.0) * k, (tall - 10.0) * k), 2.0 * k, 1.0, |_, down| gradient(down));
    // The graph: the frame times as a line on a scale twice the median, the newest at the right.
    let (g0, g1) = (9.0f32, tall - 9.0);
    round_box(&mut out, (graph_at * k, (g1 - 1.0) * k, (graph_at + graph_wide) * k, g1 * k), 0.0, 0.8, |_, _| TRACK);
    let recent: Vec<f32> = s.recent.iter().rev().take(GRAPH_FRAMES).rev().copied().collect();
    let top = 2.0 * crate::kit::median(&recent);
    crate::kit::line_graph(&mut out, &recent, GRAPH_FRAMES, (graph_at, g0, graph_at + graph_wide, g1 - 1.0), top, 1.4);
    // The texts over it.
    for row in 0..h {
        for col in 0..w {
            let from = ((row * texts.w + col) * 4) as usize;
            let a = f32::from(texts.px[from + 3]) / 255.0;
            if a > 0.0 {
                let to = ((row * w + col) * 4) as usize;
                for n in 0..4 {
                    out.px[to + n] = (f32::from(texts.px[from + n]) + f32::from(out.px[to + n]) * (1.0 - a)).round().min(255.0) as u8;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_even_rate_stands_at_half_and_a_long_frame_fills_the_graph() {
        let mut times = vec![10.0f32; 20];
        times[7] = 25.0;
        times[9] = 0.0;
        let b = bars(&times);
        assert_eq!(b.len(), 20);
        assert!((b[0] - 0.5).abs() < 1e-6);
        assert_eq!(b[7], 1.0);
        // A frame of no time still shows as a stub.
        assert_eq!(b[9], 0.04);
        assert!(bars(&[]).is_empty());
    }

    #[test]
    fn an_even_rate_is_violet_and_a_hitch_orange() {
        assert_eq!(gradient(0.0), VIOLET);
        assert_eq!(gradient(0.55), MAGENTA);
        assert_eq!(gradient(1.0), ORANGE);
        assert_eq!(bar_colour(0.5), VIOLET);
        assert_eq!(bar_colour(1.0), ORANGE);
    }

    #[test]
    fn the_panel_is_a_capsule_with_clear_corners() {
        let s = Snapshot {
            fps: 58.0,
            frame_ms: 17.2,
            low1_fps: 44.0,
            generation: (0, false),
            screen_fps: 58.0,
            counted: true,
            height: 1080,
            recent: (0..60).map(|i| 16.0 + (i % 7) as f32).collect(),
            busy: Some(97.0),
            more: None,
            detail: None,
            style: crate::Style::default(),
        };
        let c = paint(&s, 1080);
        assert!(c.w > 100 && c.h > 20);
        // The corners are outside the capsule; its middle is solid ground.
        assert_eq!(c.px[3], 0);
        let mid = ((c.h / 2 * c.w + c.w - (8.0 * c.k) as u32) * 4) as usize;
        assert!(c.px[mid + 3] > 150);

        if let Some(dir) = std::env::var_os("VICTYX_PANEL_PICTURES") {
            let c = paint(&Snapshot { height: 1440, recent: (0..60).map(|i| if i == 40 { 45.0 } else { 16.0 + (i % 7) as f32 }).collect(), ..s }, 1440);
            let mut out = format!("P6\n{} {}\n255\n", c.w, c.h).into_bytes();
            for p in c.px.chunks_exact(4) {
                let a = f32::from(p[3]) / 255.0;
                for n in 0..3 {
                    out.push((f32::from(p[n]) + [70.0, 80.0, 90.0][n] * (1.0 - a)).round().min(255.0) as u8);
                }
            }
            std::fs::write(std::path::Path::new(&dir).join("small.ppm"), out).expect("written");
        }
    }
}
