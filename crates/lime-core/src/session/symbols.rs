//! The full-width form each ASCII symbol takes while composing, as in Microsoft IME.
//! `-`, `,` and `.` are absent on purpose: they go through the romaji table (ー 、 。).

const FULL_WIDTH_OFFSET: u32 = 0xFEE0;

/// Symbols that Microsoft IME does not turn into the plain full-width form.
const SPECIAL: &[(char, char)] = &[
    ('/', '・'),
    ('[', '「'),
    (']', '」'),
    ('~', '～'),
    ('\\', '￥'),
    ('\'', '\u{2019}'),
    ('"', '\u{201D}'),
    ('`', '\u{2018}'),
];

/// Every other symbol the layouts can produce; each has a form in U+FF01 to U+FF5E.
const OFFSET_FORM: &str = "!#$%&()*+:;<=>?@^_{|}";

/// The character shown for the ASCII symbol `c`, or `None` when `c` is not one of them.
pub(super) fn full_width(c: char) -> Option<char> {
    if let Some((_, full)) = SPECIAL.iter().find(|(ascii, _)| *ascii == c) {
        return Some(*full);
    }
    OFFSET_FORM
        .contains(c)
        .then(|| char::from_u32(c as u32 + FULL_WIDTH_OFFSET))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ascii_symbol_but_the_romaji_ones_has_a_form() {
        for c in ('!'..='~').filter(char::is_ascii_punctuation) {
            let known = full_width(c).is_some();
            assert_eq!(known, !matches!(c, '-' | ',' | '.'), "{c:?}");
        }
    }

    #[test]
    fn letters_digits_and_space_have_no_form() {
        for c in ['a', 'Z', '0', ' ', 'あ'] {
            assert_eq!(full_width(c), None, "{c:?}");
        }
    }

    #[test]
    fn the_table_matches_microsoft_ime() {
        let expected = [
            ('?', '？'),
            ('!', '！'),
            ('/', '・'),
            ('[', '「'),
            (']', '」'),
            ('~', '\u{FF5E}'),
            ('\\', '\u{FFE5}'),
            ('\'', '\u{2019}'),
            ('"', '\u{201D}'),
            ('`', '\u{2018}'),
            ('(', '（'),
            ('|', '｜'),
            ('^', '＾'),
        ];
        for (ascii, full) in expected {
            assert_eq!(full_width(ascii), Some(full), "{ascii:?}");
        }
    }
}
