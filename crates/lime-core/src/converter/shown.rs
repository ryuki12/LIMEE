//! What is shown for the kana typed so far, and where it came from (docs/SPEC.md).
//!
//! The dictionary converts at once. The neural engine's answer comes later, and replaces
//! it. Between answers the text goes on growing, and the dictionary alone would bring its
//! own text back for the part already settled by the last answer, so that text would flip
//! back and forth. `Shown` is the state machine that prevents it: dictionary, answer,
//! and the words of an answer carried over into the next keystroke.
//!
//! Only words that came from an answer are carried over. The words the dictionary made
//! after it are converted again with every keystroke, so that when answers stop coming the
//! text is never worse than the dictionary's, plus what the last answer settled.

use super::{Converter, Segment};

/// Where the shown conversion comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// The dictionary alone.
    Dictionary,
    /// The neural engine's answer for exactly this reading, read back as words.
    Answer,
    /// Words kept from an answer, and the dictionary's for the end typed since.
    Carried,
}

#[derive(Debug, Clone)]
pub struct Shown {
    segments: Vec<Segment>,
    basis: Basis,
    /// How many of the leading bunsetsu came from an answer.
    answered: usize,
}

impl Shown {
    /// The dictionary's conversion of `kana`.
    pub fn dictionary(converter: &Converter, kana: &str) -> Shown {
        Shown::plain(converter.convert(kana))
    }

    /// Bunsetsu that did not come from an answer.
    pub fn plain(segments: Vec<Segment>) -> Shown {
        Shown {
            segments,
            basis: Basis::Dictionary,
            answered: 0,
        }
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    pub fn basis(&self) -> Basis {
        self.basis
    }

    pub fn text(&self) -> String {
        self.segments.iter().map(|s| s.surface.as_str()).collect()
    }

    /// The reading the bunsetsu are of.
    pub fn reading(&self) -> String {
        self.segments.iter().map(|s| s.reading.as_str()).collect()
    }

    /// The conversion of `kana`, which is this one's reading with text added or removed at
    /// the end. Of the bunsetsu an answer settled, those up to the last one whose end is
    /// also the end of a word in the dictionary's own conversion of `kana` are kept, and
    /// the rest is converted by the dictionary, joined to them. A bunsetsu that ends inside
    /// a word the dictionary reads across (わ answered 輪, then たし typed: わたし) is not
    /// kept, or the answer would leave 輪たし on screen. Without an answer in it, or with
    /// none that fits, the dictionary converts everything, as it always has.
    pub fn continued(&self, converter: &Converter, kana: &str) -> Shown {
        if self.basis == Basis::Dictionary {
            return Shown::dictionary(converter, kana);
        }
        if self.reading() == kana {
            return self.clone();
        }
        let dictionary = converter.convert(kana);
        let kept = self.kept_at_word_boundary(&dictionary, kana);
        if kept == 0 {
            return Shown::plain(dictionary);
        }
        Shown {
            segments: converter.convert_after(&self.segments[..kept], kana),
            basis: Basis::Carried,
            answered: kept,
        }
    }

    fn kept_at_word_boundary(&self, dictionary: &[Segment], kana: &str) -> usize {
        let boundaries = word_ends(dictionary);
        let candidates = Converter::fitting(&self.segments, kana).min(self.answered);
        let mut end = 0;
        let mut kept = 0;
        for (count, segment) in self.segments[..candidates].iter().enumerate() {
            end += segment.reading.len();
            if boundaries.binary_search(&end).is_ok() {
                kept = count + 1;
            }
        }
        kept
    }

    /// How many bytes of the reading an answer settled.
    fn settled_len(&self) -> usize {
        self.segments[..self.answered]
            .iter()
            .map(|s| s.reading.len())
            .sum()
    }

    /// The answer `surface` for `kana` in place of whatever is shown, if the dictionary can
    /// spell it from `kana` (`Converter::convert_to`).
    pub fn answered(&self, converter: &Converter, kana: &str, surface: &str) -> Option<Shown> {
        converter.convert_to(kana, surface).map(|segments| Shown {
            answered: segments.len(),
            segments,
            basis: Basis::Answer,
        })
    }

    /// The answer `surface` for `asked`, which is `kana` or the start of it, as the
    /// conversion of `kana`. An answer for the start is read back for that text and
    /// continued to `kana` as `continued` does. Nothing when `asked` is not the start
    /// of `kana`, when it is not longer than what an answer already settled (it is
    /// older), when the dictionary cannot spell `surface` from it, or when nothing of it
    /// is kept for `kana`.
    pub fn refined(
        &self,
        converter: &Converter,
        kana: &str,
        asked: &str,
        surface: &str,
    ) -> Option<Shown> {
        if !kana.starts_with(asked) {
            return None;
        }
        if asked.len() == kana.len() {
            return self.answered(converter, kana, surface);
        }
        if asked.len() <= self.settled_len() {
            return None;
        }
        let next = self
            .answered(converter, asked, surface)?
            .continued(converter, kana);
        (next.basis == Basis::Carried).then_some(next)
    }
}

/// Where each word of `segments` ends, in bytes of the reading, in increasing order.
fn word_ends(segments: &[Segment]) -> Vec<usize> {
    let mut end = 0;
    segments
        .iter()
        .flat_map(|s| &s.words)
        .map(|word| {
            end += word.reading.len();
            end
        })
        .collect()
}

#[cfg(test)]
mod tests;
