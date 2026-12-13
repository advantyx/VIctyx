//! The frames a performance panel is drawn from: counted as they end, read twice a second.
//!
//! The thread that presents tells the [`Meter`] of every frame's end and nothing else; the
//! meter keeps the last minute's frame times (what the slow tail is taken of), counts the
//! frames and the presents since the last reading (what the rates are of), and says when a
//! picture is due. Times are milliseconds since the meter began, handed in, so that it runs the
//! same in a test as in the game.
//!
//! - The first two seconds after the panel opens are not counted into the minute: the frames
//!   after a load or a switch are not the game's usual ones.
//! - A rate is never figured over less than a tenth of a second.

use std::collections::VecDeque;

/// How often a picture is due, in ms.
pub const EVERY_MS: f64 = 500.0;
/// What the slow tail is of.
const MINUTE_MS: f64 = 60_000.0;
/// Frames are not kept for this long after the meter began.
const WARM_MS: f64 = 2000.0;
/// The shortest while a rate is figured over.
const MIN_RATE_MS: f64 = 100.0;

/// The rates since the last reading, in frames a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    /// The title's own frames.
    pub title: f64,
    /// The pictures presented (with frame generation more than the title's).
    pub presented: f64,
}

/// The frames recorded while a panel shows.
#[derive(Clone, Debug)]
pub struct Meter {
    /// The last minute's counted frames: when each ended and its time, in ms.
    minute: VecDeque<(f64, f32)>,
    /// At the last reading: the presents' count and the time; and the title's frames since.
    presents: u64,
    read_at: f64,
    frames: u32,
    /// When a picture was last due (far in the past: at once).
    due_at: f64,
    /// When the last frame ended.
    last_frame: Option<f64>,
}

impl Meter {
    /// A meter beginning now, with `presents` presented so far.
    pub fn new(presents: u64) -> Meter {
        Meter { minute: VecDeque::new(), presents, read_at: 0.0, frames: 0, due_at: -1e9, last_frame: None }
    }

    /// One of the title's frames ended at `now`. Whether a picture is due: then the caller
    /// reads the rates ([`Meter::read`]) and paints.
    pub fn frame(&mut self, now: f64) -> bool {
        // (The time since the last frame: none at the first.)
        let ms = self.last_frame.replace(now).map_or(0.0, |last| (now - last) as f32);
        self.frames += 1;
        if ms > 0.0 && now >= WARM_MS {
            self.minute.push_back((now, ms));
            while self.minute.front().is_some_and(|f| now - f.0 > MINUTE_MS) {
                self.minute.pop_front();
            }
        }
        // (Not at the first frames: a rate over a few milliseconds is not one.)
        if now - self.due_at < EVERY_MS || now - self.read_at < MIN_RATE_MS {
            return false;
        }
        self.due_at = now;
        true
    }

    /// The next frame's picture is due whatever the time (the panel changed its size).
    pub fn due_now(&mut self) {
        self.due_at = -1e9;
    }

    /// The rates since the last reading, at `now` with `presents` presented so far; the next
    /// reading counts from here.
    pub fn read(&mut self, now: f64, presents: u64) -> Rates {
        let secs = ((now - self.read_at) / 1000.0).max(0.001);
        let rates = Rates { title: f64::from(self.frames) / secs, presented: presents.saturating_sub(self.presents) as f64 / secs };
        (self.presents, self.read_at, self.frames) = (presents, now, 0);
        rates
    }

    /// The last minute's frame times in ms, oldest first.
    pub fn times(&self) -> impl ExactSizeIterator<Item = f32> + '_ {
        self.minute.iter().map(|f| f.1)
    }

    /// The last `most` frame times at the most, oldest first (a graph's bars).
    pub fn recent(&self, most: usize) -> Vec<f32> {
        self.minute.iter().rev().take(most).rev().map(|f| f.1).collect()
    }

    /// A frame of `ms` that ended at `at`, put into the minute as it is (for a test's record).
    pub fn put(&mut self, at: f64, ms: f32) {
        self.minute.push_back((at, ms));
    }

    /// The time of the frame `index` of the minute, oldest first, changed to `ms` (for a
    /// test's record).
    pub fn set(&mut self, index: usize, ms: f32) {
        if let Some(f) = self.minute.get_mut(index) {
            f.1 = ms;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of `ms` each from `from` until `until`; how many pictures were due.
    fn run(m: &mut Meter, from: f64, until: f64, ms: f64) -> u32 {
        let (mut now, mut due) = (from, 0);
        while now < until {
            due += u32::from(m.frame(now));
            now += ms;
        }
        due
    }

    #[test]
    fn a_picture_is_due_twice_a_second_and_not_at_the_first_frames() {
        let mut m = Meter::new(0);
        // The first frame is at 0: no rate over nothing.
        assert!(!m.frame(0.0));
        assert!(!m.frame(50.0));
        assert!(m.frame(100.0));
        m.read(100.0, 0);
        // From there every half second: frames of 10 ms for two seconds more.
        assert_eq!(run(&mut m, 110.0, 2105.0, 10.0), 4);
    }

    #[test]
    fn the_rates_are_of_the_frames_and_presents_since_the_last_reading() {
        let mut m = Meter::new(1000);
        for i in 0..=50 {
            m.frame(f64::from(i) * 20.0);
        }
        // 51 frames in one second, 102 presents (frame generation).
        let r = m.read(1000.0, 1102);
        assert_eq!((r.title, r.presented), (51.0, 102.0));
        // Nothing since: the next reading starts from here.
        m.frame(1020.0);
        let r = m.read(1500.0, 1102);
        assert_eq!((r.title, r.presented), (2.0, 0.0));
    }

    #[test]
    fn the_minute_keeps_no_warm_up_frames_and_none_older_than_a_minute() {
        let mut m = Meter::new(0);
        run(&mut m, 0.0, 2000.0, 100.0);
        assert_eq!(m.times().len(), 0);
        run(&mut m, 2000.0, 2500.0, 100.0);
        assert_eq!(m.times().len(), 5);
        // Two minutes on: only the last minute's frames stand.
        run(&mut m, 2500.0, 122_500.0, 100.0);
        assert_eq!(m.times().len(), 601);
        assert!(m.times().all(|ms| (ms - 100.0).abs() < 0.01));
        assert_eq!(m.recent(3).len(), 3);
    }

    #[test]
    fn a_change_of_size_is_painted_at_the_next_frame() {
        let mut m = Meter::new(0);
        assert!(!m.frame(0.0));
        assert!(m.frame(200.0));
        m.read(200.0, 0);
        assert!(!m.frame(310.0));
        m.due_now();
        assert!(m.frame(320.0));
    }
}
