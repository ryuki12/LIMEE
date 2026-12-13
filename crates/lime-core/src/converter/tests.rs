use super::*;
use crate::testing::{Link, Word, dict};

fn convert(d: &Dictionary, kana: &str) -> String {
    Converter::new(d)
        .convert(kana)
        .iter()
        .map(|s| s.surface.as_str())
        .collect()
}

const NOUN: u16 = 1;

#[test]
fn empty_input_yields_no_segments() {
    assert!(Converter::new(&Dictionary::empty()).convert("").is_empty());
}

#[test]
fn empty_dictionary_leaves_everything_as_typed() {
    assert_eq!(convert(&Dictionary::empty(), "きょうは"), "きょうは");
}

#[test]
fn cheaper_total_path_wins_over_greedy_longest_match() {
    let words: [Word; 3] = [
        ("きょう", "今日", NOUN, NOUN, 100),
        ("きょうと", "京都", NOUN, NOUN, 5000),
        ("と", "と", NOUN, NOUN, 100),
    ];
    let d = dict(&words, 2, &[], NOUN);
    assert_eq!(convert(&d, "きょうと"), "今日と");
}

#[test]
fn longest_match_wins_when_it_is_cheaper() {
    let words: [Word; 3] = [
        ("きょう", "今日", NOUN, NOUN, 100),
        ("きょうと", "京都", NOUN, NOUN, 150),
        ("と", "と", NOUN, NOUN, 100),
    ];
    let d = dict(&words, 2, &[], NOUN);
    assert_eq!(convert(&d, "きょうと"), "京都");
}

// "あい" as one word costs 100; as あ(2)+い(3) it costs 80 plus the link 2 -> 3.
fn split_or_whole(link_cost: i16) -> String {
    let words: [Word; 3] = [
        ("あい", "愛", 1, 1, 100),
        ("あ", "亜", 2, 2, 40),
        ("い", "伊", 3, 3, 40),
    ];
    let links: [Link; 1] = [(2, 3, link_cost)];
    convert(&dict(&words, 4, &links, 1), "あい")
}

#[test]
fn connection_cost_changes_the_chosen_path() {
    assert_eq!(split_or_whole(0), "亜伊");
    assert_eq!(split_or_whole(50), "愛");
}

#[test]
fn bos_and_eos_connection_costs_are_applied() {
    let words: [Word; 2] = [("あ", "亜", 2, 2, 10), ("あ", "阿", 3, 3, 20)];
    let from_bos: [Link; 1] = [(0, 2, 100)];
    assert_eq!(convert(&dict(&words, 4, &from_bos, 1), "あ"), "阿");
    let to_eos: [Link; 1] = [(3, 0, 100)];
    assert_eq!(convert(&dict(&words, 4, &to_eos, 1), "あ"), "亜");
}

#[test]
fn unknown_chars_pass_through_and_merge() {
    let words: [Word; 1] = [("は", "は", NOUN, NOUN, 100)];
    let d = dict(&words, 2, &[], NOUN);
    let segs = Converter::new(&d).convert("ぬぬは");
    let pairs: Vec<_> = segs
        .iter()
        .map(|s| (s.reading.as_str(), s.surface.as_str()))
        .collect();
    assert_eq!(pairs, [("ぬぬ", "ぬぬ"), ("は", "は")]);
}

#[test]
fn segments_keep_the_reading_of_each_word() {
    let words: [Word; 2] = [
        ("わたし", "私", NOUN, NOUN, 100),
        ("は", "は", NOUN, NOUN, 100),
    ];
    let d = dict(&words, 2, &[], NOUN);
    let segs = Converter::new(&d).convert("わたしは");
    let pairs: Vec<_> = segs
        .iter()
        .map(|s| (s.reading.as_str(), s.surface.as_str()))
        .collect();
    assert_eq!(pairs, [("わたし", "私"), ("は", "は")]);
}

#[test]
fn non_hiragana_input_is_kept() {
    let words: [Word; 1] = [("あ", "亜", NOUN, NOUN, 100)];
    let d = dict(&words, 2, &[], NOUN);
    assert_eq!(convert(&d, "a1あ"), "a1亜");
}

mod learned {
    use super::*;
    use crate::Learning;
    use crate::testing::MemoryLearning;

    const WORDS: [Word; 7] = [
        ("きしゃ", "記者", NOUN, NOUN, 100),
        ("きしゃ", "貴社", NOUN, NOUN, 3000),
        ("き", "木", NOUN, NOUN, 10),
        ("しゃ", "社", NOUN, NOUN, 10),
        ("の", "の", NOUN, NOUN, 100),
        ("です", "です", NOUN, NOUN, 100),
        ("は", "は", NOUN, NOUN, 100),
    ];

    fn convert_with(learning: &MemoryLearning, kana: &str) -> Vec<(String, String)> {
        let d = dict(&WORDS, 2, &[], NOUN);
        Converter::with_learning(&d, learning)
            .convert(kana)
            .into_iter()
            .map(|s| (s.reading, s.surface))
            .collect()
    }

    fn text(pairs: &[(String, String)]) -> String {
        pairs.iter().map(|(_, s)| s.as_str()).collect()
    }

    #[test]
    fn a_learned_dictionary_word_beats_a_cheaper_one() {
        let learning = MemoryLearning::default();
        assert_eq!(text(&convert_with(&learning, "きしゃ")), "木社");
        learning.record("きしゃ", "貴社");
        assert_eq!(text(&convert_with(&learning, "きしゃ")), "貴社");
    }

    #[test]
    fn a_learned_word_wins_inside_a_longer_sentence() {
        let learning = MemoryLearning::default();
        learning.record("きしゃ", "貴社");
        let pairs = convert_with(&learning, "きしゃのきしゃはきしゃです");
        assert_eq!(text(&pairs), "貴社の貴社は貴社です");
    }

    #[test]
    fn a_learned_surface_missing_from_the_dictionary_becomes_an_edge() {
        let learning = MemoryLearning::default();
        learning.record("きしゃ", "キシャ");
        let pairs = convert_with(&learning, "きしゃのきしゃ");
        assert_eq!(text(&pairs), "キシャのキシャ");
        assert_eq!(pairs[0], ("きしゃ".to_string(), "キシャ".to_string()));
    }

    #[test]
    fn a_learned_reading_the_dictionary_lacks_is_one_segment() {
        let learning = MemoryLearning::default();
        learning.record("らいむ", "LIME");
        let pairs = convert_with(&learning, "らいむは");
        assert_eq!(
            pairs,
            [("らいむ".into(), "LIME".into()), ("は".into(), "は".into())]
        );
    }

    #[test]
    fn a_one_char_reading_is_learned_only_when_it_is_the_whole_input() {
        let learning = MemoryLearning::default();
        learning.record("は", "派");
        assert_eq!(text(&convert_with(&learning, "は")), "派");
        assert_eq!(
            text(&convert_with(&learning, "きしゃのはです")),
            "木社のはです"
        );
    }

    #[test]
    fn a_learned_one_char_surface_missing_from_the_dictionary_makes_no_edge_in_a_sentence() {
        let learning = MemoryLearning::default();
        learning.record("は", "ハ");
        assert_eq!(text(&convert_with(&learning, "はの")), "はの");
    }

    #[test]
    fn a_two_char_reading_is_learned_inside_a_sentence() {
        let learning = MemoryLearning::default();
        learning.record("のは", "野派");
        assert_eq!(
            text(&convert_with(&learning, "きしゃのはです")),
            "木社野派です"
        );
    }

    #[test]
    fn learning_applies_only_to_the_exact_reading() {
        let learning = MemoryLearning::default();
        learning.record("きしゃ", "貴社");
        assert_eq!(text(&convert_with(&learning, "きしゃの")), "貴社の");
        assert_eq!(text(&convert_with(&learning, "き")), "木");
    }
}
