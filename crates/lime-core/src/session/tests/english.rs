use super::*;

fn shared() -> (Arc<MemoryLearning>, Session) {
    let learning = Arc::new(MemoryLearning::default());
    let s = session_with(learning.clone());
    (learning, s)
}

fn type_run(s: &mut Session, text: &str) {
    let mut chars = text.chars();
    let first = chars.next().expect("run is not empty");
    assert!(
        s.handle(Key::Char(first)).consumed,
        "{first:?} not consumed"
    );
    type_str(s, chars.as_str());
}

#[test]
fn shift_letter_from_idle_starts_an_alphabet_run() {
    let mut s = session();
    type_run(&mut s, "Github");
    assert_eq!(preedit_text(&s), "Github");
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("Github"));
}

#[test]
fn a_run_is_never_turned_into_kana() {
    let mut s = session();
    type_run(&mut s, "Kisha");
    assert_eq!(preedit_text(&s), "Kisha");
}

#[test]
fn a_run_takes_letters_of_either_case_digits_and_symbols_as_typed() {
    let mut s = session();
    type_run(&mut s, "GitHub-2.0,n");
    assert_eq!(preedit_text(&s), "GitHub-2.0,n");
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("GitHub-2.0,n"));
}

#[test]
fn kana_and_a_run_mix_in_one_composition() {
    let mut s = session();
    type_str(&mut s, "kyouha");
    type_run(&mut s, "Github");
    assert_eq!(preedit_text(&s), "今日はGithub");
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("今日はGithub"));
}

#[test]
fn a_run_is_its_own_segment_and_romaji_before_it_is_settled() {
    let mut s = session();
    type_str(&mut s, "kyoun");
    type_run(&mut s, "Ab");
    assert_eq!(
        texts(&s.view()),
        [
            ("今日", SegmentStyle::Live),
            ("ん", SegmentStyle::Live),
            ("Ab", SegmentStyle::Live)
        ]
    );
}

#[test]
fn backspace_shortens_the_run_and_then_romaji_resumes() {
    let mut s = session();
    type_str(&mut s, "kyouha");
    type_run(&mut s, "Gi");
    s.handle(Key::Backspace);
    assert_eq!(preedit_text(&s), "今日はG");
    s.handle(Key::Backspace);
    assert_eq!(preedit_text(&s), "今日は");
    type_str(&mut s, "ki");
    assert_eq!(preedit_text(&s), "今日は木");
}

#[test]
fn deleting_a_run_typed_from_idle_ends_the_composition() {
    let mut s = session();
    type_run(&mut s, "Gi");
    s.handle(Key::Backspace);
    s.handle(Key::Backspace);
    assert!(s.view().preedit.is_empty());
}

#[test]
fn escape_discards_a_run() {
    let mut s = session();
    type_run(&mut s, "Github");
    let reaction = s.handle(Key::Escape);
    assert_eq!(reaction.commit, None);
    assert!(s.view().preedit.is_empty());
}

#[test]
fn the_candidate_list_of_a_run_is_the_run() {
    let mut s = session();
    type_str(&mut s, "kyouha");
    type_run(&mut s, "Github");
    s.handle(Key::Space);
    s.handle(Key::Right);
    s.handle(Key::Right);
    assert_eq!(candidates(&s), ["Github"]);
}

#[test]
fn the_candidate_list_offers_what_was_typed_after_the_dictionary_words() {
    let mut s = selecting("kisha");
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
    s.handle(Key::Char('5'));
    assert_eq!(preedit_text(&s), "Kisha");
}

#[test]
fn the_candidate_list_of_unconvertible_romaji_offers_the_typed_letters() {
    let s = selecting("github");
    let items = candidates(&s);
    for wanted in ["github", "Github", "ｇｉｔｈｕｂ"] {
        assert!(items.iter().any(|i| i == wanted), "{wanted} in {items:?}");
    }
}

#[test]
fn each_segment_offers_its_own_keystrokes() {
    let mut s = session();
    type_str(&mut s, "kishano");
    s.handle(Key::Space);
    s.handle(Key::Right);
    assert_eq!(&candidates(&s)[..3], ["の", "no", "No"]);
}

#[test]
fn a_candidate_that_stretches_over_a_run_has_no_typed_letters_to_offer() {
    let mut s = session();
    type_str(&mut s, "kyou");
    type_run(&mut s, "Ab");
    s.handle(Key::Space);
    s.handle(Key::ShiftRight);
    assert_eq!(candidates(&s), ["今日A", "きょうA", "キョウA"]);
}

#[test]
fn a_picked_typed_candidate_is_committed_and_shown_live_next_time() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    s.handle(Key::Char('4'));
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("kisha"));
    assert_eq!(learning.lookup("きしゃ"), None);

    let mut again = session_with(learning);
    type_str(&mut again, "kish");
    assert_eq!(preedit_text(&again), "木sh");
    type_str(&mut again, "a");
    assert_eq!(preedit_text(&again), "kisha");
    assert_eq!(again.handle(Key::Enter).commit.as_deref(), Some("kisha"));
}

#[test]
fn the_learned_typed_text_is_preselected_in_the_list() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    s.handle(Key::Char('4'));
    s.handle(Key::Enter);

    let mut again = session_with(learning);
    type_str(&mut again, "kisha");
    again.handle(Key::Space);
    assert_eq!(candidates(&again)[selected(&again)], "kisha");
}

#[test]
fn a_learned_typed_text_applies_only_to_exactly_the_same_keystrokes() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    s.handle(Key::Enter);

    let mut again = session_with(learning);
    type_str(&mut again, "kishano");
    assert_eq!(preedit_text(&again), "記者の");
}

#[test]
fn committing_an_f10_text_learns_it() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    assert_eq!(s.handle(Key::Enter).commit.as_deref(), Some("kisha"));

    let mut again = session_with(learning);
    type_str(&mut again, "kisha");
    assert_eq!(preedit_text(&again), "kisha");
}

#[test]
fn committing_an_f9_text_learns_it() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Function(FunctionKey::FullAlphanumeric));
    s.handle(Key::Enter);

    let mut again = session_with(learning);
    type_str(&mut again, "kisha");
    assert_eq!(preedit_text(&again), "ｋｉｓｈａ");
}

#[test]
fn committing_an_f6_text_learns_nothing() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Function(FunctionKey::Hiragana));
    s.handle(Key::Enter);

    let mut again = session_with(learning);
    type_str(&mut again, "kisha");
    assert_eq!(preedit_text(&again), "記者");
}

#[test]
fn ctrl_delete_on_the_learned_typed_text_forgets_it() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    s.handle(Key::Enter);

    let mut again = session_with(learning.clone());
    type_str(&mut again, "kisha");
    again.handle(Key::Space);
    again.handle(Key::CtrlDelete);

    let mut last = session_with(learning);
    type_str(&mut last, "kisha");
    assert_eq!(preedit_text(&last), "記者");
}

#[test]
fn a_run_is_not_learned() {
    let (learning, mut s) = shared();
    type_run(&mut s, "Kisha");
    s.handle(Key::Function(FunctionKey::HalfAlphanumeric));
    s.handle(Key::Enter);

    let mut again = session_with(learning);
    type_str(&mut again, "kisha");
    assert_eq!(preedit_text(&again), "記者");
}

#[test]
fn shift_letter_in_the_candidate_list_commits_and_starts_a_run() {
    let mut s = selecting("kisha");
    let reaction = s.handle(Key::Char('G'));
    assert!(reaction.consumed);
    assert_eq!(reaction.commit.as_deref(), Some("記者"));
    type_str(&mut s, "it");
    assert_eq!(preedit_text(&s), "Git");
}

#[test]
fn shift_letter_is_left_to_the_application_in_alphanumeric_mode() {
    let mut s = session();
    s.handle(Key::ToggleMode);
    assert!(!s.handle(Key::Char('G')).consumed);
    assert!(s.view().preedit.is_empty());
}
