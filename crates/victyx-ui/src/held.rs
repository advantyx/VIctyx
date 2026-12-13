//! What holds the frame rate: the graphics card, the processor, or the frame cap. Worked out
//! from three figures of the frame line, the same way for the performance card's row, the
//! session record and the benchmark card.

/// What holds the frame rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Card,
    Cap,
    Processor,
}

impl Held {
    /// The key of its name in the language catalogs.
    pub fn key(self) -> &'static str {
        match self {
            Held::Card => "perf.held.card",
            Held::Cap => "perf.held.cap",
            Held::Processor => "perf.held.processor",
        }
    }
}

/// What holds a rate of `fps` with the card busy `busy` percent of the time under a cap of `cap`
/// frames a second: the cap within a frame and a half of it, else the card from 95 % busy, else
/// the processor.
pub fn held_by(fps: f32, busy: f32, cap: f32) -> Held {
    if fps >= cap - 1.5 {
        Held::Cap
    } else if busy >= 95.0 {
        Held::Card
    } else {
        Held::Processor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_is_held_by_the_cap_then_the_card_then_the_processor() {
        assert_eq!(held_by(59.6, 99.0, 60.0), Held::Cap);
        assert_eq!(held_by(44.0, 97.0, 60.0), Held::Card);
        assert_eq!(held_by(44.0, 71.0, 60.0), Held::Processor);
        assert_eq!(held_by(118.9, 60.0, 120.0), Held::Cap);
    }
}
