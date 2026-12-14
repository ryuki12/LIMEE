//! What a learned choice does to the rest of a sentence, against the real dictionary.
//!
//! A learned reading says how the user wants that text written. It must not make the
//! conversion cut other sentences where the reading happens to occur.

mod common;

use std::sync::Arc;

use common::{Memory, open, segments, selecting, shown, type_str};
use lime_core::romaji::RomajiConverter;
use lime_core::{Converter, Key, Learning, Session};

fn kana_of(romaji: &str) -> String {
    let mut converter = RomajiConverter::new();
    romaji.chars().for_each(|c| {
        converter.push(c);
    });
    converter.finish();
    converter.kana().to_string()
}

fn convert(learning: Option<&Memory>, romaji: &str) -> String {
    let dict = open();
    let kana = kana_of(romaji);
    let segments = match learning {
        Some(learning) => Converter::with_learning(&dict, learning).convert(&kana),
        None => Converter::new(&dict).convert(&kana),
    };
    segments.iter().map(|s| s.surface.as_str()).collect()
}

fn learned(reading: &str, surface: &str) -> Memory {
    let memory = Memory::default();
    memory.record(reading, surface);
    memory
}

fn assert_unchanged(reading: &str, surface: &str, inputs: &[&str]) {
    let learning = learned(reading, surface);
    for input in inputs {
        assert_eq!(
            convert(Some(&learning), input),
            convert(None, input),
            "{input} after learning {reading} -> {surface}"
        );
    }
}

#[test]
fn learning_a_noun_does_not_cut_an_adjective() {
    assert_unchanged("かい", "会", &["akaikutu", "takaiyama", "mikaisatu"]);
}

#[test]
fn learning_a_noun_does_not_cut_a_particle_and_a_noun() {
    assert_unchanged("はな", "鼻", &["watashihanamaewo", "korehanandesu"]);
}

#[test]
fn learning_a_noun_does_not_cut_a_verb() {
    assert_unchanged("いま", "居間", &["tabeteimasu", "imanotokoro"]);
    assert_unchanged("かえる", "蛙", &["furikaeru", "kangaeru"]);
}

#[test]
fn learning_a_noun_does_not_cut_a_longer_word() {
    assert_unchanged("こうし", "講師", &["koushinsuru", "koushinnnimiru"]);
}

#[test]
fn a_learned_reading_applies_where_the_sentence_reads_it_as_the_user_did() {
    let nose = learned("はな", "鼻");
    assert_eq!(convert(Some(&nose), "hanagaitai"), "鼻が痛い");
    let meeting = learned("かい", "会");
    assert_eq!(convert(Some(&meeting), "kaihahazimaru"), "会は始まる");
    let living = learned("いま", "居間");
    assert_eq!(convert(Some(&living), "imaniiru"), "居間にいる");
}

#[test]
fn a_longer_learned_reading_wins_over_one_it_contains() {
    let learning = learned("きしゃ", "貴社");
    assert_eq!(convert(Some(&learning), "kishanokisha"), "貴社の貴社");
    learning.record("きしゃの", "汽車の");
    assert_eq!(convert(Some(&learning), "kishanokisha"), "汽車の貴社");
}

#[test]
fn the_whole_input_always_gets_its_learned_surface() {
    for (reading, surface, romaji) in [
        ("かい", "会", "kai"),
        ("は", "派", "ha"),
        ("いま", "居間", "ima"),
        ("こうし", "講師", "koushi"),
    ] {
        let learning = learned(reading, surface);
        assert_eq!(convert(Some(&learning), romaji), surface);
    }
}

#[test]
fn a_name_the_dictionary_lacks_is_applied_in_a_sentence() {
    let learning = learned("てらじ", "寺地");
    assert_eq!(
        convert(Some(&learning), "watasihaterajidesu"),
        "私は寺地です"
    );
    assert_eq!(
        convert(Some(&learning), "terajisangakimasita"),
        "寺地さんが来ました"
    );
}

#[test]
fn a_learned_katakana_surface_is_applied_where_the_reading_stands_alone() {
    let learning = learned("きしゃ", "キシャ");
    assert_eq!(convert(Some(&learning), "kishanokisha"), "キシャのキシャ");
}

#[test]
fn forgetting_a_learned_word_in_a_sentence_brings_back_the_dictionary_text() {
    let learning = Arc::new(Memory::default());
    learning.record("はな", "鼻");
    let plain = convert(None, "hanagaitai");
    let mut s = Session::new(open(), learning.clone());
    type_str(&mut s, "hanagaitai");
    assert_eq!(shown(&s), "鼻が痛い");
    s.handle(Key::Space);
    assert!(
        s.view()
            .candidates
            .expect("candidates")
            .items
            .contains(&"鼻が".to_string())
    );
    assert!(s.handle(Key::CtrlDelete).consumed);
    assert_eq!(learning.lookup("はな"), None);
    s.handle(Key::Enter);
    let mut next = Session::new(open(), learning);
    type_str(&mut next, "hanagaitai");
    assert_eq!(shown(&next), plain);
}

#[test]
fn stretching_a_bunsetsu_shows_what_the_live_display_shows() {
    let learning = Arc::new(Memory::default());
    learning.record("きしゃ", "貴社");
    let mut s = selecting(learning, "kishanokisha");
    let live = segments(&s).concat();
    s.handle(Key::ShiftRight);
    s.handle(Key::ShiftLeft);
    assert_eq!(segments(&s).concat(), live);
}
