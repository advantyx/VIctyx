//! VIctyx's progress card: what the game is making before it can be played (the pipelines of
//! a first start, or of a start after an update changed the shaders), in the performance
//! card's colours and forms ([`crate::card`]).
//!
//! A start like that stands at the title's start screen for minutes with nothing else to look
//! at, so the card says what a player asks then, top down: what is going on, how far it is
//! (the share large, the count small beside it, a bar in VIctyx's gradient) and how long it still
//! takes. The words are handed in already in the player's language; the engine counts and
//! shows (`victyx_gpu::pipeline::make`).

use crate::canvas::Canvas;
use crate::card::{area, write, write_to};
use crate::capsule::{BRIGHT, LABEL, TRACK, gradient, slant};

/// The card's width and the room inside its edge, in reference units (a screen 1080 high).
const WIDE: f32 = 480.0;
const PAD: f32 = 24.0;
/// The card's height with no line under the bar, and what each line adds.
const TALL: f32 = 104.0;
const LINE_TALL: f32 = 20.0;

/// What the card shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    /// What is being made, in the player's language.
    pub title: String,
    pub made: u64,
    pub of: u64,
    /// The share of the work done, 0 to 1, where the count does not tell it (some take the
    /// driver seconds, most an instant).
    pub work: Option<f32>,
    /// The lines under the bar: how long it still takes.
    pub under: Vec<String>,
}

impl Progress {
    /// How far it is, 0 to 1 (nothing to make is done).
    pub fn share(&self) -> f32 {
        if let Some(work) = self.work {
            return work.clamp(0.0, 1.0);
        }
        if self.of == 0 { 1.0 } else { (self.made as f64 / self.of as f64).min(1.0) as f32 }
    }

    /// The share as whole percent, never 100 before the last one is made.
    pub fn percent(&self) -> u32 {
        let whole = (self.share() * 100.0).floor() as u32;
        if self.made < self.of { whole.min(99) } else { 100 }
    }
}

/// A count with its thousands apart: 84062 as 84,062.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The card for a screen `height` high: a premultiplied picture with its own ground.
pub fn paint(p: &Progress, height: u32) -> Canvas {
    let k = (height as f32 / 1080.0).max(0.5);
    let tall = TALL + LINE_TALL * p.under.len() as f32;
    let (cw, ch) = ((WIDE * k).ceil() as u32, (tall * k).ceil() as u32);
    let mut out = Canvas::new(cw, ch);
    out.k = k;
    let mut scratch = Canvas::new((WIDE * k).ceil() as u32, (72.0 * k).ceil() as u32);
    scratch.k = k;

    // The ground: the HUD plate.
    crate::kit::ground(&mut out, 16.0, 0.94);

    // The head: an upright gradient bar, what is being made; at the right how far, the share large.
    area(&mut out, (PAD, 28.0, PAD + 4.0, 50.0), 2.0, 1.0, |_, down| gradient(down));
    write(&mut out, PAD + 14.0, 40.0, 15.0, false, BRIGHT, &p.title);
    let wide = write_to(&mut out, &mut scratch, WIDE - PAD, 40.0, 30.0, true, BRIGHT, &format!("{}%", p.percent()));
    write_to(&mut out, &mut scratch, WIDE - PAD - wide - 12.0, 46.0, 12.0, false, LABEL, &format!("{} / {}", grouped(p.made), grouped(p.of)));

    // The bar, slanted, filled as far as it is.
    let lean = 4.0;
    let (x0, x1, b0, b1) = (PAD, WIDE - PAD - lean, 64.0, 74.0);
    slant(&mut out, (x0, b0, x1, b1), lean, 1.0, |_, _| TRACK);
    let filled = (x1 - x0) * p.share();
    if filled >= 1.0 {
        let share = p.share();
        slant(&mut out, (x0, b0, x0 + filled, b1), lean, 1.0, |across, _| gradient(across * share));
    }

    // Under it: how long still.
    for (i, text) in p.under.iter().enumerate() {
        write(&mut out, PAD, 98.0 + LINE_TALL * i as f32, 12.0, false, LABEL, text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(made: u64, of: u64, under: &[&str]) -> Progress {
        Progress { title: "Compiling shaders".to_owned(), made, of, work: None, under: under.iter().map(|s| (*s).to_owned()).collect() }
    }

    #[test]
    fn the_share_is_never_whole_before_the_last_one() {
        assert_eq!(of(0, 84_062, &[]).percent(), 0);
        assert_eq!(of(63_675, 84_062, &[]).percent(), 75);
        assert_eq!(of(84_061, 84_062, &[]).percent(), 99);
        assert_eq!(of(84_062, 84_062, &[]).percent(), 100);
        // The work's own share stands over the count's.
        assert_eq!(Progress { work: Some(0.25), ..of(84_061, 84_062, &[]) }.percent(), 25);
        assert_eq!(Progress { work: Some(1.0), ..of(84_061, 84_062, &[]) }.percent(), 99);
        // Nothing to make is done; more made than asked is no more than all.
        assert_eq!(of(0, 0, &[]).percent(), 100);
        assert_eq!(of(9, 5, &[]).share(), 1.0);
    }

    #[test]
    fn counts_have_their_thousands_apart() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1000), "1,000");
        assert_eq!(grouped(84_062), "84,062");
        assert_eq!(grouped(1_234_567), "1,234,567");
    }

    #[test]
    fn the_card_grows_by_a_line_and_with_the_screen_and_its_bar_fills() {
        let bare = paint(&of(1, 2, &[]), 1080);
        assert_eq!((bare.w, bare.h), (480, 104));
        let two = paint(&of(1, 2, &["About 3 min left", "A second line"]), 1080);
        assert_eq!(two.h, 144);
        assert_eq!(paint(&of(1, 2, &[]), 2160).w, 960);
        assert_eq!(bare.px[3], 0, "the corner is clear");
        // On the bar's line: the gradient left of the middle, the track right of it.
        let at = |c: &Canvas, x: usize| {
            let i = (69 * c.w as usize + x) * 4;
            [c.px[i], c.px[i + 1], c.px[i + 2]]
        };
        let (left, right) = (at(&bare, 120), at(&bare, 360));
        assert!(left[2] > 150 && left[2] > right[2] + 60, "filled {left:?}, track {right:?}");
        // Nothing made: no fill at all.
        assert_eq!(at(&paint(&of(0, 2, &[]), 1080), 120), right);
    }

    /// With `VICTYX_PANEL_PICTURES=<folder>`: the card as a picture, to look at.
    #[test]
    fn picture() {
        let Some(dir) = std::env::var_os("VICTYX_PANEL_PICTURES") else { return };
        let c = paint(&of(63_675, 84_062, &["About 3 min left"]), 1440);
        let mut out = format!("P6\n{} {}\n255\n", c.w, c.h).into_bytes();
        for p in c.px.chunks_exact(4) {
            let a = f32::from(p[3]) / 255.0;
            for n in 0..3 {
                out.push((f32::from(p[n]) + [60.0, 60.0, 60.0][n] * (1.0 - a)).round().min(255.0) as u8);
            }
        }
        std::fs::write(std::path::Path::new(&dir).join("progress.ppm"), out).expect("written");
    }
}
