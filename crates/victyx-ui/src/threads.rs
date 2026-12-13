//! The busiest thread: why a processor that looks idle can still be what holds the rate.
//!
//! A game's frame is led by one or two threads. With sixteen cores and one thread at its limit
//! the processor reads "9% busy" in any task manager, and the frame rate is held by it all the
//! same. So the large panel says how much of one core the game's busiest thread took over the
//! last second, beside what held the rate: a thread near the whole of a core is the limit, and
//! no picture setting moves it.
//!
//! Pure arithmetic on two readings of the threads' processor times; the engine does the
//! reading (it is the one that may ask the system).
//!
//! The idea of showing the busiest thread in the panel is VODKA's (skuza-oss/vodka d766df8);
//! this is written anew, for the large panel's line.

use std::time::{Duration, Instant};

/// A thread and the processor time it has used so far, in 100 ns.
pub type Used = (u32, u64);

/// What the game's threads took between two readings, in shares of one core.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    /// The busiest thread's share of a core (0 to 1).
    pub busiest: f32,
    /// All threads together, in cores (1.0 is one core's worth).
    pub all: f32,
}

/// The load between `before` and `after`, readings `wall` apart (100 ns). Only threads in both
/// readings count: one made or ended in between has no whole interval. None without any, or
/// with no time passed.
pub fn load(before: &[Used], after: &[Used], wall: u64) -> Option<Load> {
    if wall == 0 {
        return None;
    }
    let mut busiest = 0u64;
    let mut all = 0u64;
    let mut any = false;
    for &(id, now) in after {
        if let Some(&(_, then)) = before.iter().find(|&&(b, _)| b == id) {
            let took = now.saturating_sub(then);
            busiest = busiest.max(took);
            all += took;
            any = true;
        }
    }
    any.then(|| Load { busiest: (busiest as f32 / wall as f32).clamp(0.0, 1.0), all: all as f32 / wall as f32 })
}

/// Keeps the last reading and what it gave; asks for a new one about once a second.
#[derive(Default)]
pub struct Watch {
    last: Option<(Instant, Vec<Used>)>,
    load: Option<Load>,
}

/// A reading at most this often: it asks the system about every thread.
const EVERY: Duration = Duration::from_millis(1000);
/// A reading older than this says nothing about now (the panel was off in between).
const STALE: Duration = Duration::from_millis(5000);

impl Watch {
    /// Whether a new reading is due at `now`.
    pub fn due(&self, now: Instant) -> bool {
        self.last.as_ref().is_none_or(|(at, _)| now.saturating_duration_since(*at) >= EVERY)
    }

    /// Takes the reading `used` made at `now`.
    pub fn read(&mut self, now: Instant, used: Vec<Used>) {
        self.load = match &self.last {
            Some((at, before)) if now.saturating_duration_since(*at) <= STALE => {
                load(before, &used, (now.saturating_duration_since(*at).as_nanos() / 100) as u64)
            }
            _ => None,
        };
        self.last = Some((now, used));
    }

    /// What the last two readings gave.
    pub fn load(&self) -> Option<Load> {
        self.load
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busiest_thread_is_the_one_that_took_the_most_of_the_interval() {
        // A second apart (10,000,000 x 100 ns): one thread took 0.97 s, one 0.25 s, one nothing.
        let before = [(1, 5_000_000), (2, 100), (3, 0)];
        let after = [(1, 14_700_000), (2, 2_500_100), (3, 0)];
        let l = load(&before, &after, 10_000_000).expect("threads in both");
        assert!((l.busiest - 0.97).abs() < 1e-4, "{l:?}");
        assert!((l.all - 1.22).abs() < 1e-4, "{l:?}");
    }

    #[test]
    fn a_thread_in_one_reading_only_does_not_count_and_no_time_gives_nothing() {
        let l = load(&[(1, 0)], &[(1, 1_000_000), (9, 99_000_000)], 10_000_000).expect("one in both");
        assert!((l.busiest - 0.1).abs() < 1e-4);
        assert_eq!(load(&[(1, 0)], &[(2, 5)], 10_000_000), None);
        assert_eq!(load(&[(1, 0)], &[(1, 5)], 0), None);
        // (More than the interval, from the clocks' grain: never over a whole core.)
        assert_eq!(load(&[(1, 0)], &[(1, 11_000_000)], 10_000_000).map(|l| l.busiest), Some(1.0));
    }

    #[test]
    fn the_watch_reads_once_a_second_and_forgets_over_a_gap() {
        let start = Instant::now();
        let mut w = Watch::default();
        assert!(w.due(start));
        w.read(start, vec![(1, 0)]);
        assert_eq!(w.load(), None, "one reading says nothing");
        assert!(!w.due(start + Duration::from_millis(400)));
        let second = start + Duration::from_millis(1000);
        assert!(w.due(second));
        w.read(second, vec![(1, 5_000_000)]);
        assert_eq!(w.load().map(|l| l.busiest), Some(0.5));
        // The panel was off for a while: the next reading starts anew.
        w.read(second + Duration::from_secs(30), vec![(1, 9_000_000)]);
        assert_eq!(w.load(), None);
    }
}
