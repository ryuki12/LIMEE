//! Behavior of the composition state machine, seen only through `handle` and `view`.

mod bunsetsu;
mod english;
mod idle;
mod learning;
mod live;
mod refine;
mod selecting;
mod symbols;

use std::sync::Arc;

use super::*;
use crate::testing::{MemoryLearning, Word, dict};

const NOUN: u16 = 1;
const WORDS: [Word; 14] = [
    ("きしゃ", "記者", NOUN, NOUN, 100),
    ("きしゃ", "貴社", NOUN, NOUN, 150),
    ("きしゃ", "汽車", NOUN, NOUN, 200),
    ("の", "の", NOUN, NOUN, 100),
    ("は", "は", NOUN, NOUN, 100),
    ("は", "歯", NOUN, NOUN, 300),
    ("は", "葉", NOUN, NOUN, 400),
    ("きょう", "今日", NOUN, NOUN, 100),
    ("いい", "いい", NOUN, NOUN, 100),
    ("てんき", "天気", NOUN, NOUN, 100),
    ("です", "です", NOUN, NOUN, 100),
    ("き", "木", NOUN, NOUN, 500),
    ("しゃ", "社", NOUN, NOUN, 500),
    ("かん", "缶", NOUN, NOUN, 100),
];

pub(super) fn session_with(learning: Arc<dyn Learning>) -> Session {
    Session::new(Arc::new(dict(&WORDS, 2, &[], NOUN)), learning)
}

pub(super) fn session() -> Session {
    session_with(Arc::new(MemoryLearning::default()))
}

pub(super) fn type_str(session: &mut Session, text: &str) {
    for c in text.chars() {
        assert!(session.handle(Key::Char(c)).consumed, "{c:?} not consumed");
    }
}

pub(super) fn texts(view: &View) -> Vec<(&str, SegmentStyle)> {
    view.preedit
        .iter()
        .map(|s| (s.text.as_str(), s.style))
        .collect()
}

pub(super) fn preedit_text(session: &Session) -> String {
    session
        .view()
        .preedit
        .iter()
        .map(|s| s.text.as_str())
        .collect()
}

pub(super) fn candidates(session: &Session) -> Vec<String> {
    session
        .view()
        .candidates
        .expect("candidates are open")
        .items
}

pub(super) fn selected(session: &Session) -> usize {
    session
        .view()
        .candidates
        .expect("candidates are open")
        .selected
}

/// Types `romaji`, opens the candidate list and returns the session.
pub(super) fn selecting(romaji: &str) -> Session {
    let mut s = session();
    type_str(&mut s, romaji);
    s.handle(Key::Space);
    s
}
