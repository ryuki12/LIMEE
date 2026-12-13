//! What the user typed, as runs: kana made from romaji, or alphabet kept as typed.
//!
//! This is the one place that knows which keystrokes produced which kana, so
//! Backspace, F9/F10 and the candidate list's typed-letter forms all agree.

use crate::romaji::base_spelling;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Run {
    /// Romaji turned into kana (and digits typed between kana).
    Romaji,
    /// Letters, digits and symbols kept exactly as typed; never converted.
    Alphabet,
}

/// Kana (or a literal) together with the keystrokes that produced it.
#[derive(Clone, Debug)]
pub(super) struct Unit {
    pub run: Run,
    pub raw: String,
    pub kana: String,
}

impl Unit {
    /// The unit left after Backspace takes its last kana; `None` when nothing is
    /// left. Re-spelling from the table is why a stale `tye` never outlives ち.
    pub fn without_last_kana(&self) -> Option<Unit> {
        let mut rest = self.kana.clone();
        rest.pop();
        if rest.is_empty() {
            return None;
        }
        let raw = match self.run {
            Run::Romaji => base_spelling(&rest).map_or_else(|| rest.clone(), str::to_string),
            Run::Alphabet => rest.clone(),
        };
        Some(Unit {
            run: self.run,
            raw,
            kana: rest,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Typed(Vec<Unit>);

impl Typed {
    pub fn push(&mut self, unit: Unit) {
        self.0.push(unit);
    }

    pub fn pop(&mut self) -> Option<Unit> {
        self.0.pop()
    }

    /// Whether the next keystroke continues an alphabet run.
    pub fn in_alphabet_run(&self) -> bool {
        self.0.last().is_some_and(|u| u.run == Run::Alphabet)
    }

    pub fn has_alphabet(&self) -> bool {
        self.0.iter().any(|u| u.run == Run::Alphabet)
    }

    /// The keystrokes of every settled unit.
    pub fn raw(&self) -> String {
        self.0.iter().map(|u| u.raw.as_str()).collect()
    }

    /// Kana text per run, in order; neighbours of the same run are joined.
    pub fn runs(&self) -> Vec<(Run, String)> {
        let mut runs: Vec<(Run, String)> = Vec::new();
        for unit in &self.0 {
            match runs.last_mut() {
                Some((run, kana)) if *run == unit.run => kana.push_str(&unit.kana),
                _ => runs.push((unit.run, unit.kana.clone())),
            }
        }
        runs
    }

    /// The keystrokes behind `len` kana chars starting `start` chars in. A unit
    /// belongs to the span that holds its first kana. `None` when the span
    /// reaches into an alphabet run, whose letters are their own text.
    pub fn raw_of_span(&self, start: usize, len: usize) -> Option<String> {
        let end = start + len;
        let mut at = 0;
        let mut raw = String::new();
        for unit in &self.0 {
            if (start..end).contains(&at) {
                if unit.run == Run::Alphabet {
                    return None;
                }
                raw.push_str(&unit.raw);
            }
            at += unit.kana.chars().count();
        }
        (!raw.is_empty()).then_some(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(run: Run, raw: &str, kana: &str) -> Unit {
        Unit {
            run,
            raw: raw.into(),
            kana: kana.into(),
        }
    }

    fn typed() -> Typed {
        let mut typed = Typed::default();
        typed.push(unit(Run::Romaji, "kyo", "きょ"));
        typed.push(unit(Run::Romaji, "u", "う"));
        typed.push(unit(Run::Alphabet, "G", "G"));
        typed.push(unit(Run::Alphabet, "i", "i"));
        typed
    }

    #[test]
    fn runs_join_neighbours_of_the_same_kind() {
        assert_eq!(
            typed().runs(),
            [
                (Run::Romaji, "きょう".to_string()),
                (Run::Alphabet, "Gi".to_string())
            ]
        );
    }

    #[test]
    fn a_span_maps_back_to_its_keystrokes() {
        assert_eq!(typed().raw_of_span(0, 3).as_deref(), Some("kyou"));
        assert_eq!(typed().raw_of_span(2, 1).as_deref(), Some("u"));
    }

    #[test]
    fn a_span_that_touches_an_alphabet_run_has_no_keystrokes() {
        assert_eq!(typed().raw_of_span(2, 2), None);
        assert_eq!(typed().raw_of_span(3, 1), None);
    }

    #[test]
    fn the_last_kana_of_a_unit_can_be_taken_off() {
        let rest = unit(Run::Romaji, "tye", "ちぇ").without_last_kana();
        let rest = rest.expect("ち is left");
        assert_eq!((rest.raw.as_str(), rest.kana.as_str()), ("ti", "ち"));
        assert!(unit(Run::Romaji, "ti", "ち").without_last_kana().is_none());
    }

    #[test]
    fn the_alphabet_run_ends_when_its_last_unit_is_removed() {
        let mut typed = typed();
        assert!(typed.in_alphabet_run());
        typed.pop();
        typed.pop();
        assert!(!typed.in_alphabet_run());
    }
}
