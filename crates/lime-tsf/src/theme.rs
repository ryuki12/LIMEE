//! Light or dark, as the user set it in Windows. Read on demand rather than
//! cached, because the setting changes while applications keep running.

use std::ffi::c_void;

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

const PERSONALIZE_KEY: windows::core::PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

fn read_flag(name: windows::core::PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `data` and `size` outlive the call and `size` is the byte size of `data`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PERSONALIZE_KEY,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast::<c_void>()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}

/// A missing value (older Windows, stripped images) means the light theme.
pub fn is_dark(light_theme_flag: Option<u32>) -> bool {
    light_theme_flag == Some(0)
}

/// Whether applications are set to the dark theme.
pub fn apps_use_dark_theme() -> bool {
    is_dark(read_flag(w!("AppsUseLightTheme")))
}

/// Whether the taskbar and system UI are set to the dark theme.
pub fn system_uses_dark_theme() -> bool {
    is_dark(read_flag(w!("SystemUsesLightTheme")))
}

#[cfg(test)]
mod tests {
    use super::is_dark;

    #[test]
    fn only_an_explicit_zero_means_dark() {
        assert!(is_dark(Some(0)));
        assert!(!is_dark(Some(1)));
        assert!(!is_dark(None));
    }
}
