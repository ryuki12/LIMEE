//! The neural engine's second opinion, from the service's side: ask after a key,
//! show the answer when it arrives.
//!
//! Nothing here waits. A key only hands the kana to the client's worker thread;
//! the answer comes back as a window message on the STA thread and is applied in
//! an edit session on the composition's own context. With no server, nothing
//! happens, silently.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use lime_client::{Answer, Client};

use crate::edit_session::request_refine;
use crate::refine_mail::Mailbox;
use crate::refine_window::{RefineWindow, post_answers};
use crate::state::Shared;

/// Everything the window procedure needs, shared with the owner. Not the service:
/// the window never holds a pointer to it.
struct Core {
    shared: Rc<Shared>,
    client_id: u32,
    mailbox: Arc<Mailbox>,
    /// Counts the reasons not to touch the session now: a key is being handled, or
    /// answers are being applied. A message that arrives meanwhile is set aside.
    holds: Cell<u32>,
    /// The kana last handed to the client, so the same one is not asked twice.
    asked: RefCell<Option<String>>,
}

/// Dropped in the reverse order of the fields: the worker thread ends first, then
/// the window goes, then the state they shared.
pub struct Refinement {
    client: Client,
    _window: RefineWindow,
    core: Rc<Core>,
}

/// Keeps answers from being applied while it lives. Answers that arrive meanwhile
/// are announced again, once, when the last hold ends.
pub struct Hold<'a>(&'a Core);

impl Refinement {
    /// Asks the server at `pipe_name`, or the current user's own. `None` when there is
    /// no server to name or nowhere to hear it (no window): then nothing is asked,
    /// and typing is unaffected.
    pub fn start(shared: Rc<Shared>, client_id: u32, pipe_name: Option<&str>) -> Option<Self> {
        let own_pipe;
        let pipe_name = match pipe_name {
            Some(name) => name,
            None => {
                own_pipe = lime_protocol::pipe_name().ok()?;
                &own_pipe
            }
        };
        let mailbox = Arc::new(Mailbox::new(post_answers));
        let to_mailbox = Arc::clone(&mailbox);
        let client = Client::with_listener(pipe_name, move |answer: Answer| {
            to_mailbox.deliver(answer);
        });
        let core = Rc::new(Core {
            shared,
            client_id,
            mailbox: Arc::clone(&mailbox),
            holds: Cell::new(0),
            asked: RefCell::new(None),
        });
        let on_mail = Rc::clone(&core);
        let window = RefineWindow::create(mailbox, Rc::new(move || on_mail.on_mail())).ok()?;
        Some(Self {
            client,
            _window: window,
            core,
        })
    }

    /// Call while a key is being handled, from before the session sees it until
    /// the screen shows the result: an answer applied in between would be undone by
    /// the key's own update.
    pub fn hold(&self) -> Hold<'_> {
        self.core.hold()
    }

    /// After a key was handled and shown: ask about the new kana, unless it is the
    /// one asked last. The composition's end forgets it, so the same word typed
    /// again is asked again.
    pub fn after_key(&self) {
        let core = &self.core;
        let composing = !core.shared.view.borrow().preedit.is_empty();
        if !composing {
            self.forget();
            return;
        }
        let request = core.shared.session.borrow().refine_request();
        let Some(kana) = request else { return };
        if core.asked.borrow().as_deref() == Some(kana.as_str()) {
            return;
        }
        self.client.submit(&kana);
        *core.asked.borrow_mut() = Some(kana);
    }

    pub fn forget(&self) {
        *self.core.asked.borrow_mut() = None;
    }
}

impl Core {
    fn hold(&self) -> Hold<'_> {
        self.holds.set(self.holds.get() + 1);
        Hold(self)
    }

    /// Runs on the STA thread when the window gets the message.
    fn on_mail(&self) {
        if self.holds.get() > 0 {
            // A COM call of ours pumped messages. Applying now would run inside it.
            self.mailbox.consumed();
            return;
        }
        let _hold = self.hold();
        for answer in self.mailbox.take() {
            self.apply(answer);
        }
    }

    /// Asks for the answer to be shown where the composition is. An answer with no
    /// composition to go to is dropped; one for a composition that is gone by the
    /// time the edit session runs is dropped there.
    fn apply(&self, answer: Answer) {
        // Cloned so no borrow is held across the COM call.
        let home = self
            .shared
            .composition
            .try_borrow()
            .ok()
            .and_then(|active| active.as_ref().map(|a| a.context.clone()));
        if let Some(context) = home {
            // A refused request only means the answer is not shown.
            let _ = request_refine(
                &context,
                self.client_id,
                &self.shared,
                answer.kana,
                answer.surface,
            );
        }
    }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        let core = self.0;
        core.holds.set(core.holds.get() - 1);
        if core.holds.get() == 0 {
            core.mailbox.announce_waiting();
        }
    }
}
