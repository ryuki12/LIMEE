use super::*;

const IDEOGRAPHIC_QUESTION: &str = "？";

fn composing(keys: &str) -> Session {
    let mut s = session();
    type_str(&mut s, keys);
    s
}

fn typed_then(keys: &str, key: Key) -> (Session, Reaction) {
    let mut s = composing(keys);
    let reaction = s.handle(key);
    (s, reaction)
}

#[test]
fn a_symbol_typed_while_idle_starts_a_composition_in_full_width() {
    for (typed, shown) in [
        ('?', "？"),
        ('!', "！"),
        ('/', "・"),
        ('[', "「"),
        (']', "」"),
        ('~', "～"),
        ('\\', "￥"),
        ('\'', "’"),
        ('"', "”"),
        ('`', "‘"),
        ('(', "（"),
        ('&', "＆"),
        ('@', "＠"),
        ('_', "＿"),
        ('|', "｜"),
        ('+', "＋"),
    ] {
        let mut s = session();
        let reaction = s.handle(Key::Char(typed));
        assert!(reaction.consumed, "{typed:?}");
        assert_eq!(preedit_text(&s), shown, "{typed:?}");
    }
}

#[test]
fn a_symbol_keeps_live_conversion_going() {
    let mut s = composing("kyou");
    assert!(s.handle(Key::Char('?')).consumed);
    assert_eq!(preedit_text(&s), format!("今日{IDEOGRAPHIC_QUESTION}"));
    type_str(&mut s, "ha");
    assert_eq!(preedit_text(&s), "今日？は");
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("今日？は"));
}

#[test]
fn a_symbol_settles_the_pending_romaji_first() {
    let mut s = composing("kyoun");
    s.handle(Key::Char('!'));
    assert_eq!(preedit_text(&s), "今日ん！");
}

#[test]
fn backspace_takes_a_symbol_off_like_a_kana() {
    let mut s = composing("kyou?");
    s.handle(Key::Backspace);
    assert_eq!(preedit_text(&s), "今日");
}

#[test]
fn an_apostrophe_after_n_separates_the_hatsuon() {
    let mut s = composing("kan'i");
    s.handle(Key::Function(FunctionKey::Hiragana));
    assert_eq!(preedit_text(&s), "かんい");
}

#[test]
fn any_other_apostrophe_is_a_right_single_quote() {
    let mut s = composing("ka'");
    s.handle(Key::Function(FunctionKey::Hiragana));
    assert_eq!(preedit_text(&s), "か’");
    let mut s = composing("kyon'");
    s.handle(Key::Char('\''));
    s.handle(Key::Function(FunctionKey::Hiragana));
    assert_eq!(preedit_text(&s), "きょん’");
}

#[test]
fn hyphen_comma_and_period_stay_romaji_symbols() {
    let mut s = composing("a-,.");
    s.handle(Key::Function(FunctionKey::Hiragana));
    assert_eq!(preedit_text(&s), "あー、。");
}

#[test]
fn symbols_inside_an_alphabet_run_are_typed_as_they_are() {
    for (keys, shown) in [
        ("Is?", "Is?"),
        ("C++", "C++"),
        ("User@example.com", "User@example.com"),
        ("Foo/Bar[1]~'x\"", "Foo/Bar[1]~'x\""),
    ] {
        let mut s = session();
        for c in keys.chars() {
            assert!(s.handle(Key::Char(c)).consumed, "{keys} {c:?}");
        }
        assert_eq!(preedit_text(&s), shown);
        assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some(shown));
    }
}

#[test]
fn f10_and_f9_show_the_symbols_as_typed() {
    let mut s = composing("kore?");
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    assert_eq!(preedit_text(&s), "kore?");
    s.handle(Key::Function(FunctionKey::FullAlphanumeric));
    assert_eq!(preedit_text(&s), "ｋｏｒｅ？");
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("ｋｏｒｅ？"));
}

#[test]
fn the_candidate_list_offers_the_symbol_as_typed() {
    let s = selecting("?");
    assert_eq!(candidates(&s), ["？", "?"]);
}

#[test]
fn a_symbol_in_the_candidate_list_commits_the_selection_and_starts_anew() {
    let mut s = selecting("kisha");
    let reaction = s.handle(Key::Char('?'));
    assert!(reaction.consumed);
    assert_eq!(reaction.commit.as_deref(), Some("記者"));
    assert_eq!(preedit_text(&s), "？");
    assert!(s.view().candidates.is_none());
}

#[test]
fn alphanumeric_mode_takes_no_symbol() {
    let mut s = session();
    s.handle(Key::Muhenkan);
    assert!(!s.handle(Key::Char('?')).consumed);
    assert!(s.view().preedit.is_empty());
}

#[test]
fn digits_are_still_half_width_and_left_alone_while_idle() {
    let (s, _) = typed_then("kyou", Key::Char('3'));
    assert_eq!(preedit_text(&s), "今日3");
    assert!(!session().handle(Key::Char('3')).consumed);
}

#[test]
fn the_keypad_types_half_width_characters_while_composing() {
    let mut s = composing("kyou");
    for c in ['.', '/', '+', '-', '*', '7'] {
        assert!(s.handle(Key::Numpad(c)).consumed, "{c:?}");
    }
    assert_eq!(preedit_text(&s), "今日./+-*7");
    type_str(&mut s, "ha");
    assert_eq!(preedit_text(&s), "今日./+-*7は");
}

#[test]
fn keypad_characters_count_as_typed_keystrokes() {
    let mut s = composing("ka");
    s.handle(Key::Numpad('.'));
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    assert_eq!(preedit_text(&s), "ka.");
}

#[test]
fn the_keypad_is_left_to_the_application_while_idle() {
    for c in ['0', '5', '9', '+', '-', '*', '/', '.'] {
        let mut s = session();
        let reaction = s.handle(Key::Numpad(c));
        assert!(!reaction.consumed, "{c:?}");
        assert_eq!(reaction.commit, None);
    }
}

#[test]
fn keypad_digits_pick_candidates_like_the_number_row() {
    let mut s = selecting("kisha");
    s.handle(Key::Numpad('3'));
    assert_eq!((selected(&s), preedit_text(&s).as_str()), (2, "汽車"));
}

#[test]
fn other_keypad_keys_commit_the_selection_and_pass() {
    for c in ['0', '+', '.'] {
        let mut s = selecting("kisha");
        let reaction = s.handle(Key::Numpad(c));
        assert!(!reaction.consumed, "{c:?}");
        assert_eq!(reaction.commit.as_deref(), Some("記者"));
        assert!(s.view().preedit.is_empty());
    }
}

#[test]
fn no_op_keys_do_nothing_while_composing_and_pass_while_idle() {
    let reaction = session().handle(Key::NoOp);
    assert!(!reaction.consumed);
    assert_eq!(reaction.commit, None);

    let mut s = composing("kyou");
    let before = s.view();
    let reaction = s.handle(Key::NoOp);
    assert!(reaction.consumed);
    assert_eq!(reaction.commit, None);
    assert_eq!(s.view(), before);

    let mut s = selecting("kisha");
    let before = s.view();
    let reaction = s.handle(Key::NoOp);
    assert!(reaction.consumed);
    assert_eq!(reaction.commit, None);
    assert_eq!(s.view(), before);
}
