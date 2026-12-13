//! VIctyx's benchmark card: what a lap of the moving benchmark (`VICTYX_TOUR`, `victyx_hle::tour`)
//! came to, in the performance card's colours and forms ([`crate::card`]), and the same as a
//! small JSON text.
//!
//! Read from the top down as a player asks: how fast (the lap's rate, large), how even (the
//! slowest hundredth and thousandth of its frames as rates, and its longest frame, a column
//! each), and the bottleneck over the lap (one bar in three parts: GPU, CPU, frame cap, each its
//! share of the lap's seconds, and the one that held it named, [`crate::advice`]). Under them
//! what was measured: the output's size, the lap's frames and seconds.
//!
//! The engine counts the seconds by what held the rate and shows the card
//! (`victyx_gpu::overlay`'s `lap_began`, `lap_done`).

use crate::advice::Advice;
use crate::canvas::Canvas;
use crate::words::{label, with};
use crate::card::{area, rate, write, write_to};
use crate::capsule::{BRIGHT, LABEL, LINE, MAGENTA, ORANGE, VIOLET, gradient};

/// The card's width and the room inside its edge, in reference units (a screen 1080 high).
const WIDE: f32 = 560.0;
const TALL: f32 = 356.0;
/// The room the bottleneck's bar takes with its names, and its one line under it.
const PACE: f32 = 74.0;
const ADVICE: f32 = 30.0;
const PAD: f32 = 28.0;

/// A lap's figures, as the tour measured them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lap {
    pub seconds: f32,
    pub frames: u64,
    pub fps: f32,
    /// Frame times in ms: the middle one, the slowest hundredth's, the slowest thousandth's, the
    /// longest.
    pub ms_half: f32,
    pub ms_99: f32,
    pub ms_999: f32,
    pub ms_worst: f32,
}

impl Lap {
    /// The figures of a lap of `frames` frames in `seconds` whose frame times in ms are `times`
    /// (sorted here). A share of the frames is the time at that place of the sorted list, the
    /// last one's where the place is past it; no times, no figures of them.
    pub fn of(seconds: f32, frames: u64, times: &mut [f32]) -> Lap {
        times.sort_by(f32::total_cmp);
        let at = |share: f32| times.get(((times.len() as f32 * share) as usize).min(times.len().saturating_sub(1))).copied().unwrap_or(0.0);
        Lap {
            seconds,
            frames,
            fps: frames as f32 / seconds.max(0.001),
            ms_half: at(0.5),
            ms_99: at(0.99),
            ms_999: at(0.999),
            ms_worst: at(1.0),
        }
    }
}

/// The shares of the lap by what held the rate (the card, the cap, the processor), of the
/// seconds where it is known; none if none is.
pub fn shares(held: [u64; 4]) -> Option<[f32; 3]> {
    let known = held[0] + held[1] + held[2];
    (known > 0).then(|| [0, 1, 2].map(|i| held[i] as f32 / known as f32))
}

/// The result as a small JSON text.
pub fn json(lap: &Lap, shares: Option<[f32; 3]>) -> String {
    let held = match shares {
        Some([card, cap, processor]) => format!("{{\"card\": {card:.3}, \"cap\": {cap:.3}, \"processor\": {processor:.3}}}"),
        None => "null".to_owned(),
    };
    let advice = Advice::of(shares).map_or("null".to_owned(), |a| format!("\"{}\"", a.key()));
    format!(
        "{{\n  \"version\": 1,\n  \"route\": \"city loop\",\n  \"seconds\": {:.1},\n  \"frames\": {},\n  \"fps\": {:.2},\n  \"ms_half\": {:.2},\n  \
         \"ms_99\": {:.2},\n  \"ms_999\": {:.2},\n  \"ms_worst\": {:.2},\n  \"held_share\": {held},\n  \"advice\": {advice}\n}}\n",
        lap.seconds, lap.frames, lap.fps, lap.ms_half, lap.ms_99, lap.ms_999, lap.ms_worst
    )
}


/// The card for an output of `w` by `h`: a premultiplied picture with its own ground.
pub fn paint(lap: &Lap, shares: Option<[f32; 3]>, w: u32, h: u32) -> Canvas {
    let k = (h as f32 / 1080.0).min(w as f32 / 1920.0).max(0.5);
    let advice = Advice::of(shares);
    let tall = if shares.is_some() { TALL + ADVICE } else { TALL - PACE };
    let (cw, ch) = ((WIDE * k).ceil() as u32, (tall * k).ceil() as u32);
    let mut out = Canvas::new(cw, ch);
    out.k = k;
    let mut scratch = Canvas::new((560.0 * k).ceil() as u32, (72.0 * k).ceil() as u32);
    scratch.k = k;

    // The ground: the HUD plate; the head: an upright gradient bar, what this is, and where it
    // was measured at the right.
    crate::kit::ground(&mut out, 22.0, 0.96);
    area(&mut out, (PAD, 28.0, PAD + 4.0, 52.0), 2.0, 1.0, |_, down| gradient(down));
    write(&mut out, PAD + 14.0, 41.0, 17.0, true, BRIGHT, &label("panel.benchmark", "Benchmark"));
    write_to(&mut out, &mut scratch, WIDE - PAD, 40.0, 13.0, false, LABEL, &format!("{}, {w} x {h}", label("panel.city_loop", "City loop")));

    // How fast.
    let mut x = PAD;
    x += write(&mut out, x, 100.0, 64.0, true, BRIGHT, &format!("{:.1}", lap.fps)) + 12.0;
    write(&mut out, x, 112.0, 16.0, false, LABEL, &label("panel.fps_average", "average FPS"));

    // How even: three columns.
    let (t0, t1) = (150.0f32, 216.0f32);
    let tile = (WIDE - 2.0 * PAD - 2.0 * 12.0) / 3.0;
    let names = [label("panel.low_1", "1% low"), label("panel.low_01", "0.1% low"), label("panel.longest", "Longest frame")];
    let tiles = [
        (names[0].as_str(), rate(lap.ms_99), "fps", lap.ms_99 > 2.0 * lap.ms_half),
        (names[1].as_str(), rate(lap.ms_999), "fps", lap.ms_999 > 3.0 * lap.ms_half),
        (names[2].as_str(), format!("{:.0}", lap.ms_worst), "ms", lap.ms_worst > 100.0),
    ];
    for (i, (name, figure, unit, poor)) in tiles.iter().enumerate() {
        let x0 = PAD + (tile + 12.0) * i as f32;
        write(&mut out, x0, t0 + 18.0, 11.5, false, LABEL, name);
        let wide = write(&mut out, x0, t0 + 44.0, 24.0, true, if *poor { ORANGE } else { BRIGHT }, figure);
        write(&mut out, x0 + wide + 5.0, t0 + 47.0, 13.0, false, LABEL, unit);
    }

    // What set the pace: one bar, each part its share of the lap.
    let mut y = t1 + 22.0;
    if let Some([card, cap, processor]) = shares {
        let held = [label("perf.held.card", "GPU"), label("perf.held.processor", "CPU"), label("perf.held.cap", "Frame cap")];
        let parts = [(held[0].clone(), Some(card), ORANGE), (held[1].clone(), Some(processor), VIOLET), (held[2].clone(), Some(cap), MAGENTA)];
        crate::kit::breakdown(&mut out, &mut scratch, (PAD, WIDE - PAD), y, &label("panel.set_pace", "Bottleneck breakdown"), &parts);
        y += PACE - 14.0;
        // The one that held it, as a tag.
        if let Some(advice) = advice {
            let x = write(&mut out, PAD, y + 6.0, 12.0, false, LABEL, &label("perf.held_by", "Bottleneck")) + 10.0;
            let word = advice.finding_said();
            let wide = write(&mut scratch, 0.0, 24.0, 13.0, true, BRIGHT, word) + 22.0 + crate::kit::LEAN;
            crate::kit::tag(&mut out, &mut scratch, PAD + x + wide, y + 6.0, "", word, crate::detail::advice_colour(advice));
            y += ADVICE;
        }
        y += 14.0;
    }

    // What was measured.
    area(&mut out, (PAD, y, WIDE - PAD, y + 1.0), 0.5, 0.5, |_, _| LINE);
    write(&mut out, PAD, y + 20.0, 12.0, false, LABEL, &format!("{} frames, {:.0} s", lap.frames, lap.seconds));
    write_to(&mut out, &mut scratch, WIDE - PAD, y + 20.0, 12.0, false, LABEL, &with("panel.typical", "median frame time {0} ms", &format!("{:.1}", lap.ms_half)));
    out
}

/// One switch the tuning laps measured (`VICTYX_TUNE`, `victyx_core::tune`): its words key and
/// English name, its frames a second off and on, the gain on against off in percent, and the
/// verdict (+1 faster on, -1 faster off, 0 no clear difference).
#[derive(Clone, Debug, PartialEq)]
pub struct Tuned {
    pub key: &'static str,
    pub english: &'static str,
    pub off_fps: f32,
    pub on_fps: f32,
    pub gain: f32,
    pub says: i8,
}

/// The room a switch's row takes on the tuning card.
const TUNED_ROW: f32 = 64.0;

/// The tuning card: a row a switch, each with its two rates, a bar of the gain from the middle
/// line (a tenth of the inner width for every 2.5%, either way) and the verdict as a tag.
pub fn paint_tuned(rows: &[Tuned], w: u32, h: u32) -> Canvas {
    let k = (h as f32 / 1080.0).min(w as f32 / 1920.0).max(0.5);
    let tall = 92.0 + TUNED_ROW * rows.len().max(1) as f32 + 44.0;
    let (cw, ch) = ((WIDE * k).ceil() as u32, (tall * k).ceil() as u32);
    let mut out = Canvas::new(cw, ch);
    out.k = k;
    let mut scratch = Canvas::new((560.0 * k).ceil() as u32, (72.0 * k).ceil() as u32);
    scratch.k = k;
    crate::kit::ground(&mut out, 22.0, 0.96);
    area(&mut out, (PAD, 28.0, PAD + 4.0, 52.0), 2.0, 1.0, |_, down| gradient(down));
    write(&mut out, PAD + 14.0, 41.0, 17.0, true, BRIGHT, &label("panel.tuned", "Tuned for this PC"));
    write_to(&mut out, &mut scratch, WIDE - PAD, 40.0, 13.0, false, LABEL, &format!("{}, {w} x {h}", label("panel.city_loop", "City loop")));
    let mid = WIDE / 2.0;
    let mut y = 92.0;
    for row in rows {
        write(&mut out, PAD, y, 15.0, true, BRIGHT, &label(row.key, row.english));
        let (colour, word) = match row.says {
            1 => (VIOLET, label("panel.tune_faster_on", "faster on")),
            -1 => (ORANGE, label("panel.tune_faster_off", "faster off")),
            _ => (LABEL, label("panel.tune_same", "no clear difference")),
        };
        crate::kit::tag(&mut out, &mut scratch, WIDE - PAD, y - 4.0, "", &word, colour);
        let figures = format!("{:.1} / {:.1} fps   {}{:.1}%", row.off_fps, row.on_fps, if row.gain >= 0.0 { "+" } else { "" }, row.gain);
        write(&mut out, PAD, y + 24.0, 12.5, false, LABEL, &figures);
        // The gain's bar, from the middle line.
        let bar = (row.gain / 2.5 * (WIDE - 2.0 * PAD) / 10.0).clamp(-(mid - PAD), mid - PAD);
        let (x0, x1) = if bar >= 0.0 { (mid, mid + bar.max(1.0)) } else { (mid + bar, mid) };
        area(&mut out, (PAD, y + 36.0, WIDE - PAD, y + 37.0), 0.5, 0.5, |_, _| LINE);
        area(&mut out, (mid - 0.5, y + 31.0, mid + 0.5, y + 42.0), 0.5, 0.5, |_, _| LINE);
        area(&mut out, (x0, y + 33.0, x1, y + 40.0), 1.5, 1.0, |_, _| if row.says == 0 { LABEL } else { colour });
        y += TUNED_ROW;
    }
    area(&mut out, (PAD, y, WIDE - PAD, y + 1.0), 0.5, 0.5, |_, _| LINE);
    write(&mut out, PAD, y + 20.0, 12.0, false, LABEL, &label("panel.tune_how", "laps off, on, on, off in one session"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lap() -> Lap {
        Lap { seconds: 234.9, frames: 10417, fps: 44.34, ms_half: 22.6, ms_99: 30.0, ms_999: 39.1, ms_worst: 62.5 }
    }

    #[test]
    fn a_lap_s_figures_are_places_in_its_sorted_frame_times() {
        // A thousand frames: 989 of 20 ms, ten of 40 ms, one of 90 ms.
        let mut times: Vec<f32> = (0..1000).map(|i| if i == 500 { 90.0 } else if i % 100 == 7 { 40.0 } else { 20.0 }).collect();
        let lap = Lap::of(25.0, 1000, &mut times);
        assert_eq!((lap.fps, lap.ms_half, lap.ms_99, lap.ms_999, lap.ms_worst), (40.0, 20.0, 40.0, 90.0, 90.0));
        assert_eq!(Lap::of(0.0, 0, &mut []), Lap { seconds: 0.0, ..Lap::default() });
    }

    #[test]
    fn the_shares_are_of_the_seconds_that_are_known() {
        assert_eq!(shares([0, 0, 0, 5000]), None);
        let [card, cap, processor] = shares([6000, 1000, 3000, 90_000]).unwrap();
        assert!((card - 0.6).abs() < 1e-6 && (cap - 0.1).abs() < 1e-6 && (processor - 0.3).abs() < 1e-6);
    }

    #[test]
    fn the_result_is_json_with_the_laps_figures() {
        let text = json(&lap(), Some([0.92, 0.03, 0.05]));
        assert!(text.contains("\"fps\": 44.34") && text.contains("\"frames\": 10417"), "{text}");
        assert!(text.contains("\"held_share\": {\"card\": 0.920, \"cap\": 0.030, \"processor\": 0.050}"), "{text}");
        assert!(text.contains("\"advice\": \"card\""), "{text}");
        assert!(json(&lap(), None).contains("\"held_share\": null,\n  \"advice\": null"));
    }

    #[test]
    fn the_card_is_solid_in_the_middle_and_clear_at_its_corners_and_shorter_without_shares() {
        let with = paint(&lap(), Some([0.9, 0.04, 0.06]), 1920, 1080);
        let (w, h) = (with.w as usize, with.h as usize);
        assert_eq!((w, h), (560, 386));
        assert_eq!(with.px[3], 0, "the corner is clear");
        assert!(with.px[(h / 2 * w + w / 2) * 4 + 3] > 230, "the middle is solid");
        let without = paint(&lap(), None, 1920, 1080);
        assert_eq!(without.h, 282);
        // Twice the size on a screen twice as high.
        assert_eq!(paint(&lap(), None, 3840, 2160).w, 1120);
    }

    #[test]
    fn the_tuning_card_grows_by_a_row_a_switch_and_is_solid_inside() {
        let row = |says: i8, gain: f32| Tuned { key: "panel.tune_send_split", english: "Split heavy submissions", off_fps: 40.0, on_fps: 40.0 * (1.0 + gain / 100.0), gain, says };
        let one = paint_tuned(&[row(1, 2.7)], 1920, 1080);
        let two = paint_tuned(&[row(1, 2.7), row(-1, -40.0)], 1920, 1080);
        assert_eq!(one.w, 560);
        assert_eq!(two.h - one.h, 64);
        let (w, h) = (two.w as usize, two.h as usize);
        assert_eq!(two.px[3], 0, "the corner is clear");
        assert!(two.px[(h / 2 * w + w / 4) * 4 + 3] > 230, "inside is solid");
        assert!(paint_tuned(&[], 1920, 1080).h > 0);
    }

    /// With `VICTYX_PANEL_PICTURES=<folder>`: the card as a picture, to look at.
    #[test]
    fn picture() {
        let Some(dir) = std::env::var_os("VICTYX_PANEL_PICTURES") else { return };
        let c = paint(&lap(), Some([0.92, 0.03, 0.05]), 2560, 1440);
        let mut out = format!("P6\n{} {}\n255\n", c.w, c.h).into_bytes();
        for p in c.px.chunks_exact(4) {
            // Over the menu's dark ground, as it stands over a dark scene.
            let a = f32::from(p[3]) / 255.0;
            for n in 0..3 {
                out.push((f32::from(p[n]) + [21.0, 15.0, 34.0][n] * (1.0 - a)).round().min(255.0) as u8);
            }
        }
        std::fs::write(std::path::Path::new(&dir).join("benchmark.ppm"), out).expect("written");
        let rows = [
            Tuned { key: "panel.tune_send_split", english: "Split heavy submissions", off_fps: 40.1, on_fps: 41.2, gain: 2.74, says: 1 },
            Tuned { key: "panel.tune_heap_coalesce", english: "Gathered small uploads", off_fps: 40.8, on_fps: 40.9, gain: 0.25, says: 0 },
        ];
        let c = paint_tuned(&rows, 2560, 1440);
        let mut out = format!("P6\n{} {}\n255\n", c.w, c.h).into_bytes();
        for p in c.px.chunks_exact(4) {
            let a = f32::from(p[3]) / 255.0;
            for n in 0..3 {
                out.push((f32::from(p[n]) + [21.0, 15.0, 34.0][n] * (1.0 - a)).round().min(255.0) as u8);
            }
        }
        std::fs::write(std::path::Path::new(&dir).join("tuned.ppm"), out).expect("written");
    }
}
