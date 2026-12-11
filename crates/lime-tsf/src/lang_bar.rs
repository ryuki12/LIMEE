//! The input-mode indicator: a language-bar button (and, on Windows 8 and later,
//! the taskbar indicator) showing あ or A. It is display-only in v1; clicking it
//! does nothing, because switching mode goes through the session's keys.

use std::cell::{Cell, RefCell};

use lime_core::InputMode;
use windows::Win32::Foundation::{E_INVALIDARG, E_POINTER, POINT, RECT};
use windows::Win32::UI::TextServices::{
    CLSID_TF_LangBarMgr, GUID_LBI_INPUTMODE, ITfLangBarItem, ITfLangBarItem_Impl,
    ITfLangBarItemButton, ITfLangBarItemButton_Impl, ITfLangBarItemMgr, ITfLangBarItemSink,
    ITfMenu, ITfSource, ITfSource_Impl, TF_LANGBARITEMINFO, TF_LBI_ICON, TF_LBI_STYLE_BTN_BUTTON,
    TF_LBI_STYLE_SHOWNINTRAY, TF_LBI_TEXT, TF_LBI_TOOLTIP, TfLBIClick,
};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{BSTR, Error, GUID, Interface, Ref, Result, implement};

use crate::dll::ObjectGuard;
use crate::guids::CLSID_LIME;
use crate::mode_icon::create_icon;
use crate::state::StaOnly;
use crate::theme::system_uses_dark_theme;

/// Cookie handed out for the one sink the language bar installs.
const SINK_COOKIE: u32 = 1;
const DESCRIPTION: &str = "LIMEE input mode";

pub fn glyph(mode: InputMode) -> &'static str {
    match mode {
        InputMode::Japanese => "あ",
        InputMode::Alphanumeric => "A",
    }
}

pub fn tooltip(mode: InputMode) -> &'static str {
    match mode {
        InputMode::Japanese => "LIMEE: 日本語入力",
        InputMode::Alphanumeric => "LIMEE: 英数入力",
    }
}

/// `szDescription` is a fixed 32-unit buffer; longer text is cut, and the
/// result is always NUL terminated.
pub fn description_buffer(text: &str) -> [u16; 32] {
    let mut buffer = [0u16; 32];
    for (slot, unit) in buffer.iter_mut().take(31).zip(text.encode_utf16()) {
        *slot = unit;
    }
    buffer
}

#[implement(ITfLangBarItemButton, ITfSource, Agile = false)]
pub struct InputModeItem {
    _guard: ObjectGuard,
    mode: StaOnly<Cell<InputMode>>,
    sink: StaOnly<RefCell<Option<ITfLangBarItemSink>>>,
}

impl InputModeItem {
    pub fn new(mode: InputMode) -> Self {
        Self {
            _guard: ObjectGuard::new(),
            mode: StaOnly(Cell::new(mode)),
            sink: StaOnly(RefCell::new(None)),
        }
    }

    /// Shows `mode`, telling the language bar only when it changed.
    pub fn set_mode(&self, mode: InputMode) -> Result<()> {
        if self.mode.replace(mode) == mode {
            return Ok(());
        }
        let sink = self.sink.borrow().clone();
        match sink {
            // SAFETY: COM call on interfaces owned by this object; arguments outlive the call.
            Some(sink) => unsafe { sink.OnUpdate(TF_LBI_ICON | TF_LBI_TEXT | TF_LBI_TOOLTIP) },
            None => Ok(()),
        }
    }
}

// The pointer parameters come from the fixed COM method signature, which the
// trait cannot mark `unsafe`; they are null-checked before use.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl ITfLangBarItem_Impl for InputModeItem_Impl {
    fn GetInfo(&self, pinfo: *mut TF_LANGBARITEMINFO) -> Result<()> {
        if pinfo.is_null() {
            return Err(E_POINTER.into());
        }
        let info = TF_LANGBARITEMINFO {
            clsidService: CLSID_LIME,
            guidItem: GUID_LBI_INPUTMODE,
            dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY,
            ulSort: 0,
            szDescription: description_buffer(DESCRIPTION),
        };
        // SAFETY: non-null out parameter sized for one TF_LANGBARITEMINFO.
        unsafe { pinfo.write(info) };
        Ok(())
    }

    fn GetStatus(&self) -> Result<u32> {
        Ok(0)
    }

    fn Show(&self, _fshow: windows::core::BOOL) -> Result<()> {
        Ok(())
    }

    fn GetTooltipString(&self) -> Result<BSTR> {
        Ok(BSTR::from(tooltip(self.mode.get())))
    }
}

impl ITfLangBarItemButton_Impl for InputModeItem_Impl {
    fn OnClick(&self, _click: TfLBIClick, _pt: &POINT, _prcarea: *const RECT) -> Result<()> {
        Ok(())
    }

    fn InitMenu(&self, _pmenu: Ref<ITfMenu>) -> Result<()> {
        Ok(())
    }

    fn OnMenuSelect(&self, _wid: u32) -> Result<()> {
        Ok(())
    }

    fn GetIcon(&self) -> Result<HICON> {
        create_icon(glyph(self.mode.get()), system_uses_dark_theme())
    }

    fn GetText(&self) -> Result<BSTR> {
        Ok(BSTR::from(glyph(self.mode.get())))
    }
}

// The pointer parameters come from the fixed COM method signature, which the
// trait cannot mark `unsafe`; they are null-checked before use.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl ITfSource_Impl for InputModeItem_Impl {
    fn AdviseSink(&self, riid: *const GUID, punk: Ref<windows::core::IUnknown>) -> Result<u32> {
        if riid.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: non-null, a GUID supplied by the caller.
        if unsafe { *riid } != ITfLangBarItemSink::IID {
            return Err(E_INVALIDARG.into());
        }
        let sink: ITfLangBarItemSink = punk.ok()?.cast()?;
        *self.sink.borrow_mut() = Some(sink);
        Ok(SINK_COOKIE)
    }

    fn UnadviseSink(&self, dwcookie: u32) -> Result<()> {
        if dwcookie != SINK_COOKIE {
            return Err(Error::from(E_INVALIDARG));
        }
        *self.sink.borrow_mut() = None;
        Ok(())
    }
}

/// The item as registered with the language bar, kept so it can be updated and removed.
pub struct InputModeIndicator {
    manager: ITfLangBarItemMgr,
    item: windows::core::ComObject<InputModeItem>,
}

impl InputModeIndicator {
    pub fn add(mode: InputMode) -> Result<Self> {
        // SAFETY: COM call on interfaces owned by this object; arguments outlive the call.
        let manager: ITfLangBarItemMgr = unsafe {
            windows::Win32::System::Com::CoCreateInstance(
                &CLSID_TF_LangBarMgr,
                None,
                windows::Win32::System::Com::CLSCTX_INPROC_SERVER,
            )?
        };
        let item = windows::core::ComObject::new(InputModeItem::new(mode));
        let button: ITfLangBarItem = item.to_interface::<ITfLangBarItemButton>().cast()?;
        // SAFETY: COM call on interfaces owned by this object; arguments outlive the call.
        unsafe { manager.AddItem(&button)? };
        Ok(Self { manager, item })
    }

    pub fn set_mode(&self, mode: InputMode) -> Result<()> {
        self.item.get().set_mode(mode)
    }

    pub fn remove(self) -> Result<()> {
        let button: ITfLangBarItem = self.item.to_interface::<ITfLangBarItemButton>().cast()?;
        // SAFETY: COM call on interfaces owned by this object; arguments outlive the call.
        unsafe { self.manager.RemoveItem(&button) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_follow_the_mode() {
        assert_eq!(glyph(InputMode::Japanese), "あ");
        assert_eq!(glyph(InputMode::Alphanumeric), "A");
    }

    #[test]
    fn description_is_nul_terminated_and_truncated() {
        let short = description_buffer("LIME");
        assert_eq!(&short[..5], &[76, 73, 77, 69, 0]);
        let long = description_buffer(&"x".repeat(100));
        assert_eq!(long[30], u16::from(b'x'));
        assert_eq!(long[31], 0);
    }
}
