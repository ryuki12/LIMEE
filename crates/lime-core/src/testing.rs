//! Tiny in-memory dictionaries for unit tests.

use crate::dict::{build, ConnectionMatrix, Dictionary, WordEntry};

/// `(reading, surface, left_id, right_id, cost)`
pub type Word = (&'static str, &'static str, u16, u16, i16);
/// `(right_id, left_id, cost)`; every other cell is 0.
pub type Link = (u16, u16, i16);

pub fn bytes(words: &[Word], size: usize, links: &[Link], unknown_pos: u16) -> Vec<u8> {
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
    build(&entries, &ConnectionMatrix { size, costs }, unknown_pos).expect("test dictionary builds")
}

pub fn dict(words: &[Word], size: usize, links: &[Link], unknown_pos: u16) -> Dictionary {
    Dictionary::from_bytes(bytes(words, size, links, unknown_pos)).expect("test dictionary opens")
}
