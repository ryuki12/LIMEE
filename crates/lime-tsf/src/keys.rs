//! Pure key handling: Win32 virtual keys to `lime_core::Key`, and the rule that
//! decides whether a key is eaten. Free of COM so it can be unit-tested; the
//! service only gathers the modifier state and acts on the decision.

use lime_core::{FunctionKey, InputMode, Key};

/// Virtual-key codes, spelled out so this module needs no Win32 types. A test
/// below pins each of them to the constant in Microsoft's metadata.
const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_CAPITAL: u32 = 0x14;
const VK_KANJI: u32 = 0x19;
const VK_ESCAPE: u32 = 0x1B;
const VK_CONVERT: u32 = 0x1C;
const VK_NONCONVERT: u32 = 0x1D;
const VK_SPACE: u32 = 0x20;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_INSERT: u32 = 0x2D;
const VK_DELETE: u32 = 0x2E;
const VK_0: u32 = 0x30;
const VK_9: u32 = 0x39;
const VK_A: u32 = 0x41;
const VK_Z: u32 = 0x5A;
const VK_NUMPAD0: u32 = 0x60;
const VK_NUMPAD9: u32 = 0x69;
const VK_MULTIPLY: u32 = 0x6A;
const VK_ADD: u32 = 0x6B;
const VK_SUBTRACT: u32 = 0x6D;
const VK_DECIMAL: u32 = 0x6E;
const VK_DIVIDE: u32 = 0x6F;
const VK_F6: u32 = 0x75;
const VK_F7: u32 = 0x76;
const VK_F8: u32 = 0x77;
const VK_F9: u32 = 0x78;
const VK_F10: u32 = 0x79;
const VK_LSHIFT: u32 = 0xA0;
const VK_RMENU: u32 = 0xA5;
const VK_OEM_COMMA: u32 = 0xBC;
const VK_OEM_MINUS: u32 = 0xBD;
const VK_OEM_PERIOD: u32 = 0xBE;
const VK_OEM_3: u32 = 0xC0;
const VK_OEM_AUTO: u32 = 0xF3;
const VK_OEM_ENLW: u32 = 0xF4;

/// Snapshot of the modifier keys at the time of the key event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// What the key rules need to know about the composition. Taken from the last
/// `View` the session produced, so asking never touches the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyContext {
    pub mode: InputMode,
    pub composing: bool,
}

/// What the service should do with a key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// Give the key to the session.
    Handle(Key),
    /// Not a key the session knows, but a composition is open: keep what is on
    /// screen as final text and let the key reach the application. Without
    /// this, Tab or Ctrl+C would act on text that is still underlined.
    FinalizeAndPass,
    /// Not ours.
    Pass,
}

fn is_modifier_key(vk: u32) -> bool {
    matches!(vk, VK_SHIFT | VK_CONTROL | VK_MENU | VK_CAPITAL)
        || (VK_LSHIFT..=VK_RMENU).contains(&vk)
}

fn char_for_key(vk: u32) -> Option<char> {
    match vk {
        VK_A..=VK_Z => char::from_u32(vk - VK_A + u32::from('a')),
        VK_0..=VK_9 => char::from_u32(vk - VK_0 + u32::from('0')),
        VK_OEM_MINUS => Some('-'),
        VK_OEM_COMMA => Some(','),
        VK_OEM_PERIOD => Some('.'),
        _ => None,
    }
}

fn function_key(vk: u32) -> Option<FunctionKey> {
    match vk {
        VK_F6 => Some(FunctionKey::Hiragana),
        VK_F7 => Some(FunctionKey::FullKatakana),
        VK_F8 => Some(FunctionKey::HalfKatakana),
        VK_F9 => Some(FunctionKey::FullAlphanumeric),
        VK_F10 => Some(FunctionKey::HalfAlphanumeric),
        _ => None,
    }
}

/// Keys that mean the same with or without Shift held. Shift+letter is not one
/// of them: it is translated apart, as the capital that starts an alphabet run.
fn plain_key(vk: u32) -> Option<Key> {
    if let Some(c) = char_for_key(vk) {
        return Some(Key::Char(c));
    }
    if let Some(f) = function_key(vk) {
        return Some(Key::Function(f));
    }
    match vk {
        VK_BACK => Some(Key::Backspace),
        VK_RETURN => Some(Key::Enter),
        VK_ESCAPE => Some(Key::Escape),
        VK_SPACE => Some(Key::Space),
        VK_CONVERT => Some(Key::Henkan),
        VK_NONCONVERT => Some(Key::Muhenkan),
        VK_UP => Some(Key::Up),
        VK_DOWN => Some(Key::Down),
        VK_LEFT => Some(Key::Left),
        VK_RIGHT => Some(Key::Right),
        // A JIS keyboard's 半角/全角 reports one of these three depending on the
        // driver and on whether the IME is on; only key-down reaches us.
        VK_KANJI | VK_OEM_AUTO | VK_OEM_ENLW => Some(Key::ToggleMode),
        _ => None,
    }
}

/// A keypad key is the character it shows, whatever the layout says: `.` there is a
/// period, not 。.
fn numpad_char(vk: u32) -> Option<char> {
    match vk {
        VK_NUMPAD0..=VK_NUMPAD9 => char::from_u32(vk - VK_NUMPAD0 + u32::from('0')),
        VK_MULTIPLY => Some('*'),
        VK_ADD => Some('+'),
        VK_SUBTRACT => Some('-'),
        VK_DECIMAL => Some('.'),
        VK_DIVIDE => Some('/'),
        _ => None,
    }
}

/// Keys that move or delete around a caret. LIMEE's caret is always at the end,
/// so they mean nothing, and the application must not act on them either.
fn is_caret_key(vk: u32) -> bool {
    matches!(
        vk,
        VK_PRIOR | VK_NEXT | VK_END | VK_HOME | VK_INSERT | VK_DELETE
    )
}

/// The symbol the keyboard layout gave the key, if it is one the session knows.
fn symbol_key(typed: Option<char>) -> Option<Key> {
    typed.filter(char::is_ascii_punctuation).map(Key::Char)
}

/// Keys that mean the same with or without Shift (apart from what Shift types).
fn shared_key(vk: u32, typed: Option<char>) -> Option<Key> {
    if let Some(c) = numpad_char(vk) {
        return Some(Key::Numpad(c));
    }
    if is_caret_key(vk) {
        return Some(Key::NoOp);
    }
    symbol_key(typed)
}

/// Resolves a virtual key and the modifiers into a session key. `typed` is the
/// character the keyboard layout produces for the key under these modifiers; it is
/// only consulted for symbols, because letters and digits follow the virtual key
/// (CapsLock must not turn `a` into a capital). `None` means the key is not one the
/// IME defines.
pub fn translate(vk: u32, mods: Modifiers, typed: Option<char>) -> Option<Key> {
    match (mods.ctrl, mods.alt, mods.shift) {
        (false, false, false) => plain_key(vk).or_else(|| shared_key(vk, typed)),
        (false, false, true) => match vk {
            VK_A..=VK_Z => char_for_key(vk).map(|c| Key::Char(c.to_ascii_uppercase())),
            VK_SPACE => Some(Key::ShiftSpace),
            VK_LEFT => Some(Key::ShiftLeft),
            VK_RIGHT => Some(Key::ShiftRight),
            VK_BACK => Some(Key::Backspace),
            VK_RETURN => Some(Key::Enter),
            _ => shared_key(vk, typed),
        },
        (true, false, false) => match vk {
            VK_DELETE => Some(Key::CtrlDelete),
            VK_BACK => Some(Key::Backspace),
            _ => None,
        },
        // Alt + ` toggles the mode on a US layout, where there is no 半角/全角 key.
        (false, true, false) if vk == VK_OEM_3 => Some(Key::ToggleMode),
        _ => None,
    }
}

/// Whether the session would consume `key`. This must never answer `false`
/// for a key the session consumes (the application would get it instead), so
/// where SPEC leaves a corner open it errs towards `true`; `OnKeyDown` then
/// reports what the session really did, and a key it declines still reaches
/// the application.
pub fn would_consume(key: Key, ctx: KeyContext) -> bool {
    if ctx.composing {
        return true;
    }
    match key {
        Key::ToggleMode | Key::Henkan | Key::Muhenkan => true,
        Key::Char(c) => ctx.mode == InputMode::Japanese && !c.is_ascii_digit(),
        // A full-width space, Japanese mode only.
        Key::Space => ctx.mode == InputMode::Japanese,
        _ => false,
    }
}

/// The single decision `OnTestKeyDown` and `OnKeyDown` share.
pub fn route(vk: u32, mods: Modifiers, typed: Option<char>, ctx: KeyContext) -> Route {
    match translate(vk, mods, typed) {
        Some(key) => Route::Handle(key),
        None if ctx.composing && !is_modifier_key(vk) => Route::FinalizeAndPass,
        None => Route::Pass,
    }
}

/// The route for any key in a field where the IME stays out of the way (a
/// password box, a disabled keyboard): nothing is handled, but text already
/// on screen is settled so it does not linger or follow the user to the next
/// field.
pub fn quiet_route(ctx: KeyContext) -> Route {
    if ctx.composing {
        Route::FinalizeAndPass
    } else {
        Route::Pass
    }
}

/// Whether `OnTestKeyDown` reports the key as eaten.
pub fn is_eaten(route: Route, ctx: KeyContext) -> bool {
    match route {
        Route::Handle(key) => would_consume(key, ctx),
        // Eaten only so that `OnKeyDown` runs; it then lets the key through.
        Route::FinalizeAndPass => true,
        Route::Pass => false,
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse as win;

    use super::*;

    const NONE: Modifiers = Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
    };
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ctrl: false,
        alt: false,
    };
    const CTRL: Modifiers = Modifiers {
        shift: false,
        ctrl: true,
        alt: false,
    };
    const ALT: Modifiers = Modifiers {
        shift: false,
        ctrl: false,
        alt: true,
    };
    const IDLE_JA: KeyContext = KeyContext {
        mode: InputMode::Japanese,
        composing: false,
    };
    const IDLE_EN: KeyContext = KeyContext {
        mode: InputMode::Alphanumeric,
        composing: false,
    };
    const TYPING: KeyContext = KeyContext {
        mode: InputMode::Japanese,
        composing: true,
    };

    #[test]
    fn virtual_key_constants_match_microsoft_metadata() {
        let pairs = [
            (VK_BACK, win::VK_BACK),
            (VK_RETURN, win::VK_RETURN),
            (VK_SHIFT, win::VK_SHIFT),
            (VK_CONTROL, win::VK_CONTROL),
            (VK_MENU, win::VK_MENU),
            (VK_CAPITAL, win::VK_CAPITAL),
            (VK_KANJI, win::VK_KANJI),
            (VK_ESCAPE, win::VK_ESCAPE),
            (VK_CONVERT, win::VK_CONVERT),
            (VK_NONCONVERT, win::VK_NONCONVERT),
            (VK_SPACE, win::VK_SPACE),
            (VK_LEFT, win::VK_LEFT),
            (VK_UP, win::VK_UP),
            (VK_RIGHT, win::VK_RIGHT),
            (VK_DOWN, win::VK_DOWN),
            (VK_DELETE, win::VK_DELETE),
            (VK_PRIOR, win::VK_PRIOR),
            (VK_NEXT, win::VK_NEXT),
            (VK_END, win::VK_END),
            (VK_HOME, win::VK_HOME),
            (VK_INSERT, win::VK_INSERT),
            (VK_NUMPAD0, win::VK_NUMPAD0),
            (VK_NUMPAD9, win::VK_NUMPAD9),
            (VK_MULTIPLY, win::VK_MULTIPLY),
            (VK_ADD, win::VK_ADD),
            (VK_SUBTRACT, win::VK_SUBTRACT),
            (VK_DECIMAL, win::VK_DECIMAL),
            (VK_DIVIDE, win::VK_DIVIDE),
            (VK_0, win::VK_0),
            (VK_9, win::VK_9),
            (VK_A, win::VK_A),
            (VK_Z, win::VK_Z),
            (VK_F6, win::VK_F6),
            (VK_F7, win::VK_F7),
            (VK_F8, win::VK_F8),
            (VK_F9, win::VK_F9),
            (VK_F10, win::VK_F10),
            (VK_LSHIFT, win::VK_LSHIFT),
            (VK_RMENU, win::VK_RMENU),
            (VK_OEM_COMMA, win::VK_OEM_COMMA),
            (VK_OEM_MINUS, win::VK_OEM_MINUS),
            (VK_OEM_PERIOD, win::VK_OEM_PERIOD),
            (VK_OEM_3, win::VK_OEM_3),
            (VK_OEM_AUTO, win::VK_OEM_AUTO),
            (VK_OEM_ENLW, win::VK_OEM_ENLW),
        ];
        for (ours, theirs) in pairs {
            assert_eq!(ours, u32::from(theirs.0), "vk {ours:#x}");
        }
    }

    #[test]
    fn typed_characters_become_char_keys() {
        assert_eq!(translate(0x41, NONE, None), Some(Key::Char('a')));
        assert_eq!(translate(0x5A, NONE, None), Some(Key::Char('z')));
        assert_eq!(translate(0xBD, NONE, None), Some(Key::Char('-')));
        assert_eq!(translate(0xBC, NONE, None), Some(Key::Char(',')));
        assert_eq!(translate(0xBE, NONE, None), Some(Key::Char('.')));
        assert_eq!(translate(0x30, NONE, None), Some(Key::Char('0')));
        assert_eq!(translate(0x39, NONE, None), Some(Key::Char('9')));
    }

    #[test]
    fn shifted_symbols_and_ctrl_alt_combinations_are_not_ours() {
        assert_eq!(translate(0x31, SHIFT, None), None);
        assert_eq!(translate(0x43, CTRL, None), None);
        assert_eq!(translate(0x58, ALT, None), None);
        assert_eq!(translate(VK_RETURN, ALT, None), None);
        assert_eq!(translate(VK_BACK, ALT, None), None);
    }

    #[test]
    fn shift_with_a_letter_is_the_capital_that_starts_an_alphabet_run() {
        let ctrl_shift = Modifiers {
            shift: true,
            ctrl: true,
            alt: false,
        };
        assert_eq!(translate(0x41, SHIFT, None), Some(Key::Char('A')));
        assert_eq!(translate(0x5A, SHIFT, None), Some(Key::Char('Z')));
        assert_eq!(translate(0x47, ctrl_shift, None), None);
    }

    #[test]
    fn editing_and_navigation_keys_are_translated() {
        assert_eq!(translate(VK_BACK, NONE, None), Some(Key::Backspace));
        assert_eq!(translate(VK_RETURN, NONE, None), Some(Key::Enter));
        assert_eq!(translate(VK_ESCAPE, NONE, None), Some(Key::Escape));
        assert_eq!(translate(VK_SPACE, NONE, None), Some(Key::Space));
        assert_eq!(translate(VK_SPACE, SHIFT, None), Some(Key::ShiftSpace));
        assert_eq!(translate(VK_UP, NONE, None), Some(Key::Up));
        assert_eq!(translate(VK_DOWN, NONE, None), Some(Key::Down));
        assert_eq!(translate(VK_LEFT, NONE, None), Some(Key::Left));
        assert_eq!(translate(VK_RIGHT, NONE, None), Some(Key::Right));
        assert_eq!(translate(VK_LEFT, SHIFT, None), Some(Key::ShiftLeft));
        assert_eq!(translate(VK_RIGHT, SHIFT, None), Some(Key::ShiftRight));
        assert_eq!(translate(VK_UP, SHIFT, None), None);
    }

    #[test]
    fn henkan_muhenkan_and_function_keys_are_translated() {
        assert_eq!(translate(VK_CONVERT, NONE, None), Some(Key::Henkan));
        assert_eq!(translate(VK_NONCONVERT, NONE, None), Some(Key::Muhenkan));
        assert_eq!(
            translate(VK_F6, NONE, None),
            Some(Key::Function(FunctionKey::Hiragana))
        );
        assert_eq!(
            translate(VK_F7, NONE, None),
            Some(Key::Function(FunctionKey::FullKatakana))
        );
        assert_eq!(
            translate(VK_F8, NONE, None),
            Some(Key::Function(FunctionKey::HalfKatakana))
        );
        assert_eq!(
            translate(VK_F9, NONE, None),
            Some(Key::Function(FunctionKey::FullAlphanumeric))
        );
        assert_eq!(
            translate(VK_F10, NONE, None),
            Some(Key::Function(FunctionKey::HalfAlphanumeric))
        );
        assert_eq!(translate(0x74, NONE, None), None);
        assert_eq!(translate(0x7A, NONE, None), None);
    }

    #[test]
    fn mode_toggle_keys_are_translated() {
        for vk in [VK_KANJI, VK_OEM_AUTO, VK_OEM_ENLW] {
            assert_eq!(
                translate(vk, NONE, None),
                Some(Key::ToggleMode),
                "vk {vk:#x}"
            );
        }
        assert_eq!(translate(VK_OEM_3, ALT, None), Some(Key::ToggleMode));
        assert_eq!(translate(VK_OEM_3, NONE, None), None);
    }

    #[test]
    fn ctrl_delete_is_the_learning_key_and_plain_delete_does_nothing() {
        assert_eq!(translate(VK_DELETE, CTRL, None), Some(Key::CtrlDelete));
        assert_eq!(translate(VK_DELETE, NONE, None), Some(Key::NoOp));
    }

    #[test]
    fn layout_symbols_become_char_keys_with_or_without_shift() {
        let us = [
            (0xBF, SHIFT, '?'),
            (0xDB, NONE, '['),
            (0xDD, NONE, ']'),
            (0xC0, SHIFT, '~'),
            (0xDE, NONE, '\''),
            (0xDE, SHIFT, '"'),
            (0xDC, NONE, '\\'),
            (0xC0, NONE, '`'),
            (0xBB, SHIFT, '+'),
            (0xBA, SHIFT, ':'),
        ];
        for (vk, mods, c) in us {
            assert_eq!(translate(vk, mods, Some(c)), Some(Key::Char(c)), "{c:?}");
        }
    }

    #[test]
    fn shifted_digits_follow_the_layout() {
        assert_eq!(translate(0x31, SHIFT, Some('!')), Some(Key::Char('!')));
        assert_eq!(translate(0x32, SHIFT, Some('@')), Some(Key::Char('@')));
        assert_eq!(translate(0x32, SHIFT, Some('"')), Some(Key::Char('"')));
    }

    #[test]
    fn letters_digits_and_the_three_romaji_symbols_ignore_the_layout() {
        assert_eq!(translate(0x41, NONE, Some('q')), Some(Key::Char('a')));
        assert_eq!(translate(0x41, SHIFT, Some('a')), Some(Key::Char('A')));
        assert_eq!(translate(0x31, NONE, Some('&')), Some(Key::Char('1')));
        assert_eq!(
            translate(VK_OEM_MINUS, NONE, Some('=')),
            Some(Key::Char('-'))
        );
        assert_eq!(
            translate(VK_OEM_COMMA, NONE, Some(';')),
            Some(Key::Char(','))
        );
        assert_eq!(
            translate(VK_OEM_PERIOD, NONE, Some(':')),
            Some(Key::Char('.'))
        );
    }

    #[test]
    fn a_layout_character_that_is_no_ascii_symbol_is_not_ours() {
        for typed in [
            None,
            Some('a'),
            Some('5'),
            Some(' '),
            Some('\u{9}'),
            Some('é'),
        ] {
            assert_eq!(translate(0xDB, NONE, typed), None, "{typed:?}");
        }
    }

    #[test]
    fn ctrl_and_alt_keep_layout_symbols_away() {
        let altgr = Modifiers {
            shift: false,
            ctrl: true,
            alt: true,
        };
        for mods in [CTRL, ALT, altgr] {
            assert_eq!(translate(0xDB, mods, Some('[')), None, "{mods:?}");
        }
    }

    #[test]
    fn keypad_keys_are_typed_as_they_are() {
        for (vk, c) in [
            (0x60, '0'),
            (0x65, '5'),
            (0x69, '9'),
            (0x6A, '*'),
            (0x6B, '+'),
            (0x6D, '-'),
            (0x6E, '.'),
            (0x6F, '/'),
        ] {
            assert_eq!(translate(vk, NONE, Some(c)), Some(Key::Numpad(c)), "{c:?}");
            assert_eq!(translate(vk, NONE, None), Some(Key::Numpad(c)), "{c:?}");
            assert_eq!(translate(vk, SHIFT, None), Some(Key::Numpad(c)), "{c:?}");
        }
        assert_eq!(translate(0x6C, NONE, None), None);
        assert_eq!(translate(0x65, CTRL, None), None);
    }

    #[test]
    fn caret_keys_do_nothing_with_or_without_shift() {
        for vk in [0x21, 0x22, 0x23, 0x24, 0x2D, VK_DELETE] {
            assert_eq!(translate(vk, NONE, None), Some(Key::NoOp), "{vk:#x}");
            assert_eq!(translate(vk, SHIFT, None), Some(Key::NoOp), "{vk:#x}");
        }
        assert_eq!(translate(0x24, CTRL, None), None);
        assert_eq!(translate(VK_DELETE, ALT, None), None);
    }

    #[test]
    fn shift_or_ctrl_backspace_is_backspace_and_shift_enter_is_enter() {
        let ctrl_shift = Modifiers {
            shift: true,
            ctrl: true,
            alt: false,
        };
        assert_eq!(translate(VK_BACK, SHIFT, None), Some(Key::Backspace));
        assert_eq!(translate(VK_BACK, CTRL, None), Some(Key::Backspace));
        assert_eq!(translate(VK_BACK, ctrl_shift, None), None);
        assert_eq!(translate(VK_RETURN, SHIFT, None), Some(Key::Enter));
        assert_eq!(translate(VK_RETURN, CTRL, None), None);
    }

    #[test]
    fn idle_japanese_mode_eats_romaji_space_and_mode_keys_only() {
        assert!(would_consume(Key::Char('k'), IDLE_JA));
        assert!(would_consume(Key::Char('-'), IDLE_JA));
        assert!(!would_consume(Key::Char('5'), IDLE_JA));
        assert!(would_consume(Key::Char('G'), IDLE_JA));
        assert!(would_consume(Key::Space, IDLE_JA));
        for key in [Key::Henkan, Key::Muhenkan, Key::ToggleMode] {
            assert!(would_consume(key, IDLE_JA), "{key:?}");
        }
        for key in [
            Key::Backspace,
            Key::Enter,
            Key::Escape,
            Key::Left,
            Key::Up,
            Key::ShiftSpace,
        ] {
            assert!(!would_consume(key, IDLE_JA), "{key:?}");
        }
    }

    #[test]
    fn idle_alphanumeric_mode_only_eats_mode_keys() {
        assert!(!would_consume(Key::Char('k'), IDLE_EN));
        assert!(!would_consume(Key::Char('G'), IDLE_EN));
        assert!(!would_consume(Key::Space, IDLE_EN));
        assert!(would_consume(Key::Henkan, IDLE_EN));
        assert!(would_consume(Key::Muhenkan, IDLE_EN));
        assert!(would_consume(Key::ToggleMode, IDLE_EN));
    }

    #[test]
    fn every_translated_key_is_eaten_while_composing() {
        for key in [
            Key::Backspace,
            Key::Enter,
            Key::Escape,
            Key::Down,
            Key::CtrlDelete,
            Key::Char('5'),
        ] {
            assert!(would_consume(key, TYPING), "{key:?}");
        }
    }

    #[test]
    fn untranslated_keys_finalize_only_while_composing() {
        assert_eq!(route(0x09, NONE, None, TYPING), Route::FinalizeAndPass);
        assert_eq!(route(0x43, CTRL, None, TYPING), Route::FinalizeAndPass);
        assert_eq!(route(0x24, CTRL, None, TYPING), Route::FinalizeAndPass);
        assert_eq!(route(0x09, NONE, None, IDLE_JA), Route::Pass);
        assert_eq!(route(0x43, CTRL, None, IDLE_JA), Route::Pass);
    }

    #[test]
    fn bare_modifier_presses_never_end_a_composition() {
        for vk in [0x10, 0x11, 0x12, 0x14, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5] {
            assert_eq!(route(vk, SHIFT, None, TYPING), Route::Pass, "vk {vk:#x}");
            assert_eq!(route(vk, NONE, None, TYPING), Route::Pass, "vk {vk:#x}");
        }
    }

    #[test]
    fn test_key_down_agrees_with_the_route() {
        let a = route(0x41, NONE, None, IDLE_JA);
        assert!(is_eaten(a, IDLE_JA));
        let digit = route(0x35, NONE, None, IDLE_JA);
        assert!(!is_eaten(digit, IDLE_JA));
        let tab = route(0x09, NONE, None, TYPING);
        assert!(is_eaten(tab, TYPING));
        let shifted = route(0x47, SHIFT, None, IDLE_JA);
        assert!(is_eaten(shifted, IDLE_JA));
        let shifted_alnum = route(0x47, SHIFT, None, IDLE_EN);
        assert!(!is_eaten(shifted_alnum, IDLE_EN));
        let tab_idle = route(0x09, NONE, None, IDLE_JA);
        assert!(!is_eaten(tab_idle, IDLE_JA));
    }

    #[test]
    fn symbols_are_eaten_in_japanese_mode_only() {
        let question = route(0xBF, SHIFT, Some('?'), IDLE_JA);
        assert_eq!(question, Route::Handle(Key::Char('?')));
        assert!(is_eaten(question, IDLE_JA));
        assert!(!is_eaten(route(0xBF, SHIFT, Some('?'), IDLE_EN), IDLE_EN));
    }

    #[test]
    fn keypad_and_caret_keys_are_ours_only_while_composing() {
        for (vk, key) in [
            (0x65, Key::Numpad('5')),
            (VK_DELETE, Key::NoOp),
            (0x23, Key::NoOp),
        ] {
            let typing = route(vk, NONE, None, TYPING);
            assert_eq!(typing, Route::Handle(key));
            assert!(is_eaten(typing, TYPING));
            assert!(!is_eaten(route(vk, NONE, None, IDLE_JA), IDLE_JA));
        }
    }

    #[test]
    fn shifted_backspace_and_enter_reach_the_application_while_idle() {
        let backspace = route(VK_BACK, SHIFT, None, IDLE_JA);
        assert_eq!(backspace, Route::Handle(Key::Backspace));
        assert!(!is_eaten(backspace, IDLE_JA));
        assert!(is_eaten(route(VK_RETURN, SHIFT, None, TYPING), TYPING));
        assert!(!is_eaten(route(VK_RETURN, SHIFT, None, IDLE_JA), IDLE_JA));
    }

    #[test]
    fn an_inert_field_takes_no_key_unless_a_composition_must_be_settled() {
        assert_eq!(quiet_route(IDLE_JA), Route::Pass);
        assert_eq!(quiet_route(IDLE_EN), Route::Pass);
        assert_eq!(quiet_route(TYPING), Route::FinalizeAndPass);
        assert!(!is_eaten(quiet_route(IDLE_JA), IDLE_JA));
        assert!(is_eaten(quiet_route(TYPING), TYPING));
    }
}
