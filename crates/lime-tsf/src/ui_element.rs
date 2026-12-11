//! The candidate list as a TSF UI element, for applications that draw
//! candidates themselves (UILess mode: immersive apps, full-screen games).
//!
//! Every time the list opens, changes or closes, the application's
//! `ITfUIElementMgr` is told. It answers whether our own window may be shown;
//! when it answers no, the application renders the list from this object.

use std::cell::{Cell, RefCell};

use lime_core::CandidateList;
use windows::Win32::Foundation::{E_INVALIDARG, E_POINTER};
use windows::Win32::UI::TextServices::{
    ITfCandidateListUIElement, ITfCandidateListUIElement_Impl, ITfContext, ITfDocumentMgr,
    ITfUIElement, ITfUIElement_Impl, ITfUIElementMgr, TF_CLUIE_COUNT, TF_CLUIE_CURRENTPAGE,
    TF_CLUIE_DOCUMENTMGR, TF_CLUIE_PAGEINDEX, TF_CLUIE_SELECTION, TF_CLUIE_STRING,
};
use windows::core::{BOOL, BSTR, ComObject, GUID, Interface, Result, implement};

use crate::candidate_layout::PAGE_SIZE;
use crate::dll::ObjectGuard;
use crate::state::StaOnly;

const ELEMENT_GUID: GUID = GUID::from_u128(0x6c1f0d3a_52b8_4e7c_9a04_b1d7e3f20b01);
const ELEMENT_DESCRIPTION: &str = "LIME candidate list";
/// Everything may have changed since the application last looked.
const ALL_UPDATED: u32 = TF_CLUIE_DOCUMENTMGR
    | TF_CLUIE_COUNT
    | TF_CLUIE_SELECTION
    | TF_CLUIE_STRING
    | TF_CLUIE_PAGEINDEX
    | TF_CLUIE_CURRENTPAGE;

/// Index of the first candidate of each page.
pub fn page_starts(count: usize) -> Vec<u32> {
    (0..count)
        .step_by(PAGE_SIZE)
        .map(|start| start as u32)
        .collect()
}

pub fn current_page(selected: usize) -> u32 {
    (selected / PAGE_SIZE) as u32
}

#[implement(ITfCandidateListUIElement, Agile = false)]
pub struct CandidateElement {
    _guard: ObjectGuard,
    list: StaOnly<RefCell<CandidateList>>,
    document: StaOnly<Option<ITfDocumentMgr>>,
    shown: StaOnly<Cell<bool>>,
}

impl CandidateElement {
    fn new(list: CandidateList, document: Option<ITfDocumentMgr>, shown: bool) -> Self {
        Self {
            _guard: ObjectGuard::new(),
            list: StaOnly(RefCell::new(list)),
            document: StaOnly(document),
            shown: StaOnly(Cell::new(shown)),
        }
    }
}

impl ITfUIElement_Impl for CandidateElement_Impl {
    fn GetDescription(&self) -> Result<BSTR> {
        Ok(BSTR::from(ELEMENT_DESCRIPTION))
    }

    fn GetGUID(&self) -> Result<GUID> {
        Ok(ELEMENT_GUID)
    }

    fn Show(&self, bshow: BOOL) -> Result<()> {
        self.shown.set(bshow.as_bool());
        Ok(())
    }

    fn IsShown(&self) -> Result<BOOL> {
        Ok(self.shown.get().into())
    }
}

// The pointer parameters come from the fixed COM method signature, which the
// trait cannot mark `unsafe`; they are null-checked before use.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl ITfCandidateListUIElement_Impl for CandidateElement_Impl {
    fn GetUpdatedFlags(&self) -> Result<u32> {
        Ok(ALL_UPDATED)
    }

    fn GetDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        self.document.clone().ok_or_else(|| E_POINTER.into())
    }

    fn GetCount(&self) -> Result<u32> {
        Ok(self.list.borrow().items.len() as u32)
    }

    fn GetSelection(&self) -> Result<u32> {
        Ok(self.list.borrow().selected as u32)
    }

    fn GetString(&self, uindex: u32) -> Result<BSTR> {
        let list = self.list.borrow();
        let item = list.items.get(uindex as usize).ok_or(E_INVALIDARG)?;
        Ok(BSTR::from(item.as_str()))
    }

    fn GetPageIndex(&self, pindex: *mut u32, usize: u32, pupagecnt: *mut u32) -> Result<()> {
        if pupagecnt.is_null() {
            return Err(E_POINTER.into());
        }
        let starts = page_starts(self.list.borrow().items.len());
        // SAFETY: non-null out parameter.
        unsafe { pupagecnt.write(starts.len() as u32) };
        if !pindex.is_null() {
            for (i, start) in starts.iter().take(usize as usize).enumerate() {
                // SAFETY: the caller provides `usize` slots and `i < usize`.
                unsafe { pindex.add(i).write(*start) };
            }
        }
        Ok(())
    }

    // Pages are fixed at PAGE_SIZE rows; the application cannot repaginate.
    fn SetPageIndex(&self, _pindex: *const u32, _upagecnt: u32) -> Result<()> {
        Ok(())
    }

    fn GetCurrentPage(&self) -> Result<u32> {
        Ok(current_page(self.list.borrow().selected))
    }
}

struct Registered {
    element: ComObject<CandidateElement>,
    id: u32,
}

/// Announces the candidate list to the application's UI element manager.
#[derive(Default)]
pub struct UiElementHost {
    manager: Option<ITfUIElementMgr>,
    current: Option<Registered>,
}

impl UiElementHost {
    pub fn attach(&mut self, manager: Option<ITfUIElementMgr>) {
        self.manager = manager;
    }

    /// Reports `list`, opening the element if needed. Returns whether our own
    /// window should be shown.
    pub fn publish(&mut self, context: &ITfContext, list: &CandidateList) -> Result<bool> {
        let Some(manager) = self.manager.clone() else {
            return Ok(true);
        };
        if let Some(current) = &self.current {
            *current.element.list.borrow_mut() = list.clone();
            // SAFETY: `id` came from `BeginUIElement` and has not been ended.
            unsafe { manager.UpdateUIElement(current.id)? };
            return Ok(current.element.shown.get());
        }
        // SAFETY: plain query on the context.
        let document = unsafe { context.GetDocumentMgr() }.ok();
        let element = ComObject::new(CandidateElement::new(list.clone(), document, true));
        let ui: ITfUIElement = element.to_interface::<ITfCandidateListUIElement>().cast()?;
        let mut show = BOOL::from(true);
        let mut id = 0;
        // SAFETY: both out parameters outlive the call.
        unsafe { manager.BeginUIElement(&ui, &mut show, &mut id)? };
        element.shown.set(show.as_bool());
        self.current = Some(Registered { element, id });
        Ok(show.as_bool())
    }

    /// Closes the element, if one is open.
    pub fn close(&mut self) -> Result<()> {
        let (Some(manager), Some(current)) = (self.manager.as_ref(), self.current.take()) else {
            return Ok(());
        };
        // SAFETY: `id` came from `BeginUIElement` and is ended exactly once.
        unsafe { manager.EndUIElement(current.id) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_start_every_page_size_candidates() {
        assert_eq!(page_starts(0), Vec::<u32>::new());
        assert_eq!(page_starts(9), vec![0]);
        assert_eq!(page_starts(10), vec![0, 9]);
        assert_eq!(page_starts(20), vec![0, 9, 18]);
    }

    #[test]
    fn current_page_follows_the_selection() {
        assert_eq!(current_page(0), 0);
        assert_eq!(current_page(8), 0);
        assert_eq!(current_page(9), 1);
        assert_eq!(current_page(20), 2);
    }
}
