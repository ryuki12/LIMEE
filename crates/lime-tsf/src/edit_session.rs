//! Edit sessions: the only place where document text may be read or written.

use std::mem::ManuallyDrop;
use std::rc::Rc;

use lime_core::View;
use windows::Win32::UI::TextServices::{
    ITfCompositionSink, ITfContext, ITfContextComposition, ITfEditSession, ITfEditSession_Impl,
    ITfInsertAtSelection, ITfRange, TF_AE_NONE, TF_ANCHOR_END, TF_CONTEXT_EDIT_CONTEXT_FLAGS,
    TF_E_SYNCHRONOUS, TF_ES_ASYNC, TF_ES_READWRITE, TF_ES_SYNC, TF_IAS_QUERYONLY, TF_SELECTION,
    TF_SELECTIONSTYLE,
};
use windows::core::{Interface, Result, implement};

use crate::composition_ui::{apply_attributes, clear_attributes, update_candidates};
use crate::guard::guard_recovering;
use crate::preedit::render_preedit;
use crate::state::{ActiveComposition, Shared, StaOnly};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditOp {
    /// Insert `commit` as final text, then show `view` as the composition:
    /// start one if there is none, end it when the preedit is empty.
    Apply { commit: Option<String>, view: View },
    /// End the composition, keeping whatever text it shows as final.
    Finalize,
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
    // SAFETY: TSF call on a live context or composition, made inside an edit session.
    match unsafe { context.RequestEditSession(client_id, &session, flags(TF_ES_SYNC)) } {
        Err(e) if e.code() == TF_E_SYNCHRONOUS => {
            // SAFETY: TSF call on a live context or composition, made inside an edit session.
            unsafe { context.RequestEditSession(client_id, &session, flags(TF_ES_ASYNC))? }.ok()
        }
        other => other?.ok(),
    }
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard_recovering(
            || self.shared.reset(),
            || match &self.op {
                EditOp::Apply { commit, view } => self.apply(ec, commit.as_deref(), view),
                EditOp::Finalize => self.finalize(ec),
            },
        )
    }
}

impl EditSession {
    fn apply(&self, ec: u32, commit: Option<&str>, view: &View) -> Result<()> {
        if let Some(text) = commit {
            self.commit(ec, &to_utf16(text))?;
        }
        let rendered = render_preedit(&view.preedit);
        if rendered.text.is_empty() {
            self.commit(ec, &[])?;
            self.shared.hide_candidates();
            return Ok(());
        }
        let range = self.composition_range(ec)?;
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        unsafe { range.SetText(ec, 0, &rendered.text)? };
        apply_attributes(
            &self.context,
            ec,
            &range,
            &rendered,
            self.shared.atoms.get(),
        )?;
        self.move_caret_to_end(ec, &range)?;
        update_candidates(&self.shared, &self.context, ec, &range, &rendered, view);
        Ok(())
    }

    fn finalize(&self, ec: u32) -> Result<()> {
        let active = self.shared.composition.borrow_mut().take();
        let Some(active) = active else { return Ok(()) };
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        let range = unsafe { active.composition.GetRange()? };
        clear_attributes(&self.context, ec, &range)?;
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        unsafe { active.composition.EndComposition(ec) }
    }

    /// Replaces the composition with `text` as final text and ends it; with no
    /// composition the text is inserted at the caret instead.
    fn commit(&self, ec: u32, text: &[u16]) -> Result<()> {
        let active = self.shared.composition.borrow_mut().take();
        match active {
            Some(active) => self.finish(ec, &active, text),
            None if text.is_empty() => Ok(()),
            None => self.insert_at_selection(ec, text),
        }
    }

    fn finish(&self, ec: u32, active: &ActiveComposition, text: &[u16]) -> Result<()> {
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        let range = unsafe { active.composition.GetRange()? };
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        unsafe { range.SetText(ec, 0, text)? };
        clear_attributes(&self.context, ec, &range)?;
        self.move_caret_to_end(ec, &range)?;
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        unsafe { active.composition.EndComposition(ec) }
    }

    fn composition_range(&self, ec: u32) -> Result<ITfRange> {
        let existing = self.shared.composition.borrow().clone();
        match existing {
            // SAFETY: TSF call on a live context or composition, made inside an edit session.
            Some(active) => unsafe { active.composition.GetRange() },
            None => self.start_composition(ec),
        }
    }

    fn start_composition(&self, ec: u32) -> Result<ITfRange> {
        let insert: ITfInsertAtSelection = self.context.cast()?;
        let composing: ITfContextComposition = self.context.cast()?;
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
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
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        unsafe {
            insert
                .InsertTextAtSelection(ec, Default::default(), text)
                .map(|_| ())
        }
    }

    /// Collapses a clone, not `range`: collapsing the composition's own range
    /// would shrink the composition to nothing.
    fn move_caret_to_end(&self, ec: u32, range: &ITfRange) -> Result<()> {
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        let caret = unsafe { range.Clone()? };
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        unsafe { caret.Collapse(ec, TF_ANCHOR_END)? };
        let selection = TF_SELECTION {
            range: ManuallyDrop::new(Some(caret)),
            style: TF_SELECTIONSTYLE {
                ase: TF_AE_NONE,
                fInterimChar: false.into(),
            },
        };
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        let result = unsafe {
            self.context
                .SetSelection(ec, std::slice::from_ref(&selection))
        };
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
