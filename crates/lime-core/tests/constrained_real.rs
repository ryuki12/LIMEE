//! Reading the neural engine's answer back with the real dictionary built by `cargo xtask dict`.

mod common;

use common::{Memory, open};
use lime_core::{Converter, Learning};

fn bunsetsu(kana: &str, surface: &str) -> Option<Vec<String>> {
    let dict = open();
    let segments = Converter::new(&dict).convert_to(kana, surface)?;
    Some(segments.into_iter().map(|s| s.surface).collect())
}

#[test]
fn a_sentence_becomes_the_bunsetsu_the_dictionary_would_make() {
    assert_eq!(
        bunsetsu("きょうはあめがふる", "今日は雨が降る"),
        Some(vec!["今日は".into(), "雨が".into(), "降る".into()])
    );
}

#[test]
fn a_text_that_does_not_match_the_reading_is_refused() {
    assert_eq!(bunsetsu("きょうはあめがふる", "明日は雨が降る"), None);
    assert_eq!(bunsetsu("きょうはあめがふる", "今日は雨が降る。"), None);
    assert_eq!(bunsetsu("きょうは", "きょう"), None);
}

#[test]
fn the_width_of_a_symbol_is_the_readings_not_the_texts() {
    let shown = bunsetsu("ありがとう（ほんとうに）", "ありがとう(本当に)").expect("spelled");
    assert_eq!(shown.concat(), "ありがとう（本当に）");
}

#[test]
fn a_name_the_dictionary_lacks_is_spelled_by_its_kana() {
    let shown = bunsetsu("よがけ", "ヨガケ").expect("kana stand for themselves");
    assert_eq!(shown.concat(), "ヨガケ");
}

#[test]
fn what_the_user_chose_wins_over_the_text() {
    let dict = open();
    let learning = Memory::default();
    learning.record("はな", "鼻");
    let segments = Converter::with_learning(&dict, &learning)
        .convert_to("はながいたい", "花が痛い")
        .expect("spelled");
    let text: String = segments.iter().map(|s| s.surface.as_str()).collect();
    assert_eq!(text, "鼻が痛い");
}

#[test]
fn a_number_read_in_kana_is_spelled_by_the_digits_the_engine_writes() {
    let shown = bunsetsu(
        "にせんごねんくがつにじゅうろくにちのほうそうをもってそつぎょう",
        "2005年9月26日の放送をもって卒業",
    )
    .expect("the numbers are spelled by their digits");
    assert_eq!(shown.concat(), "2005年9月26日の放送をもって卒業");
    assert_eq!(bunsetsu("にせんごねん", "2006年"), None);
}
