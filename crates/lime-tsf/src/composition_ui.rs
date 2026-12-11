//! What an edit session does to the composition besides replacing its text:
//! underlines on each segment and the candidate window beside the focused one.
//! Everything here needs the edit cookie `ec`, so it only runs inside one.

use std::ops::Range;
use std::ptr::null;

use lime_core::View;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::TextServices::{
    GUID_PROP_ATTRIBUTE, ITfContext, ITfRange, TF_ANCHOR_START,
};
use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetGUIThreadInfo};
use windows::core::Result;

use crate::candidate_layout::page_of;
use crate::display_attr::AttrAtoms;
use crate::preedit::RenderedPreedit;
use crate::state::Shared;

/// The sub-range of `base` covering `span`, counted in UTF-16 units.
pub fn sub_range(ec: u32, base: &ITfRange, span: &Range<usize>) -> Result<ITfRange> {
    // SAFETY: operates on a clone, leaving `base` (the composition) untouched.
    unsafe {
        let range = base.Clone()?;
        range.Collapse(ec, TF_ANCHOR_START)?;
        let mut moved = 0;
        range.ShiftEnd(ec, span.end as i32, &mut moved, null())?;
        range.ShiftStart(ec, span.start as i32, &mut moved, null())?;
        Ok(range)
    }
}

pub fn clear_attributes(context: &ITfContext, ec: u32, range: &ITfRange) -> Result<()> {
    // SAFETY: property access within an edit session.
    unsafe { context.GetProperty(&GUID_PROP_ATTRIBUTE)?.Clear(ec, range) }
}

/// Underlines every segment according to its style.
pub fn apply_attributes(
    context: &ITfContext,
    ec: u32,
    composition: &ITfRange,
    rendered: &RenderedPreedit,
    atoms: AttrAtoms,
) -> Result<()> {
    // SAFETY: property access within an edit session.
    let property = unsafe { context.GetProperty(&GUID_PROP_ATTRIBUTE)? };
    unsafe { property.Clear(ec, composition)? };
    for span in &rendered.spans {
        let range = sub_range(ec, composition, &span.range)?;
        // The property value is the `TfGuidAtom` of the attribute's GUID.
        let value = VARIANT::from(atoms.get(span.style) as i32);
        // SAFETY: TSF call on a live range or context, made inside an edit session.
        unsafe { property.SetValue(ec, &range, &value)? };
    }
    Ok(())
}

/// The caret of the focused window, for applications whose text store cannot
/// say where the composition is.
fn caret_screen_rect() -> Option<RECT> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is set; thread id 0 means the foreground thread.
    unsafe { GetGUIThreadInfo(0, &mut info).ok()? };
    if info.hwndCaret.0.is_null() {
        return None;
    }
    let mut top_left = POINT {
        x: info.rcCaret.left,
        y: info.rcCaret.top,
    };
    let mut bottom_right = POINT {
        x: info.rcCaret.right,
        y: info.rcCaret.bottom,
    };
    // SAFETY: converts points of the caret's own window.
    unsafe {
        ClientToScreen(info.hwndCaret, &mut top_left).ok().ok()?;
        ClientToScreen(info.hwndCaret, &mut bottom_right)
            .ok()
            .ok()?;
    }
    Some(RECT {
        left: top_left.x,
        top: top_left.y,
        right: bottom_right.x,
        bottom: bottom_right.y,
    })
}

fn anchor(
    context: &ITfContext,
    ec: u32,
    composition: &ITfRange,
    rendered: &RenderedPreedit,
) -> Result<(HWND, RECT)> {
    // SAFETY: layout queries within an edit session.
    unsafe {
        let view = context.GetActiveView()?;
        let owner = view.GetWnd().unwrap_or_default();
        let focused = sub_range(ec, composition, &rendered.anchor())?;
        let mut rect = RECT::default();
        let mut clipped = false.into();
        match view.GetTextExt(ec, &focused, &mut rect, &mut clipped) {
            Ok(()) => Ok((owner, rect)),
            Err(error) => caret_screen_rect().map(|rect| (owner, rect)).ok_or(error),
        }
    }
}

/// Shows, moves or hides the candidate window to match `view`. The popup is a
/// convenience: when it cannot be placed or drawn, typing goes on without it.
pub fn update_candidates(
    shared: &Shared,
    context: &ITfContext,
    ec: u32,
    composition: &ITfRange,
    rendered: &RenderedPreedit,
    view: &View,
) {
    let Some(list) = view
        .candidates
        .as_ref()
        .filter(|list| !list.items.is_empty())
    else {
        shared.hide_candidates();
        return;
    };
    // When the application draws the list itself, our window stays away.
    let own_window = shared
        .ui_elements
        .try_borrow_mut()
        .ok()
        .and_then(|mut host| host.publish(context, list).ok())
        .unwrap_or(true);
    let shown = own_window.then(|| page_of(list)).and_then(|page| {
        let (owner, rect) = anchor(context, ec, composition, rendered).ok()?;
        shared
            .candidates
            .try_borrow_mut()
            .ok()?
            .show(owner, rect, &page)
            .ok()
    });
    if shown.is_none()
        && let Ok(mut window) = shared.candidates.try_borrow_mut()
    {
        window.hide();
    }
}
