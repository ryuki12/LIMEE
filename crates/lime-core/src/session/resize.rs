//! Moving the end of the focused bunsetsu with Shift + ← / →.

#[derive(Clone, Copy)]
pub(super) enum Resize {
    Shrink,
    Extend,
}

/// Kana that cannot begin a bunsetsu: the small ones, which belong to the kana before
/// them (きょ, しゃ, がっ), and the long vowel mark.
const CANNOT_START_A_BUNSETSU: &str = "ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶー";

fn can_start(c: char) -> bool {
    !CANNOT_START_A_BUNSETSU.contains(c)
}

/// Byte offsets in `text` where a bunsetsu may end: before any kana that can start one,
/// and at the end. The start is not one.
fn cuts(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.char_indices()
        .skip(1)
        .filter(|&(_, c)| can_start(c))
        .map(|(offset, _)| offset)
        .chain(std::iter::once(text.len()))
}

/// New focused reading and the text after it, or `None` when it cannot move that way.
/// The end moves to the nearest cut that leaves no bunsetsu starting with a small kana.
pub(super) fn split_for(how: Resize, focused: &str, after: &str) -> Option<(String, String)> {
    let text = format!("{focused}{after}");
    let cut = match how {
        Resize::Shrink => cuts(&text).filter(|&cut| cut < focused.len()).last()?,
        Resize::Extend => cuts(&text).find(|&cut| cut > focused.len())?,
    };
    Some((text[..cut].to_string(), text[cut..].to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(how: Resize, focused: &str, after: &str) -> Option<(String, String)> {
        split_for(how, focused, after)
    }

    fn pair(focused: &str, after: &str) -> Option<(String, String)> {
        Some((focused.to_string(), after.to_string()))
    }

    #[test]
    fn shrinking_moves_the_end_back_by_one_kana() {
        assert_eq!(split(Resize::Shrink, "あいう", "え"), pair("あい", "うえ"));
    }

    #[test]
    fn extending_takes_one_kana_from_the_text_after() {
        assert_eq!(split(Resize::Extend, "あ", "いうえ"), pair("あい", "うえ"));
    }

    #[test]
    fn shrinking_skips_the_cut_before_a_small_kana() {
        assert_eq!(split(Resize::Shrink, "きょう", "は"), pair("きょ", "うは"));
        assert_eq!(split(Resize::Shrink, "きょ", "うは"), None);
    }

    #[test]
    fn extending_takes_the_small_kana_along() {
        assert_eq!(split(Resize::Extend, "き", "ょうは"), pair("きょ", "うは"));
        assert_eq!(split(Resize::Extend, "が", "っこう"), pair("がっ", "こう"));
    }

    #[test]
    fn the_long_vowel_mark_and_katakana_small_kana_stay_with_the_kana_before() {
        assert_eq!(split(Resize::Shrink, "らーめ", "ん"), pair("らー", "めん"));
        assert_eq!(split(Resize::Shrink, "らー", "めん"), None);
        assert_eq!(split(Resize::Extend, "ら", "ーめん"), pair("らー", "めん"));
        assert_eq!(split(Resize::Extend, "シ", "ャツ"), pair("シャ", "ツ"));
    }

    #[test]
    fn a_run_of_small_kana_is_skipped_as_a_whole() {
        assert_eq!(split(Resize::Shrink, "あっゃい", ""), pair("あっゃ", "い"));
        assert_eq!(split(Resize::Shrink, "あっゃ", "い"), None);
        assert_eq!(split(Resize::Extend, "あ", "っゃい"), pair("あっゃ", "い"));
    }

    #[test]
    fn nothing_moves_at_the_edges() {
        assert_eq!(split(Resize::Shrink, "あ", "い"), None);
        assert_eq!(split(Resize::Extend, "あい", ""), None);
    }

    #[test]
    fn extending_as_many_times_as_shrinking_gives_the_start_back() {
        let start = ("きょうは".to_string(), "あめ".to_string());
        let mut at = start.clone();
        let mut steps = 0;
        while let Some(next) = split_for(Resize::Shrink, &at.0, &at.1) {
            at = next;
            steps += 1;
        }
        assert_eq!(at, ("きょ".to_string(), "うはあめ".to_string()));
        for _ in 0..steps {
            at = split_for(Resize::Extend, &at.0, &at.1).unwrap();
        }
        assert_eq!(at, start);
    }
}
