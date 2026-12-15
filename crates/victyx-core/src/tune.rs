//! Tuning laps (VIctyx, `VICTYX_TUNE=<switch>[,<switch>...]`): one game, many measurements.
//!
//! Comparing two settings by starting the game twice measures two different starts: the
//! driver's caches, the title's streaming, the background of the PC. Here the switches
//! that may change while the game runs are changed between the laps of the tour
//! (`VICTYX_TOUR`), in one session: a first lap to warm up, then for each switch named four
//! laps off, on, on, off (each order once, so a drift of the PC over the run falls on both
//! sides alike). At the end the laps of each side are put together and the log, and
//! `tune.json` beside `benchmark.json`, say which side was faster and by how much.
//!
//! A switch is *live* when the code that reads it reads it again at each use, and changing
//! it between two uses leaves nothing half done ([`LIVE`]). The value a switch has from the
//! environment stays its value outside the tuning laps.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// The switches that may change while the game runs, and what each one's `on` sets.
pub const LIVE: [(&str, &str); 4] = [
    // A large late submission is cut in two (host/sendprep.rs): decided per submission.
    ("VICTYX_SEND_SPLIT", "1"),
    // Small fed-heap writes gathered into spans (heapfeed.rs): what is gathered is sent
    // before the first write that is not.
    ("VICTYX_HEAP_COALESCE", "1"),
    // The fed heap's copies sent ahead of their submission every 256 announcements
    // (heapfeed.rs `early`): decided at each announcement.
    ("VICTYX_FEED_EARLY", "256"),
    // Job workers woken for what is queued when the main thread starts to wait
    // (victyx-hle's joinwake.rs): decided at each wait.
    ("VICTYX_JOIN_WAKE", "1"),
];

/// [`LIVE`]'s places, for the readers.
pub const SEND_SPLIT: usize = 0;
pub const HEAP_COALESCE: usize = 1;
pub const FEED_EARLY: usize = 2;
pub const JOIN_WAKE: usize = 3;

/// The laps each switch takes: off, on, on, off.
pub const LAPS_EACH: u32 = 4;

/// Per live switch: 0 as the environment says, 1 off, 2 on.
static OVER: [AtomicU8; LIVE.len()] = [const { AtomicU8::new(0) }; LIVE.len()];

/// The index of a live switch by name.
pub fn index(name: &str) -> Option<usize> {
    LIVE.iter().position(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
}

/// The switch's value now: what a tuning lap set, else `from_env`.
#[inline]
pub fn live(index: usize, from_env: bool) -> bool {
    match OVER[index].load(Relaxed) {
        1 => false,
        2 => true,
        _ => from_env,
    }
}

/// Sets switch `index` for the laps to come (`None`: as the environment says).
pub fn set(index: usize, value: Option<bool>) {
    OVER[index].store(
        match value {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        },
        Relaxed,
    );
}

/// The switches `VICTYX_TUNE` names, in its order, each once; names that are not live are
/// said and left out.
pub fn plan_from(list: &str) -> Vec<usize> {
    let mut plan = Vec::new();
    for name in list.split([',', ' ', ';']).filter(|n| !n.trim().is_empty()) {
        match index(name) {
            Some(i) if !plan.contains(&i) => plan.push(i),
            Some(_) => {}
            None => tracing::warn!(
                "VICTYX_TUNE: {name:?} cannot change while the game runs and is left out (live: {})",
                LIVE.iter().map(|l| l.0).collect::<Vec<_>>().join(", ")
            ),
        }
    }
    plan
}

/// `VICTYX_TUNE`'s plan, read once.
pub fn plan() -> &'static [usize] {
    static PLAN: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
    PLAN.get_or_init(|| std::env::var("VICTYX_TUNE").map(|v| plan_from(&v)).unwrap_or_default())
}

/// The laps a plan of `n` switches takes: the warm-up and four each.
pub fn laps_for(n: usize) -> u32 {
    if n == 0 { 0 } else { 1 + LAPS_EACH * n as u32 }
}

/// What lap `lap` (0 the warm-up) of a plan measures: the switch and its side, or `None`
/// for the warm-up and past the plan's end.
pub fn lap_side(plan: &[usize], lap: u32) -> Option<(usize, bool)> {
    let k = lap.checked_sub(1)?;
    let which = *plan.get((k / LAPS_EACH) as usize)?;
    // off, on, on, off
    Some((which, matches!(k % LAPS_EACH, 1 | 2)))
}

/// Sets the switches for lap `lap` of `plan`: the one it measures as its side says, the
/// others as the environment says. Returns what it measures.
pub fn begin_lap(plan: &[usize], lap: u32) -> Option<(usize, bool)> {
    for &i in plan {
        set(i, None);
    }
    let side = lap_side(plan, lap);
    if let Some((i, on)) = side {
        set(i, Some(on));
    }
    side
}

/// One measured lap: its frames a second and its 99th-percentile frame time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub fps: f32,
    pub ms_99: f32,
}

/// One switch's verdict from its laps.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub name: &'static str,
    pub off: Measured,
    pub on: Measured,
    /// On against off in frames a second, in percent.
    pub gain: f32,
    /// Whether both laps on were faster than both laps off (or both slower): the gain
    /// is not one lap's luck.
    pub agrees: bool,
}

/// The least gain, in percent, taken as one: below it the laps' own spread.
pub const LEAST_GAIN: f32 = 1.5;

impl Verdict {
    /// Whether the switch is worth turning on here (+), off (-), or neither (0).
    pub fn says(&self) -> i8 {
        if !self.agrees || self.gain.abs() < LEAST_GAIN {
            0
        } else if self.gain > 0.0 {
            1
        } else {
            -1
        }
    }
}

/// The verdict on switch `which` from its laps (`(on, measured)` in any order).
pub fn verdict(which: usize, laps: &[(bool, Measured)]) -> Option<Verdict> {
    let side = |on: bool| laps.iter().filter(move |l| l.0 == on).map(|l| l.1);
    let (offs, ons): (Vec<_>, Vec<_>) = (side(false).collect(), side(true).collect());
    if offs.is_empty() || ons.is_empty() {
        return None;
    }
    let mean = |v: &[Measured]| Measured {
        fps: v.iter().map(|m| m.fps).sum::<f32>() / v.len() as f32,
        ms_99: v.iter().map(|m| m.ms_99).sum::<f32>() / v.len() as f32,
    };
    let (off, on) = (mean(&offs), mean(&ons));
    let gain = if off.fps > 0.0 { (on.fps / off.fps - 1.0) * 100.0 } else { 0.0 };
    let low = |v: &[Measured]| v.iter().map(|m| m.fps).fold(f32::INFINITY, f32::min);
    let high = |v: &[Measured]| v.iter().map(|m| m.fps).fold(f32::NEG_INFINITY, f32::max);
    let agrees = low(&ons) > high(&offs) || high(&ons) < low(&offs);
    Some(Verdict { name: LIVE[which].0, off, on, gain, agrees })
}

/// The verdicts as `tune.json`: `{"switches":[{"name":..,"off_fps":..,...}]}`.
pub fn json(verdicts: &[Verdict]) -> String {
    let items: Vec<String> = verdicts
        .iter()
        .map(|v| {
            format!(
                "{{\"name\":\"{}\",\"on_value\":\"{}\",\"off_fps\":{:.2},\"on_fps\":{:.2},\"off_ms_99\":{:.2},\"on_ms_99\":{:.2},\"gain_percent\":{:.2},\"agrees\":{},\"says\":{}}}",
                v.name,
                LIVE.iter().find(|l| l.0 == v.name).map_or("1", |l| l.1),
                v.off.fps,
                v.on.fps,
                v.off.ms_99,
                v.on.ms_99,
                v.gain,
                v.agrees,
                v.says()
            )
        })
        .collect();
    format!("{{\"switches\":[{}]}}", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_early_feed_is_live_and_on_sends_every_256() {
        assert_eq!(plan_from("victyx_feed_early"), vec![FEED_EARLY]);
        assert_eq!(LIVE[FEED_EARLY], ("VICTYX_FEED_EARLY", "256"));
    }

    #[test]
    fn a_plan_takes_live_names_once_in_order_and_its_laps_go_off_on_on_off() {
        let plan = plan_from("victyx_heap_coalesce, VICTYX_SEND_SPLIT;VICTYX_DRAW_SORT,VICTYX_SEND_SPLIT");
        assert_eq!(plan, vec![1, 0]);
        assert_eq!(laps_for(plan.len()), 9);
        assert_eq!(laps_for(0), 0);
        let sides: Vec<_> = (0..10).map(|lap| lap_side(&plan, lap)).collect();
        assert_eq!(
            sides,
            vec![
                None,
                Some((1, false)),
                Some((1, true)),
                Some((1, true)),
                Some((1, false)),
                Some((0, false)),
                Some((0, true)),
                Some((0, true)),
                Some((0, false)),
                None,
            ]
        );
    }

    #[test]
    fn a_lap_sets_its_switch_and_puts_the_others_back() {
        let plan = [0, 1];
        assert_eq!(begin_lap(&plan, 2), Some((0, true)));
        assert!(live(0, false));
        assert!(live(1, true) && !live(1, false), "the other as the environment says");
        assert_eq!(begin_lap(&plan, 5), Some((1, false)));
        assert!(live(0, true) && !live(0, false));
        assert!(!live(1, true));
        assert_eq!(begin_lap(&plan, 0), None);
        assert!(live(1, true) && !live(1, false));
    }

    #[test]
    fn a_verdict_needs_both_laps_on_one_side_and_a_gain_past_the_spread() {
        let m = |fps: f32| Measured { fps, ms_99: 1000.0 / fps * 1.3 };
        let clear = verdict(0, &[(false, m(40.0)), (true, m(41.5)), (true, m(41.3)), (false, m(40.2))]).unwrap();
        assert!(clear.agrees && clear.gain > 3.0);
        assert_eq!(clear.says(), 1);
        let mixed = verdict(0, &[(false, m(40.0)), (true, m(41.5)), (true, m(39.9)), (false, m(40.2))]).unwrap();
        assert!(!mixed.agrees);
        assert_eq!(mixed.says(), 0);
        let small = verdict(1, &[(false, m(40.0)), (true, m(40.3)), (true, m(40.2)), (false, m(40.1))]).unwrap();
        assert!(small.agrees);
        assert_eq!(small.says(), 0, "under {LEAST_GAIN}%");
        let worse = verdict(1, &[(false, m(40.0)), (true, m(38.0)), (true, m(38.2)), (false, m(40.1))]).unwrap();
        assert_eq!(worse.says(), -1);
        assert!(verdict(0, &[(false, m(40.0))]).is_none());
        let j = json(&[clear]);
        assert!(j.starts_with("{\"switches\":[{\"name\":\"VICTYX_SEND_SPLIT\",\"on_value\":\"1\""), "{j}");
        assert!(j.contains("\"says\":1"));
    }
}
