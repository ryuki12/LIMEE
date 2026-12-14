//! The text a constrained conversion must spell, compared by how it looks.
//!
//! The neural engine reads NFKC text and answers in it, so `（` comes back as `(` and `…` as
//! `...`. Both sides are therefore compared under a width fold, and a kana of the reading
//! may be written in either script. Only these are folded; every other difference is a
//! different text.

const FULL_WIDTH_FIRST: char = '\u{FF01}';
const FULL_WIDTH_LAST: char = '\u{FF5E}';
const FULL_WIDTH_OFFSET: u32 = 0xFEE0;
const IDEOGRAPHIC_SPACE: char = '\u{3000}';
const FULL_WIDTH_YEN: char = '\u{FFE5}';
const YEN: char = '\u{A5}';
const ELLIPSIS: char = '\u{2026}';
const TWO_DOT_LEADER: char = '\u{2025}';
const MAX_FOLDED: usize = 3;

const HIRAGANA: std::ops::RangeInclusive<char> = '\u{3041}'..='\u{3096}';
const KATAKANA: std::ops::RangeInclusive<char> = '\u{30A1}'..='\u{30F6}';
const KATAKANA_TO_HIRAGANA: u32 = 0x60;
const PROLONGED_SOUND_MARK: char = '\u{30FC}';

/// What one char becomes under the width fold: usually itself, `…` three dots.
struct Folded {
    chars: [char; MAX_FOLDED],
    len: usize,
}

impl Folded {
    fn one(c: char) -> Folded {
        Folded::repeated(c, 1)
    }

    fn repeated(c: char, len: usize) -> Folded {
        Folded {
            chars: [c; MAX_FOLDED],
            len,
        }
    }

    fn as_slice(&self) -> &[char] {
        &self.chars[..self.len]
    }
}

fn fold(c: char) -> Folded {
    match c {
        IDEOGRAPHIC_SPACE => Folded::one(' '),
        FULL_WIDTH_FIRST..=FULL_WIDTH_LAST => {
            Folded::one(char::from_u32(c as u32 - FULL_WIDTH_OFFSET).unwrap_or(c))
        }
        FULL_WIDTH_YEN => Folded::one(YEN),
        ELLIPSIS => Folded::repeated('.', 3),
        TWO_DOT_LEADER => Folded::repeated('.', 2),
        _ => Folded::one(c),
    }
}

pub(super) fn is_kana(c: char) -> bool {
    HIRAGANA.contains(&c) || KATAKANA.contains(&c) || c == PROLONGED_SOUND_MARK
}

fn as_hiragana(c: char) -> char {
    if KATAKANA.contains(&c) {
        char::from_u32(c as u32 - KATAKANA_TO_HIRAGANA).unwrap_or(c)
    } else {
        c
    }
}

/// The surface to spell, width-folded, addressed by position in chars.
pub(super) struct Target {
    chars: Vec<char>,
    /// For each folded char, the position of the char of the text it comes from.
    origin: Vec<usize>,
}

impl Target {
    pub fn new(text: &str) -> Target {
        let (chars, origin) = text
            .chars()
            .enumerate()
            .flat_map(|(at, c)| {
                fold(c)
                    .as_slice()
                    .iter()
                    .map(move |&f| (f, at))
                    .collect::<Vec<_>>()
            })
            .unzip();
        Target { chars, origin }
    }

    /// How many chars of the text lie within the first `folded` chars of the folded text.
    pub fn original_len(&self, folded: usize) -> usize {
        folded
            .checked_sub(1)
            .and_then(|last| self.origin.get(last))
            .map_or(0, |at| at + 1)
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    /// Where the text ends after `word`, if `word` is what the target has at `at`.
    pub fn spelled_by(&self, at: usize, word: &str) -> Option<usize> {
        let mut end = at;
        for folded in word.chars().map(fold) {
            for c in folded.as_slice() {
                if self.chars.get(end) != Some(c) {
                    return None;
                }
                end += 1;
            }
        }
        (end > at).then_some(end)
    }

    /// Where the text ends after `c`, if the target has `c` at `at`, written in either kana
    /// script. With it, the kana as the text writes it.
    pub fn stood_for_by(&self, at: usize, c: char) -> Option<(usize, Option<char>)> {
        let folded = fold(c);
        let same =
            folded.as_slice().iter().enumerate().all(|(i, f)| {
                self.chars.get(at + i).map(|&t| as_hiragana(t)) == Some(as_hiragana(*f))
            });
        same.then(|| (at + folded.len, is_kana(c).then(|| self.chars[at])))
    }
}
