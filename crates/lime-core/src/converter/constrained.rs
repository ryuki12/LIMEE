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

    fn words_to(&self, kana: &str, surface: &str) -> Option<Vec<Word>> {
        let target = Target::new(surface);
        if kana.is_empty() || target.len() == 0 {
            return None;
        }
        let mut lattice = Lattice::new(kana.len(), BOUNDARY_POS);
        let mut memo = Vec::new();
        let mut states = Vec::new();
        for (start, _) in kana.char_indices() {
            lattice.states_at(start, &mut states);
            for &at in &states {
                self.expand_to(&mut lattice, &mut memo, kana, (start, at), &target);
            }
        }
        let last = self.best_final_node(&lattice, kana.len(), target.len());
        (last != NO_NODE).then(|| self.apply_learning(kana, self.path_words(&lattice, kana, last)))
    }

    /// Edges that start at byte `start` of the reading and at char `at` of the text.
    fn expand_to(
        &self,
        lattice: &mut Lattice,
        memo: &mut Vec<super::Reach>,
        kana: &str,
        (start, at): (usize, usize),
        target: &Target,
    ) {
        memo.clear();
        let rest = &kana[start..];
        for entry in self.dict.common_prefix(rest) {
            let end = start + entry.reading_len;
            let Some(target_end) = target.spelled_by(at, entry.surface()) else {
                continue;
            };
            if !kana.is_char_boundary(end) {
                continue;
            }
            let reach = self.reach_cached(lattice, memo, (start, at), entry.left_id);
            let node = Node {
                start,
                source: Source::Entry(entry.index()),
                left_id: entry.left_id,
                right_id: entry.right_id,
                cost: i32::from(entry.cost),
                total: reach.cost + i32::from(entry.cost),
                prev: reach.prev,
                next_ending_here: NO_NODE,
                target_end,
                shown: None,
            };
            lattice.push(end, node);
        }
        let Some(c) = rest.chars().next() else {
            return;
        };
        if let Some((target_end, shown)) = target.stood_for_by(at, c) {
            let unknown = self.dict.unknown_pos();
            let reach = self.reach_cached(lattice, memo, (start, at), unknown);
            let node = Node {
                start,
                source: Source::Unknown,
                left_id: unknown,
                right_id: unknown,
                cost: UNKNOWN_CHAR_COST,
                total: reach.cost + UNKNOWN_CHAR_COST,
                prev: reach.prev,
                next_ending_here: NO_NODE,
                target_end,
                shown,
            };
            lattice.push(start + c.len_utf8(), node);
        }
    }
}

#[cfg(test)]
mod tests;
