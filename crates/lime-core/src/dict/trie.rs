//! Read-only walk over a yada double array stored in borrowed bytes.
//!
//! yada's own searcher indexes with `get_unchecked` and asserts on malformed
//! units, which is not acceptable for a file we only validated at the header
//! level. This walk uses checked reads and simply stops on malformed data.

use yada::unit::{UNIT_SIZE, Unit};

fn unit_at(trie: &[u8], index: usize) -> Option<Unit> {
    let at = index.checked_mul(UNIT_SIZE)?;
    let b = trie.get(at..at.checked_add(UNIT_SIZE)?)?;
    Some(Unit::from_u32(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
}

/// Yields `(value, matched_len_in_bytes)` for every stored key that is a prefix of `key`.
pub struct PrefixSearch<'a> {
    trie: &'a [u8],
    key: &'a [u8],
    unit_id: usize,
    key_pos: usize,
}

pub fn common_prefix_search<'a>(trie: &'a [u8], key: &'a [u8]) -> PrefixSearch<'a> {
    PrefixSearch {
        trie,
        key,
        unit_id: 0,
        key_pos: 0,
    }
}

impl Iterator for PrefixSearch<'_> {
    type Item = (u32, usize);

    fn next(&mut self) -> Option<Self::Item> {
        while self.key_pos < self.key.len() {
            let unit = unit_at(self.trie, self.unit_id)?;
            let c = self.key[self.key_pos];
            self.key_pos += 1;
            let next_id = unit.offset() ^ self.unit_id as u32 ^ u32::from(c);
            self.unit_id = next_id as usize;
            let unit = unit_at(self.trie, self.unit_id)?;
            if unit.label() != u32::from(c) {
                self.key_pos = self.key.len();
                return None;
            }
            if unit.has_leaf() {
                let leaf = unit_at(self.trie, (unit.offset() ^ self.unit_id as u32) as usize)?;
                return Some((leaf.value(), self.key_pos));
            }
        }
        None
    }
}

/// Value stored for exactly `key`, if any.
pub fn exact_match(trie: &[u8], key: &[u8]) -> Option<u32> {
    common_prefix_search(trie, key)
        .find(|&(_, len)| len == key.len())
        .map(|(value, _)| value)
}
