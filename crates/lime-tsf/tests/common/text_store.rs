//! An in-memory text document that real TSF can drive: the smallest `ITextStoreACP`
//! that lets an input method compose, replace and commit text in it. It stands where
//! an application's text box would, so that the service under test runs against the
//! real thread manager, context and edit-session machinery.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::input_scope::password_attribute;
use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, E_POINTER, HWND, RECT};
use windows::Win32::UI::TextServices::{
    ITextStoreACP, ITextStoreACP_Impl, ITextStoreACPSink, TEXT_STORE_LOCK_FLAGS, TS_AE_END,
    TS_ATTRVAL, TS_E_NOLAYOUT, TS_E_SYNCHRONOUS, TS_IAS_QUERYONLY, TS_LF_SYNC, TS_RT_PLAIN,
    TS_RUNINFO, TS_S_ASYNC, TS_SELECTION_ACP, TS_SELECTIONSTYLE, TS_STATUS, TS_TEXTCHANGE,
};
use windows::core::{
    BOOL, GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement,
};

/// `#[implement]` wants `Send + Sync`; this object is made and used on one STA thread.
pub struct Sta<T>(pub T);
// SAFETY: only ever touched on the thread that made it (see the type documentation).
unsafe impl<T> Send for Sta<T> {}
// SAFETY: as above.
unsafe impl<T> Sync for Sta<T> {}

impl<T> std::ops::Deref for Sta<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

/// Told which lock is about to be granted.
type LockHook = Box<dyn Fn(u32)>;

/// The document, shared between the COM object and the test that reads it.
#[derive(Default)]
pub struct Document {
    text: RefCell<Vec<u16>>,
    selection: Cell<(i32, i32)>,
    locked: Cell<bool>,
    waiting: Cell<Option<u32>>,
    /// Whether the field publishes an input scope of password.
    secret: Cell<bool>,
    sink: RefCell<Option<ITextStoreACPSink>>,
    /// Run before each lock is granted: lets a test pump messages the way a host's
    /// own message loop would while the input method is in a call.
    before_lock: RefCell<Option<LockHook>>,
}

impl Document {
    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.text.borrow())
    }

    pub fn make_password_field(&self) {
        self.secret.set(true);
    }

    pub fn before_each_lock(&self, hook: impl Fn(u32) + 'static) {
        *self.before_lock.borrow_mut() = Some(Box::new(hook));
    }

    fn len(&self) -> i32 {
        self.text.borrow().len() as i32
    }

    fn replace(&self, start: i32, end: i32, with: &[u16]) -> TS_TEXTCHANGE {
        let new_end = start + with.len() as i32;
        self.text
            .borrow_mut()
            .splice(start as usize..end as usize, with.iter().copied());
        let moved = |p: i32| match p {
            p if p >= end => p - end + new_end,
            p if p > start => new_end,
            p => p,
        };
        let (from, to) = self.selection.get();
        self.selection.set((moved(from), moved(to)));
        TS_TEXTCHANGE {
            acpStart: start,
            acpOldEnd: end,
            acpNewEnd: new_end,
        }
    }

    fn grant(&self, flags: u32) -> Result<HRESULT> {
        if let Some(hook) = self.before_lock.borrow().as_ref() {
            hook(flags);
        }
        let sink = self.sink.borrow().clone().ok_or(E_FAIL)?;
        self.locked.set(true);
        // SAFETY: the sink was handed to us by TSF and is alive while advised.
        let granted = unsafe { sink.OnLockGranted(TEXT_STORE_LOCK_FLAGS(flags)) };
        self.locked.set(false);
        if let Some(later) = self.waiting.take() {
            let _ = self.grant(later);
        }
        Ok(granted.map_or_else(|e| e.code(), |()| HRESULT(0)))
    }
}

#[implement(ITextStoreACP, Agile = false)]
pub struct TextStore {
    doc: Sta<Rc<Document>>,
}

impl TextStore {
    pub fn new(doc: Rc<Document>) -> Self {
        Self { doc: Sta(doc) }
    }
}

fn units(text: &PCWSTR, cch: u32) -> Vec<u16> {
    if text.is_null() {
        return Vec::new();
    }
    // SAFETY: TSF passes `cch` units at `text`.
    unsafe { std::slice::from_raw_parts(text.0, cch as usize) }.to_vec()
}

fn range(doc: &Document, start: i32, end: i32) -> (i32, i32) {
    (start, if end < 0 { doc.len() } else { end })
}

impl ITextStoreACP_Impl for TextStore_Impl {
    fn AdviseSink(&self, _riid: *const GUID, punk: Ref<IUnknown>, _mask: u32) -> Result<()> {
        *self.doc.sink.borrow_mut() = Some(punk.ok()?.cast()?);
        Ok(())
    }

    fn UnadviseSink(&self, _punk: Ref<IUnknown>) -> Result<()> {
        *self.doc.sink.borrow_mut() = None;
        Ok(())
    }

    fn RequestLock(&self, flags: u32) -> Result<HRESULT> {
        if self.doc.locked.get() {
            if flags & TS_LF_SYNC != 0 {
                return Ok(TS_E_SYNCHRONOUS);
            }
            self.doc.waiting.set(Some(flags));
            return Ok(TS_S_ASYNC);
        }
        self.doc.grant(flags)
    }

    fn GetStatus(&self) -> Result<TS_STATUS> {
        Ok(TS_STATUS::default())
    }

    fn QueryInsert(
        &self,
        start: i32,
        end: i32,
        cch: u32,
        out_start: *mut i32,
        out_end: *mut i32,
    ) -> Result<()> {
        // SAFETY: TSF passes valid out pointers.
        unsafe {
            *out_start = start;
            *out_end = if cch == 0 { end } else { start + cch as i32 };
        }
        Ok(())
    }

    fn GetSelection(
        &self,
        _index: u32,
        _count: u32,
        out: *mut TS_SELECTION_ACP,
        fetched: *mut u32,
    ) -> Result<()> {
        let (start, end) = self.doc.selection.get();
        // SAFETY: TSF passes room for at least one selection and a valid counter.
        unsafe {
            *out = TS_SELECTION_ACP {
                acpStart: start,
                acpEnd: end,
                style: TS_SELECTIONSTYLE {
                    ase: TS_AE_END,
                    fInterimChar: BOOL(0),
                },
            };
            *fetched = 1;
        }
        Ok(())
    }

    fn SetSelection(&self, count: u32, selection: *const TS_SELECTION_ACP) -> Result<()> {
        if count == 0 || selection.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: TSF passes `count` (at least one) selections.
        let first = unsafe { *selection };
        self.doc.selection.set((first.acpStart, first.acpEnd));
        Ok(())
    }

    fn GetText(
        &self,
        start: i32,
        end: i32,
        plain: PWSTR,
        plain_req: u32,
        plain_ret: *mut u32,
        runs: *mut TS_RUNINFO,
        runs_req: u32,
        runs_ret: *mut u32,
        next: *mut i32,
    ) -> Result<()> {
        let (start, end) = range(&self.doc, start, end);
        let text = self.doc.text.borrow();
        let count = ((end - start) as usize).min(plain_req as usize);
        // SAFETY: TSF passes buffers of the sizes it states and valid out pointers.
        unsafe {
            if !plain.is_null() {
                std::ptr::copy_nonoverlapping(text[start as usize..].as_ptr(), plain.0, count);
            }
            *plain_ret = count as u32;
            if runs_req > 0 && !runs.is_null() && count > 0 {
                *runs = TS_RUNINFO {
                    uCount: count as u32,
                    r#type: TS_RT_PLAIN,
                };
                *runs_ret = 1;
            } else if !runs_ret.is_null() {
                *runs_ret = 0;
            }
            *next = start + count as i32;
        }
        Ok(())
    }

    fn SetText(
        &self,
        _flags: u32,
        start: i32,
        end: i32,
        text: &PCWSTR,
        cch: u32,
    ) -> Result<TS_TEXTCHANGE> {
        let (start, end) = range(&self.doc, start, end);
        Ok(self.doc.replace(start, end, &units(text, cch)))
    }

    fn GetFormattedText(
        &self,
        _start: i32,
        _end: i32,
    ) -> Result<windows::Win32::System::Com::IDataObject> {
        Err(E_NOTIMPL.into())
    }

    fn GetEmbedded(
        &self,
        _pos: i32,
        _service: *const GUID,
        _riid: *const GUID,
    ) -> Result<IUnknown> {
        Err(E_NOTIMPL.into())
    }

    fn QueryInsertEmbedded(
        &self,
        _service: *const GUID,
        _format: *const windows::Win32::System::Com::FORMATETC,
    ) -> Result<BOOL> {
        Ok(BOOL(0))
    }

    fn InsertEmbedded(
        &self,
        _flags: u32,
        _start: i32,
        _end: i32,
        _data: Ref<windows::Win32::System::Com::IDataObject>,
    ) -> Result<TS_TEXTCHANGE> {
        Err(E_NOTIMPL.into())
    }

    fn InsertTextAtSelection(
        &self,
        flags: u32,
        text: &PCWSTR,
        cch: u32,
        out_start: *mut i32,
        out_end: *mut i32,
        change: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        let (start, end) = self.doc.selection.get();
        if flags & TS_IAS_QUERYONLY != 0 {
            // SAFETY: TSF passes valid out pointers for a query.
            unsafe {
                *out_start = start;
                *out_end = end;
            }
            return Ok(());
        }
        let done = self.doc.replace(start, end, &units(text, cch));
        self.doc.selection.set((done.acpNewEnd, done.acpNewEnd));
        // SAFETY: TSF passes valid out pointers, except that it may omit some.
        unsafe {
            if !out_start.is_null() {
                *out_start = done.acpStart;
            }
            if !out_end.is_null() {
                *out_end = done.acpNewEnd;
            }
            if !change.is_null() {
                *change = done;
            }
        }
        Ok(())
    }

    fn InsertEmbeddedAtSelection(
        &self,
        _flags: u32,
        _data: Ref<windows::Win32::System::Com::IDataObject>,
        _start: *mut i32,
        _end: *mut i32,
        _change: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn RequestSupportedAttrs(&self, _flags: u32, _count: u32, _attrs: *const GUID) -> Result<()> {
        Ok(())
    }

    fn RequestAttrsAtPosition(
        &self,
        _pos: i32,
        _count: u32,
        _attrs: *const GUID,
        _flags: u32,
    ) -> Result<()> {
        Ok(())
    }

    fn RequestAttrsTransitioningAtPosition(
        &self,
        _pos: i32,
        _count: u32,
        _attrs: *const GUID,
        _flags: u32,
    ) -> Result<()> {
        Ok(())
    }

    fn FindNextAttrTransition(
        &self,
        _start: i32,
        _halt: i32,
        _count: u32,
        _attrs: *const GUID,
        _flags: u32,
        _next: *mut i32,
        _found: *mut BOOL,
        _offset: *mut i32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn RetrieveRequestedAttrs(
        &self,
        count: u32,
        values: *mut TS_ATTRVAL,
        fetched: *mut u32,
    ) -> Result<()> {
        let offered = self.doc.secret.get() && count > 0;
        // SAFETY: TSF passes room for `count` values and a valid counter.
        unsafe {
            if offered {
                values.write(password_attribute());
            }
            *fetched = u32::from(offered);
        }
        Ok(())
    }

    fn GetEndACP(&self) -> Result<i32> {
        Ok(self.doc.len())
    }

    fn GetActiveView(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetACPFromPoint(
        &self,
        _view: u32,
        _point: *const windows::Win32::Foundation::POINT,
        _flags: u32,
    ) -> Result<i32> {
        Err(E_NOTIMPL.into())
    }

    // No layout: the candidate popup is not drawn, so a test shows nothing on screen.
    fn GetTextExt(
        &self,
        _view: u32,
        _start: i32,
        _end: i32,
        _rect: *mut RECT,
        _clipped: *mut BOOL,
    ) -> Result<()> {
        Err(TS_E_NOLAYOUT.into())
    }

    fn GetScreenExt(&self, _view: u32) -> Result<RECT> {
        Err(TS_E_NOLAYOUT.into())
    }

    fn GetWnd(&self, _view: u32) -> Result<HWND> {
        Err(E_NOTIMPL.into())
    }
}
