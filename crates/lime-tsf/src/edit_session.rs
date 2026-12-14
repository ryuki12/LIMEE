//! Edit sessions: the only place where document text may be read or written.

use std::mem::ManuallyDrop;
use std::rc::Rc;

use lime_core::View;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::UI::TextServices::{
    ITfCompositionSink, ITfContext, ITfContextComposition, ITfEditSession, ITfEditSession_Impl,
    ITfInsertAtSelection, ITfRange, TF_AE_NONE, TF_ANCHOR_END, TF_CONTEXT_EDIT_CONTEXT_FLAGS,
    TF_E_SYNCHRONOUS, TF_ES_ASYNC, TF_ES_ASYNCDONTCARE, TF_ES_READWRITE, TF_ES_SYNC,
    TF_IAS_QUERYONLY, TF_SELECTION, TF_SELECTIONSTYLE,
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
    /// Show the neural engine's `surface` for `kana` in place of the dictionary's
    /// conversion, if the session still takes it. Never starts a composition.
    Refine { kana: String, surface: String },
}

#[implement(ITfEditSession, Agile = false)]
pub struct EditSession {
    context: StaOnly<ITfContext>,
    /// Absent for `Refine`, which has no business starting a composition.
    sink: Option<StaOnly<ITfCompositionSink>>,
    shared: StaOnly<Rc<Shared>>,
    op: EditOp,
}

pub fn to_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn session_for(
    context: &ITfContext,
    sink: Option<&ITfCompositionSink>,
    shared: &Rc<Shared>,
    op: EditOp,
) -> ITfEditSession {
    EditSession {
        context: StaOnly(context.clone()),
        sink: sink.map(|sink| StaOnly(sink.clone())),
        shared: StaOnly(Rc::clone(shared)),
        op,
    }
    .into()
}

fn flags(mode: TF_CONTEXT_EDIT_CONTEXT_FLAGS) -> TF_CONTEXT_EDIT_CONTEXT_FLAGS {
    TF_CONTEXT_EDIT_CONTEXT_FLAGS(mode.0 | TF_ES_READWRITE.0)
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
    let session = session_for(context, Some(sink), shared, op);
    // SAFETY: TSF call on a live context or composition, made inside an edit session.
    match unsafe { context.RequestEditSession(client_id, &session, flags(TF_ES_SYNC)) } {
        Err(e) if e.code() == TF_E_SYNCHRONOUS => {
            // SAFETY: TSF call on a live context or composition, made inside an edit session.
            unsafe { context.RequestEditSession(client_id, &session, flags(TF_ES_ASYNC))? }.ok()
        }
        other => other?.ok(),
    }
}

/// Asks for the neural engine's answer to be shown in `context`. Nobody waits for
/// it, so whether it runs now or after the current session does not matter.
pub fn request_refine(
    context: &ITfContext,
    client_id: u32,
    shared: &Rc<Shared>,
    kana: String,
    surface: String,
) -> Result<()> {
    let session = session_for(context, None, shared, EditOp::Refine { kana, surface });
    // SAFETY: TSF call on a live context, made on the thread that owns it.
    unsafe { context.RequestEditSession(client_id, &session, flags(TF_ES_ASYNCDONTCARE))? }.ok()
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard_recovering(
            || self.shared.reset(),
            || match &self.op {
                EditOp::Apply { commit, view } => self.apply(ec, commit.as_deref(), view),
                EditOp::Finalize => self.finalize(ec),
                EditOp::Refine { kana, surface } => self.refine(ec, kana, surface),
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

    /// The session is refined here, inside the edit session, so that what the session
    /// holds and what the screen shows change together. Anything that no longer fits
    /// (the composition ended, moved to another context, or the session is busy) is
    /// dropped: the answer was a bonus.
    fn refine(&self, ec: u32, kana: &str, surface: &str) -> Result<()> {
        let lives_here = self
            .shared
            .composition
            .try_borrow()
            .is_ok_and(|active| active.as_ref().is_some_and(|a| a.context == *self.context));
        if !lives_here {
            return Ok(());
        }
        let Ok(mut session) = self.shared.session.try_borrow_mut() else {
            return Ok(());
        };
        if !session.refine(kana, surface) {
            return Ok(());
        }
        let view = session.view();
        drop(session);
        let Ok(mut shown) = self.shared.view.try_borrow_mut() else {
            return Ok(());
        };
        *shown = view.clone();
        drop(shown);
        self.apply(ec, None, &view)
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
        let sink = self.sink.as_ref().ok_or(E_FAIL)?;
        // SAFETY: TSF call on a live context or composition, made inside an edit session.
        unsafe {
            // QUERYONLY: ask where the caret is without inserting anything.
            let at_caret = insert.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[])?;
            let composition = composing.StartComposition(ec, &at_caret, &**sink)?;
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
