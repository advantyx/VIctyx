//! The HUD pieces every VIctyx picture is built from: the plate with two corners cut and the
//! gradient as its trim, the frame-time line, a breakdown bar of slanted named pieces, a tag,
//! and a slanted meter. The large panel ([`crate::detail`]) set the look; the medium and small
//! panels, the benchmark card and the shader screen share it through here.

use crate::canvas::Canvas;
use crate::capsule::{BRIGHT, GROUND, LABEL, LINE, ORANGE, TRACK, gradient, ink_on, plate, put, shape, slant};
use crate::card::{area, write, write_to};

/// The lean of slanted pieces, in reference units.
pub const LEAN: f32 = 6.0;

/// The ground of a picture: a plate with its top-left and bottom-right corners cut by `cut`
/// (reference units), a hair of line round it, as see-through as `solid`; the gradient as trim
/// along the top and before the bottom cut.
pub fn ground(out: &mut Canvas, cut: f32, solid: f32) {
    let k = out.k;
    let (fw, fh) = (out.w as f32, out.h as f32);
    let (cut, hair) = (cut * k, (1.2 * k).max(1.0));
    shape(out, &plate((0.0, 0.0, fw, fh), cut), 1.0, |_, _| LINE);
    shape(out, &plate((hair, hair, fw - hair, fh - hair), cut - hair * 0.41), 1.0, |_, _| GROUND);
    if solid < 1.0 {
        for p in out.px.chunks_exact_mut(4) {
            for v in p.iter_mut() {
                *v = (f32::from(*v) * solid).round() as u8;
            }
        }
    }
    let trim = (3.0 * k).max(1.5);
    let top = (fw * 0.42).max(cut + 2.0 * trim);
    shape(out, &[(cut, 0.0), (top, 0.0), (top - trim, trim), (cut, trim)], 1.0, |across, _| gradient(across));
    let low = (70.0 * k).min(fw * 0.3);
    shape(out, &[(fw - cut - low + trim, fh - trim), (fw - cut + trim * 0.4, fh - trim), (fw - cut, fh), (fw - cut - low, fh)], 1.0, |across, _| {
        gradient(0.55 + 0.45 * across)
    });
}

/// Whether a frame of `ms` is a hitch among frames whose median is `median`: half again as long.
pub fn hitch(ms: f32, median: f32) -> bool {
    median > 0.0 && ms >= 1.5 * median
}

/// The median of `frames`, none for none.
pub fn median(frames: &[f32]) -> f32 {
    let mut sorted = frames.to_vec();
    sorted.sort_unstable_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
}

/// The last `slots` of `frames` (ms) as a line across `(x0, y0, x1, y1)` (reference units) on a
/// scale whose top is `top` ms, the newest at the right, the gradient under it fading down; a
/// hitch and what passes the top go orange.
pub fn line_graph(out: &mut Canvas, frames: &[f32], slots: usize, (x0, y0, x1, y1): (f32, f32, f32, f32), top: f32, thick: f32) {
    let k = out.k;
    let frames: Vec<f32> = frames.iter().rev().take(slots).rev().copied().collect();
    if frames.len() < 2 || slots < 2 || top <= 0.0 {
        return;
    }
    let middle = median(&frames);
    let step = (x1 - x0) / (slots - 1) as f32;
    let first = slots - frames.len();
    let point = |i: usize| -> (f32, f32, [u8; 3]) {
        let ms = frames[i];
        let t = (ms / top).clamp(0.03, 1.0);
        let colour = if ms > top || hitch(ms, middle) { ORANGE } else { gradient(t * 0.9) };
        (x0 + (first + i) as f32 * step, y1 - (y1 - y0) * t, colour)
    };
    let pair = |i: usize| {
        let (a, b) = (point(i), point(i + 1));
        let colour = if a.2 == ORANGE || b.2 == ORANGE { ORANGE } else { a.2 };
        (a, b, colour)
    };
    // The fill, a pixel column at a time.
    let (px0, px1) = ((point(0).0 * k).ceil() as i32, (point(frames.len() - 1).0 * k).floor() as i32);
    let bottom = y1 * k;
    for px in px0..=px1 {
        let at = (px as f32 + 0.5) / k;
        let i = (((at - x0) / step) as usize).saturating_sub(first).min(frames.len() - 2);
        let ((xa, ya, _), (xb, yb, _), colour) = pair(i);
        let f = ((at - xa) / (xb - xa).max(1e-3)).clamp(0.0, 1.0);
        let line = (ya + (yb - ya) * f) * k;
        let depth = (bottom - line).max(1.0);
        for py in (line.floor() as i32)..(bottom.ceil() as i32) {
            let cover = ((py as f32 + 1.0 - line).clamp(0.0, 1.0)).min((bottom - py as f32).clamp(0.0, 1.0));
            let down = (py as f32 + 0.5 - line) / depth;
            put(out, px, py, colour, cover * 0.42 * (1.0 - 0.75 * down.clamp(0.0, 1.0)));
        }
    }
    // The line over it.
    let th = thick / 2.0;
    for i in 0..frames.len() - 1 {
        let ((xa, ya, _), (xb, yb, _), colour) = pair(i);
        shape(out, &[(xa * k, (ya - th) * k), (xb * k, (yb - th) * k), (xb * k, (yb + th) * k), (xa * k, (ya + th) * k)], 1.0, |_, _| colour);
    }
}

/// Dashes across `(x0, x1)` at `y`, with `name` at their left.
pub fn dashes(out: &mut Canvas, x0: f32, x1: f32, y: f32, name: &str) {
    let mut dx = x0 + 18.0;
    while dx < x1 - 2.0 {
        area(out, (dx, y - 0.5, (dx + 4.0).min(x1 - 2.0), y + 0.5), 0.0, 0.6, |_, _| LABEL);
        dx += 7.0;
    }
    write(out, x0 + 2.0, y, 9.0, true, LABEL, name);
}

/// A share as whole percent.
pub fn percent(share: f32) -> String {
    format!("{:.0}%", share * 100.0)
}

/// One breakdown from `y` across `(x0, x1)`: its title, then a bar of slanted pieces, each named
/// inside where its name fits and otherwise at the title's right after a swatch. Where the bar
/// ends, down the picture.
pub fn breakdown(out: &mut Canvas, scratch: &mut Canvas, (x0, x1): (f32, f32), y: f32, title: &str, parts: &[(String, Option<f32>, [u8; 3])]) -> f32 {
    write(out, x0, y + 6.0, 10.5, false, LABEL, title);
    let x1b = x1 - LEAN;
    let (b0, b1) = (y + 15.0, y + 35.0);
    slant(out, (x0, b0, x1b, b1), LEAN, 0.7, |_, _| TRACK);
    let mut aside = Vec::new();
    let mut at = x0;
    for (name, share, colour) in parts {
        let Some(share) = *share else { continue };
        let wide = (x1b - x0) * share;
        if wide >= 1.5 {
            // (A hair between pieces, none after the last.)
            let end = if at + wide >= x1b - 0.5 { x1b } else { at + wide - 1.5 };
            slant(out, (at, b0, end.max(at + 0.5), b1), LEAN, 1.0, |_, _| *colour);
            let text = format!("{name}  {}", percent(share));
            let need = write(scratch, 0.0, 24.0, 10.0, true, BRIGHT, &text);
            if need + 14.0 <= end - at {
                write(out, at + LEAN / 2.0 + 7.0, (b0 + b1) / 2.0 + 0.5, 10.0, true, ink_on(*colour), &text);
            } else if share > 0.0 {
                aside.push((name.as_str(), share, *colour));
            }
        } else if share > 0.0 {
            aside.push((name.as_str(), share, *colour));
        }
        at += wide;
    }
    let mut right = x1;
    for (name, share, colour) in aside.iter().rev() {
        let f = write_to(out, scratch, right, y + 6.0, 10.0, true, BRIGHT, &percent(*share));
        let n = write_to(out, scratch, right - f - 4.0, y + 6.0, 10.0, false, LABEL, name);
        let s0 = right - f - 4.0 - n - 13.0;
        slant(out, (s0, y + 1.0, s0 + 7.0, y + 11.0), 3.0, 1.0, |_, _| *colour);
        right = s0 - 10.0;
    }
    b1
}

/// A tag: `word` on a slanted piece of `colour` ending at `right`, its middle at `mid`, and
/// `name` before it. Where the name starts.
pub fn tag(out: &mut Canvas, scratch: &mut Canvas, right: f32, mid: f32, name: &str, word: &str, colour: [u8; 3]) -> f32 {
    let wide = write(scratch, 0.0, 24.0, 13.0, true, BRIGHT, word) + 22.0;
    let t1 = right - LEAN;
    slant(out, (t1 - wide, mid - 11.0, t1, mid + 11.0), LEAN, 1.0, |_, _| colour);
    write(out, t1 - wide + LEAN / 2.0 + 11.0, mid + 0.5, 13.0, true, ink_on(colour), word);
    if name.is_empty() {
        return t1 - wide;
    }
    let n = write_to(out, scratch, t1 - wide - 8.0, mid, 10.5, false, LABEL, name);
    t1 - wide - 8.0 - n
}

/// A meter from `y` across `(x0, x1)`: its name at the left, its value at the right, and under
/// them a slanted track filled to `share` in what `fill` gives across the filled part; `tick`
/// marks a share on it.
#[allow(clippy::too_many_arguments)]
pub fn meter(out: &mut Canvas, scratch: &mut Canvas, (x0, x1): (f32, f32), y: f32, name: &str, value: &str, share: f32, tick: Option<f32>, fill: impl Fn(f32) -> [u8; 3]) {
    write(out, x0, y + 8.0, 10.5, false, LABEL, name);
    write_to(out, scratch, x1, y + 8.0, 13.0, true, BRIGHT, value);
    let lean = 3.0;
    let x1b = x1 - lean;
    slant(out, (x0, y + 16.0, x1b, y + 23.0), lean, 0.8, |_, _| TRACK);
    let share = share.clamp(0.0, 1.0);
    if share > 0.0 {
        slant(out, (x0, y + 16.0, x0 + (x1b - x0) * share, y + 23.0), lean, 1.0, |across, _| fill(across * share));
    }
    if let Some(at) = tick.filter(|t| (0.0..=1.0).contains(t)) {
        let x = x0 + (x1b - x0) * at;
        slant(out, (x - 0.75, y + 14.0, x + 0.75, y + 25.0), 1.5, 0.9, |_, _| BRIGHT);
    }
}
