//! What a session was like, kept for the launcher: the record and its JSON.
//!
//! The launcher's status line said how the last session ran from the log's frame lines: a rate.
//! What a player can act on is more than the rate: which side held it (the card, the processor,
//! the frame cap) and for how much of the time, since that decides whether a smaller render
//! size, frame generation or nothing in the picture settings would raise it. A [`Record`] counts
//! the seconds of play by that ([`crate::held`]) and keeps each second's rate; its
//! [`Record::json`] is the small file the launcher reads.
//!
//! Counted are seconds of play only (a load or a hold has no rate worth keeping): the engine
//! decides which those are and when the file is written.

use crate::held::Held;

/// The most seconds kept (six hours; the counts go on past it, the rates' list does not).
const MOST: usize = 6 * 3600;
/// The points of the rate's course written for the launcher's graph.
pub const COURSE: usize = 120;

/// A session so far.
#[derive(Clone, Debug, Default)]
pub struct Record {
    /// When it began, in seconds since 1970.
    pub started_unix: u64,
    /// Each second of play: its rate.
    rates: Vec<f32>,
    /// Seconds by what held the rate: the card, the cap, the processor, not known (the card's
    /// share was not).
    held: [u64; 4],
    /// The render size's steps while the engine chooses it: the second of play, and the size's name.
    steps: Vec<(u64, &'static str)>,
    last_size: Option<&'static str>,
}

fn slot(held: Option<Held>) -> usize {
    match held {
        Some(Held::Card) => 0,
        Some(Held::Cap) => 1,
        Some(Held::Processor) => 2,
        None => 3,
    }
}

impl Record {
    pub fn new(started_unix: u64) -> Record {
        Record { started_unix, ..Record::default() }
    }

    /// The seconds of play counted.
    pub fn seconds(&self) -> u64 {
        self.held.iter().sum()
    }

    /// The seconds `held` held the rate (`None`: it was not known).
    pub fn held(&self, held: Option<Held>) -> u64 {
        self.held[slot(held)]
    }

    /// The render size's steps: the second of play, and the size's name.
    pub fn steps(&self) -> &[(u64, &'static str)] {
        &self.steps
    }

    /// A second of play at `fps`, the rate held by `held`, with the render size `size` if the
    /// engine chooses it.
    pub fn add(&mut self, fps: f64, held: Option<Held>, size: Option<&'static str>) {
        if size != self.last_size {
            if let Some(size) = size {
                self.steps.push((self.seconds(), size));
            }
            self.last_size = size;
        }
        self.held[slot(held)] += 1;
        if self.rates.len() < MOST {
            self.rates.push(fps as f32);
        }
    }

    /// The typical rate (the median second's) and the slowest tenth's (the mean of the slowest
    /// tenth of the seconds, one at the least); none without a second of play.
    pub fn figures(&self) -> Option<(f32, f32)> {
        if self.rates.is_empty() {
            return None;
        }
        let mut sorted = self.rates.clone();
        sorted.sort_unstable_by(f32::total_cmp);
        let tenth = sorted.len().div_ceil(10);
        Some((sorted[sorted.len() / 2], sorted[..tenth].iter().sum::<f32>() / tenth as f32))
    }

    /// The rate's course in at most [`COURSE`] points, each the mean of its stretch of seconds.
    pub fn course(&self) -> Vec<f32> {
        let per = self.rates.len().div_ceil(COURSE).max(1);
        self.rates.chunks(per).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect()
    }

    /// What follows for the settings from what held the rate ([`crate::advice`]); none while
    /// that is known for under half of the seconds.
    pub fn advice(&self) -> Option<crate::advice::Advice> {
        let known = self.held[0] + self.held[1] + self.held[2];
        if known * 2 < self.seconds() {
            return None;
        }
        crate::advice::Advice::of_seconds(self.held[0], self.held[1], self.held[2])
    }

    /// The record as the launcher reads it.
    pub fn json(&self) -> String {
        let (typical, low) = self.figures().unwrap_or((0.0, 0.0));
        let course: Vec<String> = self.course().iter().map(|r| format!("{r:.1}")).collect();
        let steps: Vec<String> = self.steps.iter().map(|(at, size)| format!("{{\"second\": {at}, \"size\": \"{size}\"}}")).collect();
        let advice = self.advice().map_or("null".to_owned(), |a| format!("\"{}\"", a.key()));
        format!(
            "{{\n  \"version\": 1,\n  \"started_unix\": {},\n  \"seconds\": {},\n  \"typical_fps\": {typical:.1},\n  \"slowest_tenth_fps\": {low:.1},\n  \
             \"held_seconds\": {{\"card\": {}, \"cap\": {}, \"processor\": {}, \"unknown\": {}}},\n  \"advice\": {advice},\n  \"render_size_steps\": [{}],\n  \"fps_course\": [{}]\n}}\n",
            self.started_unix,
            self.seconds(),
            self.held[0],
            self.held[1],
            self.held[2],
            self.held[3],
            steps.join(", "),
            course.join(", "),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_figures_are_the_median_second_and_the_slowest_tenth() {
        let mut log = Record::new(0);
        assert_eq!(log.figures(), None);
        for i in 0..100 {
            log.add(if i < 10 { 30.0 } else { 60.0 }, Some(if i < 10 { Held::Card } else { Held::Cap }), None);
        }
        assert_eq!(log.figures(), Some((60.0, 30.0)));
        assert_eq!(log.seconds(), 100);
        assert_eq!((log.held(Some(Held::Card)), log.held(Some(Held::Cap))), (10, 90));
    }

    #[test]
    fn the_course_is_short_however_long_the_session() {
        let mut log = Record::new(0);
        for i in 0..1000 {
            log.add(f64::from(40 + i % 3), Some(Held::Processor), None);
        }
        let course = log.course();
        assert!(course.len() <= COURSE && course.len() >= COURSE / 2);
        assert!(course.iter().all(|r| (40.0..=42.0).contains(r)));
    }

    #[test]
    fn a_change_of_the_size_is_a_step_with_its_second() {
        let mut log = Record::new(7);
        log.add(50.0, Some(Held::Card), Some("performance"));
        log.add(50.0, Some(Held::Card), Some("performance"));
        log.add(58.0, Some(Held::Card), Some("ultra performance"));
        assert_eq!(log.steps(), [(0, "performance"), (2, "ultra performance")]);
        let json = log.json();
        assert!(json.contains("\"started_unix\": 7"));
        assert!(json.contains("\"seconds\": 3"));
        assert!(json.contains("{\"second\": 2, \"size\": \"ultra performance\"}"));
        assert!(json.contains("\"held_seconds\": {\"card\": 3, \"cap\": 0, \"processor\": 0, \"unknown\": 0}"));
    }

    #[test]
    fn a_second_with_the_card_s_share_unknown_is_counted_apart() {
        let mut log = Record::new(0);
        log.add(45.0, None, None);
        assert_eq!((log.seconds(), log.held(None)), (1, 1));
        // Known for none of its seconds: nothing is advised.
        assert_eq!(log.advice(), None);
        assert!(log.json().contains("\"advice\": null"));
        for _ in 0..3 {
            log.add(45.0, Some(Held::Processor), None);
        }
        assert_eq!(log.advice(), Some(crate::advice::Advice::Processor));
        assert!(log.json().contains("\"advice\": \"processor\""));
    }
}
