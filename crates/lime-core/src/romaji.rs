//! Incremental romaji to hiragana conversion.

use std::borrow::Cow;

use crate::romaji_table::TABLE;

const VOWELS: &str = "aiueo";
/// Consonants that become 促音 (っ) when doubled. `n` is excluded on purpose.
const DOUBLEABLE: &str = "bcdfghjkmpqrstvwz";
const SOKUON: &str = "っ";
const HATSUON: &str = "ん";

struct Step {
    kana: Cow<'static, str>,
    consumed: usize,
}

fn step(kana: &'static str, consumed: usize) -> Option<Step> {
    Some(Step {
        kana: Cow::Borrowed(kana),
        consumed,
    })
}

fn is_vowel_or_y(c: char) -> bool {
    VOWELS.contains(c) || c == 'y'
}

fn lookup(romaji: &str) -> Option<&'static str> {
    TABLE.iter().find(|(k, _)| *k == romaji).map(|(_, v)| *v)
}

/// The first spelling listed for `kana`, so that a kana left over from a longer
/// sound (ち from ちぇ) is given one fixed spelling instead of the typed one.
pub(crate) fn base_spelling(kana: &str) -> Option<&'static str> {
    TABLE.iter().find(|(_, v)| *v == kana).map(|(k, _)| *k)
}

fn is_proper_prefix(romaji: &str) -> bool {
    TABLE
        .iter()
        .any(|(k, _)| k.len() > romaji.len() && k.starts_with(romaji))
}

/// Decides how a leading `n` resolves. `p[1]` is known to be a non-vowel.
fn n_step(p: &[char]) -> Option<Step> {
    // "nn" is ん at once, as in Microsoft IME: "nnn" is how ん+に is typed.
    match p[1] {
        '\'' | 'n' => step(HATSUON, 2),
        _ => step(HATSUON, 1),
    }
}

fn next_step(p: &[char]) -> Option<Step> {
    let first = *p.first()?;
    let text: String = p.iter().collect();
    if let Some(kana) = lookup(&text) {
        return step(kana, p.len());
    }
    if first == 'n' && p.get(1).is_some_and(|&c| !is_vowel_or_y(c)) {
        return n_step(p);
    }
    let doubled = p.get(1) == Some(&first) && DOUBLEABLE.contains(first);
    // "tch" is the Hepburn spelling of っち.
    let tch = first == 't' && p.get(1) == Some(&'c');
    if doubled || tch {
        return step(SOKUON, 1);
    }
    if is_proper_prefix(&text) {
        return None;
    }
    // Unmatchable leading letter stays visible as typed; dropping it hides input.
    Some(Step {
        kana: Cow::Owned(first.to_string()),
        consumed: 1,
    })
}

#[derive(Debug, Clone, Default)]
pub struct RomajiConverter {
    kana: String,
    pending: Vec<char>,
}

impl RomajiConverter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Accepts `a-z`, `-`, `,`, `.` and `'`; returns false for anything else.
    pub fn push(&mut self, c: char) -> bool {
        if !(c.is_ascii_lowercase() || matches!(c, '-' | ',' | '.' | '\'')) {
            return false;
        }
        self.pending.push(c);
        while let Some(s) = next_step(&self.pending) {
            self.kana.push_str(&s.kana);
            self.pending.drain(..s.consumed);
        }
        true
    }

    /// Removes one pending letter, or else the last kana.
    pub fn backspace(&mut self) -> bool {
        self.pending.pop().is_some() || self.kana.pop().is_some()
    }

    pub fn kana(&self) -> &str {
        &self.kana
    }

    pub fn pending(&self) -> String {
        self.pending.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.kana.is_empty() && self.pending.is_empty()
    }

    /// Appends `c` as typed (digits, capitals), settling pending letters first.
    pub fn push_literal(&mut self, c: char) {
        self.finish();
        self.kana.push(c);
    }

    /// Settles the pending letters: a trailing `n`/`nn` becomes ん, others stay literal.
    pub fn finish(&mut self) {
        let pending = self.pending();
        match pending.as_str() {
            "n" => self.kana.push_str(HATSUON),
            other => self.kana.push_str(other),
        }
        self.pending.clear();
    }

    pub fn clear(&mut self) {
        self.kana.clear();
        self.pending.clear();
    }
}

#[cfg(test)]
#[path = "romaji_official_table.rs"]
mod official_table;

#[cfg(test)]
mod tests {
    use super::official_table::OFFICIAL;
    use super::*;

    /// Entries kept although the MS-IME 2000 chart lacks them: the current IME
    /// accepts the `kw` row, and `xtsu`, `wyi`, `wye` and punctuation were here first.
    const EXTRAS: &[&str] = &[
        "kwa", "kwi", "kwu", "kwe", "kwo", "xtsu", "wyi", "wye", "-", ",", ".",
    ];

    fn official_pairs() -> Vec<(&'static str, &'static str)> {
        OFFICIAL
            .iter()
            .flat_map(|(kana, keys)| keys.split(' ').map(move |k| (k, *kana)))
            .collect()
    }

    #[test]
    fn every_official_spelling_converts() {
        for (romaji, kana) in official_pairs() {
            assert_eq!(typed_kana(romaji), kana, "{romaji}");
        }
    }

    #[test]
    fn table_has_only_official_spellings_and_known_extras() {
        let official: Vec<&str> = official_pairs().iter().map(|(k, _)| *k).collect();
        for (key, _) in TABLE {
            assert!(
                official.contains(key) || EXTRAS.contains(key),
                "{key} is not in the official table"
            );
        }
    }

    #[test]
    fn kw_row_converts() {
        assert_eq!(typed_kana("kwa"), "くぁ");
        assert_eq!(typed_kana("kwi"), "くぃ");
        assert_eq!(typed_kana("kwu"), "くぅ");
        assert_eq!(typed_kana("kwe"), "くぇ");
        assert_eq!(typed_kana("kwo"), "くぉ");
    }

    #[test]
    fn sokuon_still_works_with_new_spellings() {
        assert_eq!(typed_kana("cca"), "っか");
        assert_eq!(typed_kana("qqu"), "っく");
        assert_eq!(typed_kana("matchi"), "まっち");
        assert_eq!(typed_kana("ffyu"), "っふゅ");
    }

    fn type_all(s: &str) -> RomajiConverter {
        let mut r = RomajiConverter::new();
        s.chars().for_each(|c| {
            assert!(r.push(c), "rejected {c:?}");
        });
        r
    }

    fn typed_kana(s: &str) -> String {
        let mut r = type_all(s);
        r.finish();
        r.kana().to_string()
    }

    #[test]
    fn table_has_no_key_that_is_a_proper_prefix_of_another() {
        for (a, _) in TABLE {
            assert!(
                lookup(a).is_some() && !is_proper_prefix(a),
                "{a} shadows a longer key"
            );
        }
    }

    #[test]
    fn basic_syllables_convert() {
        assert_eq!(typed_kana("aiueo"), "あいうえお");
        assert_eq!(typed_kana("kakikukeko"), "かきくけこ");
    }

    #[test]
    fn hepburn_and_kunrei_spellings_give_same_kana() {
        assert_eq!(typed_kana("shi"), typed_kana("si"));
        assert_eq!(typed_kana("chi"), typed_kana("ti"));
        assert_eq!(typed_kana("tsu"), typed_kana("tu"));
        assert_eq!(typed_kana("fu"), typed_kana("hu"));
        assert_eq!(typed_kana("ja"), typed_kana("zya"));
        assert_eq!(typed_kana("ja"), typed_kana("jya"));
    }

    #[test]
    fn contracted_sounds_convert() {
        assert_eq!(typed_kana("kyou"), "きょう");
        assert_eq!(typed_kana("ryokou"), "りょこう");
        assert_eq!(typed_kana("nyuuryoku"), "にゅうりょく");
    }

    #[test]
    fn doubled_consonant_becomes_small_tsu() {
        assert_eq!(typed_kana("kitte"), "きって");
        assert_eq!(typed_kana("gakkou"), "がっこう");
        assert_eq!(typed_kana("matchi"), "まっち");
    }

    #[test]
    fn n_before_consonant_becomes_hatsuon() {
        assert_eq!(typed_kana("kanji"), "かんじ");
        assert_eq!(typed_kana("nihongo"), "にほんご");
    }

    #[test]
    fn n_before_vowel_stays_a_na_row_kana() {
        assert_eq!(typed_kana("kana"), "かな");
        assert_eq!(typed_kana("konnnichiha"), "こんにちは");
        assert_eq!(typed_kana("onnna"), "おんな");
    }

    #[test]
    fn apostrophe_separates_hatsuon_from_following_vowel() {
        assert_eq!(typed_kana("kan'i"), "かんい");
    }

    #[test]
    fn nn_and_trailing_n_resolve_to_hatsuon_on_finish() {
        assert_eq!(typed_kana("kon"), "こん");
        assert_eq!(typed_kana("konn"), "こん");
        assert_eq!(typed_kana("konnnichiha"), "こんにちは");
    }

    #[test]
    fn small_kana_and_symbols_convert() {
        assert_eq!(typed_kana("xa"), "ぁ");
        assert_eq!(typed_kana("lyo"), "ょ");
        assert_eq!(typed_kana("xtu"), "っ");
        assert_eq!(typed_kana("ra-men"), "らーめん");
        assert_eq!(typed_kana("a,."), "あ、。");
    }

    #[test]
    fn incomplete_romaji_is_kept_as_pending() {
        let r = type_all("ka");
        assert_eq!((r.kana(), r.pending().as_str()), ("か", ""));
        let r = type_all("kak");
        assert_eq!((r.kana(), r.pending().as_str()), ("か", "k"));
        let r = type_all("kaky");
        assert_eq!((r.kana(), r.pending().as_str()), ("か", "ky"));
        let r = type_all("kan");
        assert_eq!((r.kana(), r.pending().as_str()), ("か", "n"));
    }

    #[test]
    fn unmatchable_letters_stay_visible_without_blocking_input() {
        assert_eq!(typed_kana("kba"), "kば");
        assert_eq!(typed_kana("kta"), "kた");
        let r = type_all("kt");
        assert_eq!((r.kana(), r.pending().as_str()), ("k", "t"));
    }

    #[test]
    fn nn_becomes_hatsuon_at_once() {
        let r = type_all("nn");
        assert_eq!((r.kana(), r.pending().as_str()), ("ん", ""));
        assert_eq!(typed_kana("nna"), "んあ");
        assert_eq!(typed_kana("konnichiha"), "こんいちは");
        let r = type_all("nnn");
        assert_eq!((r.kana(), r.pending().as_str()), ("ん", "n"));
        assert_eq!(typed_kana("n'"), "ん");
        let r = type_all("nk");
        assert_eq!((r.kana(), r.pending().as_str()), ("ん", "k"));
        assert_eq!(typed_kana("na"), "な");
        assert_eq!(typed_kana("nya"), "にゃ");
    }

    #[test]
    fn ms_ime_extended_entries_convert() {
        let cases = [
            ("thu", "てゅ"),
            ("tha", "てゃ"),
            ("the", "てぇ"),
            ("tho", "てょ"),
            ("dhu", "でゅ"),
            ("dha", "でゃ"),
            ("dhe", "でぇ"),
            ("dho", "でょ"),
            ("twu", "とぅ"),
            ("dwu", "どぅ"),
            ("va", "ゔぁ"),
            ("vi", "ゔぃ"),
            ("vu", "ゔ"),
            ("ve", "ゔぇ"),
            ("vo", "ゔぉ"),
            ("kwa", "くぁ"),
            ("gwa", "ぐぁ"),
            ("tsa", "つぁ"),
            ("tsi", "つぃ"),
            ("tse", "つぇ"),
            ("tso", "つぉ"),
            ("ye", "いぇ"),
            ("wha", "うぁ"),
            ("whi", "うぃ"),
            ("whe", "うぇ"),
            ("who", "うぉ"),
            ("qa", "くぁ"),
            ("qi", "くぃ"),
            ("qe", "くぇ"),
            ("qo", "くぉ"),
            ("xka", "ヵ"),
            ("xke", "ヶ"),
            ("dya", "ぢゃ"),
            ("dyi", "ぢぃ"),
            ("dye", "ぢぇ"),
            ("kyi", "きぃ"),
            ("kye", "きぇ"),
            ("tyi", "ちぃ"),
            ("tye", "ちぇ"),
            ("fya", "ふゃ"),
            ("zyi", "じぃ"),
            ("zye", "じぇ"),
            ("jyi", "じぃ"),
            ("jye", "じぇ"),
            ("wyi", "ゐ"),
            ("wye", "ゑ"),
        ];
        for (romaji, kana) in cases {
            assert_eq!(typed_kana(romaji), kana, "{romaji}");
        }
    }

    #[test]
    fn github_keeps_every_letter() {
        assert_eq!(typed_kana("github"), "ぎてゅb");
    }

    #[test]
    fn unsupported_characters_are_rejected() {
        let mut r = RomajiConverter::new();
        assert!(!r.push('A'));
        assert!(!r.push('1'));
        assert!(!r.push(' '));
        assert!(r.is_empty());
    }

    #[test]
    fn backspace_removes_pending_letter_before_kana() {
        let mut r = type_all("kak");
        assert!(r.backspace());
        assert_eq!((r.kana(), r.pending().as_str()), ("か", ""));
        assert!(r.backspace());
        assert!(r.is_empty());
        assert!(!r.backspace());
    }

    #[test]
    fn backspace_removes_one_kana_of_a_contracted_sound_at_a_time() {
        let mut r = type_all("kya");
        assert_eq!(r.kana(), "きゃ");
        r.backspace();
        assert_eq!(r.kana(), "き");
    }

    #[test]
    fn clear_empties_everything() {
        let mut r = type_all("kak");
        r.clear();
        assert!(r.is_empty());
    }
}
