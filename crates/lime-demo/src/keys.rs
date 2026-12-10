//! Terminal keys to the IME's `Key`. A terminal cannot send 変換, 無変換 or 半角/全角,
//! so Tab, F3 and F2 stand in for them.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use lime_core::{FunctionKey, Key};

pub fn map_key(event: KeyEvent) -> Option<Key> {
    let shift = event.modifiers.contains(KeyModifiers::SHIFT);
    let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
    let alt = event.modifiers.contains(KeyModifiers::ALT);
    match event.code {
        KeyCode::Char(' ') if shift => Some(Key::ShiftSpace),
        KeyCode::Char(' ') => Some(Key::Space),
        KeyCode::Char(c) if !ctrl && !alt => Some(Key::Char(c)),
        KeyCode::Delete if ctrl => Some(Key::CtrlDelete),
        KeyCode::Left if shift => Some(Key::ShiftLeft),
        KeyCode::Right if shift => Some(Key::ShiftRight),
        KeyCode::Left => Some(Key::Left),
        KeyCode::Right => Some(Key::Right),
        KeyCode::Up => Some(Key::Up),
        KeyCode::Down => Some(Key::Down),
        KeyCode::Enter => Some(Key::Enter),
        KeyCode::Backspace => Some(Key::Backspace),
        KeyCode::Esc => Some(Key::Escape),
        KeyCode::Tab => Some(Key::ToggleMode),
        KeyCode::F(2) => Some(Key::Muhenkan),
        KeyCode::F(3) => Some(Key::Henkan),
        KeyCode::F(6) => Some(Key::Function(FunctionKey::Hiragana)),
        KeyCode::F(7) => Some(Key::Function(FunctionKey::FullKatakana)),
        KeyCode::F(8) => Some(Key::Function(FunctionKey::HalfKatakana)),
        KeyCode::F(9) => Some(Key::Function(FunctionKey::FullAlphanumeric)),
        KeyCode::F(10) => Some(Key::Function(FunctionKey::HalfAlphanumeric)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, modifiers: KeyModifiers) -> Option<Key> {
        map_key(KeyEvent::new(code, modifiers))
    }

    #[test]
    fn letters_and_space_map_directly() {
        assert_eq!(
            press(KeyCode::Char('k'), KeyModifiers::NONE),
            Some(Key::Char('k'))
        );
        assert_eq!(
            press(KeyCode::Char(' '), KeyModifiers::NONE),
            Some(Key::Space)
        );
        assert_eq!(
            press(KeyCode::Char(' '), KeyModifiers::SHIFT),
            Some(Key::ShiftSpace)
        );
    }

    #[test]
    fn shift_arrows_resize_and_plain_arrows_move() {
        assert_eq!(
            press(KeyCode::Right, KeyModifiers::SHIFT),
            Some(Key::ShiftRight)
        );
        assert_eq!(press(KeyCode::Left, KeyModifiers::NONE), Some(Key::Left));
    }

    #[test]
    fn control_letters_are_not_input() {
        assert_eq!(press(KeyCode::Char('c'), KeyModifiers::CONTROL), None);
        assert_eq!(
            press(KeyCode::Delete, KeyModifiers::CONTROL),
            Some(Key::CtrlDelete)
        );
    }

    #[test]
    fn function_keys_f6_to_f10_map_in_order() {
        assert_eq!(
            press(KeyCode::F(6), KeyModifiers::NONE),
            Some(Key::Function(FunctionKey::Hiragana))
        );
        assert_eq!(
            press(KeyCode::F(10), KeyModifiers::NONE),
            Some(Key::Function(FunctionKey::HalfAlphanumeric))
        );
    }
}
