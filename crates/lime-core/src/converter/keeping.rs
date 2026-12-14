//! Converting text that continues what is already shown, so that what the user has seen
//! does not change under them (docs/SPEC.md "変換の品質").
//!
//! After the neural engine's answer replaced the dictionary's text, the next keystroke would
//! bring the dictionary's text back for a moment, until the next answer. The words already
//! shown are kept instead, except the last few: those can still change as the word
//! completes, and the dictionary converts them again together with what was typed.

use super::{BOUNDARY_POS, Converter, Segment, bunsetsu};

impl Converter<'_> {
    /// How many of the leading `shown` bunsetsu still begin `kana`, as they are.
    pub(super) fn fitting(shown: &[Segment], kana: &str) -> usize {
        let mut end = 0;
        for (count, segment) in shown.iter().enumerate() {
            let next = end + segment.reading.len();
            if kana.get(end..next) != Some(segment.reading.as_str()) {
                return count;
            }
            end = next;
        }
        shown.len()
    }

    /// `kept` as it is, then the rest of `kana` converted as the dictionary would, joined to
    /// the last kept word as it is. A `kept` that does not begin `kana` is not used.
    pub fn convert_after(&self, kept: &[Segment], kana: &str) -> Vec<Segment> {
        let length: usize = kept.iter().map(|s| s.reading.len()).sum();
        let begins = kept
            .iter()
            .try_fold(0, |end, s| {
                let next = end + s.reading.len();
                (kana.get(end..next) == Some(s.reading.as_str())).then_some(next)
            })
            .is_some();
        if !begins {
            return self.convert(kana);
        }
        let before = kept
            .last()
            .and_then(|s| s.words.last())
            .map_or(BOUNDARY_POS, |w| w.right_id);
        let words = self.words_after(&kana[length..], before);
        let rest = bunsetsu::group(words)
            .into_iter()
            .map(|segment| self.with_learned_surface(segment));
        kept.iter().cloned().chain(rest).collect()
    }
}

#[cfg(test)]
mod tests;
