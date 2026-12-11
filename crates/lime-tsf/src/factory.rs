//! `IClassFactory` handing out `LimeTextService` instances.

use std::ffi::c_void;

use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::core::{BOOL, GUID, IUnknown, Interface, Ref, Result, implement};

use crate::dll::{ObjectGuard, lock_server};
use crate::guard::guard;
use crate::service::LimeTextService;

#[implement(IClassFactory, Agile = false)]
pub struct ClassFactory {
    _guard: ObjectGuard,
}

impl ClassFactory {
    pub fn new() -> Self {
        Self {
            _guard: ObjectGuard::new(),
        }
    }
}

impl Default for ClassFactory {
    fn default() -> Self {
        Self::new()
    }
}

// The pointer parameters come from the fixed COM method signature, which the
// trait cannot mark `unsafe`; they are null-checked before use.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        guard(|| {
            if riid.is_null() || ppvobject.is_null() {
                return Err(E_POINTER.into());
            }
            unsafe { *ppvobject = std::ptr::null_mut() };
            // A text service is never aggregated; TSF creates it standalone.
            if punkouter.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let service: IUnknown = LimeTextService::new().into();
            unsafe { service.query(riid, ppvobject).ok() }
        })
    }

    fn LockServer(&self, flock: BOOL) -> Result<()> {
        guard(|| {
            lock_server(flock.as_bool());
            Ok(())
        })
    }
}
