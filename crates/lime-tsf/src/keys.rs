//! Pure key classification. Kept free of COM so it can be unit-tested; the
//! service only gathers the modifier state and acts on the decision.

/// Virtual-key codes used here, spelled out so this module needs no Win32 types.
const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_CAPITAL: u32 = 0x14;
const VK_ESCAPE: u32 = 0x1B;
const VK_A: u32 = 0x41;
const VK_Z: u32 = 0x5A;
const VK_LSHIFT: u32 = 0xA0;
const VK_RMENU: u32 = 0xA5;
const VK_OEM_COMMA: u32 = 0xBC;
const VK_OEM_MINUS: u32 = 0xBD;
const VK_OEM_PERIOD: u32 = 0xBE;

/// Snapshot of the modifier keys at the time of the key event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl Modifiers {
    fn any(self) -> bool {
        self.shift || self.ctrl || self.alt
    }
}

/// What the engine should do with a key the service consumes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Char(char),
    Backspace,
    Commit,
    Cancel,
}

/// What the service should do with a key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyDecision {
    /// Consume the key and apply the action.
    Eat(KeyAction),
    /// Commit the current composition, then let the key reach the application.
    /// Otherwise arrows, Space and the like would move the caret away from a
    /// composition that is still open.
    CommitAndPass,
    /// Not ours.
    Pass,
}

fn is_modifier_key(vk: u32) -> bool {
    matches!(vk, VK_SHIFT | VK_CONTROL | VK_MENU | VK_CAPITAL) || (VK_LSHIFT..=VK_RMENU).contains(&vk)
}

fn char_for_key(vk: u32) -> Option<char> {
    match vk {
        VK_A..=VK_Z => char::from_u32(vk - VK_A + u32::from('a')),
        VK_OEM_MINUS => Some('-'),
        VK_OEM_COMMA => Some(','),
        VK_OEM_PERIOD => Some('.'),
        _ => None,
    }
}

/// Decides what to do with a key press given the composition state.
pub fn classify_key(vk: u32, mods: Modifiers, composing: bool) -> KeyDecision {
    // A bare modifier press must not end a composition (Shift is held before
    // typing a capital, Ctrl before a shortcut).
    if is_modifier_key(vk) {
        return KeyDecision::Pass;
    }
    if !mods.any()
        && let Some(c) = char_for_key(vk)
    {
        return KeyDecision::Eat(KeyAction::Char(c));
    }
    if !composing {
        return KeyDecision::Pass;
    }
    if mods.any() {
        return KeyDecision::CommitAndPass;
    }
    match vk {
        VK_BACK => KeyDecision::Eat(KeyAction::Backspace),
        VK_RETURN => KeyDecision::Eat(KeyAction::Commit),
        VK_ESCAPE => KeyDecision::Eat(KeyAction::Cancel),
        _ => KeyDecision::CommitAndPass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers { shift: false, ctrl: false, alt: false };
    const SHIFT: Modifiers = Modifiers { shift: true, ctrl: false, alt: false };
    const CTRL: Modifiers = Modifiers { shift: false, ctrl: true, alt: false };
    const ALT: Modifiers = Modifiers { shift: false, ctrl: false, alt: true };

    #[test]
    fn letters_become_lowercase_chars_in_any_state() {
        assert_eq!(classify_key(0x41, NONE, false), KeyDecision::Eat(KeyAction::Char('a')));
        assert_eq!(classify_key(0x5A, NONE, true), KeyDecision::Eat(KeyAction::Char('z')));
        assert_eq!(classify_key(0x4B, NONE, false), KeyDecision::Eat(KeyAction::Char('k')));
    }

    #[test]
    fn punctuation_keys_map_to_romaji_chars() {
        assert_eq!(classify_key(0xBD, NONE, false), KeyDecision::Eat(KeyAction::Char('-')));
        assert_eq!(classify_key(0xBC, NONE, false), KeyDecision::Eat(KeyAction::Char(',')));
        assert_eq!(classify_key(0xBE, NONE, false), KeyDecision::Eat(KeyAction::Char('.')));
    }

    #[test]
    fn modified_letters_are_not_eaten_outside_composition() {
        assert_eq!(classify_key(0x41, SHIFT, false), KeyDecision::Pass);
        assert_eq!(classify_key(0x43, CTRL, false), KeyDecision::Pass);
        assert_eq!(classify_key(0x58, ALT, false), KeyDecision::Pass);
        assert_eq!(classify_key(0xBD, SHIFT, false), KeyDecision::Pass);
    }

    #[test]
    fn modified_keys_commit_a_running_composition() {
        assert_eq!(classify_key(0x41, SHIFT, true), KeyDecision::CommitAndPass);
        assert_eq!(classify_key(0x43, CTRL, true), KeyDecision::CommitAndPass);
        assert_eq!(classify_key(0x0D, ALT, true), KeyDecision::CommitAndPass);
    }

    #[test]
    fn editing_keys_are_eaten_only_while_composing() {
        assert_eq!(classify_key(0x08, NONE, true), KeyDecision::Eat(KeyAction::Backspace));
        assert_eq!(classify_key(0x0D, NONE, true), KeyDecision::Eat(KeyAction::Commit));
        assert_eq!(classify_key(0x1B, NONE, true), KeyDecision::Eat(KeyAction::Cancel));
        assert_eq!(classify_key(0x08, NONE, false), KeyDecision::Pass);
        assert_eq!(classify_key(0x0D, NONE, false), KeyDecision::Pass);
        assert_eq!(classify_key(0x1B, NONE, false), KeyDecision::Pass);
    }

    #[test]
    fn other_keys_commit_while_composing_and_pass_otherwise() {
        for vk in [0x20, 0x25, 0x26, 0x27, 0x28, 0x30, 0x70] {
            assert_eq!(classify_key(vk, NONE, true), KeyDecision::CommitAndPass, "vk {vk:#x}");
            assert_eq!(classify_key(vk, NONE, false), KeyDecision::Pass, "vk {vk:#x}");
        }
    }

    #[test]
    fn bare_modifier_presses_never_end_a_composition() {
        for vk in [0x10, 0x11, 0x12, 0x14, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5] {
            assert_eq!(classify_key(vk, SHIFT, true), KeyDecision::Pass, "vk {vk:#x}");
            assert_eq!(classify_key(vk, NONE, true), KeyDecision::Pass, "vk {vk:#x}");
        }
    }
}
