//! Lattice + Viterbi conversion from hiragana to kanji-kana text.
//!
//! Edge weight is the word cost plus the dictionary's connection cost from the
//! previous word's right POS id to this word's left POS id. BOS and EOS use POS id 0.
//! The cheapest path's words are then grouped into bunsetsu (`bunsetsu`).

mod bunsetsu;
mod constrained;
mod keeping;
mod learned;
mod numeral;
mod shown;
mod target;

pub use bunsetsu::{MIN_HEAD_CHARS_TO_LEARN_ALONE, Segment, Word};
pub use shown::{Basis, Shown};

use crate::dict::{Dictionary, PosKind};
use crate::learning::{Learning, bunsetsu_key};

/// Priced above any ordinary word so unknown text only wins where nothing covers it.
const UNKNOWN_CHAR_COST: i32 = 10_000;
/// BOS/EOS, in the dictionary's numbering; also what a bunsetsu next to nothing connects to.
pub const BOUNDARY_POS: u16 = 0;
const NO_NODE: u32 = u32::MAX;

/// Where a lattice edge gets its surface from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Entry(u32),
    /// Index into `Lattice::texts`: a name the user taught that the dictionary has no word for.
    Learned(u32),
    /// Index into `Lattice::texts`: a number the text writes in digits (`constrained`).
    Digits(u32),
    /// A char nothing covers, shown as typed.
    Unknown,
}

/// One lattice edge. Positions are byte offsets into the input.
struct Node {
    start: usize,
    source: Source,
    left_id: u16,
    right_id: u16,
    /// The word's own cost, without connections.
    cost: i32,
    total: i32,
    prev: u32,
    next_ending_here: u32,
    /// Where the edge ends in the text a constrained conversion spells, in chars of the
    /// folded text; 0 in a conversion that spells nothing in particular.
    target_end: u32,
    /// The kana as the text writes it, for an edge that stands for a kana of the reading.
    shown: Option<char>,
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
    /// Right id of what comes before the text; BOS unless the text continues words already shown.
    before: u16,
    nodes: Vec<Node>,
    texts: Vec<String>,
    /// Per byte offset: head of the list of nodes that end there.
    ending_at: Vec<u32>,
}

impl Lattice {
    fn new(len: usize, before: u16) -> Lattice {
        Lattice {
            before,
            nodes: Vec::with_capacity(len * 8),
            texts: Vec::new(),
            ending_at: vec![NO_NODE; len + 1],
        }
    }

    fn push(&mut self, end: usize, mut node: Node) {
        node.next_ending_here = self.ending_at[end];
        self.ending_at[end] = self.nodes.len() as u32;
        self.nodes.push(node);
    }

    /// Where in the text a path can be when it reaches byte `start` of the reading.
    fn states_at(&self, start: usize, states: &mut Vec<usize>) {
        states.clear();
        if start == 0 {
            states.push(0);
            return;
        }
        let mut cursor = self.ending_at[start];
        while cursor != NO_NODE {
            let node = &self.nodes[cursor as usize];
            let end = node.target_end as usize;
            if !states.contains(&end) {
                states.push(end);
            }
            cursor = node.next_ending_here;
        }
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

    /// Cheapest predecessor for a word with `left_id` starting at byte `start` of the reading
    /// and, when `BY_TEXT`, at char `at` of the text. A separate instance for each keeps the
    /// plain conversion's loop free of a test it never needs.
    fn reach<const BY_TEXT: bool>(
        &self,
        lattice: &Lattice,
        (start, at): (usize, usize),
        left_id: u16,
    ) -> Reach {
        if start == 0 {
            let cost = self.dict.connection_cost(lattice.before, left_id);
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
            if (!BY_TEXT || node.target_end as usize == at) && cost < best.cost {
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

    fn reach_cached<const BY_TEXT: bool>(
        &self,
        lattice: &Lattice,
        memo: &mut Vec<Reach>,
        place: (usize, usize),
        left_id: u16,
    ) -> Reach {
        if let Some(hit) = memo.iter().find(|r| r.left_id == left_id) {
            return *hit;
        }
        let reach = self.reach::<BY_TEXT>(lattice, place, left_id);
        memo.push(reach);
        reach
    }

    fn expand_from(&self, lattice: &mut Lattice, memo: &mut Vec<Reach>, kana: &str, start: usize) {
        memo.clear();
        let rest = &kana[start..];
        for entry in self.dict.common_prefix(rest) {
            let end = start + entry.reading_len;
            if !kana.is_char_boundary(end) {
                continue;
            }
            let reach = self.reach_cached::<false>(lattice, memo, (start, 0), entry.left_id);
            let node = Node {
                start,
                source: Source::Entry(entry.index() as u32),
                left_id: entry.left_id,
                right_id: entry.right_id,
                cost: i32::from(entry.cost),
                total: reach.cost + i32::from(entry.cost),
                prev: reach.prev,
                next_ending_here: NO_NODE,
                target_end: 0,
                shown: None,
            };
            lattice.push(end, node);
        }
        for name in self.names_at(kana, start) {
            let reach = self.reach_cached::<false>(lattice, memo, (start, 0), name.left_id);
            lattice.texts.push(name.surface);
            let node = Node {
                start,
                source: Source::Learned((lattice.texts.len() - 1) as u32),
                left_id: name.left_id,
                right_id: name.right_id,
                cost: name.cost,
                total: reach.cost + name.cost,
                prev: reach.prev,
                next_ending_here: NO_NODE,
                target_end: 0,
                shown: None,
            };
            lattice.push(start + name.len, node);
        }
        let unknown = self.dict.unknown_pos();
        let reach = self.reach_cached::<false>(lattice, memo, (start, 0), unknown);
        let width = rest.chars().next().map_or(0, char::len_utf8);
        lattice.push(
            start + width,
            Node {
                start,
                source: Source::Unknown,
                left_id: unknown,
                right_id: unknown,
                cost: UNKNOWN_CHAR_COST,
                total: reach.cost + UNKNOWN_CHAR_COST,
                prev: reach.prev,
                next_ending_here: NO_NODE,
                target_end: 0,
                shown: None,
            },
        );
    }

    /// Splits `kana` into the cheapest sequence of words and groups them into bunsetsu;
    /// unknown chars pass through.
    pub fn convert(&self, kana: &str) -> Vec<Segment> {
        bunsetsu::group(self.words(kana))
            .into_iter()
            .map(|segment| self.with_learned_surface(segment))
            .collect()
    }

    /// The whole of `kana` as one bunsetsu, for text the user has stretched over several.
    pub fn convert_one(&self, kana: &str) -> Segment {
        self.with_learned_surface(Segment::from_words(self.words(kana)))
    }

    /// Applies what the user chose for this whole bunsetsu when its head is too short to
    /// be learned in the lattice. Only the surface changes, never the boundaries or the
    /// words around it. Only such bunsetsu are looked up, which keeps this cheap.
    fn with_learned_surface(&self, mut segment: Segment) -> Segment {
        if let Some(learning) = self.learning
            && segment.has_short_head_and_tail()
            && let Some(surface) = learning.lookup(&bunsetsu_key(&segment.reading))
        {
            segment.surface = surface;
        }
        segment
    }

    fn words(&self, kana: &str) -> Vec<Word> {
        self.words_after(kana, BOUNDARY_POS)
    }

    /// The words of `kana`, the first joined to a word whose right id is `before`.
    fn words_after(&self, kana: &str, before: u16) -> Vec<Word> {
        if kana.is_empty() {
            return Vec::new();
        }
        let mut lattice = Lattice::new(kana.len(), before);
        let mut memo = Vec::new();
        for (start, _) in kana.char_indices() {
            self.expand_from(&mut lattice, &mut memo, kana, start);
        }
        let last = self.best_final_node::<false>(&lattice, kana.len(), 0);
        self.apply_learning(kana, self.path_words(&lattice, kana, last))
    }

    /// The cheapest edge that ends the reading, at char `at` of the text when `BY_TEXT`.
    fn best_final_node<const BY_TEXT: bool>(
        &self,
        lattice: &Lattice,
        len: usize,
        at: usize,
    ) -> u32 {
        let mut best = (i32::MAX, NO_NODE);
        let mut cursor = lattice.ending_at[len];
        while cursor != NO_NODE {
            let node = &lattice.nodes[cursor as usize];
            let total = node.total + self.dict.connection_cost(node.right_id, BOUNDARY_POS);
            if (!BY_TEXT || node.target_end as usize == at) && total < best.0 {
                best = (total, cursor);
            }
            cursor = node.next_ending_here;
        }
        best.1
    }

    fn surface_of(&self, lattice: &Lattice, node: &Node, reading: &str) -> String {
        match node.source {
            Source::Entry(index) => self.dict.surface(index as usize).to_string(),
            Source::Learned(index) | Source::Digits(index) => lattice.texts[index as usize].clone(),
            Source::Unknown => node.shown.map_or_else(|| reading.to_string(), String::from),
        }
    }

    fn word_of(&self, lattice: &Lattice, node: &Node, reading: &str) -> Word {
        let (left_id, right_id) = (node.left_id, node.right_id);
        // A name is text of its own, so it starts a bunsetsu instead of hanging on the word
        // before it, as a run of learned words does (see `learned::merged`).
        let head = match node.source {
            Source::Learned(_) => PosKind::Independent,
            _ => self.dict.pos_kind(left_id),
        };
        Word {
            reading: reading.to_string(),
            surface: self.surface_of(lattice, node, reading),
            left_id,
            right_id,
            cost: node.cost,
            head,
            tail: self.dict.pos_kind(right_id),
        }
    }

    /// Chars nothing covers are one word however many there are. A word of digits only
    /// counts as a numeral, so that it and a numeral word after it make one bunsetsu.
    fn set_unknown_kinds(&self, word: &mut Word) {
        let numeric = word.reading.chars().all(|c| c.is_ascii_digit());
        let kind = |id| {
            if numeric {
                PosKind::Number
            } else {
                self.dict.pos_kind(id)
            }
        };
        word.head = kind(word.left_id);
        word.tail = kind(word.right_id);
    }

    fn path_words(&self, lattice: &Lattice, kana: &str, last: u32) -> Vec<Word> {
        let mut path = Vec::new();
        let mut cursor = last;
        while cursor != NO_NODE {
            let node = &lattice.nodes[cursor as usize];
            path.push(node);
            cursor = node.prev;
        }
        path.reverse();
        let mut out: Vec<Word> = Vec::with_capacity(path.len());
        let mut prev_known = true;
        for (i, node) in path.iter().enumerate() {
            let end = path.get(i + 1).map_or(kana.len(), |next| next.start);
            let reading = &kana[node.start..end];
            let known = node.source != Source::Unknown;
            match out.last_mut() {
                Some(word) if !known && !prev_known => {
                    word.reading.push_str(reading);
                    word.surface
                        .push_str(&self.surface_of(lattice, node, reading));
                    word.cost += node.cost;
                    self.set_unknown_kinds(word);
                }
                _ => {
                    let mut word = self.word_of(lattice, node, reading);
                    if !known {
                        self.set_unknown_kinds(&mut word);
                    }
                    out.push(word);
                }
            }
            prev_known = known;
        }
        out
    }
}

#[cfg(test)]
mod tests;
