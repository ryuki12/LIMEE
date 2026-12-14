//! What is shown for the kana typed so far, and where it came from (docs/SPEC.md).
//!
//! The dictionary converts at once. The neural engine's answer comes later, and replaces
//! it. Between answers the text goes on growing, and the dictionary alone would bring its
//! own text back for the part already settled by the last answer, so that text would flip
//! back and forth. `Shown` is the state machine that prevents it: dictionary, answer,
//! and the words of an answer carried over into the next keystroke.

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
    /// the end. After an answer, the bunsetsu it settled are kept (`Converter::keepable`,
    /// with `reconvert_last` given back) and only the end is converted again, joined to
    /// them. Without an answer in it, the dictionary converts everything, as it always has.
    pub fn continued(&self, converter: &Converter, kana: &str, reconvert_last: usize) -> Shown {
        if self.basis == Basis::Dictionary {
            return Shown::dictionary(converter, kana);
        }
        if self.reading() == kana {
            return self.clone();
        }
        let kept = Converter::keepable(&self.segments, kana, reconvert_last);
        if kept == 0 {
            return Shown::dictionary(converter, kana);
        }
        Shown {
            segments: converter.convert_after(&self.segments[..kept], kana),
            basis: Basis::Carried,
        }
    }

    /// The answer `surface` for `kana` in place of whatever is shown, if the dictionary can
    /// spell it from `kana` (`Converter::convert_to`).
    pub fn answered(&self, converter: &Converter, kana: &str, surface: &str) -> Option<Shown> {
        converter.convert_to(kana, surface).map(|segments| Shown {
            segments,
            basis: Basis::Answer,
        })
    }
}

#[cfg(test)]
mod tests;
