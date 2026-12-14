use super::*;
use crate::dict::PosKind;
use crate::testing::{Link, Word, dict, dict_with_kinds};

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
    fn a_learned_surface_missing_from_the_dictionary_replaces_the_words_of_its_reading() {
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

mod learned_scope {
    use super::*;
    use crate::Learning;
    use crate::testing::MemoryLearning;

    const WORDS: [Word; 13] = [
        ("あかい", "赤い", NOUN, NOUN, 100),
        ("あ", "亜", NOUN, NOUN, 300),
        ("かい", "貝", NOUN, NOUN, 2000),
        ("かい", "会", NOUN, NOUN, 3000),
        ("き", "木", NOUN, NOUN, 10),
        ("しゃ", "社", NOUN, NOUN, 10),
        ("きしゃ", "記者", NOUN, NOUN, 100),
        ("の", "の", NOUN, NOUN, 100),
        ("は", "は", NOUN, NOUN, 100),
        ("てら", "寺", NOUN, NOUN, 100),
        ("じは", "慈波", NOUN, NOUN, 50),
        ("じ", "字", NOUN, NOUN, 100),
        ("て", "手", NOUN, NOUN, 100),
    ];

    fn convert_with(learning: &MemoryLearning, kana: &str) -> String {
        let d = dict(&WORDS, 2, &[], NOUN);
        let segments = Converter::with_learning(&d, learning).convert(kana);
        segments.iter().map(|s| s.surface.as_str()).collect()
    }

    fn learned(reading: &str, surface: &str) -> MemoryLearning {
        let learning = MemoryLearning::default();
        learning.record(reading, surface);
        learning
    }

    #[test]
    fn a_reading_that_straddles_the_words_of_a_sentence_is_left_alone() {
        let learning = learned("かい", "会");
        assert_eq!(convert_with(&learning, "かい"), "会");
        assert_eq!(convert_with(&learning, "あかい"), "赤い");
    }

    #[test]
    fn the_longest_learned_run_wins() {
        let learning = learned("きしゃ", "貴社");
        learning.record("きしゃの", "汽車の");
        assert_eq!(convert_with(&learning, "きしゃのは"), "汽車のは");
        assert_eq!(convert_with(&learning, "きしゃは"), "貴社は");
    }

    #[test]
    fn a_name_is_applied_where_the_dictionary_reads_it_the_same_way_alone() {
        let learning = learned("てらじ", "寺地");
        assert_eq!(convert_with(&learning, "てらじ"), "寺地");
        assert_eq!(convert_with(&learning, "てらじの"), "寺地の");
    }

    #[test]
    fn a_name_costs_what_the_words_it_replaces_cost() {
        let learning = learned("てらじ", "寺地");
        assert_eq!(convert_with(&learning, "てらじは"), "寺慈波");
    }

    #[test]
    fn a_learned_run_starts_a_bunsetsu_and_joins_its_neighbours_as_the_run_did() {
        let d = dict(&WORDS, 2, &[], NOUN);
        let learning = learned("きしゃ", "貴社");
        let segments = Converter::with_learning(&d, &learning).convert("きしゃ");
        let word = &segments[0].words[0];
        assert_eq!((word.left_id, word.right_id), (NOUN, NOUN));
        assert_eq!(word.reading, "きしゃ");
    }
}

mod bunsetsu {
    use super::*;

    const PARTICLE: u16 = 2;
    const SUFFIX: u16 = 3;

    fn dictionary() -> Dictionary {
        let words: [Word; 5] = [
            ("きょう", "今日", NOUN, NOUN, 100),
            ("は", "は", PARTICLE, PARTICLE, 100),
            ("え", "円", SUFFIX, SUFFIX, 100),
            ("あめ", "雨", NOUN, NOUN, 100),
            ("です", "です", PARTICLE, PARTICLE, 100),
        ];
        let kinds = [(PARTICLE, PosKind::Attached), (SUFFIX, PosKind::Attached)];
        dict_with_kinds(&words, 4, &[], NOUN, &kinds)
    }

    fn readings(kana: &str) -> Vec<String> {
        let d = dictionary();
        let segments = Converter::new(&d).convert(kana);
        segments.into_iter().map(|s| s.reading).collect()
    }

    #[test]
    fn convert_returns_bunsetsu_with_their_words() {
        let d = dictionary();
        let segments = Converter::new(&d).convert("きょうはあめです");
        let words: Vec<Vec<&str>> = segments
            .iter()
            .map(|s| s.words.iter().map(|w| w.surface.as_str()).collect())
            .collect();
        assert_eq!(words, [["今日", "は"], ["雨", "です"]]);
        assert_eq!(segments[0].surface, "今日は");
    }

    #[test]
    fn unknown_text_starts_a_bunsetsu_and_takes_what_attaches() {
        assert_eq!(readings("ゆゆはあめ"), ["ゆゆは", "あめ"]);
    }

    #[test]
    fn digits_are_numerals_that_take_a_suffix() {
        assert_eq!(readings("12えあめ"), ["12え", "あめ"]);
    }

    #[test]
    fn convert_one_keeps_everything_in_one_bunsetsu() {
        let d = dictionary();
        let one = Converter::new(&d).convert_one("あめはきょう");
        assert_eq!(
            (one.reading.as_str(), one.surface.as_str()),
            ("あめはきょう", "雨は今日")
        );
        assert_eq!(one.words.len(), 3);
    }

    #[test]
    fn a_leading_attached_word_begins_its_own_bunsetsu() {
        assert_eq!(readings("はあめ"), ["は", "あめ"]);
    }
}

mod learned_connections {
    use super::*;
    use crate::Learning;
    use crate::testing::MemoryLearning;

    const VERB: u16 = 2;

    // A learned surface the dictionary lacks must connect like the words it replaces,
    // here a verb that cannot follow the noun, not like an unknown noun.
    #[test]
    fn a_learned_surface_connects_like_the_dictionary_reading_of_it() {
        let words: [Word; 3] = [
            ("たべ", "食べ", VERB, VERB, 100),
            ("る", "る", VERB, VERB, 100),
            ("たべる", "食べる", VERB, VERB, 100),
        ];
        let links: [Link; 1] = [(VERB, NOUN, 5000)];
        let d = dict(&words, 3, &links, NOUN);
        let learning = MemoryLearning::default();
        learning.record("たべる", "タベル");
        let learned = Converter::with_learning(&d, &learning).convert("たべる");
        assert_eq!(learned[0].words[0].left_id, VERB);
        assert_eq!(learned[0].words[0].right_id, VERB);
        assert_eq!(learned[0].surface, "タベル");
    }
}

mod learned_bunsetsu {
    use super::*;
    use crate::Learning;
    use crate::learning::bunsetsu_key;
    use crate::testing::MemoryLearning;

    const PARTICLE: u16 = 2;

    const WORDS: [Word; 7] = [
        ("わたし", "私", NOUN, NOUN, 100),
        ("は", "は", PARTICLE, PARTICLE, 100),
        ("は", "歯", NOUN, NOUN, 300),
        ("が", "が", PARTICLE, PARTICLE, 100),
        ("がくせい", "学生", NOUN, NOUN, 100),
        ("くせい", "区政", NOUN, NOUN, 300),
        ("はがき", "葉書", NOUN, NOUN, 100),
    ];

    fn dict_of_words() -> Dictionary {
        dict_with_kinds(&WORDS, 3, &[], NOUN, &[(PARTICLE, PosKind::Attached)])
    }

    fn learned_hagaa() -> MemoryLearning {
        let learning = MemoryLearning::default();
        learning.record(&bunsetsu_key("はが"), "歯が");
        learning
    }

    fn surfaces(learning: &MemoryLearning, kana: &str) -> Vec<String> {
        let d = dict_of_words();
        Converter::with_learning(&d, learning)
            .convert(kana)
            .into_iter()
            .map(|s| s.surface)
            .collect()
    }

    #[test]
    fn a_bunsetsu_with_exactly_that_reading_shows_the_learned_surface() {
        assert_eq!(surfaces(&learned_hagaa(), "はが"), ["歯が"]);
    }

    #[test]
    fn the_boundaries_and_the_neighbours_stay_as_the_dictionary_has_them() {
        let learning = learned_hagaa();
        assert_eq!(surfaces(&learning, "わたしはがくせい"), ["私は", "学生"]);
        assert_eq!(surfaces(&learning, "はがわたし"), ["歯が", "私"]);
    }

    #[test]
    fn stretching_over_exactly_that_reading_shows_it_too() {
        let d = dict_of_words();
        let learning = learned_hagaa();
        let segment = Converter::with_learning(&d, &learning).convert_one("はが");
        assert_eq!(segment.surface, "歯が");
    }

    #[test]
    fn a_longer_reading_that_starts_with_it_is_not_touched() {
        assert_eq!(surfaces(&learned_hagaa(), "はがき"), ["葉書"]);
    }
}
