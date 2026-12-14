//! What the user's learned choices do to a conversion (docs/SPEC.md).
//!
//! A learned reading says how the user wants that text written, not that the sentence
//! may be cut there. So the lattice never sees a learned reading the dictionary has
//! words for: once the cheapest path is found, a run of its words is rewritten if it
//! reads like the text did when the user chose it. A reading the dictionary has no
//! word for (a name) does get a lattice edge, since the dictionary's words would
//! otherwise split it, but at the price of the words it replaces.

use super::{Converter, Word};
use crate::dict::PosKind;

/// Longest reading, in chars, that is looked up; keeps the probe count per keystroke bounded.
const MAX_SPAN_CHARS: usize = 20;
/// Most words of the path that one learned reading may cover.
const MAX_RUN_WORDS: usize = 8;
/// Shorter readings are learned only as the whole input. Inside a sentence a particle
/// would otherwise be rewritten everywhere.
const MIN_RUN_CHARS: usize = 2;
/// A shorter name is mostly a part of other words, so it gets no edge. The path still
/// applies it where the sentence reads it the way it was chosen.
const MIN_NAME_CHARS: usize = 3;

/// A learned reading the dictionary has no word for, as a lattice edge.
pub(super) struct Name {
    /// Reading length in bytes.
    pub len: usize,
    pub surface: String,
    pub left_id: u16,
    pub right_id: u16,
    pub cost: i32,
}

/// Words `first..first + count` of the path, to be shown as `surface`.
struct Run {
    first: usize,
    count: usize,
    /// Reading length in bytes.
    len: usize,
    surface: String,
}

impl Converter<'_> {
    /// Learned names that start at `start`: readings of `MIN_NAME_CHARS` or more that the
    /// dictionary has no word for. Each costs what the dictionary's own words for the
    /// reading cost, and connects as they do, so it competes with them on equal terms.
    pub(super) fn names_at(&self, kana: &str, start: usize) -> Vec<Name> {
        let Some(learning) = self.learning else {
            return Vec::new();
        };
        let rest = &kana[start..];
        rest.char_indices()
            .take(MAX_SPAN_CHARS)
            .skip(MIN_NAME_CHARS - 1)
            .filter_map(|(offset, c)| {
                let len = offset + c.len_utf8();
                let reading = &rest[..len];
                let surface = learning.lookup(reading)?;
                self.dict
                    .lookup(reading)
                    .next()
                    .is_none()
                    .then(|| self.name(reading, surface))
            })
            .collect()
    }

    fn name(&self, reading: &str, surface: String) -> Name {
        let words = Converter::new(self.dict).words(reading);
        let unknown = self.dict.unknown_pos();
        let (left_id, right_id) = match (words.first(), words.last()) {
            (Some(first), Some(last)) => (first.left_id, last.right_id),
            _ => (unknown, unknown),
        };
        Name {
            len: reading.len(),
            surface,
            left_id,
            right_id,
            cost: words.iter().map(|w| w.cost).sum(),
        }
    }

    /// Replaces runs of `words` that the user taught a surface for: the longest run first,
    /// from the left.
    pub(super) fn apply_learning(&self, kana: &str, words: Vec<Word>) -> Vec<Word> {
        let runs = self.learned_runs(kana, &words);
        if runs.is_empty() {
            return words;
        }
        let mut out = Vec::with_capacity(words.len());
        let mut pending = words.into_iter();
        let mut done = 0;
        for run in runs {
            out.extend(pending.by_ref().take(run.first - done));
            let covered: Vec<Word> = pending.by_ref().take(run.count).collect();
            out.push(merged(covered, run.surface));
            done = run.first + run.count;
        }
        out.extend(pending);
        out
    }

    fn learned_runs(&self, kana: &str, words: &[Word]) -> Vec<Run> {
        let Some(learning) = self.learning else {
            return Vec::new();
        };
        let mut runs = Vec::new();
        let (mut first, mut start) = (0, 0);
        while first < words.len() {
            if let Some(run) = self.longest_run(learning, kana, words, first, start) {
                first += run.count;
                start += run.len;
                runs.push(run);
            } else {
                start += words[first].reading.len();
                first += 1;
            }
        }
        runs
    }

    fn longest_run(
        &self,
        learning: &dyn crate::Learning,
        kana: &str,
        words: &[Word],
        first: usize,
        start: usize,
    ) -> Option<Run> {
        let mut ends = Vec::new();
        let (mut len, mut chars) = (0, 0);
        for (i, word) in words[first..].iter().take(MAX_RUN_WORDS).enumerate() {
            len += word.reading.len();
            chars += word.reading.chars().count();
            if chars > MAX_SPAN_CHARS {
                break;
            }
            ends.push((i + 1, len, chars));
        }
        ends.into_iter().rev().find_map(|(count, len, chars)| {
            let whole = len == kana.len();
            if chars < MIN_RUN_CHARS && !whole {
                return None;
            }
            let reading = &kana[start..start + len];
            let surface = learning.lookup(reading)?;
            // The whole input is what the user was looking at when they chose.
            (whole || self.reads_alone_the_same(reading, &words[first..first + count])).then_some(
                Run {
                    first,
                    count,
                    len,
                    surface,
                },
            )
        })
    }

    /// Whether the dictionary alone cuts `reading` into the words of `run`.
    fn reads_alone_the_same(&self, reading: &str, run: &[Word]) -> bool {
        let alone = Converter::new(self.dict).words(reading);
        alone.len() == run.len() && alone.iter().zip(run).all(|(a, b)| a.reading == b.reading)
    }
}

/// One word for the non-empty `covered`, joining its neighbours as the run did. Whatever
/// the learned text was read as, the user chose it as text of its own, so it starts a
/// bunsetsu.
fn merged(covered: Vec<Word>, surface: String) -> Word {
    let (first, last) = (&covered[0], &covered[covered.len() - 1]);
    Word {
        reading: covered.iter().map(|w| w.reading.as_str()).collect(),
        surface,
        left_id: first.left_id,
        right_id: last.right_id,
        cost: covered.iter().map(|w| w.cost).sum(),
        head: PosKind::Independent,
        tail: last.tail,
    }
}
