//! Hand-over of the neural engine's answers from the client's worker thread to the
//! STA thread. The worker pushes and posts one window message; the STA thread
//! drains the queue when the message is dispatched.
//!
//! `posted` is true while a message is on its way, so a burst of answers costs one
//! message. The STA side must say when it consumed or declined a message
//! (`take`, `consumed`), or later answers would never be announced.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use lime_client::Answer;

/// Tells the window a message is due. `false` when it could not be posted.
pub type Poster = fn(window: isize) -> bool;

#[derive(Default)]
struct Slots {
    answers: VecDeque<Answer>,
    posted: bool,
    /// The raw window handle, or `None` before it exists and after it is destroyed.
    window: Option<isize>,
    /// The window is gone for good: answers have nowhere to go.
    closed: bool,
}

pub struct Mailbox {
    slots: Mutex<Slots>,
    poster: Poster,
}

impl Mailbox {
    pub fn new(poster: Poster) -> Self {
        Self {
            slots: Mutex::default(),
            poster,
        }
    }

    /// Where messages go. From now on a waiting answer is announced.
    pub fn attach(&self, window: isize) {
        let mut slots = self.lock();
        slots.window = Some(window);
        self.announce(&mut slots);
    }

    /// No message is posted after this returns, so the window may be destroyed. The
    /// lock is held while posting, which is what makes that true.
    pub fn detach(&self) {
        let mut slots = self.lock();
        slots.window = None;
        slots.closed = true;
        slots.answers.clear();
    }

    /// Worker thread.
    pub fn deliver(&self, answer: Answer) {
        let mut slots = self.lock();
        if slots.closed {
            return;
        }
        slots.answers.push_back(answer);
        self.announce(&mut slots);
    }

    /// STA thread: everything waiting, oldest first. The message that announced
    /// it is spent.
    pub fn take(&self) -> Vec<Answer> {
        let mut slots = self.lock();
        slots.posted = false;
        slots.answers.drain(..).collect()
    }

    /// STA thread: a message arrived but nothing is done with it now. Answers stay
    /// queued; `announce_waiting` brings them back.
    pub fn consumed(&self) {
        self.lock().posted = false;
    }

    /// STA thread: posts a message again if answers are waiting and none is on its way.
    pub fn announce_waiting(&self) {
        let mut slots = self.lock();
        self.announce(&mut slots);
    }

    fn announce(&self, slots: &mut Slots) {
        let Some(window) = slots.window else { return };
        if slots.posted || slots.answers.is_empty() {
            return;
        }
        slots.posted = (self.poster)(window);
    }

    fn lock(&self) -> MutexGuard<'_, Slots> {
        // Every update leaves the queue whole, so a poisoned lock is still sound.
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        /// Per thread, so tests running in parallel do not count each other's posts.
        static POSTS: Cell<usize> = const { Cell::new(0) };
    }

    fn posts() -> usize {
        POSTS.with(Cell::get)
    }

    fn counting(_window: isize) -> bool {
        POSTS.with(|posts| posts.set(posts.get() + 1));
        true
    }

    fn refusing(_window: isize) -> bool {
        false
    }

    fn answer(kana: &str) -> Answer {
        Answer {
            kana: kana.into(),
            surface: kana.into(),
        }
    }

    #[test]
    fn a_burst_posts_one_message_and_take_hands_over_all_in_order() {
        let mail = Mailbox::new(counting);
        mail.attach(1);

        mail.deliver(answer("a"));
        mail.deliver(answer("b"));
        assert_eq!(posts(), 1);

        let kana: Vec<_> = mail.take().into_iter().map(|a| a.kana).collect();
        assert_eq!(kana, ["a", "b"]);
        mail.deliver(answer("c"));
        assert_eq!(posts(), 2);
    }

    #[test]
    fn a_declined_message_keeps_the_answers_and_is_announced_once_when_asked() {
        let mail = Mailbox::new(counting);
        mail.attach(1);
        mail.deliver(answer("a"));

        mail.consumed();
        assert_eq!(posts(), 1);
        mail.announce_waiting();
        mail.announce_waiting();

        assert_eq!(posts(), 2);
        assert_eq!(mail.take().len(), 1);
    }

    #[test]
    fn nothing_is_posted_before_attach_or_after_detach() {
        let mail = Mailbox::new(counting);
        mail.deliver(answer("a"));
        assert_eq!(posts(), 0);

        mail.attach(1);
        assert_eq!(posts(), 1, "waiting answer is announced");

        mail.detach();
        mail.deliver(answer("b"));
        assert_eq!(posts(), 1);
        assert!(mail.take().is_empty());
    }

    #[test]
    fn a_message_that_could_not_be_posted_is_tried_again_with_the_next_answer() {
        let mail = Mailbox::new(refusing);
        mail.attach(1);
        mail.deliver(answer("a"));
        mail.deliver(answer("b"));

        assert_eq!(mail.take().len(), 2);
    }
}
