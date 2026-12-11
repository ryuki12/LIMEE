use super::*;

#[test]
fn space_opens_the_candidates_of_the_first_segment() {
    let s = selecting("kishanoha");
    assert_eq!(
        texts(&s.view()),
        [
            ("記者", SegmentStyle::Focused),
            ("の", SegmentStyle::Converted),
            ("は", SegmentStyle::Converted),
        ]
    );
    assert_eq!(
        candidates(&s),
        [
            "記者",
            "貴社",
            "汽車",
            "kisha",
            "Kisha",
            "ｋｉｓｈａ",
            "きしゃ",
            "キシャ"
        ]
    );
    assert_eq!(selected(&s), 0);
}

#[test]
fn henkan_opens_the_candidates_too() {
    let mut s = session();
    type_str(&mut s, "kisha");
    assert!(s.handle(Key::Henkan).consumed);
    assert!(s.view().candidates.is_some());
}

#[test]
fn opening_the_list_with_a_trailing_n_settles_it() {
    let mut s = session();
    type_str(&mut s, "kyoun");
    s.handle(Key::Space);
    assert_eq!(preedit_text(&s), "今日ん");
}

#[test]
fn space_down_and_henkan_choose_the_next_candidate_and_wrap() {
    let mut s = selecting("kisha");
    s.handle(Key::Space);
    assert_eq!((selected(&s), preedit_text(&s).as_str()), (1, "貴社"));
    s.handle(Key::Down);
    assert_eq!(preedit_text(&s), "汽車");
    s.handle(Key::Henkan);
    assert_eq!(preedit_text(&s), "kisha");
    s.handle(Key::Space);
    assert_eq!(preedit_text(&s), "Kisha");
    for _ in 0..3 {
        s.handle(Key::Space);
    }
    assert_eq!(preedit_text(&s), "キシャ");
    s.handle(Key::Space);
    assert_eq!((selected(&s), preedit_text(&s).as_str()), (0, "記者"));
}

#[test]
fn shift_space_and_up_choose_the_previous_candidate_and_wrap() {
    let mut s = selecting("kisha");
    s.handle(Key::ShiftSpace);
    assert_eq!(preedit_text(&s), "キシャ");
    s.handle(Key::Up);
    assert_eq!(preedit_text(&s), "きしゃ");
}

#[test]
fn a_digit_picks_that_candidate() {
    let mut s = selecting("kisha");
    s.handle(Key::Char('3'));
    assert_eq!((selected(&s), preedit_text(&s).as_str()), (2, "汽車"));
    s.handle(Key::Char('9'));
    assert_eq!(selected(&s), 2, "no ninth candidate: nothing changes");
}

#[test]
fn right_then_space_chooses_in_the_second_segment() {
    let mut s = selecting("kyouha");
    s.handle(Key::Right);
    assert_eq!(
        texts(&s.view()),
        [
            ("今日", SegmentStyle::Converted),
            ("は", SegmentStyle::Focused)
        ]
    );
    assert_eq!(candidates(&s), ["は", "歯", "葉", "ha", "Ha", "ｈａ", "ハ"]);
    s.handle(Key::Space);
    assert_eq!(preedit_text(&s), "今日歯");
}

#[test]
fn left_returns_to_the_previous_segment_and_the_ends_hold() {
    let mut s = selecting("kyouha");
    s.handle(Key::Left);
    assert_eq!(texts(&s.view())[0].1, SegmentStyle::Focused);
    s.handle(Key::Right);
    s.handle(Key::Right);
    assert_eq!(texts(&s.view())[1].1, SegmentStyle::Focused);
}

#[test]
fn enter_commits_everything_with_the_choices() {
    let mut s = selecting("kishanoha");
    s.handle(Key::Space);
    s.handle(Key::Right);
    s.handle(Key::Right);
    s.handle(Key::Space);
    let reaction = s.handle(Key::Enter);
    assert!(reaction.consumed);
    assert_eq!(reaction.commit.as_deref(), Some("貴社の歯"));
    assert!(s.view().preedit.is_empty());
    assert!(s.view().candidates.is_none());
}

#[test]
fn escape_closes_the_list_and_returns_to_live_conversion() {
    let mut s = selecting("kishanoh");
    s.handle(Key::Space);
    let reaction = s.handle(Key::Escape);
    assert!(reaction.consumed);
    assert_eq!(reaction.commit, None);
    assert!(s.view().candidates.is_none());
    assert_eq!(
        texts(&s.view()),
        [
            ("記者", SegmentStyle::Live),
            ("の", SegmentStyle::Live),
            ("h", SegmentStyle::Pending)
        ]
    );
}

#[test]
fn live_typing_continues_after_escape() {
    let mut s = selecting("kisha");
    s.handle(Key::Escape);
    type_str(&mut s, "no");
    assert_eq!(preedit_text(&s), "記者の");
}

#[test]
fn a_letter_commits_the_choice_and_starts_a_new_input() {
    let mut s = selecting("kisha");
    s.handle(Key::Space);
    let reaction = s.handle(Key::Char('k'));
    assert!(reaction.consumed);
    assert_eq!(reaction.commit.as_deref(), Some("貴社"));
    assert_eq!(texts(&s.view()), [("k", SegmentStyle::Pending)]);
    assert!(s.view().candidates.is_none());
}

#[test]
fn a_character_that_cannot_start_an_input_commits_and_passes_through() {
    let mut s = selecting("kisha");
    let reaction = s.handle(Key::Char('0'));
    assert!(!reaction.consumed);
    assert_eq!(reaction.commit.as_deref(), Some("記者"));
    assert!(s.view().preedit.is_empty());
}

#[test]
fn toggle_mode_commits_the_selection() {
    let mut s = selecting("kisha");
    s.handle(Key::Space);
    let reaction = s.handle(Key::ToggleMode);
    assert_eq!(reaction.commit.as_deref(), Some("貴社"));
    assert_eq!(s.view().mode, InputMode::Alphanumeric);
}

#[test]
fn shift_right_extends_the_focused_segment_and_reconverts_the_rest() {
    let mut s = selecting("kishanoha");
    s.handle(Key::ShiftRight);
    assert_eq!(
        texts(&s.view()),
        [
            ("記者の", SegmentStyle::Focused),
            ("は", SegmentStyle::Converted)
        ]
    );
    s.handle(Key::ShiftRight);
    assert_eq!(texts(&s.view()), [("記者のは", SegmentStyle::Focused)]);
    s.handle(Key::ShiftRight);
    assert_eq!(texts(&s.view()).len(), 1, "nothing left to take");
}

#[test]
fn shift_left_shrinks_the_focused_segment_and_reconverts_the_rest() {
    let mut s = selecting("kishano");
    s.handle(Key::ShiftLeft);
    assert_eq!(
        texts(&s.view()),
        [
            ("木し", SegmentStyle::Focused),
            ("ゃ", SegmentStyle::Converted),
            ("の", SegmentStyle::Converted)
        ]
    );
}

#[test]
fn shrinking_a_one_kana_segment_does_nothing() {
    let mut s = selecting("noha");
    s.handle(Key::ShiftLeft);
    assert_eq!(texts(&s.view())[0], ("の", SegmentStyle::Focused));
}

#[test]
fn resizing_keeps_the_segments_before_the_focus() {
    let mut s = selecting("kishanokisha");
    s.handle(Key::Space);
    s.handle(Key::Right);
    s.handle(Key::Right);
    s.handle(Key::ShiftLeft);
    let view = s.view();
    let shown = texts(&view);
    assert_eq!(shown[0], ("貴社", SegmentStyle::Converted));
    assert_eq!(shown[1], ("の", SegmentStyle::Converted));
}

#[test]
fn a_stretched_segment_lists_its_own_text_first() {
    let mut s = selecting("kyouha");
    s.handle(Key::ShiftRight);
    assert_eq!(texts(&s.view()), [("今日は", SegmentStyle::Focused)]);
    assert_eq!(
        candidates(&s),
        [
            "今日は",
            "kyouha",
            "Kyouha",
            "ｋｙｏｕｈａ",
            "きょうは",
            "キョウハ"
        ]
    );
    assert_eq!(selected(&s), 0);
}

#[test]
fn keys_without_a_meaning_here_are_swallowed() {
    let mut s = selecting("kisha");
    for key in [Key::Muhenkan, Key::Function(FunctionKey::Hiragana)] {
        let reaction = s.handle(key);
        assert!(reaction.consumed, "{key:?}");
        assert_eq!(reaction.commit, None);
    }
    assert!(s.view().candidates.is_some());
}

#[test]
fn backspace_returns_to_live_conversion_like_escape() {
    let mut s = selecting("kisha");
    s.handle(Key::Backspace);
    assert!(s.view().candidates.is_none());
    assert_eq!(texts(&s.view()), [("記者", SegmentStyle::Live)]);
}
