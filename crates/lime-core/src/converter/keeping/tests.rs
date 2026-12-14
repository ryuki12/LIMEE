use super::*;
use crate::Dictionary;
use crate::dict::PosKind;
use crate::testing::{Link, Word, dict, dict_with_kinds};

const NOUN: u16 = 1;
const PARTICLE: u16 = 2;
const VERB: u16 = 3;

fn shown(parts: &[(&str, &str)]) -> Vec<Segment> {
    parts
        .iter()
        .map(|(reading, surface)| {
            Segment::literal((*reading).to_owned(), (*surface).to_owned(), NOUN)
        })
        .collect()
}

fn fitting(parts: &[(&str, &str)], kana: &str) -> usize {
    Converter::fitting(&shown(parts), kana)
}

const SHOWN: [(&str, &str); 3] = [("きょうは", "今日は"), ("あめが", "雨が"), ("ふる", "降る")];

#[test]
fn every_bunsetsu_counts_when_text_is_added() {
    assert_eq!(fitting(&SHOWN, "きょうはあめがふるよ"), 3);
    assert_eq!(fitting(&SHOWN, "きょうはあめがふる"), 3);
}

#[test]
fn the_bunsetsu_that_no_longer_fit_do_not_count_when_text_is_removed() {
    assert_eq!(fitting(&SHOWN, "きょうはあめがふ"), 2);
    assert_eq!(fitting(&SHOWN, "きょうはあめが"), 2);
    assert_eq!(fitting(&SHOWN, "きょうはあめ"), 1);
}

#[test]
fn nothing_fits_text_that_does_not_begin_the_same() {
    assert_eq!(fitting(&SHOWN, "あしたはあめがふる"), 0);
    assert_eq!(fitting(&[], "あ"), 0);
}

fn dictionary() -> Dictionary {
    let words: [Word; 6] = [
        ("きょう", "今日", NOUN, NOUN, 100),
        ("は", "は", PARTICLE, PARTICLE, 100),
        ("かう", "買う", VERB, VERB, 100),
        ("かう", "飼う", VERB, VERB, 200),
        ("か", "蚊", NOUN, NOUN, 100),
        ("う", "う", PARTICLE, PARTICLE, 100),
    ];
    dict_with_kinds(&words, 4, &[], NOUN, &[(PARTICLE, PosKind::Attached)])
}

#[test]
fn the_kept_words_stay_as_they_were_and_the_rest_is_converted_after_them() {
    let d = dictionary();
    let before = shown(&[("きょうは", "京は")]);
    let converted = Converter::new(&d).convert_after(&before, "きょうはかう");
    let surfaces: Vec<_> = converted.iter().map(|s| s.surface.as_str()).collect();
    assert_eq!(surfaces, ["京は", "買う"]);
}

#[test]
fn nothing_kept_is_the_plain_conversion() {
    let d = dictionary();
    let plain = Converter::new(&d).convert("きょうはかう");
    assert_eq!(Converter::new(&d).convert_after(&[], "きょうはかう"), plain);
}

#[test]
fn the_rest_is_converted_with_the_connection_to_the_last_kept_word() {
    // After a word ending in id 2 only 飼う (200) connects cheaply; 買う (100) costs 1000 more.
    let words: [Word; 2] = [
        ("かう", "買う", VERB, VERB, 100),
        ("かう", "飼う", NOUN, NOUN, 200),
    ];
    let links: [Link; 1] = [(PARTICLE, VERB, 1000)];
    let d = dict(&words, 4, &links, NOUN);
    let mut after_particle = shown(&[("は", "は")]);
    after_particle[0].words[0].right_id = PARTICLE;
    let converted = Converter::new(&d).convert_after(&after_particle, "はかう");
    assert_eq!(converted[1].surface, "飼う");
    let alone = Converter::new(&d).convert("かう");
    assert_eq!(alone[0].surface, "買う");
}

#[test]
fn kept_bunsetsu_that_do_not_begin_the_text_are_not_kept() {
    let d = dictionary();
    let before = shown(&[("あした", "明日")]);
    let converted = Converter::new(&d).convert_after(&before, "きょうは");
    assert_eq!(converted, Converter::new(&d).convert("きょうは"));
}
