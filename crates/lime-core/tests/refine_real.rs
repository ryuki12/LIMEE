//! The neural engine's answer in a session over the real dictionary built by `cargo xtask dict`.
//! The answers are literals, as the engine returns them (NFKC, no segmentation).

mod common;

use std::sync::Arc;

use common::{Memory, candidates, open, segments, shown, type_str};
use lime_core::{Key, Learning, Session};

const KYOU_HA_AME_GA_FURU: &str = "kyouhaamegafuru";
const KANA: &str = "きょうはあめがふる";

fn typed(romaji: &str) -> Session {
    let mut session = Session::new(open(), Arc::new(Memory::default()));
    type_str(&mut session, romaji);
    session
}

#[test]
fn the_answer_is_shown_as_the_bunsetsu_the_dictionary_would_make() {
    let mut s = typed(KYOU_HA_AME_GA_FURU);
    assert_eq!(s.refine_request().as_deref(), Some(KANA));
    s.refine(KANA, "今日は雨が降る");
    assert_eq!(shown(&s), "今日は雨が降る");
    assert_eq!(segments(&s), ["今日は", "雨が", "降る"]);
}

#[test]
fn space_offers_the_other_conversions_of_the_first_bunsetsu() {
    let mut s = typed(KYOU_HA_AME_GA_FURU);
    s.refine(KANA, "今日は雨が降る");
    s.handle(Key::Space);
    let items = candidates(&s);
    assert_eq!(items[0], "今日は");
    assert!(items.contains(&"きょうは".to_string()), "{items:?}");
    assert!(items.len() > 3, "{items:?}");
}

#[test]
fn enter_commits_what_is_shown() {
    let mut s = typed(KYOU_HA_AME_GA_FURU);
    s.refine(KANA, "今日は雨が降る");
    assert_eq!(
        s.handle(Key::Enter).commit.as_deref(),
        Some("今日は雨が降る")
    );
}

#[test]
fn what_the_user_chose_wins_over_the_answer() {
    let learning = Arc::new(Memory::default());
    learning.record("はな", "鼻");
    let mut s = Session::new(open(), learning);
    type_str(&mut s, "hanagaitai");
    s.refine("はながいたい", "花が痛い");
    assert_eq!(shown(&s), "鼻が痛い");
}

#[test]
fn an_answer_that_does_not_match_the_reading_is_refused() {
    let mut s = typed(KYOU_HA_AME_GA_FURU);
    let before = shown(&s);
    assert!(!s.refine(KANA, "明日は雨が降る"));
    assert!(!s.refine(KANA, "今日は雨が降るよ"));
    assert!(!s.refine(KANA, ""));
    assert_eq!(shown(&s), before);
}

#[test]
fn an_answer_for_an_earlier_reading_is_refused() {
    let mut s = typed("kyouhaamega");
    type_str(&mut s, "furu");
    assert!(!s.refine("きょうはあめが", "今日は雨が"));
    assert_ne!(shown(&s), "今日は雨が降る");
}

#[test]
fn symbols_keep_the_width_the_user_typed() {
    let mut s = typed("aribato(honntouni)");
    assert_eq!(
        s.refine_request().as_deref(),
        Some("ありばと（ほんとうに）")
    );
    s.refine("ありばと（ほんとうに）", "ありばと(本当に)");
    assert_eq!(shown(&s), "ありばと（本当に）");
}

#[test]
fn typing_on_after_an_answer_keeps_what_it_settled() {
    let mut s = typed("kyouhaamega");
    s.refine("きょうはあめが", "今日は雨が");
    type_str(&mut s, "furu");
    assert_eq!(segments(&s)[..2], ["今日は", "雨が"]);
    s.refine(KANA, "今日は雨が降る");
    assert_eq!(shown(&s), "今日は雨が降る");
}
