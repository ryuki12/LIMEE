//! The character the active keyboard layout types for a key. A pure function of the
//! layout, the key and the keyboard state apart from the two reads in `typed_char`.
//!
//! The virtual key alone cannot say it: `Shift+2` is `@` on a US keyboard and `"`
//! on a JIS one, and the key right of `P` is `[` on one and `@` on the other.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardState, HKL, ToUnicodeEx,
};

const KEYBOARD_STATE_LEN: usize = 256;
/// `ToUnicodeEx` flag bit 2: leave the keyboard's dead-key state as it is. Without
/// it, merely asking would swallow the accent the application is waiting to combine.
const KEEP_KEYBOARD_STATE: u32 = 0x4;
const VK_PACKET: u32 = 0xE7;
const SCAN_CODE_MASK: isize = 0xFF;
const SCAN_CODE_SHIFT: u32 = 16;
/// A dead key or ligature can yield a few UTF-16 units; one character is all we take.
const BUFFER_UNITS: usize = 4;
const HKL_KIND_SHIFT: u32 = 28;
const INPUT_METHOD_KIND: u32 = 0xE;
/// The calling thread, whose layout `GetKeyboardLayout` reports.
const CURRENT_THREAD: u32 = 0;

pub type KeyboardState = [u8; KEYBOARD_STATE_LEN];

/// The single character `vk` types under `state` in `layout` (the thread's own when
/// `None`). `None` for a dead key, a key that types nothing, or one that types several.
pub fn char_for_key(
    layout: Option<HKL>,
    vk: u32,
    scan_code: u32,
    state: &KeyboardState,
) -> Option<char> {
    let mut buffer = [0u16; BUFFER_UNITS];
    // SAFETY: `state` is 256 bytes as the API requires and `buffer` outlives the call.
    let written = unsafe {
        ToUnicodeEx(
            vk,
            scan_code,
            state,
            &mut buffer,
            KEEP_KEYBOARD_STATE,
            layout,
        )
    };
    let units = usize::try_from(written).ok()?;
    let decoded = char::decode_utf16(buffer.get(..units)?.iter().copied());
    let mut chars = decoded.filter_map(Result::ok);
    let first = chars.next()?;
    chars.next().is_none().then_some(first)
}

/// An input method's own handle (`0xE0..`) names no keyboard layout, and translating
/// through it types nothing. The thread's active layout, which `None` selects, is the
/// real one underneath it.
fn real_layout(layout: HKL) -> Option<HKL> {
    let is_input_method = (layout.0 as usize as u32) >> HKL_KIND_SHIFT == INPUT_METHOD_KIND;
    (!is_input_method).then_some(layout)
}

/// What the key event (`vk` and the `lParam` of its message) types in the layout of the
/// calling thread.
pub fn typed_char(vk: u32, lparam: isize) -> Option<char> {
    if vk == VK_PACKET {
        return None;
    }
    let mut state = [0u8; KEYBOARD_STATE_LEN];
    // SAFETY: `state` is 256 bytes as the API requires.
    unsafe { GetKeyboardState(&mut state) }.ok()?;
    // SAFETY: no pointers involved.
    let layout = real_layout(unsafe { GetKeyboardLayout(CURRENT_THREAD) });
    let scan_code = (lparam >> SCAN_CODE_SHIFT) & SCAN_CODE_MASK;
    char_for_key(layout, vk, u32::try_from(scan_code).ok()?, &state)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardLayoutList, GetKeyboardType, KLF_NOTELLSHELL, LoadKeyboardLayoutW,
        UnloadKeyboardLayout,
    };
    use windows::core::w;

    use super::*;

    const JAPANESE_KEYBOARD: i32 = 7;
    const JIS_106_SUBTYPE: i32 = 2;
    const VK_SHIFT: usize = 0x10;
    const KEY_DOWN: u8 = 0x80;

    /// Loading and unloading a layout is process-wide, so tests take turns.
    static LAYOUTS: Mutex<()> = Mutex::new(());

    fn loaded() -> Vec<HKL> {
        // SAFETY: a null list asks for the count only.
        let count = unsafe { GetKeyboardLayoutList(None) };
        let mut list = vec![HKL::default(); usize::try_from(count).unwrap_or(0)];
        // SAFETY: `list` has room for `count` handles.
        unsafe { GetKeyboardLayoutList(Some(&mut list)) };
        list
    }

    /// Runs `check` with the layout `klid` loaded, and leaves the process's list of
    /// layouts as it was. A machine that cannot load the layout skips the check.
    fn with_layout(klid: windows::core::PCWSTR, check: impl FnOnce(HKL)) {
        let _turn = LAYOUTS.lock().unwrap_or_else(|e| e.into_inner());
        let before = loaded();
        // SAFETY: `klid` is a NUL-terminated literal.
        let Ok(layout) = (unsafe { LoadKeyboardLayoutW(klid, KLF_NOTELLSHELL) }) else {
            eprintln!("keyboard layout not available here; skipped");
            return;
        };
        check(layout);
        if !before.contains(&layout) {
            // SAFETY: the handle was loaded just above and nothing uses it any more.
            let _ = unsafe { UnloadKeyboardLayout(layout) };
        }
    }

    /// Layout 00000411 takes its key positions from the machine's keyboard hardware: on
    /// a 101-key machine it types the US positions. The hardware type is asked of the
    /// driver, not inferred from the characters, so a wrong position cannot excuse
    /// itself.
    fn has_jis_keyboard() -> bool {
        // SAFETY: no pointers involved.
        let (kind, subtype) = unsafe { (GetKeyboardType(0), GetKeyboardType(1)) };
        (kind, subtype) == (JAPANESE_KEYBOARD, JIS_106_SUBTYPE)
    }

    fn typed(layout: HKL, vk: u32, shift: bool) -> Option<char> {
        let mut state = [0u8; KEYBOARD_STATE_LEN];
        if shift {
            state[VK_SHIFT] = KEY_DOWN;
        }
        char_for_key(Some(layout), vk, 0, &state)
    }

    fn assert_typed(layout: HKL, keys: &[(u32, bool, char)]) {
        for &(vk, shift, expected) in keys {
            let got = typed(layout, vk, shift);
            assert_eq!(got, Some(expected), "vk {vk:#x} shift {shift}");
        }
    }

    #[test]
    fn an_input_method_handle_is_not_a_layout() {
        for raw in [0xE001_0411_u32, 0xE020_0411] {
            let handle = HKL(raw as i32 as isize as *mut core::ffi::c_void);
            assert_eq!(real_layout(handle), None, "{raw:#x}");
        }
        for raw in [0x0411_0411_u32, 0x0409_0409] {
            let handle = HKL(raw as i32 as isize as *mut core::ffi::c_void);
            assert_eq!(real_layout(handle), Some(handle), "{raw:#x}");
        }
    }

    #[test]
    fn the_thread_layout_serves_when_none_is_given() {
        let mut state = [0u8; KEYBOARD_STATE_LEN];
        state[VK_SHIFT] = KEY_DOWN;
        // SAFETY: no pointers involved.
        let own = unsafe { GetKeyboardLayout(CURRENT_THREAD) };
        assert_eq!(
            char_for_key(None, 0x32, 0, &state),
            char_for_key(Some(own), 0x32, 0, &state)
        );
    }

    #[test]
    fn a_us_keyboard_types_its_symbols() {
        with_layout(w!("00000409"), |us| {
            assert_typed(
                us,
                &[
                    (0xBF, true, '?'),
                    (0xBF, false, '/'),
                    (0xDB, false, '['),
                    (0xDD, false, ']'),
                    (0xC0, true, '~'),
                    (0xC0, false, '`'),
                    (0xDE, false, '\''),
                    (0xDE, true, '"'),
                    (0xDC, false, '\\'),
                    (0xDC, true, '|'),
                    (0x31, true, '!'),
                    (0x32, true, '@'),
                    (0x36, true, '^'),
                    (0x37, true, '&'),
                    (0x38, true, '*'),
                    (0x39, true, '('),
                    (0x30, true, ')'),
                    (0xBD, true, '_'),
                    (0xBB, false, '='),
                    (0xBB, true, '+'),
                    (0xBA, true, ':'),
                    (0xBA, false, ';'),
                ],
            );
        });
    }

    #[test]
    fn a_jis_keyboard_types_its_symbols() {
        with_layout(w!("00000411"), |jis| {
            if !has_jis_keyboard() {
                assert_typed(jis, &[(0x32, true, '@')]);
                return;
            }
            assert_typed(
                jis,
                &[
                    (0x32, true, '"'),
                    (0x36, true, '&'),
                    (0x37, true, '\''),
                    (0x38, true, '('),
                    (0x39, true, ')'),
                    (0xBD, true, '='),
                    (0xDE, false, '^'),
                    (0xDE, true, '~'),
                    (0xC0, false, '@'),
                    (0xC0, true, '`'),
                    (0xDB, false, '['),
                    (0xDD, false, ']'),
                    (0xBB, false, ';'),
                    (0xBB, true, '+'),
                    (0xBA, false, ':'),
                    (0xBA, true, '*'),
                    (0xBF, true, '?'),
                ],
            );
        });
    }

    #[test]
    fn both_backslash_keys_of_a_jis_keyboard_type_a_backslash() {
        with_layout(w!("00000411"), |jis| {
            if !has_jis_keyboard() {
                let keys = [(0xDC, false), (0xE2, false), (0xDC, true), (0xE2, true)];
                let expected = ['\\', '\\', '|', '|'];
                for ((vk, shift), want) in keys.into_iter().zip(expected) {
                    assert_eq!(
                        typed(jis, vk, shift),
                        Some(want),
                        "vk {vk:#x} shift {shift}"
                    );
                }
                return;
            }
            assert_typed(
                jis,
                &[
                    // The yen key, and the ろ key beside the right Shift.
                    (0xDC, false, '\\'),
                    (0xE2, false, '\\'),
                    (0xDC, true, '|'),
                    (0xE2, true, '_'),
                ],
            );
        });
    }

    #[test]
    fn a_dead_key_types_nothing_and_stays_pending() {
        with_layout(w!("00020409"), |international| {
            assert_eq!(typed(international, 0xDE, false), None);
            assert_eq!(typed(international, 0x41, false), Some('a'));
        });
    }

    #[test]
    fn a_key_that_types_nothing_gives_none() {
        with_layout(w!("00000409"), |us| {
            assert_eq!(typed(us, 0x70, false), None);
            assert_eq!(typed(us, 0x25, false), None);
        });
    }
}
