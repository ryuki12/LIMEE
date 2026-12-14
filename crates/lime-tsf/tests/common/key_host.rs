//! Stands in for the thread manager at the one call real TSF refuses an unregistered
//! text service: `AdviseKeyEventSink` answers `E_INVALIDARG` for a client that is not
//! a registered TIP, and registering one writes the registry. The service is handed
//! this object to activate with, keeps the key sink it advises, and the test calls
//! that sink exactly as TSF would. Everything else in the test is the real thing.

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{E_NOTIMPL, HWND, LPARAM, WPARAM};
use windows::Win32::UI::TextServices::{
    IEnumTfDocumentMgrs, IEnumTfFunctionProviders, ITfCompartmentMgr, ITfContext, ITfDocumentMgr,
    ITfFunctionProvider, ITfKeyEventSink, ITfKeystrokeMgr, ITfKeystrokeMgr_Impl, ITfThreadMgr,
    ITfThreadMgr_Impl, TF_PRESERVEDKEY,
};
use windows::core::{BOOL, BSTR, GUID, PCWSTR, Ref, Result, implement};

use super::text_store::Sta;

/// The sink the service advised, shared with the test.
pub type AdvisedSink = Rc<RefCell<Option<ITfKeyEventSink>>>;

#[implement(ITfThreadMgr, ITfKeystrokeMgr, Agile = false)]
pub struct KeyHost {
    sink: Sta<AdvisedSink>,
}

impl KeyHost {
    pub fn new(sink: AdvisedSink) -> Self {
        Self { sink: Sta(sink) }
    }
}

fn unsupported<T>() -> Result<T> {
    Err(E_NOTIMPL.into())
}

impl ITfKeystrokeMgr_Impl for KeyHost_Impl {
    fn AdviseKeyEventSink(&self, _tid: u32, sink: Ref<ITfKeyEventSink>, _fg: BOOL) -> Result<()> {
        *self.sink.borrow_mut() = Some(sink.ok()?.clone());
        Ok(())
    }

    fn UnadviseKeyEventSink(&self, _tid: u32) -> Result<()> {
        *self.sink.borrow_mut() = None;
        Ok(())
    }

    fn GetForeground(&self) -> Result<GUID> {
        unsupported()
    }

    fn TestKeyDown(&self, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        unsupported()
    }

    fn TestKeyUp(&self, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        unsupported()
    }

    fn KeyDown(&self, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        unsupported()
    }

    fn KeyUp(&self, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        unsupported()
    }

    fn GetPreservedKey(&self, _pic: Ref<ITfContext>, _key: *const TF_PRESERVEDKEY) -> Result<GUID> {
        unsupported()
    }

    fn IsPreservedKey(&self, _guid: *const GUID, _key: *const TF_PRESERVEDKEY) -> Result<BOOL> {
        unsupported()
    }

    fn PreserveKey(
        &self,
        _tid: u32,
        _guid: *const GUID,
        _key: *const TF_PRESERVEDKEY,
        _desc: &PCWSTR,
        _cch: u32,
    ) -> Result<()> {
        unsupported()
    }

    fn UnpreserveKey(&self, _guid: *const GUID, _key: *const TF_PRESERVEDKEY) -> Result<()> {
        unsupported()
    }

    fn SetPreservedKeyDescription(
        &self,
        _guid: *const GUID,
        _desc: &PCWSTR,
        _cch: u32,
    ) -> Result<()> {
        unsupported()
    }

    fn GetPreservedKeyDescription(&self, _guid: *const GUID) -> Result<BSTR> {
        unsupported()
    }

    fn SimulatePreservedKey(&self, _pic: Ref<ITfContext>, _guid: *const GUID) -> Result<BOOL> {
        unsupported()
    }
}

impl ITfThreadMgr_Impl for KeyHost_Impl {
    fn Activate(&self) -> Result<u32> {
        unsupported()
    }

    fn Deactivate(&self) -> Result<()> {
        unsupported()
    }

    fn CreateDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        unsupported()
    }

    fn EnumDocumentMgrs(&self) -> Result<IEnumTfDocumentMgrs> {
        unsupported()
    }

    fn GetFocus(&self) -> Result<ITfDocumentMgr> {
        unsupported()
    }

    fn SetFocus(&self, _doc: Ref<ITfDocumentMgr>) -> Result<()> {
        unsupported()
    }

    fn AssociateFocus(&self, _hwnd: HWND, _doc: Ref<ITfDocumentMgr>) -> Result<ITfDocumentMgr> {
        unsupported()
    }

    fn IsThreadFocus(&self) -> Result<BOOL> {
        unsupported()
    }

    fn GetFunctionProvider(&self, _clsid: *const GUID) -> Result<ITfFunctionProvider> {
        unsupported()
    }

    fn EnumFunctionProviders(&self) -> Result<IEnumTfFunctionProviders> {
        unsupported()
    }

    fn GetGlobalCompartment(&self) -> Result<ITfCompartmentMgr> {
        unsupported()
    }
}
