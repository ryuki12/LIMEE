//! What a password box tells TSF: an input scope of `IS_PASSWORD`, offered through the
//! text store's attribute calls.

use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::System::Com::CoTaskMemAlloc;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::TextServices::{
    GUID_PROP_INPUTSCOPE, IS_PASSWORD, ITfInputScope, ITfInputScope_Impl, InputScope, TS_ATTRVAL,
};
use windows::core::{BSTR, IUnknown, Result, implement};

#[implement(ITfInputScope)]
struct Password;

impl ITfInputScope_Impl for Password_Impl {
    fn GetInputScopes(&self, scopes: *mut *mut InputScope, count: *mut u32) -> Result<()> {
        // SAFETY: TSF passes valid out pointers and frees the list with `CoTaskMemFree`.
        unsafe {
            let list = CoTaskMemAlloc(size_of::<InputScope>()).cast::<InputScope>();
            *list = IS_PASSWORD;
            *scopes = list;
            *count = 1;
        }
        Ok(())
    }

    fn GetPhrase(&self, _phrases: *mut *mut BSTR, _count: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetRegularExpression(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetSRGS(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetXML(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
}

/// The attribute a password box publishes.
pub fn password_attribute() -> TS_ATTRVAL {
    let scope: IUnknown = ITfInputScope::from(Password).into();
    TS_ATTRVAL {
        idAttr: GUID_PROP_INPUTSCOPE,
        dwOverlapId: 0,
        varValue: VARIANT::from(scope),
    }
}
