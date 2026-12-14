//! DLL entry point, exported COM functions and the object/lock counters that
//! back `DllCanUnloadNow`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, E_POINTER, HINSTANCE, HMODULE, S_FALSE, S_OK, TRUE,
};
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;
use windows::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows::core::{BOOL, GUID, HRESULT, Interface};

use crate::candidate_window::unregister_class;
use crate::factory::ClassFactory;
use crate::guard::{guard, guard_hresult};
use crate::guids::CLSID_LIME;
use crate::refine_window;
use crate::registry;

static MODULE: AtomicIsize = AtomicIsize::new(0);
static OBJECT_COUNT: AtomicUsize = AtomicUsize::new(0);
static LOCK_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Handle of this DLL, needed to look up its own path at registration time.
pub fn module_handle() -> HMODULE {
    HMODULE(MODULE.load(Ordering::Acquire) as *mut c_void)
}

/// The DLL may be unloaded only when no COM object or server lock is alive.
pub fn can_unload(objects: usize, locks: usize) -> bool {
    objects == 0 && locks == 0
}

pub fn lock_server(lock: bool) {
    if lock {
        LOCK_COUNT.fetch_add(1, Ordering::AcqRel);
    } else {
        LOCK_COUNT.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Keeps `DllCanUnloadNow` honest: embed one in every COM object this DLL hands out.
pub struct ObjectGuard;

impl ObjectGuard {
    pub fn new() -> Self {
        OBJECT_COUNT.fetch_add(1, Ordering::AcqRel);
        ObjectGuard
    }
}

impl Default for ObjectGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ObjectGuard {
    fn drop(&mut self) {
        OBJECT_COUNT.fetch_sub(1, Ordering::AcqRel);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(hinst: HINSTANCE, reason: u32, reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(hinst.0 as isize, Ordering::Release);
        // Best effort: thread notifications are of no use to this DLL.
        let _ = unsafe { DisableThreadLibraryCalls(HMODULE(hinst.0)) };
    }
    // A non-null `reserved` means the process is terminating, and Windows
    // removes its window classes itself; only a real unload needs this.
    if reason == DLL_PROCESS_DETACH && reserved.is_null() {
        unregister_class();
        refine_window::unregister_class();
    }
    TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    // When in doubt the DLL stays loaded.
    guard(|| {
        let objects = OBJECT_COUNT.load(Ordering::Acquire);
        let locks = LOCK_COUNT.load(Ordering::Acquire);
        Ok(if can_unload(objects, locks) {
            S_OK
        } else {
            S_FALSE
        })
    })
    .unwrap_or(S_FALSE)
}

/// # Safety
/// `rclsid`, `riid` and `ppv` must be valid pointers as required by COM.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    guard(|| {
        if rclsid.is_null() || riid.is_null() || ppv.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *ppv = std::ptr::null_mut() };
        if unsafe { *rclsid } != CLSID_LIME {
            return Err(CLASS_E_CLASSNOTAVAILABLE.into());
        }
        let factory: IClassFactory = ClassFactory::new().into();
        unsafe { factory.query(riid, ppv).ok() }
    })
    .into()
}

#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    guard_hresult(registry::register_server)
}

#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    guard_hresult(registry::unregister_server)
}

#[cfg(test)]
mod tests {
    use super::can_unload;

    #[test]
    fn unloads_only_when_idle() {
        assert!(can_unload(0, 0));
        assert!(!can_unload(1, 0));
        assert!(!can_unload(0, 1));
        assert!(!can_unload(2, 3));
    }
}
