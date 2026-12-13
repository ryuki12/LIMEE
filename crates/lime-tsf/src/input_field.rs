//! Fields the IME must leave alone: password boxes and anywhere the
//! application has switched the keyboard off. Reading the state is the only
//! COM work here; the decisions are plain functions so they can be tested.
//!
//! Every read fails open: when the state cannot be read (the application
//! publishes no input scope, a synchronous read session is refused) the field
//! counts as ordinary. An IME that stops working in normal fields is worse than
//! one that misses an exotic password box.

use std::cell::Cell;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UI4};
use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED, GUID_PROP_INPUTSCOPE,
    IS_ALPHANUMERIC_PIN, IS_ALPHANUMERIC_PIN_SET, IS_NUMERIC_PASSWORD, IS_NUMERIC_PIN, IS_PASSWORD,
    ITfCompartmentMgr, ITfContext, ITfEditSession, ITfEditSession_Impl, ITfInputScope, ITfRange,
    InputScope, TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_DEFAULT_SELECTION, TF_ES_READ, TF_ES_SYNC,
    TF_SELECTION,
};
use windows::core::{GUID, IUnknown, Interface, Result, implement};

use crate::guard::guard;
use crate::state::StaOnly;

/// Input scopes that mean "what is typed here is a secret".
const SECRET_SCOPES: [i32; 5] = [
    IS_PASSWORD.0,
    IS_NUMERIC_PASSWORD.0,
    IS_NUMERIC_PIN.0,
    IS_ALPHANUMERIC_PIN.0,
    IS_ALPHANUMERIC_PIN_SET.0,
];

/// Compartments the application sets on a context to say "no text service here".
const KEYBOARD_OFF: [GUID; 2] = [
    GUID_COMPARTMENT_KEYBOARD_DISABLED,
    GUID_COMPARTMENT_EMPTYCONTEXT,
];

/// Whether any of `scopes` marks the field as holding a secret.
pub fn has_secret_scope(scopes: &[i32]) -> bool {
    scopes.iter().any(|scope| SECRET_SCOPES.contains(scope))
}

/// Whether a cached answer for the field may be used instead of reading again.
/// A browser keeps one context across fields, so the same context says
/// nothing about the field; only a running composition pins it, because the
/// composition cannot move to another field without ending.
pub fn cache_is_fresh(composing: bool, same_context: bool) -> bool {
    composing && same_context
}

/// The last input-scope answer and the context it was read from. Holding the
/// context keeps its address from being reused by a different one.
#[derive(Default)]
pub struct FieldCache {
    entry: Option<(ITfContext, bool)>,
}

impl FieldCache {
    pub fn lookup(&self, context: &ITfContext, composing: bool) -> Option<bool> {
        let (cached, secret) = self.entry.as_ref()?;
        cache_is_fresh(composing, cached == context).then_some(*secret)
    }

    pub fn store(&mut self, context: &ITfContext, secret: bool) {
        self.entry = Some((context.clone(), secret));
    }

    pub fn clear(&mut self) {
        self.entry = None;
    }
}

fn variant_is_nonzero(value: &VARIANT) -> bool {
    // SAFETY: `vt` names the union member that is valid to read.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        match inner.vt {
            VT_I4 => inner.Anonymous.lVal != 0,
            VT_UI4 => inner.Anonymous.ulVal != 0,
            // An unset compartment is VT_EMPTY: the application never switched anything off.
            _ => false,
        }
    }
}

fn compartment_is_set(manager: &ITfCompartmentMgr, guid: &GUID) -> bool {
    // SAFETY: COM calls on interfaces held by the caller; arguments outlive the call.
    unsafe { manager.GetCompartment(guid).and_then(|c| c.GetValue()) }
        .is_ok_and(|value| variant_is_nonzero(&value))
}

fn any_compartment_set(manager: &ITfCompartmentMgr) -> bool {
    KEYBOARD_OFF
        .iter()
        .any(|guid| compartment_is_set(manager, guid))
}

/// Whether the application disabled the keyboard for `context`. Read on every
/// call: it is a cheap in-process lookup and needs no edit session.
pub fn keyboard_off(context: &ITfContext) -> bool {
    context
        .cast::<ITfCompartmentMgr>()
        .is_ok_and(|manager| any_compartment_set(&manager))
}

/// The scopes carried by the `GUID_PROP_INPUTSCOPE` value.
fn scopes_in(value: &VARIANT) -> Result<Vec<i32>> {
    // Not an object (VT_EMPTY): the application publishes no scope for this spot.
    let Ok(unknown) = IUnknown::try_from(value) else {
        return Ok(Vec::new());
    };
    let scope: ITfInputScope = unknown.cast()?;
    let mut list: *mut InputScope = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: COM call on a live interface; the out pointers outlive the call.
    unsafe { scope.GetInputScopes(&mut list, &mut count)? };
    if list.is_null() {
        return Ok(Vec::new());
    }
    // SAFETY: on success `list` points to `count` entries, allocated for us.
    let scopes = unsafe { std::slice::from_raw_parts(list, count as usize) }
        .iter()
        .map(|scope| scope.0)
        .collect();
    // SAFETY: the callee allocated `list` with CoTaskMemAlloc and we own it now.
    unsafe { CoTaskMemFree(Some(list as *const c_void)) };
    Ok(scopes)
}

/// Where to read the scope: the selection, or the start of the document.
fn probe_range(context: &ITfContext, ec: u32) -> Result<ITfRange> {
    let mut selection = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    // SAFETY: TSF call inside an edit session; the out pointers outlive the call.
    let selected =
        unsafe { context.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched) };
    let [first] = selection;
    let range = ManuallyDrop::into_inner(first.range);
    match (selected, range) {
        (Ok(()), Some(range)) if fetched > 0 => Ok(range),
        // SAFETY: TSF call on a live context, made inside an edit session.
        _ => unsafe { context.GetStart(ec) },
    }
}

fn secret_at(context: &ITfContext, ec: u32) -> Result<bool> {
    // SAFETY: TSF calls on a live context, made inside an edit session.
    let property = unsafe { context.GetAppProperty(&GUID_PROP_INPUTSCOPE)? };
    let range = probe_range(context, ec)?;
    // SAFETY: as above.
    let value = unsafe { property.GetValue(ec, &range)? };
    Ok(has_secret_scope(&scopes_in(&value)?))
}

#[implement(ITfEditSession, Agile = false)]
struct ReadScopes {
    context: StaOnly<ITfContext>,
    answer: StaOnly<Rc<Cell<Option<bool>>>>,
}

impl ITfEditSession_Impl for ReadScopes_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        let secret = guard(|| secret_at(&self.context, ec))?;
        self.answer.set(Some(secret));
        Ok(())
    }
}

/// Reads the input scope of the field `context` is showing: `Some(true)` for a
/// password or PIN field, `None` if it could not be read.
pub fn read_secret(context: &ITfContext, client_id: u32) -> Option<bool> {
    let answer = Rc::new(Cell::new(None));
    let session: ITfEditSession = ReadScopes {
        context: StaOnly(context.clone()),
        answer: StaOnly(Rc::clone(&answer)),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0);
    // SAFETY: TSF call on a live context; the session outlives the call.
    // Not asynchronous on refusal: the answer is needed before this key goes on.
    // A refusal leaves `answer` empty, which callers treat as an ordinary field.
    let _ = unsafe { context.RequestEditSession(client_id, &session, flags) };
    answer.get()
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::E_NOTIMPL;
    use windows::Win32::System::Com::{CoTaskMemAlloc, IEnumGUID};
    use windows::Win32::UI::TextServices::{
        ITfCompartment, ITfCompartment_Impl, ITfCompartmentMgr_Impl, ITfInputScope_Impl,
    };
    use windows::core::BSTR;

    use super::*;

    #[test]
    fn every_password_and_pin_scope_is_secret() {
        for scope in SECRET_SCOPES {
            assert!(has_secret_scope(&[scope]), "scope {scope}");
        }
        assert!(has_secret_scope(&[0, IS_PASSWORD.0, 1]));
    }

    #[test]
    fn ordinary_scopes_are_not_secret() {
        assert!(!has_secret_scope(&[]));
        // IS_DEFAULT, IS_URL, IS_EMAIL_USERNAME, IS_NUMBER.
        assert!(!has_secret_scope(&[0, 1, 5, 29]));
    }

    #[test]
    fn a_cached_answer_is_used_only_inside_a_composition_of_the_same_context() {
        assert!(cache_is_fresh(true, true));
        assert!(!cache_is_fresh(true, false));
        assert!(!cache_is_fresh(false, true));
        assert!(!cache_is_fresh(false, false));
    }

    #[implement(ITfCompartment)]
    struct FakeCompartment(Option<i32>);

    impl ITfCompartment_Impl for FakeCompartment_Impl {
        fn SetValue(&self, _tid: u32, _value: *const VARIANT) -> Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn GetValue(&self) -> Result<VARIANT> {
            Ok(self.0.map_or_else(VARIANT::default, VARIANT::from))
        }
    }

    /// Holds a value for each listed compartment; every other one is unset.
    #[implement(ITfCompartmentMgr)]
    struct FakeCompartments(Vec<(GUID, i32)>);

    impl ITfCompartmentMgr_Impl for FakeCompartments_Impl {
        fn GetCompartment(&self, guid: *const GUID) -> Result<ITfCompartment> {
            // SAFETY: the caller passes a valid GUID pointer.
            let guid = unsafe { *guid };
            let value = self.0.iter().find(|(g, _)| *g == guid).map(|(_, v)| *v);
            Ok(FakeCompartment(value).into())
        }

        fn ClearCompartment(&self, _tid: u32, _guid: *const GUID) -> Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn EnumCompartments(&self) -> Result<IEnumGUID> {
            Err(E_NOTIMPL.into())
        }
    }

    fn compartments(set: &[(GUID, i32)]) -> ITfCompartmentMgr {
        FakeCompartments(set.to_vec()).into()
    }

    #[test]
    fn a_disabled_keyboard_or_an_empty_context_switches_the_ime_off() {
        let disabled = compartments(&[(GUID_COMPARTMENT_KEYBOARD_DISABLED, 1)]);
        assert!(any_compartment_set(&disabled));
        let empty = compartments(&[(GUID_COMPARTMENT_EMPTYCONTEXT, 1)]);
        assert!(any_compartment_set(&empty));
    }

    #[test]
    fn unset_or_zero_compartments_leave_the_ime_on() {
        assert!(!any_compartment_set(&compartments(&[])));
        let zero = compartments(&[
            (GUID_COMPARTMENT_KEYBOARD_DISABLED, 0),
            (GUID_COMPARTMENT_EMPTYCONTEXT, 0),
        ]);
        assert!(!any_compartment_set(&zero));
    }

    #[implement(ITfInputScope)]
    struct FakeScopes(Vec<i32>);

    impl ITfInputScope_Impl for FakeScopes_Impl {
        fn GetInputScopes(&self, out: *mut *mut InputScope, count: *mut u32) -> Result<()> {
            let bytes = self.0.len() * size_of::<InputScope>();
            // SAFETY: the caller passes valid out pointers; the buffer is sized for the copy.
            unsafe {
                let buffer = CoTaskMemAlloc(bytes.max(1)).cast::<i32>();
                std::ptr::copy_nonoverlapping(self.0.as_ptr(), buffer, self.0.len());
                *out = buffer.cast();
                *count = self.0.len() as u32;
            }
            Ok(())
        }

        fn GetPhrase(&self, _p: *mut *mut BSTR, _count: *mut u32) -> Result<()> {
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

    fn scope_value(scopes: &[i32]) -> VARIANT {
        let scope: ITfInputScope = FakeScopes(scopes.to_vec()).into();
        VARIANT::from(IUnknown::from(scope))
    }

    #[test]
    fn scopes_are_read_out_of_the_property_value() {
        let value = scope_value(&[0, IS_PASSWORD.0]);
        assert_eq!(scopes_in(&value).unwrap(), vec![0, IS_PASSWORD.0]);
        assert!(has_secret_scope(&scopes_in(&value).unwrap()));
        assert!(!has_secret_scope(&scopes_in(&scope_value(&[1])).unwrap()));
    }

    #[test]
    fn a_field_without_a_published_scope_is_ordinary() {
        assert!(scopes_in(&VARIANT::default()).unwrap().is_empty());
        assert!(scopes_in(&scope_value(&[])).unwrap().is_empty());
    }
}
