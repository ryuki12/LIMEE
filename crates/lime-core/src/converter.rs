//! Lattice + Viterbi conversion from hiragana to kanji-kana text.
//!
//! Edge weight is the word cost plus the dictionary's connection cost from the
//! previous word's right POS id to this word's left POS id. BOS and EOS use POS id 0.

use crate::dict::Dictionary;
use crate::learned::Learned;
use crate::learning::Learning;

/// Priced above any ordinary word so unknown text only wins where nothing covers it.
const UNKNOWN_CHAR_COST: i32 = 10_000;
const BOUNDARY_POS: u16 = 0;
const NO_NODE: u32 = u32::MAX;

/// Where a lattice edge gets its surface from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Entry(usize),
    /// Index into `Lattice::learned`: a user choice the dictionary has no word for.
    Learned(usize),
    /// A char nothing covers, shown as typed.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub reading: String,
    pub surface: String,
}

/// One lattice edge. Positions are byte offsets into the input.
struct Node {
    start: usize,
    source: Source,
    right_id: u16,
    total: i32,
    prev: u32,
    next_ending_here: u32,
}

/// Cheapest way to reach the start of a word whose left id is `left_id`.
#[derive(Clone, Copy)]
struct Reach {
    left_id: u16,
    cost: i32,
    prev: u32,
}

pub struct Converter<'a> {
    dict: &'a Dictionary,
    learning: Option<&'a dyn Learning>,
}

struct Lattice {
    nodes: Vec<Node>,
    learned: Vec<String>,
    /// Per byte offset: head of the list of nodes that end there.
    ending_at: Vec<u32>,
}

impl Lattice {
    fn new(len: usize) -> Lattice {
        Lattice {
            nodes: Vec::with_capacity(len * 8),
            learned: Vec::new(),
            ending_at: vec![NO_NODE; len + 1],
        }
    }

    fn push(&mut self, end: usize, mut node: Node) {
        node.next_ending_here = self.ending_at[end];
        self.ending_at[end] = self.nodes.len() as u32;
        self.nodes.push(node);
    }
}

impl<'a> Converter<'a> {
    pub fn new(dict: &'a Dictionary) -> Self {
        Converter {
            dict,
            learning: None,
        }
    }

    /// Like `new`, but the user's learned choices become part of the lattice, so they win
    /// inside longer text too.
    pub fn with_learning(dict: &'a Dictionary, learning: &'a dyn Learning) -> Self {
        Converter {
            dict,
            learning: Some(learning),
        }
    }

    /// Cheapest predecessor for a word with `left_id` starting at `start`.
    fn reach(&self, lattice: &Lattice, start: usize, left_id: u16) -> Reach {
        if start == 0 {
            let cost = self.dict.connection_cost(BOUNDARY_POS, left_id);
            return Reach {
                left_id,
                cost,
                prev: NO_NODE,
            };
        }
        let mut best = Reach {
            left_id,
            cost: i32::MAX,
            prev: NO_NODE,
        };
        let mut cursor = lattice.ending_at[start];
        while cursor != NO_NODE {
            let node = &lattice.nodes[cursor as usize];
            let cost = node.total + self.dict.connection_cost(node.right_id, left_id);
            if cost < best.cost {
                best = Reach {
                    left_id,
                    cost,
                    prev: cursor,
                };
            }
            cursor = node.next_ending_here;
        }
        best
    }

    fn reach_cached(
        &self,
        lattice: &Lattice,
        memo: &mut Vec<Reach>,
        start: usize,
        left_id: u16,
    ) -> Reach {
        if let Some(hit) = memo.iter().find(|r| r.left_id == left_id) {
            return *hit;
        }
        let reach = self.reach(lattice, start, left_id);
        memo.push(reach);
        reach
    }

    fn expand_from(&self, lattice: &mut Lattice, memo: &mut Vec<Reach>, kana: &str, start: usize) {
        memo.clear();
        let rest = &kana[start..];
        let mut learned = self.learned_at(kana, start);
        for entry in self.dict.common_prefix(rest) {
            let end = start + entry.reading_len;
            if !kana.is_char_boundary(end) {
                continue;
            }
            let bonus = learned.claim(entry.reading_len, entry.surface());
            let reach = self.reach_cached(lattice, memo, start, entry.left_id);
            let node = Node {
                start,
                source: Source::Entry(entry.index()),
                right_id: entry.right_id,
                total: reach.cost + i32::from(entry.cost) - bonus,
                prev: reach.prev,
                next_ending_here: NO_NODE,
            };
            lattice.push(end, node);
        }
        let unknown = self.dict.unknown_pos();
        for hit in learned.unclaimed() {
            let reach = self.reach_cached(lattice, memo, start, unknown);
            lattice.learned.push(hit.surface);
            let node = Node {
                start,
                source: Source::Learned(lattice.learned.len() - 1),
                right_id: unknown,
                total: reach.cost - hit.bonus,
                prev: reach.prev,
                next_ending_here: NO_NODE,
            };
            lattice.push(start + hit.len, node);
        }
        let reach = self.reach_cached(lattice, memo, start, unknown);
        let width = rest.chars().next().map_or(0, char::len_utf8);
        lattice.push(
            start + width,
            Node {
                start,
                source: Source::Unknown,
                right_id: unknown,
                total: reach.cost + UNKNOWN_CHAR_COST,
                prev: reach.prev,
                next_ending_here: NO_NODE,
            },
        );
    }

    fn learned_at(&self, kana: &str, start: usize) -> Learned {
        match self.learning {
            Some(learning) => Learned::at(learning, kana, start),
            None => Learned::none(),
        }
    }

    /// Splits `kana` into the cheapest sequence of words; unknown chars pass through.
    pub fn convert(&self, kana: &str) -> Vec<Segment> {
        if kana.is_empty() {
            return Vec::new();
        }
        let mut lattice = Lattice::new(kana.len());
        let mut memo = Vec::new();
        for (start, _) in kana.char_indices() {
            self.expand_from(&mut lattice, &mut memo, kana, start);
        }
        let last = self.best_final_node(&lattice, kana.len());
        self.segments(&lattice, kana, last)
    }

    fn best_final_node(&self, lattice: &Lattice, len: usize) -> u32 {
        let mut best = (i32::MAX, NO_NODE);
        let mut cursor = lattice.ending_at[len];
        while cursor != NO_NODE {
            let node = &lattice.nodes[cursor as usize];
            let total = node.total + self.dict.connection_cost(node.right_id, BOUNDARY_POS);
            if total < best.0 {
                best = (total, cursor);
            }
            cursor = node.next_ending_here;
        }
        best.1
    }

    fn surface_of(&self, lattice: &Lattice, source: Source, reading: &str) -> String {
        match source {
            Source::Entry(index) => self.dict.surface(index).to_string(),
            Source::Learned(index) => lattice.learned[index].clone(),
            Source::Unknown => reading.to_string(),
        }
    }

    fn segments(&self, lattice: &Lattice, kana: &str, last: u32) -> Vec<Segment> {
        let mut path = Vec::new();
        let mut cursor = last;
        while cursor != NO_NODE {
            let node = &lattice.nodes[cursor as usize];
            path.push(node);
            cursor = node.prev;
        }
        path.reverse();
        let mut out: Vec<Segment> = Vec::with_capacity(path.len());
        let mut prev_known = true;
        for (i, node) in path.iter().enumerate() {
            let end = path.get(i + 1).map_or(kana.len(), |next| next.start);
            let reading = &kana[node.start..end];
            let known = node.source != Source::Unknown;
            match out.last_mut() {
                Some(seg) if !known && !prev_known => {
                    seg.reading.push_str(reading);
                    seg.surface.push_str(reading);
                }
                _ => out.push(Segment {
                    reading: reading.to_string(),
                    surface: self.surface_of(lattice, node.source, reading),
                }),
            }
            prev_known = known;
        }
        out
    }
}

#[cfg(test)]
mod tests;
