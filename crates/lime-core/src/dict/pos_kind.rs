//! What a part-of-speech id does to bunsetsu boundaries.
//!
//! The ids belong to the source dictionary and change between its versions, so the
//! build step decides each id's kind from the dictionary's own names and the engine
//! only reads the byte.

/// How words with this POS id group into a bunsetsu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum PosKind {
    /// A word that starts a bunsetsu.
    #[default]
    Independent = 0,
    /// Particles, auxiliaries, suffixes: joins the word before it.
    Attached = 1,
    /// Joins the word after it (お, 第).
    Prefix = 2,
    /// Digits and numerals: a run of them is one bunsetsu.
    Number = 3,
    /// Punctuation and brackets: always a bunsetsu of its own.
    Symbol = 4,
    /// A noun that takes する (入力), as an `Independent` that lets `SuruVerb` join it.
    SahenNoun = 5,
    /// する and its forms: joins a `SahenNoun`, and is `Independent` anywhere else.
    SuruVerb = 6,
}

impl PosKind {
    pub const ALL: [PosKind; 7] = [
        PosKind::Independent,
        PosKind::Attached,
        PosKind::Prefix,
        PosKind::Number,
        PosKind::Symbol,
        PosKind::SahenNoun,
        PosKind::SuruVerb,
    ];

    pub fn to_byte(self) -> u8 {
        self as u8
    }

    /// An unknown byte reads as `Independent`, the kind that never glues words together.
    pub fn from_byte(byte: u8) -> PosKind {
        Self::ALL
            .into_iter()
            .find(|kind| kind.to_byte() == byte)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_survives_a_byte_round_trip() {
        for kind in PosKind::ALL {
            assert_eq!(PosKind::from_byte(kind.to_byte()), kind);
        }
    }

    #[test]
    fn an_unknown_byte_is_independent() {
        assert_eq!(PosKind::from_byte(200), PosKind::Independent);
    }
}
