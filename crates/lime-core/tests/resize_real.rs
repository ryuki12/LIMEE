//! Shift + ← / → on a bunsetsu against the real dictionary built by `cargo xtask dict`.

mod common;

use std::sync::Arc;

use common::{Memory, segments, selecting};
use lime_core::{Key, Session};

const SMALL_KANA: &str = "ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮー";

fn session(romaji: &str) -> Session {
    selecting(Arc::new(Memory::default()), romaji)
}

/// The bunsetsu shown after each of `presses` presses of `key`.
fn focused_after(s: &mut Session, key: Key, presses: usize) -> Vec<Vec<String>> {
    (0..presses)
        .map(|_| {
            s.handle(key);
            segments(s)
        })
        .collect()
}

fn starts_with_small_kana(text: &str) -> bool {
    text.chars().next().is_some_and(|c| SMALL_KANA.contains(c))
}

#[test]
fn shrinking_never_cuts_inside_a_contracted_sound() {
    let mut s = session("kyouhaamedesu");
    assert_eq!(segments(&s), ["今日は", "雨です"]);
    let shrunk = focused_after(&mut s, Key::ShiftLeft, 4);
    assert_eq!(shrunk[0][..2], ["今日", "は"]);
    assert_eq!(shrunk[1][0], "きょ");
    assert_eq!(shrunk[2], shrunk[1], "no cut is left before き|ょ");
    assert_eq!(shrunk[3], shrunk[1]);
}

#[test]
fn no_bunsetsu_starts_with_a_small_kana_after_a_resize() {
    for key in [Key::ShiftLeft, Key::ShiftRight] {
        let mut s = session("gakkouniikimashita");
        for shown in focused_after(&mut s, key, 8) {
            assert!(
                !shown.iter().any(|text| starts_with_small_kana(text)),
                "{shown:?}"
            );
        }
    }
}

#[test]
fn extending_skips_to_the_next_cut_and_takes_the_small_kana_along() {
    let mut s = session("kyouhaamedesu");
    focused_after(&mut s, Key::ShiftLeft, 2);
    let extended = focused_after(&mut s, Key::ShiftRight, 2);
    assert_eq!(extended[0][..2], ["今日", "は"]);
    assert_eq!(extended[1], ["今日は", "雨です"]);
}

#[test]
fn shrinking_and_extending_as_many_times_gives_the_bunsetsu_back() {
    let mut s = session("kyouhaamedesu");
    let start = segments(&s);
    focused_after(&mut s, Key::ShiftLeft, 2);
    focused_after(&mut s, Key::ShiftRight, 2);
    assert_eq!(segments(&s), start);
}
