//! State shared between the text service and the edit sessions it requests.
//!
//! `Rc<RefCell<..>>` is enough: TSF text services run in a single-threaded
//! apartment. Borrows must never be held across a COM call, because TSF can
//! call back into the service (for example `OnCompositionTerminated`).

use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock};

use lime_core::{Learning, NoLearning, Session, View};
use windows::Win32::UI::TextServices::{ITfComposition, ITfContext};

use crate::candidate_window::CandidateWindow;
use crate::dictionary::shared_dictionary;
use crate::display_attr::AttrAtoms;
use crate::lang_bar::InputModeIndicator;
use crate::ui_element::UiElementHost;

/// A running composition and the context it lives in.
#[derive(Clone)]
pub struct ActiveComposition {
    pub composition: ITfComposition,
    pub context: ITfContext,
}

pub struct Shared {
    pub session: RefCell<Session>,
    /// The session's view after the last key. `OnTestKeyDown` answers from it,
    /// so asking never goes through the session.
    pub view: RefCell<View>,
    pub composition: RefCell<Option<ActiveComposition>>,
    pub atoms: Cell<AttrAtoms>,
    pub candidates: RefCell<CandidateWindow>,
    pub ui_elements: RefCell<UiElementHost>,
    pub indicator: RefCell<Option<InputModeIndicator>>,
}

/// The user's learned conversions, opened once per process. If the store
/// cannot be opened, nothing is learned but input keeps working.
fn learning() -> Arc<dyn Learning> {
    static STORE: OnceLock<Arc<dyn Learning>> = OnceLock::new();
    STORE.get_or_init(open_learning).clone()
}

fn open_learning() -> Arc<dyn Learning> {
    lime_learning::default_path()
        .and_then(lime_learning::SqliteLearning::open)
        .map_or_else(
            |_| Arc::new(NoLearning) as Arc<dyn Learning>,
            |store| Arc::new(store),
        )
}

fn fresh_session() -> Session {
    Session::new(shared_dictionary(), learning())
}

impl Shared {
    /// Back to "not composing" after a caught panic. `RefCell` borrows are
    /// released by unwinding, but the session and the composition may disagree
    /// about what is in flight, so both are dropped. `try_borrow_mut` because
    /// recovery itself must not panic; a borrow still held by a caller further
    /// up the stack is left alone and cleared by that caller's own recovery.
    pub fn reset(&self) {
        if let Ok(mut session) = self.session.try_borrow_mut() {
            session.reset();
        }
        if let Ok(mut view) = self.view.try_borrow_mut() {
            *view = View::default();
        }
        if let Ok(mut composition) = self.composition.try_borrow_mut() {
            *composition = None;
        }
        self.hide_candidates();
    }

    /// Takes the candidate list off screen and tells the application it is gone.
    /// Best effort and never panics: a stale popup is not worth failing a key for.
    pub fn hide_candidates(&self) {
        if let Ok(mut candidates) = self.candidates.try_borrow_mut() {
            candidates.hide();
        }
        if let Ok(mut elements) = self.ui_elements.try_borrow_mut() {
            let _ = elements.close();
        }
    }
}

impl Default for Shared {
    fn default() -> Self {
        Self::with_session(fresh_session())
    }
}

impl Shared {
    pub fn with_session(session: Session) -> Self {
        Self {
            session: RefCell::new(session),
            view: RefCell::new(View::default()),
            composition: RefCell::new(None),
            atoms: Cell::new(AttrAtoms::default()),
            candidates: RefCell::new(CandidateWindow::new()),
            ui_elements: RefCell::new(UiElementHost::default()),
            indicator: RefCell::new(None),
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
