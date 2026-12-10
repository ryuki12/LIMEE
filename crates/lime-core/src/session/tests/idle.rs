use super::*;

#[test]
fn space_commits_a_full_width_space() {
    let mut s = session();
    let reaction = s.handle(Key::Space);
    assert!(reaction.consumed);
    assert_eq!(reaction.commit.as_deref(), Some("\u{3000}"));
    assert!(s.view().preedit.is_empty());
}

#[test]
fn digits_and_editing_keys_are_left_to_the_application() {
    let mut s = session();
    for key in [
        Key::Char('1'),
        Key::Char('A'),
        Key::Enter,
        Key::Backspace,
        Key::Escape,
        Key::Left,
        Key::CtrlDelete,
        Key::ShiftSpace,
        Key::Function(FunctionKey::FullKatakana),
    ] {
        let reaction = s.handle(key);
        assert!(!reaction.consumed, "{key:?}");
        assert_eq!(reaction.commit, None);
    }
    assert!(s.view().preedit.is_empty());
}

#[test]
fn romaji_letters_start_a_composition() {
    for c in ['k', '-', ',', '.'] {
        let mut s = session();
        assert!(s.handle(Key::Char(c)).consumed, "{c:?}");
        assert!(!s.view().preedit.is_empty(), "{c:?}");
    }
}

#[test]
fn muhenkan_switches_to_alphanumeric_and_henkan_back() {
    let mut s = session();
    assert!(s.handle(Key::Muhenkan).consumed);
    assert_eq!(s.view().mode, InputMode::Alphanumeric);
    assert!(s.handle(Key::Henkan).consumed);
    assert_eq!(s.view().mode, InputMode::Japanese);
}

#[test]
fn pressing_henkan_again_stays_in_japanese() {
    let mut s = session();
    assert!(s.handle(Key::Henkan).consumed);
    assert!(s.handle(Key::Henkan).consumed);
    assert_eq!(s.view().mode, InputMode::Japanese);
}

#[test]
fn toggle_mode_flips_between_the_two_modes() {
    let mut s = session();
    assert!(s.handle(Key::ToggleMode).consumed);
    assert_eq!(s.view().mode, InputMode::Alphanumeric);
    assert!(s.handle(Key::ToggleMode).consumed);
    assert_eq!(s.view().mode, InputMode::Japanese);
}

#[test]
fn alphanumeric_mode_passes_every_key_except_the_mode_keys() {
    let mut s = session();
    s.handle(Key::ToggleMode);
    for key in [
        Key::Char('k'),
        Key::Char('1'),
        Key::Space,
        Key::Enter,
        Key::Muhenkan,
        Key::Backspace,
    ] {
        let reaction = s.handle(key);
        assert_eq!(reaction, Reaction::default(), "{key:?}");
    }
    assert!(s.view().preedit.is_empty());
    assert!(s.handle(Key::Henkan).consumed);
    assert_eq!(s.view().mode, InputMode::Japanese);
}

#[test]
fn reset_drops_the_composition_and_keeps_the_mode() {
    let mut s = session();
    type_str(&mut s, "kisha");
    s.reset();
    assert!(s.view().preedit.is_empty());
    assert_eq!(s.view().mode, InputMode::Japanese);
    s.handle(Key::Muhenkan);
    s.reset();
    assert_eq!(s.view().mode, InputMode::Alphanumeric);
}
