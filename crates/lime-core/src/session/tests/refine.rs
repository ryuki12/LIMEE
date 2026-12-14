//! The neural engine's answer shown in place of the dictionary's text (docs/SPEC.md).

use super::*;
use crate::dict::PosKind;
use crate::learning::raw_input_key;
use crate::testing::dict_with_kinds;

const NOUN: u16 = 1;
const PARTICLE: u16 = 2;
const SIZE: usize = 3;

// The dictionary alone reads きょうはあめが as 京は飴が; the neural answer says 今日は雨が.
const WORDS: [Word; 12] = [
    ("きょう", "京", NOUN, NOUN, 50),
    ("きょう", "今日", NOUN, NOUN, 100),
    ("は", "は", PARTICLE, PARTICLE, 100),
    ("は", "歯", NOUN, NOUN, 300),
    ("あめ", "飴", NOUN, NOUN, 100),
    ("あめ", "雨", NOUN, NOUN, 200),
    ("が", "が", PARTICLE, PARTICLE, 100),
    ("はな", "花", NOUN, NOUN, 100),
    ("はな", "鼻", NOUN, NOUN, 300),
    ("いたい", "痛い", NOUN, NOUN, 100),
    ("ふる", "降る", NOUN, NOUN, 100),
    ("ふる", "古", NOUN, NOUN, 50),
];

const KANA: &str = "きょうはあめが";
const ANSWER: &str = "今日は雨が";
const ROMAJI: &str = "kyouhaamega";

fn refining_session(learning: Arc<MemoryLearning>) -> Session {
    let kinds = [(PARTICLE, PosKind::Attached)];
    let dict = dict_with_kinds(&WORDS, SIZE, &[], NOUN, &kinds);
    Session::new(Arc::new(dict), learning)
}

fn typed(romaji: &str) -> Session {
    let mut s = refining_session(Arc::default());
    type_str(&mut s, romaji);
    s
}

fn bunsetsu(s: &Session) -> Vec<String> {
    s.view().preedit.into_iter().map(|p| p.text).collect()
}

#[test]
fn the_answer_replaces_the_text_of_the_same_reading() {
    let mut s = typed(ROMAJI);
    assert_eq!(preedit_text(&s), "京は飴が");
    assert_eq!(s.refine_request().as_deref(), Some(KANA));

    assert!(s.refine(KANA, ANSWER));

    assert_eq!(bunsetsu(&s), ["今日は", "雨が"]);
    assert_eq!(
        s.refine_request(),
        None,
        "nothing more to ask for this reading"
    );
}

#[test]
fn an_answer_that_changes_nothing_says_so() {
    let mut s = typed("kyouhaame");
    assert_eq!(preedit_text(&s), "京は飴");
    assert!(!s.refine("きょうはあめ", "京は飴"));
    assert_eq!(preedit_text(&s), "京は飴");
}

#[test]
fn enter_commits_what_is_shown() {
    let mut s = typed(ROMAJI);
    s.refine(KANA, ANSWER);
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some(ANSWER));
}

#[test]
fn space_opens_the_candidates_of_the_refined_bunsetsu_with_the_shown_text_first() {
    let mut s = typed(ROMAJI);
    s.refine(KANA, ANSWER);
    s.handle(Key::Space);
    let items = candidates(&s);
    assert_eq!(items[0], "今日は");
    assert!(items.contains(&"京は".to_string()), "{items:?}");
    assert_eq!(selected(&s), 0);
}

#[test]
fn escape_from_the_candidates_returns_to_the_refined_text() {
    let mut s = typed(ROMAJI);
    s.refine(KANA, ANSWER);
    s.handle(Key::Space);
    s.handle(Key::Escape);
    assert_eq!(bunsetsu(&s), ["今日は", "雨が"]);
}

#[test]
fn choosing_another_candidate_is_learned_as_before() {
    let learning = Arc::new(MemoryLearning::default());
    let mut s = refining_session(learning.clone());
    type_str(&mut s, ROMAJI);
    s.refine(KANA, ANSWER);
    s.handle(Key::Space);
    let index = candidates(&s).iter().position(|c| c == "京は").unwrap();
    (0..index).for_each(|_| {
        s.handle(Key::Space);
    });
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("京は雨が"));
    assert_eq!(learning.lookup("きょう").as_deref(), Some("京"));
}

#[test]
fn leaving_the_answer_as_it_is_learns_nothing() {
    let learning = Arc::new(MemoryLearning::default());
    let mut s = refining_session(learning.clone());
    type_str(&mut s, ROMAJI);
    s.refine(KANA, ANSWER);
    s.handle(Key::Space);
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きょう"), None);
    assert_eq!(learning.lookup("きょうは"), None);
}

#[test]
fn what_the_user_chose_before_wins_over_the_answer() {
    let learning = Arc::new(MemoryLearning::default());
    learning.record("はな", "鼻");
    let mut s = refining_session(learning);
    type_str(&mut s, "hanagaitai");
    assert_eq!(s.refine_request().as_deref(), Some("はながいたい"));
    s.refine("はながいたい", "花が痛い");
    assert_eq!(preedit_text(&s), "鼻が痛い");
}

#[test]
fn a_reading_decided_by_what_the_user_chose_is_not_asked_for() {
    let learning = Arc::new(MemoryLearning::default());
    learning.record("はな", "鼻");
    let mut s = refining_session(learning.clone());
    type_str(&mut s, "hana");
    assert_eq!(s.refine_request(), None);
    assert!(!s.refine("はな", "花"));
    assert_eq!(preedit_text(&s), "鼻");

    learning.record(&crate::learning::bunsetsu_key("はが"), "歯が");
    let mut s = refining_session(learning.clone());
    type_str(&mut s, "haga");
    assert_eq!(s.refine_request(), None);

    learning.record(&raw_input_key("kyou"), "kyou");
    let mut s = refining_session(learning);
    type_str(&mut s, "kyou");
    assert_eq!(s.refine_request(), None);
}

#[test]
fn an_answer_for_other_text_is_dropped() {
    let mut s = typed(ROMAJI);
    assert!(!s.refine("あめが", "雨が"));
    assert!(
        !s.refine("きょうはあめがふ", "今日は雨がふ"),
        "longer than the reading"
    );
    assert!(!s.refine("きょうはあめふ", "今日は雨ふ"));
    assert_eq!(preedit_text(&s), "京は飴が");
}

#[test]
fn an_answer_for_a_text_deleted_since_is_dropped() {
    let mut s = typed("kyouhaamegafu");
    s.handle(Key::Backspace);
    assert!(!s.refine("きょうはあめがふ", "今日は雨がふ"));
    assert_eq!(preedit_text(&s), "京は飴が");
}

#[test]
fn a_late_answer_for_the_start_of_the_reading_is_used() {
    let mut s = typed("kyouhaamegafu");
    assert!(s.refine(KANA, ANSWER));
    assert_eq!(bunsetsu(&s), ["今日は", "雨が", "ふ"]);
    assert_eq!(s.refine_request().as_deref(), Some("きょうはあめがふ"));
}

#[test]
fn an_older_answer_does_not_replace_what_a_longer_one_settled() {
    let mut s = typed("kyouhaamegafu");
    assert!(s.refine(KANA, ANSWER));
    assert!(!s.refine("きょうは", "京は"));
    assert!(!s.refine(KANA, "京は飴が"));
    assert_eq!(bunsetsu(&s), ["今日は", "雨が", "ふ"]);
}

#[test]
fn an_answer_that_does_not_spell_the_reading_is_dropped() {
    let mut s = typed(ROMAJI);
    assert!(!s.refine(KANA, "明日は雨が"));
    assert!(!s.refine(KANA, ""));
    assert!(!s.refine(KANA, "今日は雨"));
    assert_eq!(preedit_text(&s), "京は飴が");
    assert_eq!(s.refine_request().as_deref(), Some(KANA));
}

#[test]
fn an_answer_changes_nothing_when_nothing_is_being_typed() {
    let mut s = refining_session(Arc::default());
    assert_eq!(s.refine_request(), None);
    assert!(!s.refine(KANA, ANSWER));
    assert!(s.view().preedit.is_empty());
}

#[test]
fn an_answer_changes_nothing_once_the_candidates_are_open() {
    let mut s = typed(ROMAJI);
    s.handle(Key::Space);
    assert_eq!(s.refine_request(), None);
    let before = s.view();
    assert!(!s.refine(KANA, ANSWER));
    assert_eq!(s.view(), before);
}

#[test]
fn nothing_is_asked_for_while_a_function_key_form_is_shown() {
    for key in [
        FunctionKey::Hiragana,
        FunctionKey::FullKatakana,
        FunctionKey::HalfKatakana,
        FunctionKey::FullAlphanumeric,
        FunctionKey::HalfAlphanumeric,
    ] {
        let mut s = typed(ROMAJI);
        s.handle(Key::Function(key));
        assert_eq!(s.refine_request(), None, "{key:?}");
        let before = s.view();
        assert!(!s.refine(KANA, ANSWER), "{key:?}");
        assert_eq!(s.view(), before, "{key:?}");
    }
}

#[test]
fn the_converted_form_is_asked_for_again_after_a_function_key() {
    let mut s = typed(ROMAJI);
    s.handle(Key::Function(FunctionKey::Hiragana));
    s.handle(Key::Space);
    s.handle(Key::Escape);
    assert_eq!(s.refine_request().as_deref(), Some(KANA));
}

#[test]
fn nothing_is_asked_for_when_the_input_has_a_typed_alphabet_run() {
    let mut s = typed("kyouhaGi");
    assert_eq!(s.refine_request(), None);
    assert!(!s.refine("きょうはGi", "今日はGi"));
}

#[test]
fn nothing_is_asked_for_in_alphanumeric_mode() {
    let mut s = typed(ROMAJI);
    s.handle(Key::ToggleMode);
    assert_eq!(s.refine_request(), None);
    assert!(!s.refine(KANA, ANSWER));
    s.handle(Key::Char('a'));
    assert_eq!(s.refine_request(), None);
}

#[test]
fn digits_and_symbols_typed_in_the_run_are_part_of_the_reading() {
    let mut s = typed("kyouha2?");
    assert_eq!(s.refine_request().as_deref(), Some("きょうは2？"));
    assert!(s.refine("きょうは2？", "今日は2?"));
    assert_eq!(preedit_text(&s), "今日は2？");
}

#[test]
fn a_letter_not_yet_settled_stays_pending_next_to_the_answer() {
    let mut s = typed("kyouhak");
    assert_eq!(s.refine_request().as_deref(), Some("きょうは"));
    assert!(s.refine("きょうは", "今日は"));
    assert_eq!(
        texts(&s.view()),
        [("今日は", SegmentStyle::Live), ("k", SegmentStyle::Pending)]
    );
    assert_eq!(s.refine_request(), None);
}

#[test]
fn a_composition_that_ended_is_not_refined() {
    let mut s = typed(ROMAJI);
    s.handle(Key::Enter);
    assert!(!s.refine(KANA, ANSWER));
    assert!(s.view().preedit.is_empty());
}

mod carried_over {
    use super::*;

    fn answered() -> Session {
        let mut s = typed(ROMAJI);
        s.refine(KANA, ANSWER);
        s
    }

    #[test]
    fn a_letter_not_yet_settled_does_not_bring_the_dictionary_text_back() {
        let mut s = answered();
        type_str(&mut s, "f");
        assert_eq!(
            texts(&s.view()),
            [
                ("今日は", SegmentStyle::Live),
                ("雨が", SegmentStyle::Live),
                ("f", SegmentStyle::Pending)
            ]
        );
        assert_eq!(s.refine_request(), None, "the reading is the same");
    }

    #[test]
    fn typing_on_keeps_every_bunsetsu_the_answer_settled() {
        let mut s = answered();
        type_str(&mut s, "fu");
        assert_eq!(bunsetsu(&s), ["今日は", "雨が", "ふ"]);
        assert_eq!(s.refine_request().as_deref(), Some("きょうはあめがふ"));
    }

    #[test]
    fn the_next_answer_replaces_everything() {
        let mut s = answered();
        type_str(&mut s, "furu");
        assert_eq!(bunsetsu(&s), ["今日は", "雨が", "古"]);
        assert!(s.refine("きょうはあめがふる", "今日は雨が降る"));
        assert_eq!(bunsetsu(&s), ["今日は", "雨が", "降る"]);
    }

    #[test]
    fn backspace_keeps_the_answered_words_that_still_fit() {
        let mut s = answered();
        type_str(&mut s, "fu");
        s.refine("きょうはあめがふ", "今日は雨がふ");
        assert_eq!(bunsetsu(&s), ["今日は", "雨が", "ふ"]);
        s.handle(Key::Backspace);
        assert_eq!(bunsetsu(&s), ["今日は", "雨が"]);
        assert_eq!(
            s.refine_request().as_deref(),
            Some(KANA),
            "what an answer for the shorter text says is not known yet"
        );
        s.handle(Key::Backspace);
        assert_eq!(bunsetsu(&s), ["今日は", "飴"]);
        assert_eq!(s.refine_request().as_deref(), Some("きょうはあめ"));
    }

    #[test]
    fn what_is_carried_is_what_the_candidates_and_enter_use() {
        let mut s = answered();
        type_str(&mut s, "fu");
        assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("今日は雨がふ"));
        let mut s = answered();
        type_str(&mut s, "fu");
        s.handle(Key::Space);
        assert_eq!(candidates(&s)[0], "今日は");
    }

    #[test]
    fn without_an_answer_every_key_converts_afresh() {
        let mut s = typed("kyouhaamega");
        type_str(&mut s, "fu");
        assert_eq!(bunsetsu(&s), ["京は", "飴が", "ふ"]);
        let mut s = typed("kyouhaamega");
        s.refine("あめが", "雨が");
        assert_eq!(bunsetsu(&s), ["京は", "飴が"]);
    }
}
