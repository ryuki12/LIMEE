//! The text service object: TSF activation, key events and composition events.

use std::cell::RefCell;
use std::rc::Rc;

use windows::core::{implement, IUnknownImpl, Interface, Ref, Result, BOOL};
use windows::Win32::Foundation::{E_FAIL, E_POINTER, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext, ITfKeyEventSink,
    ITfKeyEventSink_Impl, ITfKeystrokeMgr, ITfTextInputProcessor_Impl, ITfTextInputProcessorEx,
    ITfTextInputProcessorEx_Impl, ITfThreadMgr,
};

use crate::dll::ObjectGuard;
use crate::edit_session::{request, EditOp};
use crate::guard::{guard_key, guard_recovering};
use crate::keys::{classify_key, KeyAction, KeyDecision, Modifiers};
use crate::state::{Shared, StaOnly};

struct Activation {
    thread_mgr: ITfThreadMgr,
    client_id: u32,
}

#[implement(ITfTextInputProcessorEx, ITfKeyEventSink, ITfCompositionSink, Agile = false)]
pub struct LimeTextService {
    _guard: ObjectGuard,
    shared: StaOnly<Rc<Shared>>,
    activation: StaOnly<RefCell<Option<Activation>>>,
}

impl LimeTextService {
    pub fn new() -> Self {
        Self {
            _guard: ObjectGuard::new(),
            shared: StaOnly(Rc::new(Shared::default())),
            activation: StaOnly(RefCell::new(None)),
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
    unsafe { GetKeyState(i32::from(vk.0)) < 0 }
}

fn read_modifiers() -> Modifiers {
    Modifiers { shift: is_down(VK_SHIFT), ctrl: is_down(VK_CONTROL), alt: is_down(VK_MENU) }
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
        unsafe { keystroke.AdviseKeyEventSink(client_id, &sink, true)? };
        *self.activation.borrow_mut() = Some(Activation { thread_mgr, client_id });
        Ok(())
    }

    fn client_id(&self) -> Result<u32> {
        self.activation.borrow().as_ref().map(|a| a.client_id).ok_or_else(|| E_FAIL.into())
    }

    fn edit(&self, context: &ITfContext, op: EditOp) -> Result<()> {
        let sink: ITfCompositionSink = self.to_object().to_interface();
        request(context, self.client_id()?, &sink, &self.shared, op)
    }

    fn decide(&self, wparam: WPARAM) -> KeyDecision {
        let composing = !self.shared.engine.borrow().is_empty();
        classify_key(wparam.0 as u32, read_modifiers(), composing)
    }

    fn apply(&self, context: &ITfContext, action: KeyAction) -> Result<()> {
        let op = match action {
            KeyAction::Char(c) => {
                if !self.shared.engine.borrow_mut().push_char(c) {
                    return Ok(());
                }
                EditOp::Update
            }
            KeyAction::Backspace => {
                self.shared.engine.borrow_mut().backspace();
                if self.shared.engine.borrow().is_empty() {
                    EditOp::End { commit: false }
                } else {
                    EditOp::Update
                }
            }
            KeyAction::Commit => EditOp::End { commit: true },
            KeyAction::Cancel => EditOp::End { commit: false },
        };
        self.edit(context, op)
    }

    /// Commits whatever is pending on the composition's own context.
    fn commit_pending(&self) -> Result<()> {
        let active = self.shared.composition.borrow().clone();
        match active {
            Some(active) => self.edit(&active.context, EditOp::End { commit: true }),
            None => {
                self.shared.engine.borrow_mut().clear();
                Ok(())
            }
        }
    }
}

impl ITfTextInputProcessor_Impl for LimeTextService_Impl {
    fn Activate(&self, ptim: Ref<ITfThreadMgr>, tid: u32) -> Result<()> {
        self.guarded(|| self.activate(ptim, tid))
    }

    fn Deactivate(&self) -> Result<()> {
        self.guarded(|| {
            let committed = self.commit_pending();
            let Some(activation) = self.activation.borrow_mut().take() else {
                return committed;
            };
            let keystroke: ITfKeystrokeMgr = activation.thread_mgr.cast()?;
            let unadvised = unsafe { keystroke.UnadviseKeyEventSink(activation.client_id) };
            *self.shared.composition.borrow_mut() = None;
            committed.and(unadvised)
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

    fn OnTestKeyDown(&self, _pic: Ref<ITfContext>, wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        self.guarded_key(|| Ok(matches!(self.decide(wparam), KeyDecision::Eat(_)).into()))
    }

    // Key-up is never eaten: the application sees a lone WM_KEYUP for keys we
    // consumed on key-down, which is harmless and keeps this sink stateless.
    fn OnTestKeyUp(&self, _pic: Ref<ITfContext>, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        self.guarded_key(|| Ok(false.into()))
    }

    fn OnKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        self.guarded_key(|| match self.decide(wparam) {
            KeyDecision::Eat(action) => {
                let context = pic.ok().map_err(|_| E_POINTER)?;
                self.apply(context, action)?;
                Ok(true.into())
            }
            KeyDecision::CommitAndPass => {
                let context = pic.ok().map_err(|_| E_POINTER)?;
                self.edit(context, EditOp::End { commit: true })?;
                Ok(false.into())
            }
            KeyDecision::Pass => Ok(false.into()),
        })
    }

    fn OnKeyUp(&self, _pic: Ref<ITfContext>, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        self.guarded_key(|| Ok(false.into()))
    }

    fn OnPreservedKey(&self, _pic: Ref<ITfContext>, _rguid: *const windows::core::GUID) -> Result<BOOL> {
        self.guarded_key(|| Ok(false.into()))
    }
}

impl ITfCompositionSink_Impl for LimeTextService_Impl {
    fn OnCompositionTerminated(&self, _ecwrite: u32, _composition: Ref<ITfComposition>) -> Result<()> {
        self.guarded(|| {
            // The application ended the composition (focus change, click, ...);
            // keep no state that refers to it.
            *self.shared.composition.borrow_mut() = None;
            self.shared.engine.borrow_mut().clear();
            Ok(())
        })
    }
}
