//! Words grouped into bunsetsu: a content word with whatever attaches to it.
//!
//! The lattice finds words; the user moves, picks and stretches bunsetsu, so this is
//! the unit the session works with. Each bunsetsu keeps its words so that the part a
//! candidate may replace (the head) can be told from the part that stays (the tail).

use crate::dict::PosKind;

/// One word of the conversion path with what the grouping and the candidates need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub reading: String,
    pub surface: String,
    pub left_id: u16,
    pub right_id: u16,
    pub cost: i32,
    /// Kind of `left_id`: how the word joins what comes before it.
    pub head: PosKind,
    /// Kind of `right_id`: what the word lets the next word do.
    pub tail: PosKind,
}

impl Word {
    /// Prefix, numeral and symbol rules apply to words made of that kind only. A compound
    /// such as 十一回 starts as a numeral and ends as a suffix, and takes no part in a run.
    fn is_wholly(&self, kind: PosKind) -> bool {
        self.head == kind && self.tail == kind
    }
}

/// Whether `next` hangs on `prev` as its attachment (a particle, an auxiliary, a suffix,
/// する after a noun), as opposed to being joined only because of a prefix or a numeral run.
pub(super) fn attaches(prev: &Word, next: &Word) -> bool {
    if prev.is_wholly(PosKind::Symbol) {
        return false;
    }
    match next.head {
        PosKind::Attached => true,
        PosKind::SuruVerb => prev.tail == PosKind::SahenNoun,
        _ => false,
    }
}

fn joins(prev: &Word, next: &Word) -> bool {
    if prev.is_wholly(PosKind::Symbol) || next.is_wholly(PosKind::Symbol) {
        return false;
    }
    attaches(prev, next)
        || prev.is_wholly(PosKind::Prefix)
        || (prev.is_wholly(PosKind::Number) && next.is_wholly(PosKind::Number))
}

/// A head this short is learned together with its tail, so what it records stays
/// confined to that bunsetsu (see `learning::bunsetsu_key`).
pub const MIN_HEAD_CHARS_TO_LEARN_ALONE: usize = 2;

/// A bunsetsu, as shown and as selected. `surface` is what the words spell unless the
/// user's choice for the whole bunsetsu replaced it; `words` are always the dictionary's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub reading: String,
    pub surface: String,
    pub words: Vec<Word>,
}

impl Segment {
    pub(super) fn from_words(words: Vec<Word>) -> Segment {
        Segment {
            reading: words.iter().map(|w| w.reading.as_str()).collect(),
            surface: words.iter().map(|w| w.surface.as_str()).collect(),
            words,
        }
    }

    /// Text that is shown as it stands, such as typed letters: one independent word whose
    /// connection ids are `pos` (the dictionary's unknown-word POS).
    pub fn literal(reading: String, surface: String, pos: u16) -> Segment {
        let word = Word {
            reading: reading.clone(),
            surface: surface.clone(),
            left_id: pos,
            right_id: pos,
            cost: 0,
            head: PosKind::Independent,
            tail: PosKind::Independent,
        };
        Segment {
            reading,
            surface,
            words: vec![word],
        }
    }

    /// Index of the first word that attaches to the one before it; the words from there on
    /// are the tail a candidate leaves alone. `None` when the segment has no tail.
    pub fn tail_start(&self) -> Option<usize> {
        self.words
            .windows(2)
            .position(|pair| attaches(&pair[0], &pair[1]))
            .map(|i| i + 1)
    }

    /// Whether the head is too short to be learned alone while a tail follows it, so
    /// that a choice is learned for the bunsetsu as a whole (は|が).
    pub fn has_short_head_and_tail(&self) -> bool {
        let head_chars: usize = self
            .head_words()
            .iter()
            .map(|w| w.reading.chars().count())
            .sum();
        self.tail_start().is_some() && head_chars < MIN_HEAD_CHARS_TO_LEARN_ALONE
    }

    pub fn head_words(&self) -> &[Word] {
        &self.words[..self.tail_start().unwrap_or(self.words.len())]
    }

    pub fn tail_words(&self) -> &[Word] {
        &self.words[self.tail_start().unwrap_or(self.words.len())..]
    }
}

fn joined(words: &[Word], text: impl Fn(&Word) -> &str) -> String {
    words.iter().map(text).collect()
}

impl Segment {
    pub fn head_reading(&self) -> String {
        joined(self.head_words(), |w| &w.reading)
    }

    pub fn head_surface(&self) -> String {
        joined(self.head_words(), |w| &w.surface)
    }

    pub fn tail_reading(&self) -> String {
        joined(self.tail_words(), |w| &w.reading)
    }

    pub fn tail_surface(&self) -> String {
        joined(self.tail_words(), |w| &w.surface)
    }
}

/// Groups consecutive words into bunsetsu.
pub(super) fn group(words: Vec<Word>) -> Vec<Segment> {
    let mut groups: Vec<Vec<Word>> = Vec::new();
    for word in words {
        match groups.last_mut() {
            Some(group) if group.last().is_some_and(|prev| joins(prev, &word)) => group.push(word),
            _ => groups.push(vec![word]),
        }
    }
    groups.into_iter().map(Segment::from_words).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(reading: &str, head: PosKind, tail: PosKind) -> Word {
        Word {
            reading: reading.into(),
            surface: reading.into(),
            left_id: 0,
            right_id: 0,
            cost: 0,
            head,
            tail,
        }
    }

    fn w(reading: &str, kind: PosKind) -> Word {
        word(reading, kind, kind)
    }

    fn readings(words: Vec<Word>) -> Vec<String> {
        group(words).into_iter().map(|s| s.reading).collect()
    }

    #[test]
    fn an_attached_word_joins_the_word_before_it() {
        let words = vec![
            w("きょう", PosKind::Independent),
            w("は", PosKind::Attached),
            w("あめ", PosKind::Independent),
            w("です", PosKind::Attached),
        ];
        assert_eq!(readings(words), ["きょうは", "あめです"]);
    }

    #[test]
    fn attached_words_chain_and_a_leading_one_starts_its_own_bunsetsu() {
        let words = vec![
            w("は", PosKind::Attached),
            w("が", PosKind::Attached),
            w("たべ", PosKind::Independent),
            w("て", PosKind::Attached),
            w("いる", PosKind::Attached),
        ];
        assert_eq!(readings(words), ["はが", "たべている"]);
    }

    #[test]
    fn a_prefix_joins_the_word_after_it() {
        let words = vec![w("お", PosKind::Prefix), w("かね", PosKind::Independent)];
        assert_eq!(readings(words), ["おかね"]);
    }

    #[test]
    fn numerals_and_their_suffix_make_one_bunsetsu() {
        let words = vec![
            w("じゅう", PosKind::Number),
            w("に", PosKind::Number),
            w("がつ", PosKind::Attached),
        ];
        assert_eq!(readings(words), ["じゅうにがつ"]);
    }

    #[test]
    fn a_compound_numeral_does_not_extend_a_numeral_run() {
        let words = vec![
            word("じゅういちかい", PosKind::Number, PosKind::Attached),
            w("に", PosKind::Number),
        ];
        assert_eq!(readings(words), ["じゅういちかい", "に"]);
    }

    #[test]
    fn symbols_stand_alone_and_nothing_attaches_to_them() {
        let words = vec![
            w("あめ", PosKind::Independent),
            w("、", PosKind::Symbol),
            w("です", PosKind::Attached),
        ];
        assert_eq!(readings(words), ["あめ", "、", "です"]);
    }

    #[test]
    fn a_word_that_only_ends_like_a_symbol_still_takes_particles() {
        let words = vec![
            word("あいすばー", PosKind::Independent, PosKind::Symbol),
            w("の", PosKind::Attached),
        ];
        assert_eq!(readings(words), ["あいすばーの"]);
    }

    #[test]
    fn suru_joins_only_a_noun_that_takes_it() {
        let words = vec![
            w("にゅうりょく", PosKind::SahenNoun),
            w("する", PosKind::SuruVerb),
            w("あめ", PosKind::Independent),
            w("する", PosKind::SuruVerb),
        ];
        assert_eq!(readings(words), ["にゅうりょくする", "あめ", "する"]);
    }

    #[test]
    fn the_tail_starts_at_the_first_attached_word() {
        let segment = group(vec![
            w("お", PosKind::Prefix),
            w("かね", PosKind::Independent),
            w("は", PosKind::Attached),
            w("ない", PosKind::Attached),
        ])
        .remove(0);
        let readings = |words: &[Word]| -> String { words.iter().map(|w| &*w.reading).collect() };
        assert_eq!(readings(segment.head_words()), "おかね");
        assert_eq!(readings(segment.tail_words()), "はない");
    }

    #[test]
    fn a_segment_without_attachments_has_no_tail() {
        let segment = Segment::literal("a".into(), "A".into(), 0);
        assert_eq!(segment.tail_start(), None);
        assert!(segment.tail_words().is_empty());
        assert_eq!(segment.head_words().len(), 1);
    }
}
