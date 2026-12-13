//! COM class registration and TSF profile/category registration.
//!
//! Registration runs from `DllRegisterServer`, i.e. inside `regsvr32` with
//! administrator rights. Failures are returned as they are; a half-finished
//! registration is cleaned up by `unregister_server`, which keeps going after
//! an error so that as much as possible is removed.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
    GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    ITfCategoryMgr, ITfInputProcessorProfileMgr,
};
use windows::core::{Error, GUID, HSTRING, Result};

use crate::dll::module_handle;
use crate::guids::{
    CLSID_LIME, GUID_LIME_PROFILE, LANGID_JAPANESE, SERVICE_NAME, guid_to_registry_string,
};

/// Keyboard TIP, plus the two capabilities Windows 8+ requires before it shows
/// a TIP in Store apps and on the taskbar input indicator, and the display
/// attribute provider category so applications can ask how to underline.
const CATEGORIES: [GUID; 4] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

/// The profile icon is the first icon resource of the DLL, as Microsoft IME does.
const PROFILE_ICON_INDEX: u32 = 0;

/// Long enough for any path Windows loads a DLL from; truncation is an error.
const PATH_BUFFER_LEN: usize = 32 * 1024;

pub fn clsid_key_path() -> String {
    format!("CLSID\\{}", guid_to_registry_string(&CLSID_LIME))
}

/// `REG_SZ` payload: UTF-16 little endian with the terminating NUL.
pub fn to_reg_sz_bytes(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

struct RegKey(HKEY);

impl RegKey {
    fn create(parent: HKEY, subkey: &str) -> Result<Self> {
        let mut key = HKEY::default();
        unsafe {
            RegCreateKeyExW(
                parent,
                &HSTRING::from(subkey),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut key,
                None,
            )
            .ok()?;
        }
        Ok(Self(key))
    }

    /// Sets a string value; `None` names the key's default value.
    fn set_string(&self, name: Option<&str>, value: &str) -> Result<()> {
        let name = HSTRING::from(name.unwrap_or(""));
        let data = to_reg_sz_bytes(value);
        unsafe { RegSetValueExW(self.0, &name, None, REG_SZ, Some(&data)).ok() }
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        // Nothing useful can be done if closing fails.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Balances `CoInitializeEx`. `regsvr32` already initializes OLE, so this
/// normally only bumps a refcount, but other hosts of `DllRegisterServer`
/// may not.
struct ComApartment {
    initialized: bool,
}

impl ComApartment {
    fn enter() -> Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr == RPC_E_CHANGED_MODE {
            // The thread is already in another apartment model, which is fine.
            return Ok(Self { initialized: false });
        }
        hr.ok()?;
        Ok(Self { initialized: true })
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

pub(crate) fn module_path() -> Result<String> {
    let mut buffer = vec![0u16; PATH_BUFFER_LEN];
    let len = unsafe { GetModuleFileNameW(Some(module_handle()), &mut buffer) } as usize;
    if len == 0 {
        return Err(Error::from_thread());
    }
    if len >= buffer.len() {
        return Err(Error::from(
            windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER,
        ));
    }
    Ok(String::from_utf16_lossy(&buffer[..len]))
}

fn write_com_registration(dll_path: &str) -> Result<()> {
    let clsid = RegKey::create(HKEY_CLASSES_ROOT, &clsid_key_path())?;
    clsid.set_string(None, SERVICE_NAME)?;
    let server = RegKey::create(
        HKEY_CLASSES_ROOT,
        &format!("{}\\InprocServer32", clsid_key_path()),
    )?;
    server.set_string(None, dll_path)?;
    server.set_string(Some("ThreadingModel"), "Apartment")
}

fn register_profile(icon_file: &str) -> Result<()> {
    let profiles: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)? };
    let description: Vec<u16> = SERVICE_NAME.encode_utf16().collect();
    let icon_file: Vec<u16> = icon_file.encode_utf16().collect();
    unsafe {
        profiles.RegisterProfile(
            &CLSID_LIME,
            LANGID_JAPANESE,
            &GUID_LIME_PROFILE,
            &description,
            &icon_file,
            PROFILE_ICON_INDEX,
            HKL::default(),
            0,
            true,
            0,
        )
    }
}

fn register_categories() -> Result<()> {
    let manager: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)? };
    for category in &CATEGORIES {
        unsafe { manager.RegisterCategory(&CLSID_LIME, category, &CLSID_LIME)? };
    }
    Ok(())
}

pub fn register_server() -> Result<()> {
    let dll_path = module_path()?;
    let _apartment = ComApartment::enter()?;
    write_com_registration(&dll_path)?;
    register_profile(&dll_path)?;
    register_categories()
}

fn unregister_categories() -> Result<()> {
    let manager: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)? };
    let mut first_error = Ok(());
    for category in CATEGORIES.iter().rev() {
        let result = unsafe { manager.UnregisterCategory(&CLSID_LIME, category, &CLSID_LIME) };
        first_error = first_error.and(result);
    }
    first_error
}

fn unregister_profile() -> Result<()> {
    let profiles: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)? };
    unsafe { profiles.UnregisterProfile(&CLSID_LIME, LANGID_JAPANESE, &GUID_LIME_PROFILE, 0) }
}

fn delete_com_registration() -> Result<()> {
    let status = unsafe { RegDeleteTreeW(HKEY_CLASSES_ROOT, &HSTRING::from(clsid_key_path())) };
    // Already gone is the state we want.
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    status.ok()
}

/// Removes everything `register_server` created, in reverse order.
pub fn unregister_server() -> Result<()> {
    let _apartment = ComApartment::enter()?;
    let categories = unregister_categories();
    let profile = unregister_profile();
    let com = delete_com_registration();
    categories.and(profile).and(com)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clsid_key_path_is_under_clsid() {
        assert_eq!(
            clsid_key_path(),
            "CLSID\\{A588D3B8-A2C5-4153-893A-F2515BDA6B79}"
        );
    }

    #[test]
    fn reg_sz_is_utf16_le_with_terminator() {
        assert_eq!(
            to_reg_sz_bytes("LIME"),
            [b'L', 0, b'I', 0, b'M', 0, b'E', 0, 0, 0]
        );
        assert_eq!(to_reg_sz_bytes(""), [0, 0]);
    }

    /// Icon file names registered with TSF are resolved by the shell, so the
    /// binary itself must carry the icon; the test executable gets the same
    /// resource as the DLL.
    #[test]
    fn module_carries_profile_icon() {
        use windows::Win32::UI::Shell::ExtractIconExW;
        use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

        let mut buffer = vec![0u16; PATH_BUFFER_LEN];
        let len = unsafe { GetModuleFileNameW(None, &mut buffer) } as usize;
        assert!(len > 0 && len < buffer.len());
        buffer[len] = 0;
        let path = windows::core::PCWSTR(buffer.as_ptr());

        let mut small = HICON::default();
        let extracted =
            unsafe { ExtractIconExW(path, PROFILE_ICON_INDEX as i32, None, Some(&mut small), 1) };
        assert_eq!(extracted, 1, "no icon resource {PROFILE_ICON_INDEX}");
        // SAFETY: `small` was just returned by ExtractIconExW and is owned here.
        unsafe { DestroyIcon(small).unwrap() };
    }

    #[test]
    fn reg_sz_encodes_non_ascii_as_utf16() {
        assert_eq!(to_reg_sz_bytes("あ"), [0x42, 0x30, 0, 0]);
    }
}
