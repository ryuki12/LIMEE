//! Shared by the tests that run against the real dictionary built by `cargo xtask dict`.

// Each test binary compiles this module and uses a different part of it.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use lime_core::{Dictionary, Key, Learning, Session};

pub fn open() -> Arc<Dictionary> {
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
pub struct Memory(Mutex<HashMap<String, String>>);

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
    fn forget(&self, reading: &str, surface: &str) {
        let mut map = self.0.lock().unwrap();
        if map.get(reading).is_some_and(|s| s == surface) {
            map.remove(reading);
        }
    }
}

pub fn type_str(session: &mut Session, text: &str) {
    text.chars().for_each(|c| {
        session.handle(Key::Char(c));
    });
}

pub fn shown(session: &Session) -> String {
    segments(session).concat()
}

/// The preedit as the bunsetsu it is made of.
pub fn segments(session: &Session) -> Vec<String> {
    session
        .view()
        .preedit
        .iter()
        .map(|s| s.text.clone())
        .collect()
}

/// A session over the real dictionary, with `romaji` typed and Space pressed.
pub fn selecting(learning: Arc<Memory>, romaji: &str) -> Session {
    let mut session = Session::new(open(), learning);
    type_str(&mut session, romaji);
    session.handle(Key::Space);
    session
}

pub fn candidates(session: &Session) -> Vec<String> {
    session
        .view()
        .candidates
        .expect("candidates are open")
        .items
}

/// Moves the selection to `surface` with Space and returns whether it was in the list.
pub fn choose(session: &mut Session, surface: &str) -> bool {
    let Some(index) = candidates(session).iter().position(|c| c == surface) else {
        return false;
    };
    (0..index).for_each(|_| {
        session.handle(Key::Space);
    });
    true
}
