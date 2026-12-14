use super::*;
use crate::Dictionary;
use crate::dict::PosKind;
use crate::testing::{Word, dict_with_kinds};

const NOUN: u16 = 1;
const PARTICLE: u16 = 2;
const KEEP_ONE: usize = 1;

// The dictionary alone reads きょうはあめが as 京は飴が; the neural answer says 今日は雨が.
const WORDS: [Word; 10] = [
    ("きょう", "京", NOUN, NOUN, 50),
    ("きょう", "今日", NOUN, NOUN, 100),
    ("は", "は", PARTICLE, PARTICLE, 100),
    ("あめ", "飴", NOUN, NOUN, 100),
    ("あめ", "雨", NOUN, NOUN, 200),
    ("が", "が", PARTICLE, PARTICLE, 100),
    ("ふる", "降る", NOUN, NOUN, 100),
    ("ふる", "古", NOUN, NOUN, 50),
    ("ふ", "不", NOUN, NOUN, 100),
    ("る", "る", NOUN, NOUN, 100),
];

fn dictionary() -> Dictionary {
    dict_with_kinds(&WORDS, 3, &[], NOUN, &[(PARTICLE, PosKind::Attached)])
}

fn bunsetsu(shown: &Shown) -> Vec<&str> {
    shown
        .segments()
        .iter()
        .map(|s| s.surface.as_str())
        .collect()
}

fn answered(d: &Dictionary) -> Shown {
    let converter = Converter::new(d);
    let shown = Shown::dictionary(&converter, "きょうはあめが");
    shown
        .answered(&converter, "きょうはあめが", "今日は雨が")
        .expect("spelled")
}

#[test]
fn the_dictionary_conversion_is_what_convert_gives() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let shown = Shown::dictionary(&converter, "きょうはあめが");
    assert_eq!(shown.basis(), Basis::Dictionary);
    assert_eq!(shown.segments(), converter.convert("きょうはあめが"));
    assert_eq!(bunsetsu(&shown), ["京は", "飴が"]);
}

#[test]
fn an_answer_replaces_the_conversion_of_its_reading() {
    let d = dictionary();
    let shown = answered(&d);
    assert_eq!(shown.basis(), Basis::Answer);
    assert_eq!(bunsetsu(&shown), ["今日は", "雨が"]);
}

#[test]
fn an_answer_that_does_not_spell_the_reading_gives_nothing() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let shown = Shown::dictionary(&converter, "きょうは");
    assert!(shown.answered(&converter, "きょうは", "明日は").is_none());
}

#[test]
fn text_continued_after_the_dictionary_is_converted_afresh() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let shown = Shown::dictionary(&converter, "きょうはあめ");
    let next = shown.continued(&converter, "きょうはあめが", KEEP_ONE);
    assert_eq!(next.basis(), Basis::Dictionary);
    assert_eq!(next.segments(), converter.convert("きょうはあめが"));
}

#[test]
fn text_added_after_an_answer_keeps_all_but_the_last_bunsetsu() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let next = answered(&d).continued(&converter, "きょうはあめがふ", KEEP_ONE);
    assert_eq!(next.basis(), Basis::Carried);
    assert_eq!(bunsetsu(&next), ["今日は", "飴が", "不"]);
}

#[test]
fn what_is_kept_is_never_converted_again() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let next = answered(&d).continued(&converter, "きょうはあめがふる", 0);
    assert_eq!(bunsetsu(&next), ["今日は", "雨が", "古"]);
}

#[test]
fn an_unchanged_reading_keeps_the_answer() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let shown = answered(&d);
    let same = shown.continued(&converter, "きょうはあめが", KEEP_ONE);
    assert_eq!(same.basis(), Basis::Answer);
    assert_eq!(same.segments(), shown.segments());
}

#[test]
fn text_removed_after_an_answer_keeps_every_bunsetsu_that_still_fits() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let longer = answered(&d).continued(&converter, "きょうはあめがふ", KEEP_ONE);
    let back = longer.continued(&converter, "きょうはあめが", KEEP_ONE);
    assert_eq!(bunsetsu(&back), ["今日は", "飴が"]);
    let shorter = answered(&d).continued(&converter, "きょうはあ", KEEP_ONE);
    assert_eq!(bunsetsu(&shorter), ["今日は", "あ"]);
}

#[test]
fn when_nothing_can_be_kept_the_conversion_is_the_dictionarys() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let next = answered(&d).continued(&converter, "あめが", KEEP_ONE);
    assert_eq!(next.basis(), Basis::Dictionary);
    assert_eq!(next.segments(), converter.convert("あめが"));
    let single = {
        let shown = Shown::dictionary(&converter, "きょう");
        shown.answered(&converter, "きょう", "今日").unwrap()
    };
    let next = single.continued(&converter, "きょうは", KEEP_ONE);
    assert_eq!(next.basis(), Basis::Dictionary);
}

#[test]
fn a_later_answer_replaces_what_was_carried() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let carried = answered(&d).continued(&converter, "きょうはあめがふる", KEEP_ONE);
    assert_eq!(bunsetsu(&carried), ["今日は", "飴が", "古"]);
    let next = carried
        .answered(&converter, "きょうはあめがふる", "今日は雨が降る")
        .expect("spelled");
    assert_eq!(next.basis(), Basis::Answer);
    assert_eq!(bunsetsu(&next), ["今日は", "雨が", "降る"]);
}

#[test]
fn words_the_dictionary_made_after_an_answer_are_not_carried_over() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let first = answered(&d).continued(&converter, "きょうはあめがふ", 0);
    assert_eq!(bunsetsu(&first), ["今日は", "雨が", "不"]);
    let next = first.continued(&converter, "きょうはあめがふる", 0);
    assert_eq!(
        bunsetsu(&next),
        ["今日は", "雨が", "古"],
        "ふる is converted as one word, not ふ and る"
    );
}

#[test]
fn removing_text_keeps_the_answered_words_that_were_carried_but_not_the_dictionarys() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let longer = answered(&d).continued(&converter, "きょうはあめがふる", KEEP_ONE);
    assert_eq!(bunsetsu(&longer), ["今日は", "飴が", "古"]);
    let back = longer.continued(&converter, "きょうはあめがふ", KEEP_ONE);
    assert_eq!(bunsetsu(&back), ["今日は", "飴が", "不"]);
    let back = longer.continued(&converter, "きょう", KEEP_ONE);
    assert_eq!(
        bunsetsu(&back),
        ["京"],
        "今日は no longer fits, so nothing is kept"
    );
}
