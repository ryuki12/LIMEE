//! State shared between the text service and the edit sessions it requests.
//!
//! `Rc<RefCell<..>>` is enough: TSF text services run in a single-threaded
//! apartment. Borrows must never be held across a COM call, because TSF can
//! call back into the service (for example `OnCompositionTerminated`).

use std::cell::RefCell;

use lime_core::LiveEngine;
use windows::Win32::UI::TextServices::{ITfComposition, ITfContext};

use crate::dictionary::shared_dictionary;

/// A running composition and the context it lives in.
#[derive(Clone)]
pub struct ActiveComposition {
    pub composition: ITfComposition,
    pub context: ITfContext,
}

pub struct Shared {
    pub engine: RefCell<LiveEngine>,
    pub composition: RefCell<Option<ActiveComposition>>,
}

impl Shared {
    fn fresh_engine() -> LiveEngine {
        LiveEngine::new(shared_dictionary())
    }

    /// Back to "not composing" after a caught panic. `RefCell` borrows are
    /// released by unwinding, but the engine and the composition may disagree
    /// about what is in flight, so both are replaced. `try_borrow_mut` because
    /// recovery itself must not panic; a borrow still held by a caller further
    /// up the stack is left alone and cleared by that caller's own recovery.
    pub fn reset(&self) {
        if let Ok(mut engine) = self.engine.try_borrow_mut() {
            *engine = Self::fresh_engine();
        }
        if let Ok(mut composition) = self.composition.try_borrow_mut() {
            *composition = None;
        }
    }
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            engine: RefCell::new(Self::fresh_engine()),
            composition: RefCell::new(None),
        }
    }
}

/// Marks a value as usable only on the thread that owns the COM apartment.
///
/// `#[implement]` demands `Send + Sync`, which COM interface pointers are not.
/// A TSF text service is created, called and released on one STA thread
/// (`ThreadingModel = Apartment`), and the objects are declared non-agile, so
/// the value is never actually touched from another thread. This type is the
/// single place where that promise is made.
pub struct StaOnly<T>(pub T);

// SAFETY: see the type documentation; the apartment guarantees thread affinity.
unsafe impl<T> Send for StaOnly<T> {}
// SAFETY: see the type documentation; the apartment guarantees thread affinity.
unsafe impl<T> Sync for StaOnly<T> {}

impl<T> std::ops::Deref for StaOnly<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}
