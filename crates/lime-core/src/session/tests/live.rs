use super::*;

#[test]
fn every_key_reconverts_the_whole_input() {
    let mut s = session();
    type_str(&mut s, "kyou");
    assert_eq!(preedit_text(&s), "今日");
    type_str(&mut s, "ha");
    assert_eq!(preedit_text(&s), "今日は");
}

#[test]
fn converted_text_is_live_and_trailing_romaji_is_pending() {
    let mut s = session();
    type_str(&mut s, "kyouk");
    assert_eq!(
        texts(&s.view()),
        [("今日", SegmentStyle::Live), ("k", SegmentStyle::Pending)]
    );
}

#[test]
fn digits_are_appended_as_half_width() {
    let mut s = session();
    type_str(&mut s, "kyou2");
    assert_eq!(preedit_text(&s), "今日2");
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("今日2"));
}

#[test]
fn backspace_removes_a_pending_letter_and_then_a_kana() {
    let mut s = session();
    type_str(&mut s, "kyouk");
    s.handle(Key::Backspace);
    assert_eq!(preedit_text(&s), "今日");
    s.handle(Key::Backspace);
    assert_eq!(preedit_text(&s), "木ょ");
}

#[test]
fn deleting_the_last_character_ends_the_composition() {
    let mut s = session();
    type_str(&mut s, "ki");
    assert!(s.handle(Key::Backspace).consumed);
    assert!(s.view().preedit.is_empty());
    assert!(!s.handle(Key::Backspace).consumed);
}

#[test]
fn enter_commits_the_converted_text_and_settles_a_trailing_n() {
    let mut s = session();
    type_str(&mut s, "kyoun");
    let reaction = s.handle(Key::Enter);
    assert!(reaction.consumed);
    assert_eq!(reaction.commit.as_deref(), Some("今日ん"));
    assert!(s.view().preedit.is_empty());
}

#[test]
fn escape_discards_the_input() {
    let mut s = session();
    type_str(&mut s, "kisha");
    let reaction = s.handle(Key::Escape);
    assert!(reaction.consumed);
    assert_eq!(reaction.commit, None);
    assert!(s.view().preedit.is_empty());
}

#[test]
fn ctrl_delete_is_left_to_the_application() {
    let mut s = session();
    type_str(&mut s, "kisha");
    assert!(!s.handle(Key::CtrlDelete).consumed);
    assert_eq!(preedit_text(&s), "記者");
}

#[test]
fn a_character_that_cannot_be_composed_commits_and_passes_through() {
    let mut s = session();
    type_str(&mut s, "kyou");
    let reaction = s.handle(Key::Char('!'));
    assert!(!reaction.consumed);
    assert_eq!(reaction.commit.as_deref(), Some("今日"));
    assert!(s.view().preedit.is_empty());
}

#[test]
fn toggle_mode_commits_the_composition_and_switches() {
    let mut s = session();
    type_str(&mut s, "kisha");
    let reaction = s.handle(Key::ToggleMode);
    assert_eq!(reaction.commit.as_deref(), Some("記者"));
    assert_eq!(s.view().mode, InputMode::Alphanumeric);
    assert!(s.view().preedit.is_empty());
}

fn forced(romaji: &str, key: Key) -> (String, Option<String>) {
    let mut s = session();
    type_str(&mut s, romaji);
    s.handle(key);
    let shown = preedit_text(&s);
    (shown, s.handle(Key::Enter).commit)
}

fn function(key: FunctionKey) -> Key {
    Key::Function(key)
}

#[test]
fn f6_shows_hiragana() {
    let (shown, committed) = forced("kisha", function(FunctionKey::Hiragana));
    assert_eq!(shown, "きしゃ");
    assert_eq!(committed.as_deref(), Some("きしゃ"));
}

#[test]
fn f7_shows_full_width_katakana() {
    let (shown, committed) = forced("kisha", function(FunctionKey::FullKatakana));
    assert_eq!(shown, "キシャ");
    assert_eq!(committed.as_deref(), Some("キシャ"));
}

#[test]
fn f8_shows_half_width_katakana() {
    assert_eq!(
        forced("gakkou", function(FunctionKey::HalfKatakana)).0,
        "ｶﾞｯｺｳ"
    );
}

#[test]
fn f9_shows_the_typed_letters_in_full_width() {
    assert_eq!(
        forced("kisha", function(FunctionKey::FullAlphanumeric)).0,
        "ｋｉｓｈａ"
    );
}

#[test]
fn f10_shows_the_typed_letters_as_typed() {
    let (shown, committed) = forced("kisha", function(FunctionKey::HalfAlphanumeric));
    assert_eq!(shown, "kisha");
    assert_eq!(committed.as_deref(), Some("kisha"));
}

#[test]
fn f10_keeps_the_keystrokes_after_backspace_and_digits() {
    let mut s = session();
    type_str(&mut s, "shi");
    s.handle(Key::Backspace);
    type_str(&mut s, "ka1");
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    assert_eq!(preedit_text(&s), "ka1");
}

#[test]
fn a_forced_script_settles_a_trailing_n() {
    assert_eq!(forced("kan", function(FunctionKey::FullKatakana)).0, "カン");
}

#[test]
fn muhenkan_toggles_between_katakana_and_hiragana() {
    let mut s = session();
    type_str(&mut s, "kisha");
    assert!(s.handle(Key::Muhenkan).consumed);
    assert_eq!(preedit_text(&s), "キシャ");
    s.handle(Key::Muhenkan);
    assert_eq!(preedit_text(&s), "きしゃ");
    s.handle(Key::Muhenkan);
    assert_eq!(preedit_text(&s), "キシャ");
}

#[test]
fn typing_after_a_forced_script_returns_to_live_conversion() {
    let mut s = session();
    type_str(&mut s, "kisha");
    s.handle(Key::Function(FunctionKey::FullKatakana));
    type_str(&mut s, "no");
    assert_eq!(preedit_text(&s), "記者の");
}

#[test]
fn space_after_a_forced_script_opens_candidates_for_the_conversion() {
    let mut s = session();
    type_str(&mut s, "kisha");
    s.handle(Key::Muhenkan);
    s.handle(Key::Space);
    assert_eq!(preedit_text(&s), "記者");
    assert!(s.view().candidates.is_some());
}

#[test]
fn a_letter_that_starts_no_kana_stays_in_the_preedit() {
    let mut s = session();
    type_str(&mut s, "kta");
    assert_eq!(preedit_text(&s), "kた");
}

#[test]
fn nn_shows_hatsuon_immediately_and_nna_continues_with_a_vowel() {
    let mut s = session();
    type_str(&mut s, "nn");
    assert_eq!(texts(&s.view()), [("ん", SegmentStyle::Live)]);
    type_str(&mut s, "a");
    assert_eq!(preedit_text(&s), "んあ");
}

#[test]
fn backspace_removes_one_kana_of_a_contracted_sound() {
    let mut s = session();
    type_str(&mut s, "tye");
    assert_eq!(preedit_text(&s), "ちぇ");
    s.handle(Key::Backspace);
    assert_eq!(preedit_text(&s), "ち");
    s.handle(Key::Backspace);
    assert!(s.view().preedit.is_empty());
}

#[test]
fn typing_after_a_partial_backspace_continues_normally() {
    let mut s = session();
    type_str(&mut s, "tye");
    s.handle(Key::Backspace);
    type_str(&mut s, "ya");
    assert_eq!(preedit_text(&s), "ちや");
}

#[test]
fn f10_after_a_partial_backspace_shows_the_base_spelling_of_what_is_left() {
    let mut s = session();
    type_str(&mut s, "kya");
    s.handle(Key::Backspace);
    assert_eq!(preedit_text(&s), "木");
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    assert_eq!(preedit_text(&s), "ki");
}

#[test]
fn candidate_letters_after_a_partial_backspace_match_the_kana_left() {
    let mut s = session();
    type_str(&mut s, "kya");
    s.handle(Key::Backspace);
    s.handle(Key::Space);
    let list = s.view().candidates.expect("candidates").items;
    assert!(list.iter().any(|c| c == "ki"), "{list:?}");
    assert!(!list.iter().any(|c| c.contains("kya")), "{list:?}");
}

#[test]
fn learned_letters_after_a_partial_backspace_use_the_kana_left() {
    let learning = Arc::new(MemoryLearning::default());
    let mut s = session_with(learning.clone());
    type_str(&mut s, "tye");
    s.handle(Key::Backspace);
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("ti"));
    assert_eq!(
        learning
            .lookup(&crate::learning::raw_input_key("ti"))
            .as_deref(),
        Some("ti")
    );
    assert_eq!(
        learning.lookup(&crate::learning::raw_input_key("tye")),
        None
    );
}
