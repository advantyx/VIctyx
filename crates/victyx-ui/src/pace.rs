//! The render size chosen from a run's figures (`upscaler_mode = auto`): the walk itself.
//!
//! With an upscaler the player picks a render size once, by a name ("performance", "quality"),
//! and has no way to know which one the card can carry at the frame cap but to try each and
//! watch the rate. Two figures the choice turns on are known every second: the rate against the
//! cap, and how much of the second the card was busy. The [`Walk`] steps through the same sizes
//! by them: down one when the card is the reason the cap is missed, up one when the cap is held
//! with so much of the card's time left that the next size fits too.
//!
//! A change of size is not free: the title makes its render targets again, which is a hitch. So
//! this is a setting found, not a size that follows every frame as a console's dynamic
//! resolution does: a step needs seconds of evidence, steps are half a minute apart at the
//! least, a size that had to be left again is not tried twice, and after a few steps up the size
//! stays where it is until the next start (steps down, which keep the rate, are always allowed).
//!
//! What a smaller size is worth depends on the scene: at a 4K output in the city about 22 ms of
//! the card's frame does not shrink with the render size at all (ray tracing, geometry), and
//! `ultra performance` gave 9 % over `performance` (12-09, a whole lap each). The walk cannot
//! see that from inside a run (the rate before and after a step is of two different places), so
//! it keeps a step down once made.
//!
//! The engine feeds [`Walk::judge`] once a second and asks its upscaler for [`SIZES`]`[step]`.

/// The sizes walked, each side as a part of the output's, smallest first: the settings' own
/// (`upscaler_mode`), without `native`, which no upscaler quality mode is.
pub const SIZES: [f64; 5] = [1.0 / 3.0, 0.5, 0.58, 2.0 / 3.0, 0.77];
/// Where it starts: `performance`, the settings' default.
pub const START: usize = 1;

/// The rate counts as missed under this part of the target.
const MISSED: f64 = 0.93;
/// The card counts as the reason from this busy share (percent).
const CARD_BOUND: f64 = 93.0;
/// The next size up is tried when the card's share, scaled by the pixels it adds, stays under this.
const ROOM: f64 = 88.0;
/// Seconds of a missed rate before a step down, and of room before a step up.
const DOWN_AFTER: f64 = 6.0;
const UP_AFTER: f64 = 30.0;
/// Seconds after a step in which nothing is judged (the reset's own hitch, the upscaler's history).
const SETTLE: f64 = 30.0;
/// Steps up in one run.
pub const MOST_UP: u32 = 4;
/// The render size is not taken under this many lines: below it the picture falls apart faster
/// than the rate rises (at a 1440p output `performance` is the smallest size walked, at 4K
/// `ultra performance`).
const LEAST_LINES: f64 = 700.0;

/// What a second's figures ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Stay,
    Down,
    Up,
}

/// The walk's state.
#[derive(Clone, Debug)]
pub struct Walk {
    /// The size in force, in [`SIZES`].
    pub step: usize,
    /// The highest size still tried (one that was left again for the rate is not).
    pub ceiling: usize,
    /// Seconds the rate was missed with the card busy, and seconds of room, in a row.
    slow: f64,
    room: f64,
    /// Seconds since the last step; whether that step was one up; steps up so far.
    quiet: f64,
    last_up: bool,
    ups: u32,
}

impl Default for Walk {
    fn default() -> Walk {
        Walk::new()
    }
}

impl Walk {
    pub const fn new() -> Walk {
        Walk { step: START, ceiling: SIZES.len() - 1, slow: 0.0, room: 0.0, quiet: SETTLE, last_up: false, ups: 0 }
    }

    /// `secs` of play at `fps` against `target`, the card `busy` percent of the time; `floor`
    /// is the smallest size taken ([`floor`]).
    pub fn judge(&mut self, secs: f64, fps: f64, busy: f64, target: f64, floor: usize) -> Move {
        self.quiet += secs;
        if self.quiet < SETTLE {
            (self.slow, self.room) = (0.0, 0.0);
            return Move::Stay;
        }
        let missed = fps < target * MISSED && busy >= CARD_BOUND;
        // (The card's share at the next size, were all of its work by the pixel: an upper bound,
        // so a step up that does not fit is rare.)
        let grown = SIZES.get(self.step + 1).map(|next| busy * (next / SIZES[self.step]).powi(2));
        let roomy = fps >= target - 1.5 && grown.is_some_and(|share| share <= ROOM);
        self.slow = if missed { self.slow + secs } else { 0.0 };
        self.room = if roomy { self.room + secs } else { 0.0 };
        if self.slow >= DOWN_AFTER && self.step > floor {
            // A size just stepped up to did not hold: not tried again.
            if self.last_up {
                self.ceiling = self.step - 1;
            }
            self.step -= 1;
            self.stepped(false);
            Move::Down
        } else if self.room >= UP_AFTER && self.step < self.ceiling && self.ups < MOST_UP {
            self.step += 1;
            self.ups += 1;
            self.stepped(true);
            Move::Up
        } else {
            Move::Stay
        }
    }

    /// A second that is not play (a load, a hold, no upscaler answering): the evidence so far
    /// starts anew.
    pub fn gap(&mut self) {
        (self.slow, self.room) = (0.0, 0.0);
    }

    /// Whether the size just left (by the step down that led here) is not tried again.
    pub fn left_for_good(&self) -> bool {
        self.ceiling < SIZES.len() - 1 && self.ceiling == self.step
    }

    fn stepped(&mut self, up: bool) {
        (self.slow, self.room, self.quiet, self.last_up) = (0.0, 0.0, 0.0, up);
    }
}

/// The smallest size of [`SIZES`] whose render height at an output `height` lines high is
/// [`LEAST_LINES`] or more (the start's size where the height is not known or none is).
pub fn floor(height: u32) -> usize {
    if height == 0 {
        return START;
    }
    SIZES.iter().position(|s| s * f64::from(height) >= LEAST_LINES).unwrap_or(SIZES.len() - 1).min(START)
}

/// The settings' name of a size of [`SIZES`].
pub fn name(step: usize) -> &'static str {
    ["ultra performance", "performance", "balanced", "quality", "ultra quality"][step.min(SIZES.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `secs` seconds, one at a time; the moves made.
    fn run(w: &mut Walk, secs: u32, fps: f64, busy: f64) -> Vec<Move> {
        (0..secs).map(|_| w.judge(1.0, fps, busy, 60.0, 0)).filter(|m| *m != Move::Stay).collect()
    }

    #[test]
    fn a_missed_rate_with_the_card_busy_steps_down_once_and_then_waits() {
        let mut w = Walk::new();
        assert_eq!(run(&mut w, 5, 48.0, 99.0), []);
        assert_eq!(run(&mut w, 1, 48.0, 99.0), [Move::Down]);
        assert_eq!(w.step, START - 1);
        // Nothing is judged while the new size settles; then the same evidence is needed again,
        // and there is no size under the smallest.
        assert_eq!(run(&mut w, 29, 30.0, 99.0), []);
        assert_eq!(run(&mut w, 60, 30.0, 99.0), []);
        assert_eq!(w.step, 0);
    }

    #[test]
    fn a_missed_rate_with_the_card_idle_is_not_the_size_s_to_mend() {
        let mut w = Walk::new();
        assert_eq!(run(&mut w, 120, 40.0, 60.0), []);
        assert_eq!(w.step, START);
    }

    #[test]
    fn room_at_the_cap_steps_up_and_a_size_that_does_not_hold_is_left_for_good() {
        let mut w = Walk::new();
        // 60 % busy at the cap: the next size's pixels (x1.35) fit under the bound.
        assert_eq!(run(&mut w, 29, 60.0, 60.0), []);
        assert_eq!(run(&mut w, 1, 60.0, 60.0), [Move::Up]);
        assert_eq!(w.step, START + 1);
        // 70 % busy: the size after would not fit (x1.32 is 92 %), so it stays.
        assert_eq!(run(&mut w, 120, 60.0, 70.0), []);
        // The scene grows heavier: down again, and that size is not tried twice.
        assert_eq!(run(&mut w, 6, 50.0, 99.0), [Move::Down]);
        assert_eq!((w.step, w.ceiling), (START, START));
        assert!(w.left_for_good());
        assert_eq!(run(&mut w, 300, 60.0, 40.0), []);
    }

    #[test]
    fn the_smallest_size_keeps_seven_hundred_lines() {
        // 4K: a third is 720 lines. 1440p: half is. 1080p: no size under the start's is taken.
        assert_eq!(floor(2160), 0);
        assert_eq!(floor(1440), 1);
        assert_eq!(floor(1080), START);
        assert_eq!(floor(0), START);
        let mut w = Walk::new();
        let moves: Vec<Move> = (0..200).map(|_| w.judge(1.0, 30.0, 99.0, 60.0, floor(1440))).filter(|m| *m != Move::Stay).collect();
        assert_eq!(moves, []);
    }

    #[test]
    fn the_steps_up_in_a_run_are_few() {
        let mut w = Walk::new();
        let moves = run(&mut w, 1000, 60.0, 20.0);
        assert_eq!(moves.len(), 3);
        assert_eq!(w.step, SIZES.len() - 1);
        let mut w = Walk { step: 0, ..Walk::new() };
        assert_eq!(run(&mut w, 1000, 60.0, 5.0).len(), MOST_UP as usize);
    }

    #[test]
    fn a_gap_starts_the_evidence_anew() {
        let mut w = Walk::new();
        assert_eq!(run(&mut w, 5, 48.0, 99.0), []);
        w.gap();
        assert_eq!(run(&mut w, 5, 48.0, 99.0), []);
        assert_eq!(run(&mut w, 1, 48.0, 99.0), [Move::Down]);
    }
}
