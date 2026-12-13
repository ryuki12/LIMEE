//! Bunsetsu and candidate lists against the real dictionary built by `cargo xtask dict`.

mod common;

use std::sync::Arc;

use common::{Memory, candidates, choose, open, segments, selecting, shown, type_str};
use lime_core::{Key, Learning, Session};

fn bunsetsu(romaji: &str) -> Vec<String> {
    let mut session = Session::new(open(), Arc::new(Memory::default()));
    type_str(&mut session, romaji);
    segments(&session)
}

#[test]
fn a_particle_stays_with_its_word() {
    assert_eq!(bunsetsu("kyouhaamedesu"), ["今日は", "雨です"]);
    assert_eq!(bunsetsu("watashihagakuseidesu"), ["私は", "学生です"]);
    assert_eq!(bunsetsu("gakkouniikimashita"), ["学校に", "行きました"]);
}

#[test]
fn an_auxiliary_verb_chain_is_one_bunsetsu() {
    assert_eq!(bunsetsu("tabeteiru"), ["食べている"]);
    assert_eq!(bunsetsu("benkyoushiteimasu"), ["勉強しています"]);
    assert_eq!(bunsetsu("tabetakunai"), ["食べたくない"]);
}

#[test]
fn suru_stays_with_the_noun_it_follows() {
    assert_eq!(bunsetsu("nihongowonyuuryokusuru"), ["日本語を", "入力する"]);
}

#[test]
fn numerals_take_their_counter() {
    assert_eq!(bunsetsu("ame3endesu"), ["雨", "3円です"]);
    assert_eq!(bunsetsu("nigatsu12nichi"), ["2月", "12日"]);
}

#[test]
fn a_prefix_stays_with_the_word_after_it() {
    assert_eq!(bunsetsu("okaneha"), ["お金は"]);
    assert_eq!(bunsetsu("gokakuninkudasai"), ["ご確認ください"]);
    assert_eq!(bunsetsu("daisanshou"), ["第3章"]);
}

#[test]
fn punctuation_is_a_bunsetsu_of_its_own() {
    assert_eq!(
        bunsetsu("watashiha,gakuseidesu."),
        ["私は", "、", "学生です", "。"]
    );
}

#[test]
fn a_particle_at_the_start_begins_a_bunsetsu() {
    assert_eq!(bunsetsu("wohanasu"), ["を", "話す"]);
}

#[test]
fn the_head_can_be_replaced_with_the_particle_kept() {
    let mut s = selecting(Arc::new(Memory::default()), "kyouhaamedesu");
    let items = candidates(&s);
    assert_eq!(items[0], "今日は");
    assert!(items.contains(&"京は".to_string()), "{items:?}");
    assert!(choose(&mut s, "京は"));
    assert_eq!(shown(&s), "京は雨です");
}

#[test]
fn a_chosen_head_is_learned_for_other_attachments() {
    let learning = Arc::new(Memory::default());
    let mut s = selecting(learning.clone(), "kishano");
    assert!(choose(&mut s, "貴社の"));
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きしゃ").as_deref(), Some("貴社"));
    let mut next = Session::new(open(), learning);
    type_str(&mut next, "kishaha");
    assert_eq!(shown(&next), "貴社は");
}

#[test]
fn a_one_char_head_is_learned_with_its_particle() {
    let learning = Arc::new(Memory::default());
    let mut s = selecting(learning.clone(), "hagaitai");
    assert!(choose(&mut s, "歯が"));
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("はが"), None);
    assert_eq!(learning.lookup("は"), None);
    let mut next = Session::new(open(), learning);
    type_str(&mut next, "hagaitai");
    assert_eq!(shown(&next), "歯が痛い");
}

#[test]
fn forgetting_restores_the_dictionary_choice() {
    let learning = Arc::new(Memory::default());
    let mut s = selecting(learning.clone(), "kishano");
    assert!(choose(&mut s, "貴社の"));
    s.handle(Key::Enter);
    let mut next = selecting(learning.clone(), "kishano");
    assert_eq!(candidates(&next)[0], "貴社の");
    next.handle(Key::CtrlDelete);
    next.handle(Key::Enter);
    assert_eq!(learning.lookup("きしゃ"), None);
    let mut again = Session::new(open(), learning);
    type_str(&mut again, "kishano");
    assert_ne!(shown(&again), "貴社の");
}

fn position(items: &[String], surface: &str) -> usize {
    items
        .iter()
        .position(|c| c == surface)
        .unwrap_or_else(|| panic!("{surface} is not in {items:?}"))
}

#[test]
fn the_shown_text_is_first_and_the_rest_follows_by_cost_in_place() {
    let items = candidates(&selecting(Arc::new(Memory::default()), "kan"));
    assert_eq!(items[0], "感");
    assert!(position(&items, "間") < position(&items, "澗"), "{items:?}");
}

#[test]
fn words_that_cannot_end_a_sentence_rank_below_real_words() {
    let items = candidates(&selecting(Arc::new(Memory::default()), "kisha"));
    assert_eq!(items[0], "記者");
    for odd in ["帰しゃ", "期しゃ"] {
        assert!(
            position(&items, "汽車") < position(&items, odd),
            "{items:?}"
        );
        assert!(
            position(&items, "帰社") < position(&items, odd),
            "{items:?}"
        );
    }
}

#[test]
fn a_bunsetsu_with_a_particle_offers_other_heads_with_it() {
    let items = candidates(&selecting(Arc::new(Memory::default()), "kyouhaamedesu"));
    assert_eq!(items[0], "今日は");
    assert!(items.contains(&"教は".to_string()), "{items:?}");
    assert!(items.contains(&"キョウハ".to_string()), "{items:?}");
}

#[test]
fn the_dictionary_words_of_the_reading_are_still_there() {
    let items = candidates(&selecting(Arc::new(Memory::default()), "kyouhaamedesu"));
    assert!(items.contains(&"教派".to_string()), "{items:?}");
}

#[test]
fn a_reading_with_hundreds_of_words_stays_bounded() {
    let items = candidates(&selecting(Arc::new(Memory::default()), "kouji"));
    assert!(items.len() < 320, "{}", items.len());
}

#[test]
fn symbols_typed_mid_sentence_are_bunsetsu_of_their_own() {
    assert_eq!(bunsetsu("kyouhaame?"), ["今日は", "雨", "？"]);
    assert_eq!(bunsetsu("ame/kaze"), ["雨", "・", "風"]);
    assert_eq!(bunsetsu("ame'kaze"), ["雨", "’", "風"]);
}

#[test]
fn nothing_attaches_to_a_closing_bracket() {
    assert_eq!(bunsetsu("[kyou]haame"), ["「", "今日", "」", "は", "雨"]);
}

fn learned(romaji: &str, choice: &str) -> Arc<Memory> {
    let learning = Arc::new(Memory::default());
    let mut s = selecting(learning.clone(), romaji);
    assert!(choose(&mut s, choice), "{choice} is not offered");
    s.handle(Key::Enter);
    learning
}

fn bunsetsu_with(learning: &Arc<Memory>, romaji: &str) -> Vec<String> {
    let mut session = Session::new(open(), learning.clone());
    type_str(&mut session, romaji);
    segments(&session)
}

/// What each input shows when nothing is learned must stay what it shows after learning
/// `choice` for `romaji`: the learned bunsetsu changes only itself.
fn assert_unchanged_by_learning(romaji: &str, choice: &str, inputs: &[&str]) {
    let learning = learned(romaji, choice);
    for input in inputs {
        assert_eq!(
            bunsetsu_with(&learning, input),
            bunsetsu(input),
            "{input} after learning {choice}"
        );
    }
}

#[test]
fn a_learned_one_char_head_does_not_rewrite_other_sentences() {
    assert_unchanged_by_learning(
        "hagaitai",
        "歯が",
        &[
            "watashihagakuseidesu",
            "korehagakkoudesu",
            "sorehaganbaru",
            "kyouhagakkouniiku",
        ],
    );
    assert_unchanged_by_learning(
        "kigaame",
        "木が",
        &["tenkigaii", "genkigadenai", "byoukigananoru"],
    );
    assert_unchanged_by_learning("nigaii", "荷が", &["kuninigate", "anatanigaiken"]);
}

#[test]
fn a_whole_replacement_of_a_one_char_head_bunsetsu_stays_in_its_bunsetsu_too() {
    assert_unchanged_by_learning(
        "hagaitai",
        "芳賀",
        &["watashihagakuseidesu", "korehagakkoudesu", "sorehaganbaru"],
    );
}

#[test]
fn a_learned_one_char_head_applies_to_its_own_bunsetsu() {
    let learning = learned("hagaitai", "歯が");
    assert_eq!(bunsetsu_with(&learning, "hagaitai"), ["歯が", "痛い"]);
    assert_eq!(learning.lookup("はが"), None);
}

#[test]
fn forgetting_the_learned_one_char_head_undoes_it() {
    let learning = learned("hagaitai", "歯が");
    let mut s = selecting(learning.clone(), "hagaitai");
    assert_eq!(candidates(&s)[0], "歯が");
    s.handle(Key::CtrlDelete);
    s.handle(Key::Enter);
    assert_eq!(bunsetsu_with(&learning, "hagaitai"), bunsetsu("hagaitai"));
}
