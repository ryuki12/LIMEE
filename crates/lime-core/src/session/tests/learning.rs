use super::*;

fn shared() -> (Arc<MemoryLearning>, Session) {
    let learning = Arc::new(MemoryLearning::default());
    let s = session_with(learning.clone());
    (learning, s)
}

fn pick_and_commit(s: &mut Session, romaji: &str, presses: &[Key]) -> Option<String> {
    type_str(s, romaji);
    s.handle(Key::Space);
    for &key in presses {
        s.handle(key);
    }
    s.handle(Key::Enter).commit
}

#[test]
fn a_picked_candidate_is_learned_on_commit() {
    let (learning, mut s) = shared();
    let committed = pick_and_commit(&mut s, "kisha", &[Key::Space]);
    assert_eq!(committed.as_deref(), Some("貴社"));
    assert_eq!(learning.lookup("きしゃ").as_deref(), Some("貴社"));
}

#[test]
fn a_learned_choice_comes_first_the_next_time() {
    let (learning, mut s) = shared();
    pick_and_commit(&mut s, "kisha", &[Key::Space]);
    type_str(&mut s, "kisha");
    assert_eq!(preedit_text(&s), "貴社");
    s.handle(Key::Space);
    assert_eq!(
        candidates(&s),
        [
            "貴社",
            "記者",
            "汽車",
            "kisha",
            "Kisha",
            "ｋｉｓｈａ",
            "きしゃ",
            "キシャ"
        ]
    );
    assert_eq!(selected(&s), 0);
    assert_eq!(learning.lookup("きしゃ").as_deref(), Some("貴社"));
}

#[test]
fn a_learned_choice_wins_inside_a_longer_sentence() {
    let (_, mut s) = shared();
    pick_and_commit(&mut s, "kisha", &[Key::Space]);
    type_str(&mut s, "kyouhakishanokishadesu");
    assert_eq!(preedit_text(&s), "今日は貴社の貴社です");
}

#[test]
fn a_one_char_choice_is_not_applied_inside_a_longer_text() {
    let (learning, mut s) = shared();
    pick_and_commit(&mut s, "ha", &[Key::Space]);
    assert!(learning.lookup("は").is_some());
    type_str(&mut s, "kishanoha");
    assert_eq!(preedit_text(&s), "記者のは");
}

#[test]
fn a_katakana_choice_missing_from_the_dictionary_is_learned_too() {
    let (_, mut s) = shared();
    let committed = pick_and_commit(&mut s, "kisha", &[Key::Up]);
    assert_eq!(committed.as_deref(), Some("キシャ"));
    type_str(&mut s, "kishanoha");
    assert_eq!(preedit_text(&s), "キシャのは");
}

#[test]
fn the_most_recent_choice_wins() {
    let (learning, mut s) = shared();
    pick_and_commit(&mut s, "kisha", &[Key::Space]);
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    s.handle(Key::Char('3'));
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きしゃ").as_deref(), Some("汽車"));
    type_str(&mut s, "kisha");
    assert_eq!(preedit_text(&s), "汽車");
}

#[test]
fn committing_without_choosing_learns_nothing() {
    let (learning, mut s) = shared();
    pick_and_commit(&mut s, "kisha", &[]);
    assert_eq!(learning.lookup("きしゃ"), None);
}

#[test]
fn live_commits_and_escape_learn_nothing() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Enter);
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    s.handle(Key::Space);
    s.handle(Key::Escape);
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きしゃ"), None);
}

#[test]
fn every_segment_the_user_chose_is_learned_and_the_others_are_not() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kishanoha");
    s.handle(Key::Space);
    s.handle(Key::Space);
    s.handle(Key::Right);
    s.handle(Key::Right);
    s.handle(Key::Space);
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きしゃ").as_deref(), Some("貴社"));
    assert_eq!(learning.lookup("は").as_deref(), Some("歯"));
    assert_eq!(learning.lookup("の"), None);
}

#[test]
fn a_letter_that_commits_the_selection_learns_it() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    s.handle(Key::Space);
    s.handle(Key::Char('n'));
    assert_eq!(learning.lookup("きしゃ").as_deref(), Some("貴社"));
}

#[test]
fn ctrl_delete_forgets_the_selected_candidate_and_refreshes_the_list() {
    let (learning, mut s) = shared();
    pick_and_commit(&mut s, "kisha", &[Key::Space]);
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    assert_eq!(candidates(&s)[0], "貴社");
    assert!(s.handle(Key::CtrlDelete).consumed);
    assert_eq!(learning.lookup("きしゃ"), None);
    assert_eq!(
        candidates(&s),
        [
            "貴社",
            "記者",
            "汽車",
            "kisha",
            "Kisha",
            "ｋｉｓｈａ",
            "きしゃ",
            "キシャ"
        ]
    );
    assert_eq!(preedit_text(&s), "貴社", "the shown surface stays selected");
    assert_eq!(selected(&s), 0);
}

#[test]
fn forgetting_cancels_the_choice_made_in_the_same_selection() {
    let (learning, mut s) = shared();
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    s.handle(Key::Space);
    s.handle(Key::CtrlDelete);
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きしゃ"), None);
}

#[test]
fn ctrl_delete_on_a_surface_that_was_not_learned_keeps_the_learned_one() {
    let (learning, mut s) = shared();
    pick_and_commit(&mut s, "kisha", &[Key::Space]);
    type_str(&mut s, "kisha");
    s.handle(Key::Space);
    s.handle(Key::Space);
    s.handle(Key::CtrlDelete);
    assert_eq!(learning.lookup("きしゃ").as_deref(), Some("貴社"));
}
