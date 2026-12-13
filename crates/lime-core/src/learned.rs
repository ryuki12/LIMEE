//! Learned (reading -> surface) pairs as lattice input.
//!
//! The lattice asks once per start position and gets every learned span that begins
//! there, so a keystroke costs one lookup per candidate span, not one per edge.

use crate::learning::Learning;

/// Longest reading, in chars, that is looked up; keeps the probe count per keystroke bounded.
const MAX_SPAN_CHARS: usize = 20;
/// Per char so that a learned long reading outweighs learned fragments of it, and strong
/// enough to outweigh any dictionary cost or connection cost difference.
const BONUS_PER_CHAR: i32 = 8_000;

/// Readings of this many chars or fewer are learned only as the whole input. Inside a
/// sentence a one-char reading such as a particle would otherwise be rewritten everywhere.
const WHOLE_INPUT_ONLY_CHARS: usize = 1;

pub(crate) struct Hit {
    /// Reading length in bytes.
    pub len: usize,
    pub surface: String,
    pub bonus: i32,
    used: bool,
}

pub(crate) struct Learned(Vec<Hit>);

impl Learned {
    pub fn none() -> Learned {
        Learned(Vec::new())
    }

    pub fn at(learning: &dyn Learning, kana: &str, start: usize) -> Learned {
        let rest = &kana[start..];
        let is_whole_input =
            kana.chars().take(WHOLE_INPUT_ONLY_CHARS + 1).count() <= WHOLE_INPUT_ONLY_CHARS;
        let hits = rest
            .char_indices()
            .take(MAX_SPAN_CHARS)
            .enumerate()
            .filter_map(|(chars_before, (offset, c))| {
                if chars_before < WHOLE_INPUT_ONLY_CHARS && !is_whole_input {
                    return None;
                }
                let len = offset + c.len_utf8();
                let surface = learning.lookup(&rest[..len])?;
                Some(Hit {
                    len,
                    surface,
                    bonus: BONUS_PER_CHAR * (chars_before as i32 + 1),
                    used: false,
                })
            })
            .collect();
        Learned(hits)
    }

    /// Bonus for a dictionary word spanning `len` bytes, if the user chose exactly it.
    pub fn claim(&mut self, len: usize, surface: &str) -> i32 {
        match self
            .0
            .iter_mut()
            .find(|h| h.len == len && h.surface == surface)
        {
            Some(hit) => {
                hit.used = true;
                hit.bonus
            }
            None => 0,
        }
    }

    /// Hits no dictionary word accounted for; they need an edge of their own.
    pub fn unclaimed(self) -> impl Iterator<Item = Hit> {
        self.0.into_iter().filter(|h| !h.used)
    }
}
