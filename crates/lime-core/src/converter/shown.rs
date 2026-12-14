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
    /// the end. The bunsetsu an answer settled are kept, and the rest is converted again by
    /// the dictionary, joined to them. When text was added, the last `reconvert_last` of
    /// them are converted again too, since they can still change as the word completes.
    /// When text was removed, every one that still fits is kept: the end now is where a
    /// bunsetsu ended before. Without an answer in it, the dictionary converts everything,
    /// as it always has.
    pub fn continued(&self, converter: &Converter, kana: &str, reconvert_last: usize) -> Shown {
        if self.basis == Basis::Dictionary {
            return Shown::dictionary(converter, kana);
        }
        if self.reading() == kana {
            return self.clone();
        }
        let fitting = Converter::fitting(&self.segments, kana);
        let kept = if fitting == self.segments.len() {
            self.answered.saturating_sub(reconvert_last)
        } else {
            fitting.min(self.answered)
        };
        if kept == 0 {
            return Shown::dictionary(converter, kana);
        }
        Shown {
            segments: converter.convert_after(&self.segments[..kept], kana),
            basis: Basis::Carried,
            answered: kept,
        }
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
}

#[cfg(test)]
mod tests;
