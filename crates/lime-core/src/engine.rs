//! Live-conversion engine: re-converts the whole sentence on every keystroke.

use std::sync::Arc;

use crate::converter::{Converter, Segment};
use crate::dict::Dictionary;
use crate::romaji::RomajiConverter;

pub struct LiveEngine {
    romaji: RomajiConverter,
    dict: Arc<Dictionary>,
}

/// Without a dictionary the engine passes kana through unconverted.
impl Default for LiveEngine {
    fn default() -> Self {
        Self::new(Arc::new(Dictionary::empty()))
    }
}

impl LiveEngine {
    pub fn new(dict: Arc<Dictionary>) -> LiveEngine {
        LiveEngine {
            romaji: RomajiConverter::new(),
            dict,
        }
    }

    /// Returns true when the character was accepted as input.
    pub fn push_char(&mut self, c: char) -> bool {
        self.romaji.push(c)
    }

    /// Deletes one pending romaji letter, or else one kana.
    pub fn backspace(&mut self) -> bool {
        self.romaji.backspace()
    }

    pub fn is_empty(&self) -> bool {
        self.romaji.is_empty()
    }

    /// Settled kana followed by the pending romaji letters.
    pub fn kana(&self) -> String {
        format!("{}{}", self.romaji.kana(), self.romaji.pending())
    }

    /// Converted text with the pending romaji appended as typed.
    pub fn preedit(&self) -> String {
        let converted: String = self.segments().into_iter().map(|s| s.surface).collect();
        format!("{converted}{}", self.romaji.pending())
    }

    /// Segmentation of the settled kana only; pending romaji is excluded.
    pub fn segments(&self) -> Vec<Segment> {
        Converter::new(&self.dict).convert(self.romaji.kana())
    }

    /// Settles a trailing `n`, returns the converted text and resets the engine.
    pub fn commit(&mut self) -> String {
        self.romaji.finish();
        let text = self.segments().into_iter().map(|s| s.surface).collect();
        self.romaji.clear();
        text
    }

    /// Like `commit` but returns hiragana without conversion.
    pub fn commit_kana(&mut self) -> String {
        self.romaji.finish();
        let text = self.romaji.kana().to_string();
        self.romaji.clear();
        text
    }

    pub fn clear(&mut self) {
        self.romaji.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{dict, Word};

    const NOUN: u16 = 1;
    const WORDS: [Word; 10] = [
        ("わたし", "私", NOUN, NOUN, 100),
        ("は", "は", NOUN, NOUN, 100),
        ("きょう", "今日", NOUN, NOUN, 100),
        ("いい", "いい", NOUN, NOUN, 100),
        ("てんき", "天気", NOUN, NOUN, 100),
        ("です", "です", NOUN, NOUN, 100),
        ("ね", "ね", NOUN, NOUN, 100),
        ("がくせい", "学生", NOUN, NOUN, 100),
        ("にほん", "日本", NOUN, NOUN, 100),
        ("ご", "語", NOUN, NOUN, 100),
    ];

    fn engine() -> LiveEngine {
        LiveEngine::new(Arc::new(dict(&WORDS, 2, &[], NOUN)))
    }

    fn type_str(e: &mut LiveEngine, s: &str) {
        s.chars().for_each(|c| {
            assert!(e.push_char(c));
        });
    }

    #[test]
    fn preedit_is_updated_after_every_keystroke() {
        let mut e = engine();
        let mut seen = Vec::new();
        for c in "watashiha".chars() {
            e.push_char(c);
            seen.push(e.preedit());
        }
        assert_eq!(seen[0], "w");
        assert_eq!(seen[1], "わ");
        assert_eq!(seen[6], "私");
        assert_eq!(seen[7], "私h");
        assert_eq!(seen[8], "私は");
    }

    #[test]
    fn whole_sentence_is_reconverted_as_more_is_typed() {
        let mut e = engine();
        type_str(&mut e, "kyouhaiitenkidesune");
        assert_eq!(e.preedit(), "今日はいい天気ですね");
        assert_eq!(e.kana(), "きょうはいいてんきですね");
    }

    #[test]
    fn pending_romaji_is_appended_as_typed() {
        let mut e = engine();
        type_str(&mut e, "gakusek");
        assert_eq!(e.preedit(), "がくせk");
        assert_eq!(e.kana(), "がくせk");
    }

    #[test]
    fn commit_returns_converted_text_and_clears_state() {
        let mut e = engine();
        type_str(&mut e, "watashihagakuseidesu");
        assert_eq!(e.commit(), "私は学生です");
        assert!(e.is_empty());
        assert_eq!(e.preedit(), "");
        assert!(e.segments().is_empty());
    }

    #[test]
    fn commit_settles_trailing_n_as_hatsuon() {
        let mut e = engine();
        type_str(&mut e, "nihon");
        assert_eq!(e.commit_kana(), "にほん");
        type_str(&mut e, "nihon");
        assert_eq!(e.commit(), "日本");
    }

    #[test]
    fn commit_kana_skips_conversion_and_clears() {
        let mut e = engine();
        type_str(&mut e, "kyou");
        assert_eq!(e.commit_kana(), "きょう");
        assert!(e.is_empty());
    }

    #[test]
    fn backspace_walks_back_through_pending_then_kana() {
        let mut e = engine();
        type_str(&mut e, "kyok");
        assert!(e.backspace());
        assert_eq!(e.kana(), "きょ");
        assert!(e.backspace());
        assert_eq!(e.kana(), "き");
        assert!(e.backspace());
        assert!(!e.backspace());
        assert!(e.is_empty());
    }

    #[test]
    fn unsupported_characters_are_not_accepted() {
        let mut e = engine();
        assert!(!e.push_char('A'));
        assert!(!e.push_char(' '));
        assert!(e.is_empty());
    }

    #[test]
    fn commit_on_empty_engine_returns_empty_string() {
        let mut e = engine();
        assert_eq!(e.commit(), "");
        assert_eq!(e.commit_kana(), "");
    }

    #[test]
    fn clear_discards_input_without_committing() {
        let mut e = engine();
        type_str(&mut e, "kyou");
        e.clear();
        assert!(e.is_empty());
    }

    #[test]
    fn default_engine_keeps_kana_unconverted() {
        let mut e = LiveEngine::default();
        type_str(&mut e, "kyou");
        assert_eq!(e.preedit(), "きょう");
        assert_eq!(e.commit(), "きょう");
    }
}
