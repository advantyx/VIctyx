//! The bottleneck over a stretch of time, in one word: GPU, CPU, frame cap, or both by turns.
//!
//! The benchmark card and the session record say which side held the rate and for how much of
//! the time. [`Advice::of`] draws one answer from the shares, so the panels, the JSON files and
//! the launcher name the same bottleneck.
//!
//! It is deliberately coarse: a side "holds" from three fifths of the seconds; anything less
//! clear is said to be shared, and nothing is advised from no figures.

/// The conclusion drawn from what held the rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    /// The graphics card set the pace.
    Card,
    /// The processor set the pace.
    Processor,
    /// The frame cap was reached most of the time.
    Cap,
    /// The card and the processor took turns.
    Shared,
}

/// A side holds the rate from this share of the seconds.
const HOLDS: f32 = 0.6;

impl Advice {
    /// From the shares of the time the card, the frame cap and the processor held the rate
    /// (as [`crate::benchmark::shares`] gives them); none without them.
    pub fn of(shares: Option<[f32; 3]>) -> Option<Advice> {
        let [card, cap, processor] = shares?;
        Some(if cap >= HOLDS {
            Advice::Cap
        } else if card >= HOLDS {
            Advice::Card
        } else if processor >= HOLDS {
            Advice::Processor
        } else if cap > card && cap > processor {
            // Under the cap more than under either side, though not three fifths of the time.
            Advice::Cap
        } else {
            Advice::Shared
        })
    }

    /// From seconds counted by what held the rate: the card, the cap, the processor.
    pub fn of_seconds(card: u64, cap: u64, processor: u64) -> Option<Advice> {
        let known = card + cap + processor;
        Advice::of((known > 0).then(|| [card, cap, processor].map(|s| s as f32 / known as f32)))
    }

    /// Its name in the JSON files.
    pub fn key(self) -> &'static str {
        match self {
            Advice::Card => "card",
            Advice::Processor => "processor",
            Advice::Cap => "cap",
            Advice::Shared => "shared",
        }
    }

    /// The bottleneck, named as a player names it.
    pub fn finding(self) -> &'static str {
        match self {
            Advice::Card => "GPU",
            Advice::Processor => "CPU",
            Advice::Cap => "Frame cap",
            Advice::Shared => "GPU and CPU",
        }
    }

    /// The finding in the player's language.
    pub fn finding_said(self) -> &'static str {
        crate::words::said(&format!("advice.{}.finding", self.key()), self.finding())
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_holds_from_three_fifths_of_the_time() {
        assert_eq!(Advice::of(None), None);
        assert_eq!(Advice::of(Some([0.97, 0.0, 0.03])), Some(Advice::Card));
        assert_eq!(Advice::of(Some([0.1, 0.0, 0.9])), Some(Advice::Processor));
        assert_eq!(Advice::of(Some([0.2, 0.7, 0.1])), Some(Advice::Cap));
        assert_eq!(Advice::of(Some([0.5, 0.0, 0.5])), Some(Advice::Shared));
        assert_eq!(Advice::of(Some([0.59, 0.0, 0.41])), Some(Advice::Shared));
        // The cap most of all, though under three fifths: still room.
        assert_eq!(Advice::of(Some([0.3, 0.5, 0.2])), Some(Advice::Cap));
    }

    #[test]
    fn seconds_are_shares_of_those_known() {
        assert_eq!(Advice::of_seconds(0, 0, 0), None);
        assert_eq!(Advice::of_seconds(90, 5, 5), Some(Advice::Card));
        assert_eq!(Advice::of_seconds(10, 0, 30), Some(Advice::Processor));
    }

    #[test]
    fn every_advice_has_its_words() {
        for a in [Advice::Card, Advice::Processor, Advice::Cap, Advice::Shared] {
            assert!(!a.finding().is_empty() && !a.finding().ends_with('.'));
            assert!(a.key().chars().all(|c| c.is_ascii_lowercase()));
        }
    }
}
