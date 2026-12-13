//! The session against the real dictionary built by `cargo xtask dict`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use lime_core::{Dictionary, Key, Learning, Session};

fn open() -> Arc<Dictionary> {
    let path = std::env::var_os("LIME_DICT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/build/lime.dict"),
        PathBuf::from,
    );
    let dict = Dictionary::open(&path).unwrap_or_else(|e| {
        panic!(
            "cannot open {} ({e}); run `cargo xtask dict` first or set LIME_DICT",
            path.display()
        )
    });
    Arc::new(dict)
}

#[derive(Default)]
struct Memory(Mutex<HashMap<String, String>>);

impl Learning for Memory {
    fn lookup(&self, reading: &str) -> Option<String> {
        self.0.lock().unwrap().get(reading).cloned()
    }
    fn record(&self, reading: &str, surface: &str) {
        self.0
            .lock()
            .unwrap()
            .insert(reading.into(), surface.into());
    }
    fn forget(&self, _: &str, _: &str) {}
}

fn type_str(session: &mut Session, text: &str) {
    text.chars().for_each(|c| {
        session.handle(Key::Char(c));
    });
}

fn shown(session: &Session) -> String {
    session
        .view()
        .preedit
        .iter()
        .map(|s| s.text.as_str())
        .collect()
}

#[test]
fn a_sentence_is_converted_as_typed() {
    let mut s = Session::new(open(), Arc::new(Memory::default()));
    type_str(&mut s, "kyouhaiitenkidesune");
    assert_eq!(shown(&s), "今日はいい天気ですね");
    assert_eq!(
        s.handle(Key::Enter).commit.as_deref(),
        Some("今日はいい天気ですね")
    );
}

#[test]
fn symbols_do_not_cut_the_sentence_and_it_keeps_converting() {
    let mut s = Session::new(open(), Arc::new(Memory::default()));
    type_str(&mut s, "kyouhaiitenkidesune?");
    assert_eq!(shown(&s), "今日はいい天気ですね？");
    type_str(&mut s, "!/[kyou]");
    assert_eq!(shown(&s), "今日はいい天気ですね？！・「今日」");
    assert_eq!(
        s.handle(Key::Enter).commit.as_deref(),
        Some("今日はいい天気ですね？！・「今日」")
    );
}

#[test]
fn a_chosen_candidate_wins_later_inside_a_longer_sentence() {
    let learning = Arc::new(Memory::default());
    let dict = open();
    let mut s = Session::new(dict.clone(), learning.clone());
    type_str(&mut s, "kisha");
    let before = shown(&s);
    s.handle(Key::Space);
    let items = s.view().candidates.expect("candidates").items;
    let other = items
        .iter()
        .find(|i| **i != before && **i != "きしゃ" && **i != "キシャ")
        .cloned()
        .expect("another word");
    let index = items.iter().position(|i| *i == other).unwrap();
    s.handle(Key::Char(char::from_digit(index as u32 + 1, 10).unwrap()));
    s.handle(Key::Enter);
    assert_eq!(learning.lookup("きしゃ"), Some(other.clone()));

    let mut next = Session::new(dict, learning);
    type_str(&mut next, "kyouhakishanokishadesu");
    let text = shown(&next);
    assert_eq!(text.matches(&other).count(), 2, "{text}");
}

#[test]
fn a_one_char_choice_does_not_change_the_particle_in_a_sentence() {
    let learning = Arc::new(Memory::default());
    learning.record("は", "派");
    let mut alone = Session::new(open(), learning.clone());
    type_str(&mut alone, "ha");
    assert_eq!(shown(&alone), "派");

    let mut s = Session::new(open(), learning);
    type_str(&mut s, "kyouhaiitenki");
    assert_eq!(shown(&s), "今日はいい天気");
}
