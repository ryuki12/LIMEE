use super::*;
use crate::dict::PosKind;
use crate::learning::bunsetsu_key;
use crate::testing::{Link, MemoryLearning, Word, dict, dict_with_kinds};
use crate::{Dictionary, Learning};

const NOUN: u16 = 1;
const PARTICLE: u16 = 2;

const WORDS: [Word; 11] = [
    ("きょう", "今日", NOUN, NOUN, 100),
    ("きょう", "京", NOUN, NOUN, 50),
    ("は", "は", PARTICLE, PARTICLE, 100),
    ("は", "歯", NOUN, NOUN, 300),
    ("あめ", "雨", NOUN, NOUN, 200),
    ("あめ", "飴", NOUN, NOUN, 100),
    ("が", "が", PARTICLE, PARTICLE, 100),
    ("はな", "花", NOUN, NOUN, 100),
    ("はな", "鼻", NOUN, NOUN, 300),
    ("いたい", "痛い", NOUN, NOUN, 100),
    ("こーひー", "コーヒー", NOUN, NOUN, 100),
];

fn dictionary() -> Dictionary {
    dict_with_kinds(&WORDS, 3, &[], NOUN, &[(PARTICLE, PosKind::Attached)])
}

/// `(reading, surface)` of each bunsetsu, or `None` when the text was refused.
fn bunsetsu(kana: &str, surface: &str) -> Option<Vec<(String, String)>> {
    let d = dictionary();
    let segments = Converter::new(&d).convert_to(kana, surface)?;
    Some(owned(&segments))
}

fn owned(segments: &[Segment]) -> Vec<(String, String)> {
    segments
        .iter()
        .map(|s| (s.reading.clone(), s.surface.clone()))
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Option<Vec<(String, String)>> {
    Some(
        list.iter()
            .map(|(r, s)| ((*r).to_owned(), (*s).to_owned()))
            .collect(),
    )
}

#[test]
fn the_words_that_spell_the_text_become_bunsetsu() {
    assert_eq!(
        bunsetsu("きょうはあめ", "今日は雨"),
        pairs(&[("きょうは", "今日は"), ("あめ", "雨")])
    );
}

#[test]
fn a_word_the_dictionary_would_not_pick_is_taken_when_the_text_says_so() {
    let d = dictionary();
    let alone = Converter::new(&d).convert("きょうはあめ");
    assert_eq!(alone[0].surface, "京は");
    assert_eq!(alone[1].surface, "飴");
    assert_eq!(
        bunsetsu("きょうはあめ", "今日は雨"),
        pairs(&[("きょうは", "今日は"), ("あめ", "雨")])
    );
}

#[test]
fn text_that_is_not_a_spelling_of_the_reading_is_refused() {
    assert_eq!(bunsetsu("きょうは", "明日は"), None);
    assert_eq!(bunsetsu("きょうは", "今日"), None);
    assert_eq!(bunsetsu("きょう", "今日は"), None);
}

#[test]
fn nothing_is_refined_from_nothing() {
    assert_eq!(bunsetsu("", ""), None);
    assert_eq!(bunsetsu("きょう", ""), None);
}

#[test]
fn a_kana_the_text_keeps_stands_for_itself() {
    assert_eq!(
        bunsetsu("きょうはあめ", "今日はあめ"),
        pairs(&[("きょうは", "今日は"), ("あめ", "あめ")])
    );
}

#[test]
fn a_kana_may_be_written_in_katakana() {
    let d = Dictionary::empty();
    let segments = Converter::new(&d).convert_to("よがけ", "ヨガケ").unwrap();
    assert_eq!(owned(&segments), [("よがけ".into(), "ヨガケ".into())]);
}

#[test]
fn a_dictionary_word_is_not_taken_for_text_in_another_script() {
    assert_eq!(
        bunsetsu("こーひー", "こーひー"),
        pairs(&[("こーひー", "こーひー")])
    );
    assert_eq!(
        bunsetsu("こーひー", "コーヒー"),
        pairs(&[("こーひー", "コーヒー")])
    );
}

#[test]
fn a_symbol_matches_across_width_and_keeps_the_width_of_the_reading() {
    assert_eq!(
        bunsetsu("（はな）", "(花)"),
        pairs(&[("（", "（"), ("はな", "花"), ("）", "）")])
    );
    assert_eq!(
        bunsetsu("(はな)", "（花）"),
        pairs(&[("(", "("), ("はな", "花"), (")", ")")])
    );
}

#[test]
fn an_ellipsis_matches_its_three_dots() {
    assert_eq!(
        bunsetsu("はな…", "花..."),
        pairs(&[("はな", "花"), ("…", "…")])
    );
    assert_eq!(bunsetsu("はな…", "花.."), None);
}

#[test]
fn digits_stand_for_themselves() {
    assert_eq!(
        bunsetsu("3はな", "3花"),
        pairs(&[("3", "3"), ("はな", "花")])
    );
    assert_eq!(bunsetsu("3はな", "4花"), None);
}

#[test]
fn the_cheapest_of_the_paths_that_spell_the_text_wins() {
    const WORDS: [Word; 3] = [
        ("あ", "a", NOUN, NOUN, 10),
        ("い", "b", NOUN, NOUN, 10),
        ("あい", "ab", NOUN, NOUN, 100),
    ];
    let words_of = |d: &Dictionary| -> Vec<String> {
        let segments = Converter::new(d).convert_to("あい", "ab").unwrap();
        segments
            .iter()
            .flat_map(|s| s.words.iter().map(|w| w.reading.clone()))
            .collect()
    };
    assert_eq!(words_of(&dict(&WORDS, 2, &[], NOUN)), ["あ", "い"]);
    let links: [Link; 1] = [(NOUN, NOUN, 500)];
    assert_eq!(words_of(&dict(&WORDS, 2, &links, NOUN)), ["あい"]);
}

#[test]
fn the_result_carries_the_words_and_ids_of_the_dictionary() {
    let d = dictionary();
    let segments = Converter::new(&d)
        .convert_to("きょうはあめ", "今日は雨")
        .unwrap();
    let words: Vec<_> = segments[0]
        .words
        .iter()
        .map(|w| (w.reading.as_str(), w.surface.as_str(), w.left_id))
        .collect();
    assert_eq!(words, [("きょう", "今日", NOUN), ("は", "は", PARTICLE)]);
    assert_eq!(segments[0].tail_surface(), "は");
}

mod spelled {
    use super::*;

    fn spelled(kana: &str, surface: &str) -> usize {
        Converter::new(&dictionary()).spelled_chars(kana, surface)
    }

    #[test]
    fn a_text_that_is_a_reading_is_spelled_in_full() {
        assert_eq!(spelled("きょうはあめ", "今日は雨"), 4);
    }

    #[test]
    fn a_text_that_is_not_is_spelled_up_to_where_it_stops() {
        assert_eq!(spelled("きょうはあめ", "今日は晴れ"), 3);
        assert_eq!(spelled("きょうはあめ", "明日は雨"), 0);
        assert_eq!(spelled("きょうは", "今日は雨"), 3);
    }

    #[test]
    fn the_position_is_counted_in_the_chars_of_the_text_not_the_folded_text() {
        assert_eq!(spelled("はな…あめ", "花...晴れ"), 4);
        assert_eq!(spelled("はな…あめ", "花..."), 4);
    }

    #[test]
    fn nothing_is_spelled_from_nothing() {
        assert_eq!(spelled("", ""), 0);
        assert_eq!(spelled("きょう", ""), 0);
    }
}

mod numerals {
    use super::*;

    const DIGIT: u16 = 2;
    const SUFFIX: u16 = 3;

    // に is the digit 2 as a dictionary word; にせんご is no word, but a number.
    const WORDS: [Word; 6] = [
        ("に", "2", DIGIT, DIGIT, 1000),
        ("に", "似", NOUN, NOUN, 2500),
        ("せん", "戦", NOUN, NOUN, 2400),
        ("ご", "5", DIGIT, DIGIT, 1400),
        ("ねん", "年", SUFFIX, SUFFIX, 100),
        ("にち", "日", SUFFIX, SUFFIX, 100),
    ];

    fn read(kana: &str, surface: &str) -> Option<Vec<Vec<(String, String)>>> {
        let kinds = [(DIGIT, PosKind::Number), (SUFFIX, PosKind::Attached)];
        let d = dict_with_kinds(&WORDS, 4, &[], NOUN, &kinds);
        let segments = Converter::new(&d).convert_to(kana, surface)?;
        Some(
            segments
                .iter()
                .map(|s| {
                    s.words
                        .iter()
                        .map(|w| (w.reading.clone(), w.surface.clone()))
                        .collect()
                })
                .collect(),
        )
    }

    fn word(reading: &str, surface: &str) -> (String, String) {
        (reading.to_owned(), surface.to_owned())
    }

    #[test]
    fn a_number_read_in_kana_is_spelled_by_its_digits() {
        assert_eq!(
            read("にせんごねん", "2005年"),
            Some(vec![vec![word("にせんご", "2005"), word("ねん", "年")]])
        );
    }

    #[test]
    fn the_digits_are_those_of_the_number() {
        assert_eq!(read("にせんごねん", "2004年"), None);
        assert_eq!(read("にせんごねん", "2500年"), None);
        assert_eq!(read("にせんごねん", "二千五年"), None);
    }

    #[test]
    fn full_width_digits_match_too() {
        let shown = read("にせんごねん", "２００５年").expect("spelled");
        assert_eq!(shown[0][0], word("にせんご", "2005"));
    }

    #[test]
    fn a_single_digit_is_still_the_dictionarys_word() {
        assert_eq!(
            read("にねん", "2年"),
            Some(vec![vec![word("に", "2"), word("ねん", "年")]])
        );
    }
}

mod learning {
    use super::*;

    fn learned(reading: &str, surface: &str) -> MemoryLearning {
        let learning = MemoryLearning::default();
        learning.record(reading, surface);
        learning
    }

    fn shown(learning: &MemoryLearning, kana: &str, surface: &str) -> Option<String> {
        let d = dictionary();
        let segments = Converter::with_learning(&d, learning).convert_to(kana, surface)?;
        Some(segments.iter().map(|s| s.surface.as_str()).collect())
    }

    #[test]
    fn what_the_user_chose_wins_over_the_text() {
        let learning = learned("はな", "鼻");
        assert_eq!(
            shown(&learning, "はながいたい", "花が痛い").as_deref(),
            Some("鼻が痛い")
        );
    }

    #[test]
    fn a_text_that_does_not_spell_the_reading_is_refused_whatever_was_learned() {
        let learning = learned("はな", "鼻");
        assert_eq!(shown(&learning, "はな", "葉"), None);
    }

    #[test]
    fn a_choice_for_a_whole_short_bunsetsu_applies() {
        let learning = learned(&bunsetsu_key("はが"), "歯が");
        assert_eq!(shown(&learning, "はが", "はが").as_deref(), Some("歯が"));
    }
}
