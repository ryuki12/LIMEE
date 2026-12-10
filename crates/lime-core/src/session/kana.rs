//! Script conversions behind F6 to F10 and the 無変換 key.

const HIRAGANA: std::ops::RangeInclusive<char> = '\u{3041}'..='\u{3096}';
const KATAKANA: std::ops::RangeInclusive<char> = '\u{30A1}'..='\u{30F6}';
const KATAKANA_OFFSET: u32 = 0x60;
const FULL_WIDTH_OFFSET: u32 = 0xFEE0;
const IDEOGRAPHIC_SPACE: char = '\u{3000}';

#[rustfmt::skip]
const HALF_WIDTH: &[(char, &str)] = &[
    ('ァ', "ｧ"), ('ア', "ｱ"), ('ィ', "ｨ"), ('イ', "ｲ"), ('ゥ', "ｩ"), ('ウ', "ｳ"), ('ェ', "ｪ"), ('エ', "ｴ"), ('ォ', "ｫ"), ('オ', "ｵ"),
    ('カ', "ｶ"), ('ガ', "ｶﾞ"), ('キ', "ｷ"), ('ギ', "ｷﾞ"), ('ク', "ｸ"), ('グ', "ｸﾞ"), ('ケ', "ｹ"), ('ゲ', "ｹﾞ"), ('コ', "ｺ"), ('ゴ', "ｺﾞ"),
    ('サ', "ｻ"), ('ザ', "ｻﾞ"), ('シ', "ｼ"), ('ジ', "ｼﾞ"), ('ス', "ｽ"), ('ズ', "ｽﾞ"), ('セ', "ｾ"), ('ゼ', "ｾﾞ"), ('ソ', "ｿ"), ('ゾ', "ｿﾞ"),
    ('タ', "ﾀ"), ('ダ', "ﾀﾞ"), ('チ', "ﾁ"), ('ヂ', "ﾁﾞ"), ('ッ', "ｯ"), ('ツ', "ﾂ"), ('ヅ', "ﾂﾞ"), ('テ', "ﾃ"), ('デ', "ﾃﾞ"), ('ト', "ﾄ"), ('ド', "ﾄﾞ"),
    ('ナ', "ﾅ"), ('ニ', "ﾆ"), ('ヌ', "ﾇ"), ('ネ', "ﾈ"), ('ノ', "ﾉ"),
    ('ハ', "ﾊ"), ('バ', "ﾊﾞ"), ('パ', "ﾊﾟ"), ('ヒ', "ﾋ"), ('ビ', "ﾋﾞ"), ('ピ', "ﾋﾟ"), ('フ', "ﾌ"), ('ブ', "ﾌﾞ"), ('プ', "ﾌﾟ"),
    ('ヘ', "ﾍ"), ('ベ', "ﾍﾞ"), ('ペ', "ﾍﾟ"), ('ホ', "ﾎ"), ('ボ', "ﾎﾞ"), ('ポ', "ﾎﾟ"),
    ('マ', "ﾏ"), ('ミ', "ﾐ"), ('ム', "ﾑ"), ('メ', "ﾒ"), ('モ', "ﾓ"),
    ('ャ', "ｬ"), ('ヤ', "ﾔ"), ('ュ', "ｭ"), ('ユ', "ﾕ"), ('ョ', "ｮ"), ('ヨ', "ﾖ"),
    ('ラ', "ﾗ"), ('リ', "ﾘ"), ('ル', "ﾙ"), ('レ', "ﾚ"), ('ロ', "ﾛ"),
    ('ヮ', "ﾜ"), ('ワ', "ﾜ"), ('ヲ', "ｦ"), ('ン', "ﾝ"), ('ヴ', "ｳﾞ"),
    ('ー', "ｰ"), ('、', "､"), ('。', "｡"), ('「', "｢"), ('」', "｣"), ('・', "･"),
];

fn shifted(c: char, from: &std::ops::RangeInclusive<char>, down: bool) -> char {
    if !from.contains(&c) {
        return c;
    }
    let code = if down {
        c as u32 - KATAKANA_OFFSET
    } else {
        c as u32 + KATAKANA_OFFSET
    };
    char::from_u32(code).unwrap_or(c)
}

pub fn to_katakana(text: &str) -> String {
    text.chars().map(|c| shifted(c, &HIRAGANA, false)).collect()
}

pub fn to_hiragana(text: &str) -> String {
    text.chars().map(|c| shifted(c, &KATAKANA, true)).collect()
}

pub fn to_half_width_katakana(text: &str) -> String {
    let mut out = String::new();
    for c in to_katakana(text).chars() {
        match HALF_WIDTH.iter().find(|(full, _)| *full == c) {
            Some((_, half)) => out.push_str(half),
            None => out.push(c),
        }
    }
    out
}

/// ASCII to its full-width form (`a` to `ａ`, space to U+3000).
pub fn to_full_width_ascii(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            ' ' => IDEOGRAPHIC_SPACE,
            '!'..='~' => char::from_u32(c as u32 + FULL_WIDTH_OFFSET).unwrap_or(c),
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiragana_and_katakana_convert_both_ways() {
        assert_eq!(to_katakana("きょうは、ぎゃく-1a"), "キョウハ、ギャク-1a");
        assert_eq!(to_hiragana("キョウハ、ヴ"), "きょうは、ゔ");
    }

    #[test]
    fn long_vowel_mark_is_unchanged_by_the_full_width_conversions() {
        assert_eq!(to_katakana("らーめん"), "ラーメン");
        assert_eq!(to_hiragana("ラーメン"), "らーめん");
    }

    #[test]
    fn half_width_katakana_splits_voiced_marks() {
        assert_eq!(to_half_width_katakana("がっこう"), "ｶﾞｯｺｳ");
        assert_eq!(to_half_width_katakana("ぱーてぃ、"), "ﾊﾟｰﾃｨ､");
    }

    #[test]
    fn full_width_ascii_covers_letters_digits_and_symbols() {
        assert_eq!(to_full_width_ascii("kyou-1,."), "ｋｙｏｕ－１，．");
    }
}
