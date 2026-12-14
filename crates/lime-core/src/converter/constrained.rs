//! A conversion that must spell a given text: how the neural engine's answer is read back
//! as dictionary words (docs/SPEC.md "変換の品質").
//!
//! The engine answers one plain string per reading, with no words and no bunsetsu. Reading
//! it back as the cheapest dictionary path that spells exactly that text gives the rest of
//! the IME what it already works with: bunsetsu, candidates, and learning. A text the
//! dictionary cannot spell from the reading is refused, so nothing unrelated to what was
//! typed can be shown.
//!
//! The lattice is the one of `Converter::words`, with the position in the text as part of
//! where an edge ends, so only edges that continue the text can follow each other.

use super::numeral::numerals;
use super::target::Target;
use super::{
    BOUNDARY_POS, Converter, Lattice, NO_NODE, Node, Segment, Source, UNKNOWN_CHAR_COST, Word,
    bunsetsu,
};

impl Converter<'_> {
    /// The bunsetsu of the cheapest dictionary path whose readings make up `kana` and whose
    /// surfaces spell `surface`; `None` when there is none, or when either is empty.
    ///
    /// Symbols and digits are compared without regard to width, and a kana of the reading
    /// may stand for itself in hiragana or katakana (a name the dictionary lacks). Such a
    /// symbol is shown as the reading has it. What was learned for a reading still wins over
    /// `surface`, as it does in `convert`.
    pub fn convert_to(&self, kana: &str, surface: &str) -> Option<Vec<Segment>> {
        let words = self.words_to(kana, surface)?;
        Some(
            bunsetsu::group(words)
                .into_iter()
                .map(|segment| self.with_learned_surface(segment))
                .collect(),
        )
    }

    /// How many chars of `surface`, from its start, the words of the dictionary can spell
    /// from the start of `kana`: where `surface` stops being a reading of it. For telling
    /// why `convert_to` refused a text; the text is spelled in full when it is `surface`'s
    /// length.
    pub fn spelled_chars(&self, kana: &str, surface: &str) -> usize {
        let target = Target::new(surface);
        let lattice = self.lattice_to(kana, &target);
        let furthest = lattice
            .nodes
            .iter()
            .map(|n| n.target_end as usize)
            .max()
            .unwrap_or(0);
        target.original_len(furthest)
    }

    fn words_to(&self, kana: &str, surface: &str) -> Option<Vec<Word>> {
        let target = Target::new(surface);
        let lattice = self.lattice_to(kana, &target);
        let last = self.best_final_node::<true>(&lattice, kana.len(), target.len());
        (last != NO_NODE).then(|| self.apply_learning(kana, self.path_words(&lattice, kana, last)))
    }

    /// Every edge, from the start of `kana` and of the text, that spells the text so far.
    fn lattice_to(&self, kana: &str, target: &Target) -> Lattice {
        let mut lattice = Lattice::new(kana.len(), BOUNDARY_POS);
        if kana.is_empty() || target.len() == 0 {
            return lattice;
        }
        let mut memo = Vec::new();
        let mut states = Vec::new();
        for (start, _) in kana.char_indices() {
            lattice.states_at(start, &mut states);
            for &at in &states {
                self.expand_to(&mut lattice, &mut memo, kana, (start, at), target);
            }
        }
        lattice
    }

    /// Edges that start at byte `start` of the reading and at char `at` of the text.
    fn expand_to(
        &self,
        lattice: &mut Lattice,
        memo: &mut Vec<super::Reach>,
        kana: &str,
        place: (usize, usize),
        target: &Target,
    ) {
        memo.clear();
        self.expand_words_to(lattice, memo, kana, place, target);
        self.expand_numerals(lattice, memo, kana, place, target);
        self.expand_kana_to(lattice, memo, kana, place, target);
    }

    /// Dictionary words that read the reading here and are what the text has here.
    fn expand_words_to(
        &self,
        lattice: &mut Lattice,
        memo: &mut Vec<super::Reach>,
        kana: &str,
        (start, at): (usize, usize),
        target: &Target,
    ) {
        for entry in self.dict.common_prefix(&kana[start..]) {
            let end = start + entry.reading_len;
            let Some(target_end) = target.spelled_by(at, entry.surface()) else {
                continue;
            };
            if !kana.is_char_boundary(end) {
                continue;
            }
            let reach = self.reach_cached::<true>(lattice, memo, (start, at), entry.left_id);
            let node = Node {
                start,
                source: Source::Entry(entry.index() as u32),
                left_id: entry.left_id,
                right_id: entry.right_id,
                cost: i32::from(entry.cost),
                total: reach.cost + i32::from(entry.cost),
                prev: reach.prev,
                next_ending_here: NO_NODE,
                target_end: target_end as u32,
                shown: None,
            };
            lattice.push(end, node);
        }
    }

    /// The kana of the reading here, standing for itself where the text has it.
    fn expand_kana_to(
        &self,
        lattice: &mut Lattice,
        memo: &mut Vec<super::Reach>,
        kana: &str,
        (start, at): (usize, usize),
        target: &Target,
    ) {
        let Some(c) = kana[start..].chars().next() else {
            return;
        };
        let Some((target_end, shown)) = target.stood_for_by(at, c) else {
            return;
        };
        let unknown = self.dict.unknown_pos();
        let reach = self.reach_cached::<true>(lattice, memo, (start, at), unknown);
        let node = Node {
            start,
            source: Source::Unknown,
            left_id: unknown,
            right_id: unknown,
            cost: UNKNOWN_CHAR_COST,
            total: reach.cost + UNKNOWN_CHAR_COST,
            prev: reach.prev,
            next_ending_here: NO_NODE,
            target_end: target_end as u32,
            shown,
        };
        lattice.push(start + c.len_utf8(), node);
    }
}

impl Converter<'_> {
    /// A number read in kana, where the text has its digits. It connects as the dictionary's
    /// own digit words do, since the dictionary has no word for a number.
    fn expand_numerals(
        &self,
        lattice: &mut Lattice,
        memo: &mut Vec<super::Reach>,
        kana: &str,
        (start, at): (usize, usize),
        target: &Target,
    ) {
        for (len, value) in numerals(&kana[start..]) {
            let digits = value.to_string();
            let Some(target_end) = target.spelled_by(at, &digits) else {
                continue;
            };
            let Some(digit) = self.digit_word() else {
                return;
            };
            let reach = self.reach_cached::<true>(lattice, memo, (start, at), digit.left_id);
            lattice.texts.push(digits);
            let node = Node {
                start,
                source: Source::Digits((lattice.texts.len() - 1) as u32),
                left_id: digit.left_id,
                right_id: digit.right_id,
                cost: i32::from(digit.cost),
                total: reach.cost + i32::from(digit.cost),
                prev: reach.prev,
                next_ending_here: NO_NODE,
                target_end: target_end as u32,
                shown: None,
            };
            lattice.push(start + len, node);
        }
    }

    /// The dictionary's cheapest word for a single Arabic digit, found by the reading of
    /// the digits one to nine.
    fn digit_word(&self) -> Option<DigitWord> {
        DIGIT_READINGS.iter().find_map(|reading| {
            self.dict
                .lookup(reading)
                .find(|e| e.surface().chars().all(|c| c.is_ascii_digit()))
                .map(|e| DigitWord {
                    left_id: e.left_id,
                    right_id: e.right_id,
                    cost: e.cost,
                })
        })
    }
}

const DIGIT_READINGS: [&str; 9] = [
    "いち",
    "に",
    "さん",
    "よん",
    "ご",
    "ろく",
    "なな",
    "はち",
    "きゅう",
];

struct DigitWord {
    left_id: u16,
    right_id: u16,
    cost: i16,
}

#[cfg(test)]
mod tests;
