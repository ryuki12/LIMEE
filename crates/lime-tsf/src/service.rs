//! The text service object: TSF activation, key events and composition events.

use std::cell::RefCell;
use std::rc::Rc;

use lime_core::{InputMode, Key, Session};
use windows::Win32::Foundation::{E_FAIL, E_POINTER, LPARAM, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, IEnumTfDisplayAttributeInfo, ITfCategoryMgr, ITfComposition,
    ITfCompositionSink, ITfCompositionSink_Impl, ITfContext, ITfDisplayAttributeInfo,
    ITfDisplayAttributeProvider, ITfDisplayAttributeProvider_Impl, ITfKeyEventSink,
    ITfKeyEventSink_Impl, ITfKeystrokeMgr, ITfTextInputProcessor_Impl, ITfTextInputProcessorEx,
    ITfTextInputProcessorEx_Impl, ITfThreadMgr, ITfUIElementMgr,
};
use windows::core::{BOOL, GUID, IUnknownImpl, Interface, Ref, Result, implement};

use crate::display_attr::{AttrAtoms, AttributeEnum, attribute_info};
use crate::dll::ObjectGuard;
use crate::edit_session::{EditOp, request};
use crate::guard::{guard_key, guard_recovering};
use crate::input_field::{FieldCache, keyboard_off, read_secret};
use crate::keys::{KeyContext, Modifiers, Route, is_eaten, quiet_route, route};
use crate::lang_bar::InputModeIndicator;
use crate::layout_char::typed_char;
use crate::refinement::{Hold, Refinement};
use crate::state::{Shared, StaOnly};

struct Activation {
    thread_mgr: ITfThreadMgr,
    client_id: u32,
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfCompositionSink,
    ITfDisplayAttributeProvider,
    Agile = false
)]
pub struct LimeTextService {
    _guard: ObjectGuard,
    shared: StaOnly<Rc<Shared>>,
    activation: StaOnly<RefCell<Option<Activation>>>,
    field: StaOnly<RefCell<FieldCache>>,
    /// Alive between `Activate` and `Deactivate`, and only if a window could be made.
    refinement: StaOnly<RefCell<Option<Rc<Refinement>>>>,
    /// The conversion server's pipe; `None` is the current user's own.
    pipe_name: Option<String>,
}

impl LimeTextService {
    pub fn new() -> Self {
        Self::with_shared(Shared::default(), None)
    }

    /// A service over `session` that asks the server at `pipe_name`. For tests,
    /// which must not touch the user's learning database or server.
    pub fn with_session(session: Session, pipe_name: String) -> Self {
        Self::with_shared(Shared::with_session(session), Some(pipe_name))
    }

    fn with_shared(shared: Shared, pipe_name: Option<String>) -> Self {
        Self {
            _guard: ObjectGuard::new(),
            shared: StaOnly(Rc::new(shared)),
            activation: StaOnly(RefCell::new(None)),
            field: StaOnly(RefCell::new(FieldCache::default())),
            refinement: StaOnly(RefCell::new(None)),
            pipe_name,
        }
    }
}

impl Default for LimeTextService {
    fn default() -> Self {
        Self::new()
    }
}

fn is_down(vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    // The high bit of GetKeyState is "currently down".
    // SAFETY: COM call on interfaces held by this service; arguments outlive the call.
    unsafe { GetKeyState(i32::from(vk.0)) < 0 }
}

/// What the layout types for the key, asked only when a symbol is possible: Ctrl and
/// Alt turn the key into a shortcut, whatever the layout would have typed.
fn layout_symbol(vk: u32, lparam: LPARAM, mods: Modifiers) -> Option<char> {
    if mods.ctrl || mods.alt {
        return None;
    }
    typed_char(vk, lparam.0)
}

fn read_modifiers() -> Modifiers {
    Modifiers {
        shift: is_down(VK_SHIFT),
        ctrl: is_down(VK_CONTROL),
        alt: is_down(VK_MENU),
    }
}

impl LimeTextService_Impl {
    /// Panic firewall for non-key entry points; see `crate::guard`.
    fn guarded<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        guard_recovering(|| self.shared.reset(), f)
    }

    /// Panic firewall for key handlers: a panic leaves the key to the app.
    fn guarded_key(&self, f: impl FnOnce() -> Result<BOOL>) -> Result<BOOL> {
        guard_key(|| self.shared.reset(), f)
    }

    fn activate(&self, thread_mgr: Ref<ITfThreadMgr>, client_id: u32) -> Result<()> {
        let thread_mgr = thread_mgr.ok()?.clone();
        let keystroke: ITfKeystrokeMgr = thread_mgr.cast()?;
        let sink: ITfKeyEventSink = self.to_object().to_interface();
        // SAFETY: COM call on interfaces held by this service; arguments outlive the call.
        unsafe { keystroke.AdviseKeyEventSink(client_id, &sink, true)? };
        let ui_manager = thread_mgr.cast::<ITfUIElementMgr>().ok();
        *self.activation.borrow_mut() = Some(Activation {
            thread_mgr,
            client_id,
        });
        self.shared.ui_elements.borrow_mut().attach(ui_manager);
        self.install_ui();
        let pipe_name = self.pipe_name.as_deref();
        let started = Refinement::start(Rc::clone(&self.shared), client_id, pipe_name);
        *self.refinement.borrow_mut() = started.map(Rc::new);
        Ok(())
    }

    /// Cloned out of the cell so no borrow is held across a COM call.
    fn refinement(&self) -> Option<Rc<Refinement>> {
        self.refinement.borrow().clone()
    }

    /// Underlines and the mode indicator are polish: if either cannot be set
    /// up, the IME still types, just without that nicety.
    fn install_ui(&self) {
        // SAFETY: COM call on interfaces held by this service; arguments outlive the call.
        let atoms = unsafe {
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        }
        .and_then(|manager| AttrAtoms::register(&manager));
        self.shared.atoms.set(atoms.unwrap_or_default());
        let mode = self.shared.view.borrow().mode;
        *self.shared.indicator.borrow_mut() = InputModeIndicator::add(mode).ok();
    }

    fn client_id(&self) -> Result<u32> {
        self.activation
            .borrow()
            .as_ref()
            .map(|a| a.client_id)
            .ok_or_else(|| E_FAIL.into())
    }

    fn edit(&self, context: &ITfContext, op: EditOp) -> Result<()> {
        let sink: ITfCompositionSink = self.to_object().to_interface();
        request(context, self.client_id()?, &sink, &self.shared, op)
    }

    fn key_context(&self) -> KeyContext {
        let view = self.shared.view.borrow();
        KeyContext {
            mode: view.mode,
            composing: !view.preedit.is_empty(),
        }
    }

    /// Whether the IME must stay out of the field `context` shows: the keyboard
    /// is switched off there, or it takes a password or PIN. The input scope
    /// needs an edit session, so it is cached; see `FieldCache` for when it is
    /// read again.
    fn field_is_inert(&self, context: &ITfContext, composing: bool) -> bool {
        if keyboard_off(context) {
            return true;
        }
        let cached = self.field.borrow().lookup(context, composing);
        if let Some(secret) = cached {
            return secret;
        }
        let Ok(client_id) = self.client_id() else {
            return false;
        };
        match read_secret(context, client_id) {
            Some(secret) => {
                self.field.borrow_mut().store(context, secret);
                secret
            }
            None => {
                self.field.borrow_mut().clear();
                false
            }
        }
    }

    /// The one decision `OnTestKeyDown` and `OnKeyDown` share. The field is
    /// only looked at for a key the IME would take: any other key reaches the
    /// application whatever the field is.
    fn route_key(&self, pic: &Ref<ITfContext>, vk: u32, lparam: LPARAM) -> (Route, KeyContext) {
        let ctx = self.key_context();
        let mods = read_modifiers();
        let route = route(vk, mods, layout_symbol(vk, lparam, mods), ctx);
        let inert = is_eaten(route, ctx)
            && pic
                .ok()
                .is_ok_and(|context| self.field_is_inert(context, ctx.composing));
        (if inert { quiet_route(ctx) } else { route }, ctx)
    }

    /// Takes the session's current view as the one on screen and shows its mode.
    fn adopt_view(&self) -> lime_core::View {
        let view = self.shared.session.borrow().view();
        *self.shared.view.borrow_mut() = view.clone();
        self.show_mode(view.mode);
        view
    }

    fn show_mode(&self, mode: InputMode) {
        if let Some(indicator) = self.shared.indicator.borrow().as_ref() {
            // The language bar is told lazily; a failed update only leaves a stale glyph.
            let _ = indicator.set_mode(mode);
        }
    }

    /// Runs `key` through the session and renders the outcome. Returns whether
    /// the key was consumed.
    fn handle(&self, context: &ITfContext, key: Key) -> Result<bool> {
        let refinement = self.refinement();
        let _hold: Option<Hold<'_>> = refinement.as_deref().map(Refinement::hold);
        let was_composing = self.key_context().composing;
        let reaction = self.shared.session.borrow_mut().handle(key);
        let view = self.adopt_view();
        if reaction.commit.is_some() || was_composing || !view.preedit.is_empty() {
            self.edit(
                context,
                EditOp::Apply {
                    commit: reaction.commit,
                    view,
                },
            )?;
        }
        if let Some(refinement) = &refinement {
            refinement.after_key();
        }
        Ok(reaction.consumed)
    }

    /// Keeps the text on screen as final and forgets the composition.
    fn finalize(&self, context: &ITfContext) -> Result<()> {
        let ended = self.edit(context, EditOp::Finalize);
        self.forget_composition();
        ended
    }

    /// Finalizes in the context the composition lives in, which is not the
    /// key's once the focus has moved on; `fallback` serves when there is none.
    fn finalize_active(&self, fallback: Option<&ITfContext>) -> Result<()> {
        // Cloned so no borrow is held across the COM call.
        let home = self
            .shared
            .composition
            .borrow()
            .as_ref()
            .map(|active| active.context.clone());
        match home.as_ref().or(fallback) {
            Some(context) => self.finalize(context),
            None => Ok(()),
        }
    }

    fn forget_composition(&self) {
        if let Some(refinement) = self.refinement() {
            refinement.forget();
        }
        *self.shared.composition.borrow_mut() = None;
        self.shared.session.borrow_mut().reset();
        self.adopt_view();
        self.shared.hide_candidates();
    }
}

impl ITfTextInputProcessor_Impl for LimeTextService_Impl {
    fn Activate(&self, ptim: Ref<ITfThreadMgr>, tid: u32) -> Result<()> {
        self.guarded(|| self.activate(ptim, tid))
    }

    fn Deactivate(&self) -> Result<()> {
        self.guarded(|| {
            // First, so that no answer is applied to what is being wound down. Dropping
            // it ends the worker thread and destroys the window.
            let stopped = self.refinement.borrow_mut().take();
            drop(stopped);
            let committed = self.finalize_active(None);
            self.shared.hide_candidates();
            self.field.borrow_mut().clear();
            self.shared.ui_elements.borrow_mut().attach(None);
            let removed = match self.shared.indicator.borrow_mut().take() {
                Some(indicator) => indicator.remove(),
                None => Ok(()),
            };
            let Some(activation) = self.activation.borrow_mut().take() else {
                return committed.and(removed);
            };
            let keystroke: ITfKeystrokeMgr = activation.thread_mgr.cast()?;
            // SAFETY: COM call on interfaces held by this service; arguments outlive the call.
            let unadvised = unsafe { keystroke.UnadviseKeyEventSink(activation.client_id) };
            committed.and(removed).and(unadvised)
        })
    }
}

impl ITfTextInputProcessorEx_Impl for LimeTextService_Impl {
    fn ActivateEx(&self, ptim: Ref<ITfThreadMgr>, tid: u32, _flags: u32) -> Result<()> {
        self.guarded(|| self.activate(ptim, tid))
    }
}

impl ITfKeyEventSink_Impl for LimeTextService_Impl {
    fn OnSetFocus(&self, _foreground: BOOL) -> Result<()> {
        self.guarded(|| Ok(()))
    }

    fn OnTestKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        self.guarded_key(|| {
            let (route, ctx) = self.route_key(&pic, wparam.0 as u32, lparam);
            Ok(is_eaten(route, ctx).into())
        })
    }

    // Key-up is never eaten: the application sees a lone WM_KEYUP for keys we
    // consumed on key-down, which is harmless and keeps this sink stateless.
    fn OnTestKeyUp(&self, _pic: Ref<ITfContext>, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        self.guarded_key(|| Ok(false.into()))
    }

    fn OnKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        self.guarded_key(|| match self.route_key(&pic, wparam.0 as u32, lparam).0 {
            Route::Handle(key) => {
                let context = pic.ok().map_err(|_| E_POINTER)?;
                Ok(self.handle(context, key)?.into())
            }
            Route::FinalizeAndPass => {
                let context = pic.ok().map_err(|_| E_POINTER)?;
                self.finalize_active(Some(context))?;
                Ok(false.into())
            }
            Route::Pass => Ok(false.into()),
        })
    }

    fn OnKeyUp(&self, _pic: Ref<ITfContext>, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        self.guarded_key(|| Ok(false.into()))
    }

    fn OnPreservedKey(&self, _pic: Ref<ITfContext>, _rguid: *const GUID) -> Result<BOOL> {
        self.guarded_key(|| Ok(false.into()))
    }
}

impl ITfCompositionSink_Impl for LimeTextService_Impl {
    fn OnCompositionTerminated(
        &self,
        _ecwrite: u32,
        _composition: Ref<ITfComposition>,
    ) -> Result<()> {
        self.guarded(|| {
            // The application ended the composition (focus change, click, ...);
            // keep no state that refers to it.
            self.forget_composition();
            Ok(())
        })
    }
}

// The pointer parameters come from the fixed COM method signature, which the
// trait cannot mark `unsafe`; they are null-checked before use.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl ITfDisplayAttributeProvider_Impl for LimeTextService_Impl {
    fn EnumDisplayAttributeInfo(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        self.guarded(|| Ok(AttributeEnum::new(0).into()))
    }

    fn GetDisplayAttributeInfo(&self, guid: *const GUID) -> Result<ITfDisplayAttributeInfo> {
        self.guarded(|| {
            // SAFETY: COM passes a valid GUID pointer; null is rejected first.
            let guid = unsafe { guid.as_ref() }.ok_or(E_POINTER)?;
            attribute_info(guid)
        })
    }
}
