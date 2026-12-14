//! Converting text that continues what is already shown, so that what the user has seen
//! does not change under them (docs/SPEC.md "変換の品質").
//!
//! After the neural engine's answer replaced the dictionary's text, the next keystroke would
//! bring the dictionary's text back for a moment, until the next answer. The words already
//! shown are kept instead, except the last few: those can still change as the word
//! completes, and the dictionary converts them again together with what was typed.

use super::{BOUNDARY_POS, Converter, Segment, bunsetsu};

impl Converter<'_> {
    /// How many of the leading `shown` bunsetsu stay as they are now that the text is `kana`.
    ///
    /// Only bunsetsu that still begin `kana` stay. When all of them do, text was added at
    /// the end, and the last `reconvert_last` of them are given back to be converted again
    /// with it. When some no longer fit, text was removed, and every bunsetsu that still
    /// fits stays: the end now is where a bunsetsu ended before.
    pub fn keepable(shown: &[Segment], kana: &str, reconvert_last: usize) -> usize {
        let mut end = 0;
        let mut count = 0;
        for segment in shown {
            let next = end + segment.reading.len();
            if kana.get(end..next) != Some(segment.reading.as_str()) {
                return count;
            }
            end = next;
            count += 1;
        }
        count.saturating_sub(reconvert_last)
    }

    /// `kept` as it is, then the rest of `kana` converted as the dictionary would, joined to
    /// the last kept word as it is. `kept` must be what `keepable` returned for `kana`; a
    /// `kept` that does not begin `kana` is not used.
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
