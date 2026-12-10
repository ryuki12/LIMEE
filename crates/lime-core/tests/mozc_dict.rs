//! Conversion quality against the real dictionary built by `cargo xtask dict`.

use std::path::PathBuf;

use lime_core::{Converter, Dictionary};

fn dict_path() -> PathBuf {
    std::env::var_os("LIME_DICT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/build/lime.dict"),
        PathBuf::from,
    )
}

fn open() -> Dictionary {
    let path = dict_path();
    Dictionary::open(&path).unwrap_or_else(|e| {
        panic!(
            "cannot open {} ({e}); run `cargo xtask dict` first or set LIME_DICT",
            path.display()
        )
    })
}

fn convert(dict: &Dictionary, kana: &str) -> String {
    let segments = Converter::new(dict).convert(kana);
    segments.iter().map(|s| s.surface.as_str()).collect()
}

fn assert_converts(kana: &str, expected: &str) {
    assert_eq!(convert(&open(), kana), expected, "{kana}");
}

#[test]
fn kyou_wa_ii_tenki() {
    assert_converts("きょうはいいてんきですね", "今日はいい天気ですね");
}

#[test]
fn watashi_wa_gakusei() {
    assert_converts("わたしはがくせいです", "私は学生です");
}

#[test]
fn nihongo_wo_nyuuryoku() {
    assert_converts("にほんごをにゅうりょくする", "日本語を入力する");
}

#[test]
fn live_henkan_wa_benri() {
    assert_converts("らいぶへんかんはべんりです", "ライブ変換は便利です");
}

// Plain Viterbi over Mozc costs picks フル (noun, 3080; が->フル 1295) over 降る
// (verb, 3411; が->降る 1759). Mozc itself fixes this with processing outside the dictionary.
#[test]
#[ignore = "plain Mozc costs give 明日は雨がフルかもしれない"]
fn ashita_wa_ame() {
    assert_converts(
        "あしたはあめがふるかもしれない",
        "明日は雨が降るかもしれない",
    );
}

#[test]
fn unknown_characters_survive_next_to_known_words() {
    assert_eq!(convert(&open(), "ぬぬぬ"), "ぬぬぬ");
}

#[test]
fn empty_input_converts_to_nothing() {
    assert_eq!(convert(&open(), ""), "");
}
