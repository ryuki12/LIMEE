use super::*;
use crate::Dictionary;
use crate::dict::PosKind;
use crate::testing::{Word, dict_with_kinds};

const NOUN: u16 = 1;
const PARTICLE: u16 = 2;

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
    let next = shown.continued(&converter, "きょうはあめが");
    assert_eq!(next.basis(), Basis::Dictionary);
    assert_eq!(next.segments(), converter.convert("きょうはあめが"));
}

#[test]
fn text_added_after_an_answer_keeps_the_bunsetsu_the_dictionary_also_ends_a_word_at() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let next = answered(&d).continued(&converter, "きょうはあめがふ");
    assert_eq!(next.basis(), Basis::Carried);
    assert_eq!(bunsetsu(&next), ["今日は", "雨が", "不"]);
}

#[test]
fn what_is_kept_is_never_converted_again() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let next = answered(&d).continued(&converter, "きょうはあめがふる");
    assert_eq!(bunsetsu(&next), ["今日は", "雨が", "古"]);
}

#[test]
fn an_unchanged_reading_keeps_the_answer() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let shown = answered(&d);
    let same = shown.continued(&converter, "きょうはあめが");
    assert_eq!(same.basis(), Basis::Answer);
    assert_eq!(same.segments(), shown.segments());
}

#[test]
fn text_removed_after_an_answer_keeps_every_bunsetsu_that_still_fits() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let longer = answered(&d).continued(&converter, "きょうはあめがふ");
    let back = longer.continued(&converter, "きょうはあめが");
    assert_eq!(bunsetsu(&back), ["今日は", "雨が"]);
    let shorter = answered(&d).continued(&converter, "きょうはあ");
    assert_eq!(bunsetsu(&shorter), ["今日は", "あ"]);
}

#[test]
fn when_nothing_can_be_kept_the_conversion_is_the_dictionarys() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let next = answered(&d).continued(&converter, "あめが");
    assert_eq!(next.basis(), Basis::Dictionary);
    assert_eq!(next.segments(), converter.convert("あめが"));
    let single = {
        let shown = Shown::dictionary(&converter, "きょう");
        shown.answered(&converter, "きょう", "今日").unwrap()
    };
    let next = single.continued(&converter, "きょうは");
    assert_eq!(
        bunsetsu(&next),
        ["今日", "は"],
        "きょう ends a word in きょうは too"
    );
}

#[test]
fn a_later_answer_replaces_what_was_carried() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let carried = answered(&d).continued(&converter, "きょうはあめがふる");
    assert_eq!(bunsetsu(&carried), ["今日は", "雨が", "古"]);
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
    let first = answered(&d).continued(&converter, "きょうはあめがふ");
    assert_eq!(bunsetsu(&first), ["今日は", "雨が", "不"]);
    let next = first.continued(&converter, "きょうはあめがふる");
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
    let longer = answered(&d).continued(&converter, "きょうはあめがふる");
    assert_eq!(bunsetsu(&longer), ["今日は", "雨が", "古"]);
    let back = longer.continued(&converter, "きょうはあめがふ");
    assert_eq!(bunsetsu(&back), ["今日は", "雨が", "不"]);
    let back = longer.continued(&converter, "きょう");
    assert_eq!(
        bunsetsu(&back),
        ["京"],
        "今日は no longer fits, so nothing is kept"
    );
}

// わ is answered 輪, and たし then makes わたし one word for the dictionary.
const WATASHI: [Word; 4] = [
    ("わ", "輪", NOUN, NOUN, 100),
    ("わたし", "私", NOUN, NOUN, 100),
    ("た", "田", NOUN, NOUN, 100),
    ("し", "市", NOUN, NOUN, 100),
];

#[test]
fn an_answer_is_not_kept_where_the_dictionary_reads_one_word_across_it() {
    let d = dict_with_kinds(&WATASHI, 3, &[], NOUN, &[]);
    let converter = Converter::new(&d);
    let wa = Shown::dictionary(&converter, "わ")
        .answered(&converter, "わ", "輪")
        .expect("spelled");
    let next = wa
        .continued(&converter, "わた")
        .continued(&converter, "わたし");
    assert_eq!(next.text(), "私", "not 輪 + たし");
    assert_eq!(next.basis(), Basis::Dictionary);
}

#[test]
fn a_late_answer_for_a_prefix_is_read_back_and_continued_to_the_reading() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let typed = Shown::dictionary(&converter, "きょうはあめがふ");
    let next = typed
        .refined(
            &converter,
            "きょうはあめがふ",
            "きょうはあめが",
            "今日は雨が",
        )
        .expect("applied");
    assert_eq!(next.basis(), Basis::Carried);
    assert_eq!(bunsetsu(&next), ["今日は", "雨が", "不"]);
}

#[test]
fn an_answer_for_the_whole_reading_is_the_answer() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let typed = Shown::dictionary(&converter, "きょうはあめが");
    let next = typed
        .refined(&converter, "きょうはあめが", "きょうはあめが", "今日は雨が")
        .expect("applied");
    assert_eq!(next.basis(), Basis::Answer);
}

#[test]
fn an_older_answer_does_not_replace_what_a_longer_answer_settled() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let settled = answered(&d).continued(&converter, "きょうはあめがふ");
    let shorter = settled.refined(&converter, "きょうはあめがふ", "きょうは", "京は");
    assert!(shorter.is_none(), "きょうは is shorter than きょうはあめが");
    let equal = settled.refined(&converter, "きょうはあめがふ", "きょうはあめが", "京は飴が");
    assert!(
        equal.is_none(),
        "an answer as long as the settled one is not newer"
    );
    assert_eq!(bunsetsu(&settled), ["今日は", "雨が", "不"]);
}

#[test]
fn an_answer_for_text_that_is_not_a_prefix_changes_nothing() {
    let d = dictionary();
    let converter = Converter::new(&d);
    let typed = Shown::dictionary(&converter, "きょうはあめがふ");
    assert!(
        typed
            .refined(&converter, "きょうはあめがふ", "きょうはあめ", "今日は雨")
            .is_some()
    );
    assert!(
        typed
            .refined(&converter, "きょうはあめ", "きょうはあめが", "今日は雨が")
            .is_none()
    );
    assert!(
        typed
            .refined(&converter, "きょうはあめがふ", "あめが", "雨が")
            .is_none()
    );
}
