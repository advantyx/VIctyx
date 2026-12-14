//! VIctyx's large performance panel: how the frames came over time, where the medium card
//! ([`crate::card`]) says how they are at the moment.
//!
//! Drawn as a game HUD: a plate with two corners cut, slanted pieces, the gradient as trim.
//! Top down: the rate with its slow tail beside it and the frame time at the right; the last
//! frames as a line against a fixed scale in milliseconds (so a hitch keeps its height from one
//! look to the next, with dashes where 60 and 30 frames a second stand); the share of the last
//! minute's time at each rate (by time, not by frames: a second at 20 frames a second is a
//! second of the player's, though only 20 frames of 1,200) as one bar of named pieces; what held
//! the rate through that minute, the same, with a thin strip under it a piece a half second;
//! and at the foot the busiest thread and, once a third of the minute is known, the bottleneck
//! as a tag ([`crate::advice`]).
//!
//! The engine hands in the frames and keeps the strip's [`Course`] (`victyx_gpu::overlay`).

use std::collections::VecDeque;

use crate::advice::Advice;
use crate::canvas::Canvas;
use crate::words::{label, with};
use crate::capsule::{BRIGHT, LABEL, LINE, MAGENTA, ORANGE, SHADE_MID, TRACK, VIOLET, gradient, plate, shape};
use crate::kit;
use crate::card::{area, rate, write, write_to};
use crate::held::Held;
use crate::small::scale;
use crate::snapshot::Snapshot;

/// The card's width and the room inside its edge, in reference units.
const WIDE: f32 = 420.0;
const PAD: f32 = 18.0;
const TALL: f32 = 300.0;
/// The plate's cut corners.
const CUT: f32 = 16.0;
/// The room the foot (busiest thread, bottleneck tag) takes when there is one.
const FOOT: f32 = 40.0;
/// The half seconds known from which the bottleneck is said.
const ADVICE_FROM: usize = COURSE / 3;
/// A half second whose bottleneck is not known.
const UNKNOWN: [u8; 3] = [0x6E, 0x62, 0x86];
/// The frames the graph has bars for: two units a bar across the graph's inside.
pub const GRAPH_FRAMES: usize = 190;
/// The half seconds the strip of what held the rate has pieces for: a minute.
pub const COURSE: usize = 120;
/// The tops the graph's scale may have, in ms.
const TOPS: [f32; 8] = [20.0, 25.0, 100.0 / 3.0, 40.0, 50.0, 200.0 / 3.0, 100.0, 200.0];
/// The rates the minute's time is shared out between, from the best: at or over each, and under
/// the last.
const RATES: [f32; 3] = [60.0, 45.0, 30.0];

/// What the panel shows beyond the snapshot's figures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    /// The last minute's slow tail, as frame times (ms): the slowest hundredth, the slowest
    /// thousandth, the longest.
    pub lows: Option<[f32; 3]>,
    /// The share of the last minute's time at each rate ([`falls`]).
    pub falls: Option<[f32; 4]>,
    /// What held the rate each half second of the last minute, oldest first (none: not known).
    pub course: Vec<Option<Held>>,
    /// The share of one core the game's busiest thread took over the last second
    /// ([`crate::threads`]); none where it is not read.
    pub busiest: Option<f32>,
}

/// What held the rate, half second by half second, for the last minute.
#[derive(Clone, Debug, Default)]
pub struct Course(VecDeque<Option<Held>>);

impl Course {
    /// The next half second's.
    pub fn add(&mut self, held: Option<Held>) {
        if self.0.len() == COURSE {
            self.0.pop_front();
        }
        self.0.push_back(held);
    }

    /// Oldest first.
    pub fn all(&self) -> Vec<Option<Held>> {
        self.0.iter().copied().collect()
    }
}

/// The share of the time `times` (frame times, ms) add up to that was spent at 60 frames a
/// second or over, from 45, from 30, and under 30; none for no time at all.
pub fn falls(times: impl Iterator<Item = f32>) -> Option<[f32; 4]> {
    let mut sums = [0.0f64; 4];
    for ms in times.filter(|ms| *ms > 0.0) {
        let fps = 1000.0 / ms;
        // (A hair of room: a frame of 16.67 ms is one at 60.)
        let place = RATES.iter().position(|&r| fps >= r - 0.05).unwrap_or(3);
        sums[place] += f64::from(ms);
    }
    let whole: f64 = sums.iter().sum();
    (whole > 0.0).then(|| sums.map(|s| (s / whole) as f32))
}

/// The top of the graph's scale for `times`, in ms: the first of the fixed tops that most of
/// the frames (19 of 20) stay under with a little room, so that a few hitches do not flatten
/// the rest; they are drawn to the top.
pub fn top_for(times: &[f32]) -> f32 {
    if times.is_empty() {
        return TOPS[0];
    }
    let mut sorted = times.to_vec();
    sorted.sort_unstable_by(f32::total_cmp);
    let most = sorted[(sorted.len() * 19 / 20).min(sorted.len() - 1)] * 1.1;
    TOPS.iter().copied().find(|&t| t >= most).unwrap_or(TOPS[TOPS.len() - 1])
}

/// The card orange, the processor violet, the frame cap magenta (as the medium panel and the
/// benchmark card).
pub fn held_colour(held: Option<Held>) -> [u8; 3] {
    match held {
        Some(Held::Card) => ORANGE,
        Some(Held::Processor) => VIOLET,
        Some(Held::Cap) => MAGENTA,
        // (Not known, as the minute's first seconds: a grey that reads against the ground.)
        None => UNKNOWN,
    }
}

/// What follows for the settings from what held the rate in `course`; none while less than a
/// third of a minute of it is known.
pub fn advice(course: &[Option<Held>]) -> Option<Advice> {
    let count = |held: Held| course.iter().filter(|h| **h == Some(held)).count() as u64;
    let (card, cap, processor) = (count(Held::Card), count(Held::Cap), count(Held::Processor));
    if ((card + cap + processor) as usize) < ADVICE_FROM {
        return None;
    }
    Advice::of_seconds(card, cap, processor)
}

/// The bottleneck's colour, as its piece in the breakdown.
pub fn advice_colour(advice: Advice) -> [u8; 3] {
    match advice {
        Advice::Card => ORANGE,
        Advice::Processor => VIOLET,
        Advice::Cap => MAGENTA,
        Advice::Shared => SHADE_MID,
    }
}

/// The rate large, an upright gradient bar, the 1 % and 0.1 % lows stacked after it; the frame
/// time at the right, the worst frame under it. Shared with the medium panel.
pub fn head(out: &mut Canvas, scratch: &mut Canvas, s: &Snapshot, lows: Option<[f32; 3]>, (x0, x1): (f32, f32)) {
    let mut x = x0;
    x += write(out, x, 38.0, 34.0, true, BRIGHT, &format!("{:.0}", s.fps)) + 6.0;
    if s.generation.0 > 1 {
        // (Under each other: beside each other they ran the lows into the frame time.)
        let unit = write(out, x, 28.0, 12.0, false, LABEL, "FPS");
        let shown = write(out, x, 46.0, 14.0, true, ORANGE, &format!("{:.0}", s.screen_fps)) + 4.0;
        x += unit.max(shown + write(out, x + shown, 46.5, 10.0, false, LABEL, "FG"));
    } else {
        x += write(out, x, 44.0, 12.0, false, LABEL, "FPS");
    }
    let gap = if s.generation.0 > 1 { 9.0 } else { 14.0 };
    x += gap;
    area(out, (x, 20.0, x + 4.0, 52.0), 2.0, 1.0, |_, down| gradient(down));
    x += gap;
    let names = [label("panel.low_1", "1% low"), label("panel.low_01", "0.1% low")];
    let name_wide = names.iter().map(|n| write(scratch, 0.0, 24.0, 10.5, false, LABEL, n)).fold(0.0, f32::max);
    for (i, name) in names.iter().enumerate() {
        let mid = 28.0 + 18.0 * i as f32;
        write(out, x, mid, 10.5, false, LABEL, name);
        let figure = lows.map_or("--".to_owned(), |l| rate(l[i]));
        write(out, x + name_wide + 8.0, mid, 14.0, true, BRIGHT, &figure);
    }
    let unit = write_to(out, scratch, x1, 30.0, 12.0, false, LABEL, "ms");
    write_to(out, scratch, x1 - unit - 5.0, 28.0, 20.0, true, BRIGHT, &format!("{:.1}", s.frame_ms));
    if let Some(l) = lows {
        let unit = write_to(out, scratch, x1, 47.0, 10.0, false, LABEL, "ms");
        let f = write_to(out, scratch, x1 - unit - 4.0, 47.0, 12.0, true, if l[2] >= 50.0 { ORANGE } else { BRIGHT }, &format!("{:.1}", l[2]));
        write_to(out, scratch, x1 - unit - 4.0 - f - 6.0, 47.0, 10.0, false, LABEL, &label("panel.longest", "Worst frame"));
    }
}

/// The frame times from `y`: a title and scale, the plate-shaped ground, the line, and dashes
/// where 60 and 30 frames a second stand. Where it ends. Shared with the medium panel.
pub fn frame_graph(out: &mut Canvas, scratch: &mut Canvas, recent: &[f32], slots: usize, (x0, x1): (f32, f32), y: f32, tall: f32) -> f32 {
    let k = out.k;
    let top = top_for(recent);
    write(out, x0, y, 10.5, false, LABEL, &label("panel.frame_times", "Frame times"));
    write_to(out, scratch, x1, y, 10.0, false, LABEL, &with("panel.scale", "{0} ms", &format!("{top:.0}")));
    let (gy0, gy1) = (y + 10.0, y + 10.0 + tall);
    shape(out, &plate((x0 * k, gy0 * k, x1 * k, gy1 * k), 8.0 * k), 0.55, |_, _| TRACK);
    let (g0, g1) = (gy0 + 6.0, gy1 - 2.0);
    kit::line_graph(out, recent, slots, (x0 + 4.0, g0, x1 - 4.0, g1), top, 1.6);
    for fps in [60.0f32, 30.0] {
        let ms = 1000.0 / fps;
        if ms < top * 0.97 {
            kit::dashes(out, x0 + 4.0, x1 - 4.0, g1 - (g1 - g0) * ms / top, &format!("{fps:.0}"));
        }
    }
    gy1
}

/// The panel for a screen `height` high: a premultiplied picture with its own ground.
pub fn paint(s: &Snapshot, d: &Detail, height: u32) -> Canvas {
    let k = scale(height) * s.style.scale;
    let solid = (0.6 + 0.35 * s.style.opacity).min(0.95);
    let advice = advice(&d.course);
    let foot = advice.is_some() || d.busiest.is_some();
    let tall = TALL + if foot { FOOT } else { 0.0 };
    let (w, h) = ((WIDE * k).ceil() as u32, (tall * k).ceil() as u32);
    let mut out = Canvas::new(w, h);
    out.k = k;
    let mut scratch = Canvas::new((460.0 * k).ceil() as u32, (48.0 * k).ceil() as u32);
    scratch.k = k;
    kit::ground(&mut out, CUT, solid);

    head(&mut out, &mut scratch, s, d.lows, (PAD, WIDE - PAD));
    frame_graph(&mut out, &mut scratch, &s.recent, GRAPH_FRAMES, (PAD, WIDE - PAD), 74.0, 92.0);

    // The minute by rate.
    let parts: Vec<(String, Option<f32>, [u8; 3])> = [("60+", VIOLET), ("45-60", SHADE_MID), ("30-45", MAGENTA), ("<30", ORANGE)]
        .iter()
        .enumerate()
        .map(|(i, &(name, colour))| (name.to_owned(), d.falls.map(|f| f[i]), colour))
        .collect();
    let y = kit::breakdown(&mut out, &mut scratch, (PAD, WIDE - PAD), 190.0, &label("panel.minute_rates", "FPS breakdown (1 min)"), &parts);

    // The minute by bottleneck, and under it the minute as it went, a piece a half second.
    let sides = [Held::Card, Held::Processor, Held::Cap];
    let known = d.course.iter().flatten().count();
    let parts: Vec<(String, Option<f32>, [u8; 3])> = sides
        .iter()
        .map(|&held| {
            let share = (known > 0).then(|| d.course.iter().filter(|h| **h == Some(held)).count() as f32 / known as f32);
            (victyx_core::i18n::text(held.key()).to_string(), share, held_colour(Some(held)))
        })
        .collect();
    let y = kit::breakdown(&mut out, &mut scratch, (PAD, WIDE - PAD), y + 12.0, &label("panel.minute_held", "Bottleneck breakdown (1 min)"), &parts);
    let (x0, x1) = (PAD, WIDE - PAD - kit::LEAN);
    let (s0, s1) = (y + 5.0, y + 9.0);
    let piece = (x1 - x0) / COURSE as f32;
    let first = COURSE - d.course.len().min(COURSE);
    if first > 0 {
        area(&mut out, (x0, s0, x0 + first as f32 * piece, s1), 0.0, 1.0, |_, _| UNKNOWN);
    }
    // (A run of one kind is one box: pieces drawn each by itself leave seams between them.)
    let shown: Vec<Option<Held>> = d.course.iter().rev().take(COURSE).rev().copied().collect();
    let mut from = 0;
    while from < shown.len() {
        let held = shown[from];
        let to = from + shown[from..].iter().take_while(|h| **h == held).count();
        area(&mut out, (x0 + (first + from) as f32 * piece, s0, x0 + (first + to) as f32 * piece, s1), 0.0, 1.0, |_, _| held_colour(held));
        from = to;
    }

    // The foot: the busiest thread at the left, the bottleneck as a tag at the right.
    if foot {
        let y = TALL;
        area(&mut out, (PAD, y - 6.0, WIDE - PAD, y - 5.0), 0.0, 0.8, |_, _| LINE);
        let mid = y + 14.0;
        if let Some(share) = d.busiest {
            let x = write(&mut out, PAD, mid, 10.5, false, LABEL, &label("panel.busiest", "Busiest CPU thread")) + 7.0;
            write(&mut out, PAD + x, mid, 13.0, true, if share >= 0.9 { ORANGE } else { BRIGHT }, &kit::percent(share));
        }
        if let Some(advice) = advice {
            kit::tag(&mut out, &mut scratch, WIDE - PAD, mid, &label("perf.held_by", "Bottleneck"), advice.finding_said(), advice_colour(advice));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_minute_is_shared_out_by_time_not_by_frames() {
        // A second at 100 frames a second and a second at 20: half the time each, though five
        // frames of six are the fast ones.
        let times = std::iter::repeat_n(10.0f32, 100).chain(std::iter::repeat_n(50.0, 20));
        let f = falls(times).unwrap();
        assert!((f[0] - 0.5).abs() < 1e-5 && (f[3] - 0.5).abs() < 1e-5 && f[1] == 0.0 && f[2] == 0.0, "{f:?}");
        // The edges: 16.67 ms is at 60, 22.2 ms at 45, 33.3 ms at 30, 34 ms under it.
        let f = falls([16.67f32, 22.2, 33.3, 34.0].into_iter()).unwrap();
        assert!(f.iter().all(|&s| s > 0.1), "{f:?}");
        assert_eq!(falls(std::iter::empty()), None);
        assert_eq!(falls([0.0f32].into_iter()), None);
    }

    #[test]
    fn the_scale_is_a_fixed_top_most_frames_stay_under() {
        assert_eq!(top_for(&[]), 20.0);
        // Even 16.7 ms frames: the 20 ms scale, and one hitch in a hundred does not move it.
        let mut times = vec![16.7f32; 100];
        assert_eq!(top_for(&times), 20.0);
        times[40] = 120.0;
        assert_eq!(top_for(&times), 20.0);
        // 22.6 ms frames (44 frames a second): 25 ms; 30 ms frames: 33.3.
        assert_eq!(top_for(&[22.6; 50]), 25.0);
        assert!((top_for(&[30.0; 50]) - 100.0 / 3.0).abs() < 1e-4);
        // Past every top: the last one.
        assert_eq!(top_for(&[500.0; 10]), 200.0);
    }

    #[test]
    fn the_conclusion_waits_for_a_third_of_a_minute() {
        let some = |n: usize, held: Held| -> Vec<Option<Held>> { (0..COURSE).map(|i| (i < n).then_some(held)).collect() };
        assert_eq!(advice(&some(ADVICE_FROM - 1, Held::Card)), None);
        assert_eq!(advice(&some(ADVICE_FROM, Held::Card)), Some(Advice::Card));
        assert_eq!(advice(&some(COURSE, Held::Cap)), Some(Advice::Cap));
        assert_eq!(advice(&[]), None);
    }

    #[test]
    fn the_course_keeps_a_minute() {
        let mut c = Course::default();
        for i in 0..COURSE + 30 {
            c.add((i >= 30).then_some(Held::Card));
        }
        let all = c.all();
        assert_eq!(all.len(), COURSE);
        assert!(all.iter().all(|h| *h == Some(Held::Card)));
    }

    fn example(height: u32) -> (Snapshot, Detail) {
        let recent: Vec<f32> = (0..GRAPH_FRAMES)
            .map(|i| match i {
                61 => 58.0,
                140..=143 => 34.0 + (i % 3) as f32,
                _ => 21.0 + ((i * 7) % 5) as f32 * 0.8,
            })
            .collect();
        let course = (0..COURSE)
            .map(|i| match i {
                0..=9 => None,
                40..=52 => Some(Held::Processor),
                100..=104 => Some(Held::Cap),
                _ => Some(Held::Card),
            })
            .collect();
        let s = Snapshot {
            fps: 44.3,
            frame_ms: 22.6,
            low1_fps: 33.0,
            generation: (0, false),
            screen_fps: 44.3,
            counted: true,
            height,
            recent,
            busy: Some(97.0),
            more: None,
            detail: None,
            style: crate::Style::default(),
        };
        (s, Detail { lows: Some([30.0, 39.1, 62.5]), falls: Some([0.04, 0.58, 0.33, 0.05]), course, busiest: Some(0.93) })
    }

    #[test]
    fn the_panel_is_solid_in_the_middle_clear_at_its_corners_and_grows_with_the_screen() {
        let (s, d) = example(1080);
        let c = paint(&s, &d, 1080);
        // (The panels' own scale: `small::scale`.)
        let size = |height: u32| ((WIDE * scale(height)).ceil() as u32, (TALL * scale(height)).ceil() as u32);
        // (With the foot: most of the example's minute is known.)
        assert_eq!((c.w, c.h), (size(1080).0, ((TALL + FOOT) * scale(1080)).ceil() as u32));
        assert_eq!(c.px[3], 0, "the corner is clear");
        assert!(c.px[((c.h / 2 * c.w + c.w / 2) * 4 + 3) as usize] > 180, "the middle stands");
        assert_eq!(paint(&s, &d, 2160).w, size(2160).0);
        assert!(size(2160).0 > size(1080).0 * 3 / 2);
        // Nothing known yet: it still paints.
        let bare = paint(&Snapshot { recent: Vec::new(), ..s }, &Detail::default(), 1080);
        assert_eq!((bare.w, bare.h), size(1080));
    }

    /// With `VICTYX_PANEL_PICTURES=<folder>`: the panel as a picture, to look at.
    #[test]
    fn picture() {
        let Some(dir) = std::env::var_os("VICTYX_PANEL_PICTURES") else { return };
        for (name, times) in [("detail", 0), ("detail-generated", 4)] {
            let (mut s, d) = example(1440);
            (s.fps, s.generation.0, s.screen_fps) = (144.3, times, 577.2);
            let c = paint(&s, &d, 1440);
            let mut out = format!("P6\n{} {}\n255\n", c.w, c.h).into_bytes();
            for p in c.px.chunks_exact(4) {
                let a = f32::from(p[3]) / 255.0;
                for n in 0..3 {
                    out.push((f32::from(p[n]) + [70.0, 80.0, 90.0][n] * (1.0 - a)).round().min(255.0) as u8);
                }
            }
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).expect("written");
        }
    }

    /// With `VICTYX_PANEL_PICTURES=<folder>`, run by itself (it sets the language for the whole
    /// process): the panel in a language of each script, to see that the words fit and are drawn.
    #[test]
    #[ignore]
    fn pictures_in_other_languages() {
        let Some(dir) = std::env::var_os("VICTYX_PANEL_PICTURES") else { return };
        for tag in ["de", "ru", "zh-CN", "fr"] {
            victyx_core::i18n::set_language(Some(tag));
            let (s, d) = example(1440);
            let c = paint(&s, &d, 1440);
            let mut out = format!("P6\n{} {}\n255\n", c.w, c.h).into_bytes();
            for p in c.px.chunks_exact(4) {
                let a = f32::from(p[3]) / 255.0;
                for n in 0..3 {
                    out.push((f32::from(p[n]) + [70.0, 80.0, 90.0][n] * (1.0 - a)).round().min(255.0) as u8);
                }
            }
            std::fs::write(std::path::Path::new(&dir).join(format!("detail-{tag}.ppm")), out).expect("written");
        }
        victyx_core::i18n::set_language(Some("en"));
    }
}
