//! The panels' words in the player's language.
//!
//! The painted panels were written in English only, though the menu beside them follows the
//! language chosen there. Their words are in the catalogs (`locales/*.json`, under `panel.` and
//! `advice.`), and every painter asks for them here with the English it was written with: a
//! catalog without the key, or a build without catalogs, still says what it said before.
//!
//! Labels are set as written, in sentence case: capitals spaced out over every heading were
//! decoration, and harder to read at a panel's small sizes.

/// The catalog's words for `key`, or `english`.
pub fn said(key: &str, english: &'static str) -> &'static str {
    victyx_core::i18n::lookup(key).unwrap_or(english)
}

/// A label: the words for `key`.
pub fn label(key: &str, english: &'static str) -> String {
    said(key, english).to_owned()
}

/// The words for `key` with `{0}` filled in by `figure`.
pub fn with(key: &str, english: &'static str, figure: &str) -> String {
    said(key, english).replacen("{0}", figure, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_no_catalog_has_says_its_english() {
        assert_eq!(said("panel.no_such_words", "as written"), "as written");
        assert_eq!(label("panel.no_such_words", "as written"), "as written");
        assert_eq!(with("panel.no_such_words", "scale {0} ms", "33"), "scale 33 ms");
    }

    /// The catalogs' English is what the painters were written with: the pictures of the
    /// panels stay what they were.
    #[test]
    fn the_catalogs_english_is_the_painters() {
        if victyx_core::i18n::language() != "en" {
            return; // (the tests run in the system's language where one is set)
        }
        assert_eq!(label("panel.frame_times", "x"), "Frame times");
        assert_eq!(label("panel.low_01", "x"), "0.1% low");
        assert_eq!(with("panel.typical", "x", "22.6"), "median frame time 22.6 ms");
        assert_eq!(said("advice.card.finding", "x"), "GPU");
    }
}
