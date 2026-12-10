//! Edit sessions: the only place where document text may be read or written.

use std::mem::ManuallyDrop;
use std::rc::Rc;

use windows::core::{implement, Interface, Result};
use windows::Win32::UI::TextServices::{
    ITfCompositionSink, ITfContext, ITfContextComposition, ITfEditSession, ITfEditSession_Impl,
    ITfInsertAtSelection, ITfRange, TF_AE_NONE, TF_ANCHOR_END, TF_CONTEXT_EDIT_CONTEXT_FLAGS,
    TF_ES_ASYNC, TF_ES_READWRITE, TF_ES_SYNC, TF_E_SYNCHRONOUS, TF_IAS_QUERYONLY, TF_SELECTION,
    TF_SELECTIONSTYLE,
};

use crate::guard::guard_recovering;
use crate::state::{ActiveComposition, Shared, StaOnly};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditOp {
    /// Replace the composition text with the engine's current preedit,
    /// starting the composition first if there is none.
    Update,
    /// Finish the composition, either with the converted text or with nothing.
    End { commit: bool },
}

#[implement(ITfEditSession, Agile = false)]
pub struct EditSession {
    context: StaOnly<ITfContext>,
    sink: StaOnly<ITfCompositionSink>,
    shared: StaOnly<Rc<Shared>>,
    op: EditOp,
}

pub fn to_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Runs `op` on `context`. Synchronous first so the key's effect is visible
/// before the application sees the next key; the asynchronous fallback is for
/// hosts that refuse nested synchronous sessions.
pub fn request(
    context: &ITfContext,
    client_id: u32,
    sink: &ITfCompositionSink,
    shared: &Rc<Shared>,
    op: EditOp,
) -> Result<()> {
    let session: ITfEditSession = EditSession {
        context: StaOnly(context.clone()),
        sink: StaOnly(sink.clone()),
        shared: StaOnly(Rc::clone(shared)),
        op,
    }
    .into();
    let flags = |mode: TF_CONTEXT_EDIT_CONTEXT_FLAGS| {
        TF_CONTEXT_EDIT_CONTEXT_FLAGS(mode.0 | TF_ES_READWRITE.0)
    };
    match unsafe { context.RequestEditSession(client_id, &session, flags(TF_ES_SYNC)) } {
        Err(e) if e.code() == TF_E_SYNCHRONOUS => {
            unsafe { context.RequestEditSession(client_id, &session, flags(TF_ES_ASYNC))? }.ok()
        }
        other => other?.ok(),
    }
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard_recovering(
            || self.shared.reset(),
            || match self.op {
                EditOp::Update => self.update(ec),
                EditOp::End { commit } => self.end(ec, commit),
            },
        )
    }
}

impl EditSession {
    fn update(&self, ec: u32) -> Result<()> {
        let text = to_utf16(&self.shared.engine.borrow().preedit());
        let range = self.composition_range(ec)?;
        unsafe { range.SetText(ec, 0, &text)? };
        self.move_caret_to_end(ec, &range)
    }

    fn end(&self, ec: u32, commit: bool) -> Result<()> {
        let active = self.shared.composition.borrow_mut().take();
        let text = if commit {
            self.shared.engine.borrow_mut().commit()
        } else {
            self.shared.engine.borrow_mut().clear();
            String::new()
        };
        let utf16 = to_utf16(&text);
        match active {
            Some(active) => self.finish(ec, &active, &utf16),
            None if utf16.is_empty() => Ok(()),
            // The composition never started (its async request failed); do
            // not lose the text the user typed.
            None => self.insert_at_selection(ec, &utf16),
        }
    }

    fn finish(&self, ec: u32, active: &ActiveComposition, text: &[u16]) -> Result<()> {
        let range = unsafe { active.composition.GetRange()? };
        unsafe { range.SetText(ec, 0, text)? };
        self.move_caret_to_end(ec, &range)?;
        unsafe { active.composition.EndComposition(ec) }
    }

    fn composition_range(&self, ec: u32) -> Result<ITfRange> {
        let existing = self.shared.composition.borrow().clone();
        match existing {
            Some(active) => unsafe { active.composition.GetRange() },
            None => self.start_composition(ec),
        }
    }

    fn start_composition(&self, ec: u32) -> Result<ITfRange> {
        let insert: ITfInsertAtSelection = self.context.cast()?;
        let composing: ITfContextComposition = self.context.cast()?;
        unsafe {
            // QUERYONLY: ask where the caret is without inserting anything.
            let at_caret = insert.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[])?;
            let composition = composing.StartComposition(ec, &at_caret, &*self.sink)?;
            let range = composition.GetRange()?;
            *self.shared.composition.borrow_mut() = Some(ActiveComposition {
                composition,
                context: self.context.clone(),
            });
            Ok(range)
        }
    }

    fn insert_at_selection(&self, ec: u32, text: &[u16]) -> Result<()> {
        let insert: ITfInsertAtSelection = self.context.cast()?;
        unsafe { insert.InsertTextAtSelection(ec, Default::default(), text).map(|_| ()) }
    }

    /// Collapses a clone, not `range`: collapsing the composition's own range
    /// would shrink the composition to nothing.
    fn move_caret_to_end(&self, ec: u32, range: &ITfRange) -> Result<()> {
        let caret = unsafe { range.Clone()? };
        unsafe { caret.Collapse(ec, TF_ANCHOR_END)? };
        let selection = TF_SELECTION {
            range: ManuallyDrop::new(Some(caret)),
            style: TF_SELECTIONSTYLE { ase: TF_AE_NONE, fInterimChar: false.into() },
        };
        let result = unsafe { self.context.SetSelection(ec, std::slice::from_ref(&selection)) };
        // `TF_SELECTION` holds the range in a `ManuallyDrop`; release it here.
        drop(ManuallyDrop::into_inner(selection.range));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::to_utf16;

    #[test]
    fn utf16_conversion_handles_japanese_and_ascii() {
        assert_eq!(to_utf16("今日a"), vec![0x4ECA, 0x65E5, 0x61]);
        assert!(to_utf16("").is_empty());
    }
}
