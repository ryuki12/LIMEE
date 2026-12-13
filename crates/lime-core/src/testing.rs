//! Tiny in-memory dictionaries for unit tests.

use crate::dict::{ConnectionMatrix, Dictionary, PosKind, WordEntry, build};

/// `(reading, surface, left_id, right_id, cost)`
pub type Word = (&'static str, &'static str, u16, u16, i16);
/// `(right_id, left_id, cost)`; every other cell is 0.
pub type Link = (u16, u16, i16);

/// `(pos_id, kind)`; every other id is `Independent`.
pub type Kinds = [(u16, PosKind)];

pub fn bytes(words: &[Word], size: usize, links: &[Link], unknown_pos: u16) -> Vec<u8> {
    bytes_with_kinds(words, size, links, unknown_pos, &[])
}

pub fn bytes_with_kinds(
    words: &[Word],
    size: usize,
    links: &[Link],
    unknown_pos: u16,
    kinds: &Kinds,
) -> Vec<u8> {
    let entries: Vec<WordEntry> = words
        .iter()
        .map(|&(reading, surface, left_id, right_id, cost)| WordEntry {
            reading,
            surface,
            left_id,
            right_id,
            cost,
        })
        .collect();
    let mut costs = vec![0i16; size * size];
    for &(r, l, c) in links {
        costs[usize::from(r) * size + usize::from(l)] = c;
    }
    let mut pos_kinds = vec![PosKind::Independent; size];
    for &(id, kind) in kinds {
        pos_kinds[usize::from(id)] = kind;
    }
    build(
        &entries,
        &ConnectionMatrix { size, costs },
        unknown_pos,
        &pos_kinds,
    )
    .expect("test dictionary builds")
}

pub fn dict(words: &[Word], size: usize, links: &[Link], unknown_pos: u16) -> Dictionary {
    Dictionary::from_bytes(bytes(words, size, links, unknown_pos)).expect("test dictionary opens")
}

pub fn dict_with_kinds(
    words: &[Word],
    size: usize,
    links: &[Link],
    unknown_pos: u16,
    kinds: &Kinds,
) -> Dictionary {
    Dictionary::from_bytes(bytes_with_kinds(words, size, links, unknown_pos, kinds))
        .expect("test dictionary opens")
}

/// Learning kept in memory, for tests that need `record` to be observable.
#[derive(Default)]
pub struct MemoryLearning(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl crate::Learning for MemoryLearning {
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
