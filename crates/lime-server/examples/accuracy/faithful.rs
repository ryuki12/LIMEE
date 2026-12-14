//! 出力が読みに忠実か（読みから出てきうる文字列か）を、辞書で機械的に確かめる。
//!
//! 出力を、読みの文字そのままの部分と、辞書の語（読みと表記の組）の部分に分けられれば、
//! 読みを全部使い切ったとき「裏が取れた」とする。取れなかったものは、幻覚とは限らない。
//! 辞書にない語、数字の書き方の違いも含むので、人が確かめる候補を絞るための印として使う。

use std::collections::HashSet;

use karukan_engine::{katakana_to_hiragana, normalize_nfkc};

/// `reading` の先頭に読みが一致する語の、(表記, 読みの長さ（バイト）)。
pub type WordsAt<'a> = dyn Fn(&str) -> Vec<(String, usize)> + 'a;

/// モデルが NFKC にそろえた読みで動くので、記号の幅とかなの種類の違いは無視する。
fn folded(text: &str) -> Vec<char> {
    katakana_to_hiragana(&normalize_nfkc(text))
        .chars()
        .collect()
}

/// `output` が `reading` から読みの文字そのままと辞書の語だけで組み立てられるか。
pub fn is_backed_by_reading(reading: &str, output: &str, words_at: &WordsAt) -> bool {
    let reading = folded(reading);
    let output = folded(output);
    let mut seen = HashSet::new();
    let mut pending = vec![(0usize, 0usize)];
    while let Some((o, r)) = pending.pop() {
        if (o, r) == (output.len(), reading.len()) {
            return true;
        }
        if o == output.len() || r == reading.len() || !seen.insert((o, r)) {
            continue;
        }
        if output[o] == reading[r] {
            pending.push((o + 1, r + 1));
        }
        let rest: String = reading[r..].iter().collect();
        for (surface, reading_bytes) in words_at(&rest) {
            let surface = folded(&surface);
            if !surface.is_empty() && output[o..].starts_with(&surface) {
                let consumed = rest[..reading_bytes].chars().count();
                pending.push((o + surface.len(), r + consumed));
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 「かん→感」「じ→字」「かんじ→漢字」だけを知っている辞書。
    fn tiny(rest: &str) -> Vec<(String, usize)> {
        [("かんじ", "漢字"), ("かん", "感"), ("じ", "字")]
            .iter()
            .filter(|(reading, _)| rest.starts_with(reading))
            .map(|(reading, surface)| ((*surface).to_owned(), reading.len()))
            .collect()
    }

    #[test]
    fn a_word_that_the_dictionary_reads_that_way_is_backed() {
        assert!(is_backed_by_reading("かんじ", "漢字", &tiny));
        assert!(is_backed_by_reading("かんじ", "感字", &tiny));
    }

    #[test]
    fn text_with_no_basis_in_the_reading_is_not_backed() {
        assert!(!is_backed_by_reading("かんじ", "感想", &tiny));
        assert!(!is_backed_by_reading("かんじ", "漢字です", &tiny));
        assert!(!is_backed_by_reading("かんじ", "漢", &tiny));
    }

    #[test]
    fn kana_in_the_reading_may_be_kept_in_either_script() {
        assert!(is_backed_by_reading("かんじです", "漢字デス", &tiny));
        assert!(is_backed_by_reading("こーひー", "コーヒー", &tiny));
    }

    #[test]
    fn symbols_match_across_width() {
        assert!(is_backed_by_reading("かんじ（", "漢字(", &tiny));
        assert!(is_backed_by_reading("かんじ(", "漢字（", &tiny));
    }

    #[test]
    fn nothing_from_nothing_is_backed() {
        assert!(is_backed_by_reading("", "", &tiny));
    }
}
