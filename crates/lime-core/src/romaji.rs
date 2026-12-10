//! Incremental romaji to hiragana conversion.

const VOWELS: &str = "aiueo";
/// Consonants that become 促音 (っ) when doubled. `n` is excluded on purpose.
const DOUBLEABLE: &str = "bcdfghjkmpqrstvwz";
const SOKUON: &str = "っ";
const HATSUON: &str = "ん";

#[rustfmt::skip]
const TABLE: &[(&str, &str)] = &[
    ("a", "あ"), ("i", "い"), ("u", "う"), ("e", "え"), ("o", "お"),
    ("xa", "ぁ"), ("xi", "ぃ"), ("xu", "ぅ"), ("xe", "ぇ"), ("xo", "ぉ"),
    ("la", "ぁ"), ("li", "ぃ"), ("lu", "ぅ"), ("le", "ぇ"), ("lo", "ぉ"),
    ("ka", "か"), ("ki", "き"), ("ku", "く"), ("ke", "け"), ("ko", "こ"),
    ("kya", "きゃ"), ("kyu", "きゅ"), ("kyo", "きょ"),
    ("ga", "が"), ("gi", "ぎ"), ("gu", "ぐ"), ("ge", "げ"), ("go", "ご"),
    ("gya", "ぎゃ"), ("gyu", "ぎゅ"), ("gyo", "ぎょ"),
    ("sa", "さ"), ("si", "し"), ("shi", "し"), ("su", "す"), ("se", "せ"), ("so", "そ"),
    ("sha", "しゃ"), ("shu", "しゅ"), ("she", "しぇ"), ("sho", "しょ"),
    ("sya", "しゃ"), ("syu", "しゅ"), ("sye", "しぇ"), ("syo", "しょ"),
    ("za", "ざ"), ("zi", "じ"), ("ji", "じ"), ("zu", "ず"), ("ze", "ぜ"), ("zo", "ぞ"),
    ("ja", "じゃ"), ("ju", "じゅ"), ("je", "じぇ"), ("jo", "じょ"),
    ("zya", "じゃ"), ("zyu", "じゅ"), ("zyo", "じょ"),
    ("jya", "じゃ"), ("jyu", "じゅ"), ("jyo", "じょ"),
    ("ta", "た"), ("ti", "ち"), ("chi", "ち"), ("tu", "つ"), ("tsu", "つ"), ("te", "て"), ("to", "と"),
    ("cha", "ちゃ"), ("chu", "ちゅ"), ("che", "ちぇ"), ("cho", "ちょ"),
    ("tya", "ちゃ"), ("tyu", "ちゅ"), ("tyo", "ちょ"),
    ("cya", "ちゃ"), ("cyu", "ちゅ"), ("cyo", "ちょ"),
    ("thi", "てぃ"), ("dhi", "でぃ"),
    ("da", "だ"), ("di", "ぢ"), ("du", "づ"), ("de", "で"), ("do", "ど"),
    ("dya", "ぢゃ"), ("dyu", "ぢゅ"), ("dyo", "ぢょ"),
    ("na", "な"), ("ni", "に"), ("nu", "ぬ"), ("ne", "ね"), ("no", "の"),
    ("nya", "にゃ"), ("nyu", "にゅ"), ("nyo", "にょ"),
    ("ha", "は"), ("hi", "ひ"), ("hu", "ふ"), ("fu", "ふ"), ("he", "へ"), ("ho", "ほ"),
    ("hya", "ひゃ"), ("hyu", "ひゅ"), ("hyo", "ひょ"),
    ("fa", "ふぁ"), ("fi", "ふぃ"), ("fe", "ふぇ"), ("fo", "ふぉ"),
    ("ba", "ば"), ("bi", "び"), ("bu", "ぶ"), ("be", "べ"), ("bo", "ぼ"),
    ("bya", "びゃ"), ("byu", "びゅ"), ("byo", "びょ"),
    ("pa", "ぱ"), ("pi", "ぴ"), ("pu", "ぷ"), ("pe", "ぺ"), ("po", "ぽ"),
    ("pya", "ぴゃ"), ("pyu", "ぴゅ"), ("pyo", "ぴょ"),
    ("ma", "ま"), ("mi", "み"), ("mu", "む"), ("me", "め"), ("mo", "も"),
    ("mya", "みゃ"), ("myu", "みゅ"), ("myo", "みょ"),
    ("ya", "や"), ("yu", "ゆ"), ("yo", "よ"),
    ("xya", "ゃ"), ("xyu", "ゅ"), ("xyo", "ょ"), ("lya", "ゃ"), ("lyu", "ゅ"), ("lyo", "ょ"),
    ("xtu", "っ"), ("xtsu", "っ"), ("ltu", "っ"), ("ltsu", "っ"),
    ("ra", "ら"), ("ri", "り"), ("ru", "る"), ("re", "れ"), ("ro", "ろ"),
    ("rya", "りゃ"), ("ryu", "りゅ"), ("ryo", "りょ"),
    ("wa", "わ"), ("wi", "うぃ"), ("we", "うぇ"), ("wo", "を"), ("xwa", "ゎ"), ("lwa", "ゎ"),
    ("-", "ー"), (",", "、"), (".", "。"),
];

struct Step {
    kana: &'static str,
    consumed: usize,
}

fn step(kana: &'static str, consumed: usize) -> Option<Step> {
    Some(Step { kana, consumed })
}

fn is_vowel_or_y(c: char) -> bool {
    VOWELS.contains(c) || c == 'y'
}

fn lookup(romaji: &str) -> Option<&'static str> {
    TABLE.iter().find(|(k, _)| *k == romaji).map(|(_, v)| *v)
}

fn is_proper_prefix(romaji: &str) -> bool {
    TABLE
        .iter()
        .any(|(k, _)| k.len() > romaji.len() && k.starts_with(romaji))
}

/// Decides how a leading `n` resolves. `p[1]` is known to be a non-vowel.
fn n_step(p: &[char]) -> Option<Step> {
    match p[1] {
        '\'' => step(HATSUON, 2),
        'n' => match p.get(2) {
            // "nn" is held back: "konnichiha" needs the second n for "ni".
            None => None,
            Some(&c) if is_vowel_or_y(c) => step(HATSUON, 1),
            Some(_) => step(HATSUON, 2),
        },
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
    // Unmatchable leading letter: drop it so later input is not blocked.
    step(if first == 'n' { HATSUON } else { "" }, 1)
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
            self.kana.push_str(s.kana);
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
            "n" | "nn" => self.kana.push_str(HATSUON),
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
mod tests {
    use super::*;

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
        assert_eq!(typed_kana("konnichiha"), "こんにちは");
        assert_eq!(typed_kana("onna"), "おんな");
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
    fn unmatchable_letters_are_dropped_without_blocking_input() {
        assert_eq!(typed_kana("kba"), "ば");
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
