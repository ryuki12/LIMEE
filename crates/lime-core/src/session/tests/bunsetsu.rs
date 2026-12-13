//! Bunsetsu: a content word and what attaches to it move, list and learn as one.

use super::*;
use crate::dict::PosKind;
use crate::learning::bunsetsu_key;
use crate::testing::dict_with_kinds;

const NOUN: u16 = 1;
const PARTICLE: u16 = 2;
const SIZE: usize = 3;

const WORDS: [Word; 19] = [
    ("きょう", "今日", NOUN, NOUN, 100),
    ("きょう", "京", NOUN, NOUN, 400),
    ("きょう", "教", NOUN, NOUN, 500),
    ("きょうは", "教派", NOUN, NOUN, 450),
    ("は", "は", PARTICLE, PARTICLE, 100),
    ("は", "歯", NOUN, NOUN, 300),
    ("は", "葉", NOUN, NOUN, 400),
    ("が", "が", PARTICLE, PARTICLE, 100),
    ("あめ", "雨", NOUN, NOUN, 100),
    ("あめ", "飴", NOUN, NOUN, 300),
    ("です", "です", PARTICLE, PARTICLE, 100),
    ("きしゃ", "記者", NOUN, NOUN, 100),
    ("きしゃ", "貴社", NOUN, NOUN, 150),
    ("きしゃ", "汽車", NOUN, NOUN, 200),
    ("の", "の", PARTICLE, PARTICLE, 100),
    ("いたい", "痛い", NOUN, NOUN, 100),
    ("がくせい", "学生", NOUN, NOUN, 100),
    ("わたし", "私", NOUN, NOUN, 100),
    ("くせい", "区政", NOUN, NOUN, 300),
];

fn bunsetsu_session(learning: Arc<MemoryLearning>) -> Session {
    let kinds = [(PARTICLE, PosKind::Attached)];
    let dict = dict_with_kinds(&WORDS, SIZE, &[], NOUN, &kinds);
    Session::new(Arc::new(dict), learning)
}

fn typed(romaji: &str) -> (Arc<MemoryLearning>, Session) {
    let learning = Arc::new(MemoryLearning::default());
    let mut s = bunsetsu_session(learning.clone());
    type_str(&mut s, romaji);
    (learning, s)
}

fn pick(s: &mut Session, surface: &str) {
    let index = candidates(s).iter().position(|c| c == surface).unwrap();
    for _ in 0..index {
        s.handle(Key::Space);
    }
}

fn shown(s: &Session) -> Vec<String> {
    s.view().preedit.iter().map(|p| p.text.clone()).collect()
}

#[test]
fn a_particle_stays_with_the_word_before_it() {
    let (_, s) = typed("kyouhaamedesu");
    assert_eq!(shown(&s), ["今日は", "雨です"]);
}

#[test]
fn the_shown_text_is_the_same_whatever_the_bunsetsu() {
    let (_, s) = typed("kyouhaamedesu");
    assert_eq!(preedit_text(&s), "今日は雨です");
}

#[test]
fn a_particle_at_the_start_is_a_bunsetsu_of_its_own() {
    let (_, s) = typed("gaame");
    assert_eq!(shown(&s), ["が", "雨"]);
}

#[test]
fn space_lists_alternatives_by_how_cheaply_they_fit_in_place() {
    let (_, mut s) = typed("kyouhaame");
    s.handle(Key::Space);
    assert_eq!(
        candidates(&s),
        [
            "今日は",
            "教派",
            "京は",
            "教は",
            "kyouha",
            "Kyouha",
            "ｋｙｏｕｈａ",
            "きょうは",
            "キョウハ"
        ]
    );
    assert_eq!(selected(&s), 0);
}

#[test]
fn right_moves_by_bunsetsu() {
    let (_, mut s) = typed("kyouhaamedesu");
    s.handle(Key::Space);
    s.handle(Key::Right);
    assert_eq!(candidates(&s)[..3], ["雨です", "飴です", "amedesu"]);
}

#[test]
fn choosing_another_head_teaches_the_head_not_the_bunsetsu() {
    let (learning, mut s) = typed("kyouhaame");
    s.handle(Key::Space);
    pick(&mut s, "京は");
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("京は雨"));
    assert_eq!(learning.lookup("きょう").as_deref(), Some("京"));
    assert_eq!(learning.lookup("きょうは"), None);
}

#[test]
fn a_learned_head_applies_with_other_particles_too() {
    let (_, mut s) = typed("kyouhaame");
    s.handle(Key::Space);
    pick(&mut s, "京は");
    s.handle(Key::Enter);
    type_str(&mut s, "kyounoame");
    assert_eq!(preedit_text(&s), "京の雨");
}

#[test]
fn a_one_char_head_is_learned_together_with_its_particle() {
    let (learning, mut s) = typed("hagaame");
    s.handle(Key::Space);
    pick(&mut s, "歯が");
    s.handle(Key::Enter);
    assert_eq!(
        learning.lookup(&bunsetsu_key("はが")).as_deref(),
        Some("歯が")
    );
    assert_eq!(learning.lookup("はが"), None);
    assert_eq!(learning.lookup("は"), None);
    type_str(&mut s, "hagaame");
    assert_eq!(shown(&s), ["歯が", "雨"]);
}

#[test]
fn a_whole_bunsetsu_choice_is_learned_whole() {
    let (learning, mut s) = typed("kyouhaame");
    s.handle(Key::Space);
    pick(&mut s, "教派");
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きょうは").as_deref(), Some("教派"));
    assert_eq!(learning.lookup("きょう"), None);
}

#[test]
fn a_katakana_choice_is_learned_for_the_whole_bunsetsu() {
    let (learning, mut s) = typed("kyouhaame");
    s.handle(Key::Space);
    s.handle(Key::Up);
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きょうは").as_deref(), Some("キョウハ"));
}

#[test]
fn forgetting_a_learned_head_brings_back_the_dictionary_choice() {
    let (learning, mut s) = typed("kyouhaame");
    s.handle(Key::Space);
    pick(&mut s, "京は");
    s.handle(Key::Enter);
    type_str(&mut s, "kyouha");
    assert_eq!(preedit_text(&s), "京は");
    s.handle(Key::Space);
    assert!(s.handle(Key::CtrlDelete).consumed);
    assert_eq!(learning.lookup("きょう"), None);
    s.handle(Key::Escape);
    s.handle(Key::Escape);
    type_str(&mut s, "kyouha");
    assert_eq!(preedit_text(&s), "今日は");
}

const VERB: u16 = 3;

// 汽車 is the cheapest word, but as a verb form it cannot end the input; alternatives are
// ranked by what they cost where they stand, not by the word alone.
#[test]
fn a_cheap_word_that_cannot_stand_there_ranks_below_one_that_can() {
    let words: [Word; 3] = [
        ("きしゃ", "記者", NOUN, NOUN, 100),
        ("きしゃ", "汽車", VERB, VERB, 50),
        ("きしゃ", "貴社", NOUN, NOUN, 300),
    ];
    let links = [(VERB, 0, 5000)];
    let dict = crate::testing::dict(&words, 4, &links, NOUN);
    let mut s = Session::new(Arc::new(dict), Arc::new(MemoryLearning::default()));
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    assert_eq!(candidates(&s)[..3], ["記者", "貴社", "汽車"]);
}

#[test]
fn the_neighbours_of_a_bunsetsu_count_too() {
    let words: [Word; 4] = [
        ("きしゃ", "記者", NOUN, NOUN, 100),
        ("きしゃ", "汽車", VERB, VERB, 50),
        ("きしゃ", "貴社", NOUN, NOUN, 300),
        ("が", "が", PARTICLE, PARTICLE, 100),
    ];
    // A verb form may be followed by が but not by the end of the input.
    let links = [(VERB, 0, 5000), (NOUN, PARTICLE, 900), (VERB, PARTICLE, 0)];
    let kinds = [(PARTICLE, PosKind::Attached)];
    let dict = dict_with_kinds(&words, 4, &links, NOUN, &kinds);
    let mut s = Session::new(Arc::new(dict), Arc::new(MemoryLearning::default()));
    type_str(&mut s, "kishaga");
    s.handle(Key::Space);
    assert_eq!(candidates(&s)[..3], ["汽車が", "記者が", "貴社が"]);
}

/// A session that has just committed 歯が (or another choice) for はが.
fn after_choosing_for_haga(choice: &str) -> (Arc<MemoryLearning>, Session) {
    let (learning, mut s) = typed("hagaame");
    s.handle(Key::Space);
    pick(&mut s, choice);
    s.handle(Key::Enter);
    (learning, s)
}

#[test]
fn a_learned_one_char_head_does_not_rewrite_a_sentence_that_contains_its_reading() {
    let (_, mut s) = after_choosing_for_haga("歯が");
    type_str(&mut s, "watashihagakusei");
    assert_eq!(shown(&s), ["私は", "学生"]);
}

#[test]
fn a_replacement_of_the_whole_bunsetsu_stays_out_of_other_sentences_too() {
    let (_, mut s) = after_choosing_for_haga("ハガ");
    type_str(&mut s, "hagaame");
    assert_eq!(shown(&s), ["ハガ", "雨"]);
    s.handle(Key::Escape);
    type_str(&mut s, "watashihagakusei");
    assert_eq!(shown(&s), ["私は", "学生"]);
}

#[test]
fn the_learned_one_char_head_is_a_candidate_of_its_bunsetsu() {
    let (_, mut s) = after_choosing_for_haga("歯が");
    type_str(&mut s, "hagaame");
    s.handle(Key::Space);
    assert_eq!(candidates(&s)[..2], ["歯が", "はが"]);
}

#[test]
fn forgetting_a_learned_one_char_head_brings_back_the_dictionary_choice() {
    let (learning, mut s) = after_choosing_for_haga("歯が");
    type_str(&mut s, "hagaame");
    assert_eq!(shown(&s), ["歯が", "雨"]);
    s.handle(Key::Space);
    s.handle(Key::CtrlDelete);
    assert_eq!(learning.lookup(&bunsetsu_key("はが")), None);
    s.handle(Key::Escape);
    s.handle(Key::Escape);
    type_str(&mut s, "hagaame");
    assert_eq!(shown(&s), ["はが", "雨"]);
}
