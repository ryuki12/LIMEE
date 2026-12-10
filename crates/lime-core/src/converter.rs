//! Lattice + Viterbi conversion from hiragana to kanji-kana text.
//!
//! Edge weight is the word cost plus the dictionary's connection cost from the
//! previous word's right POS id to this word's left POS id. BOS and EOS use POS id 0.

use crate::dict::Dictionary;

/// Priced above any ordinary word so unknown text only wins where nothing covers it.
const UNKNOWN_CHAR_COST: i32 = 10_000;
const BOUNDARY_POS: u16 = 0;
const NO_NODE: u32 = u32::MAX;
const NO_ENTRY: usize = usize::MAX;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub reading: String,
    pub surface: String,
}

/// One lattice edge. Positions are byte offsets into the input.
struct Node {
    start: usize,
    entry: usize,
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
}

struct Lattice {
    nodes: Vec<Node>,
    /// Per byte offset: head of the list of nodes that end there.
    ending_at: Vec<u32>,
}

impl Lattice {
    fn new(len: usize) -> Lattice {
        Lattice {
            nodes: Vec::with_capacity(len * 8),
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
        Converter { dict }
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
        for entry in self.dict.common_prefix(rest) {
            let end = start + entry.reading_len;
            if !kana.is_char_boundary(end) {
                continue;
            }
            let reach = self.reach_cached(lattice, memo, start, entry.left_id);
            lattice.push(
                end,
                Node {
                    start,
                    entry: entry.index(),
                    right_id: entry.right_id,
                    total: reach.cost + i32::from(entry.cost),
                    prev: reach.prev,
                    next_ending_here: NO_NODE,
                },
            );
        }
        let unknown = self.dict.unknown_pos();
        let reach = self.reach_cached(lattice, memo, start, unknown);
        let width = rest.chars().next().map_or(0, char::len_utf8);
        lattice.push(
            start + width,
            Node {
                start,
                entry: NO_ENTRY,
                right_id: unknown,
                total: reach.cost + UNKNOWN_CHAR_COST,
                prev: reach.prev,
                next_ending_here: NO_NODE,
            },
        );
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
            let known = node.entry != NO_ENTRY;
            match out.last_mut() {
                Some(seg) if !known && !prev_known => {
                    seg.reading.push_str(reading);
                    seg.surface.push_str(reading);
                }
                _ => out.push(Segment {
                    reading: reading.to_string(),
                    surface: if known {
                        self.dict.surface(node.entry).to_string()
                    } else {
                        reading.to_string()
                    },
                }),
            }
            prev_known = known;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{dict, Link, Word};

    fn convert(d: &Dictionary, kana: &str) -> String {
        Converter::new(d)
            .convert(kana)
            .iter()
            .map(|s| s.surface.as_str())
            .collect()
    }

    const NOUN: u16 = 1;

    #[test]
    fn empty_input_yields_no_segments() {
        assert!(Converter::new(&Dictionary::empty()).convert("").is_empty());
    }

    #[test]
    fn empty_dictionary_leaves_everything_as_typed() {
        assert_eq!(convert(&Dictionary::empty(), "きょうは"), "きょうは");
    }

    #[test]
    fn cheaper_total_path_wins_over_greedy_longest_match() {
        let words: [Word; 3] = [
            ("きょう", "今日", NOUN, NOUN, 100),
            ("きょうと", "京都", NOUN, NOUN, 5000),
            ("と", "と", NOUN, NOUN, 100),
        ];
        let d = dict(&words, 2, &[], NOUN);
        assert_eq!(convert(&d, "きょうと"), "今日と");
    }

    #[test]
    fn longest_match_wins_when_it_is_cheaper() {
        let words: [Word; 3] = [
            ("きょう", "今日", NOUN, NOUN, 100),
            ("きょうと", "京都", NOUN, NOUN, 150),
            ("と", "と", NOUN, NOUN, 100),
        ];
        let d = dict(&words, 2, &[], NOUN);
        assert_eq!(convert(&d, "きょうと"), "京都");
    }

    // "あい" as one word costs 100; as あ(2)+い(3) it costs 80 plus the link 2 -> 3.
    fn split_or_whole(link_cost: i16) -> String {
        let words: [Word; 3] = [
            ("あい", "愛", 1, 1, 100),
            ("あ", "亜", 2, 2, 40),
            ("い", "伊", 3, 3, 40),
        ];
        let links: [Link; 1] = [(2, 3, link_cost)];
        convert(&dict(&words, 4, &links, 1), "あい")
    }

    #[test]
    fn connection_cost_changes_the_chosen_path() {
        assert_eq!(split_or_whole(0), "亜伊");
        assert_eq!(split_or_whole(50), "愛");
    }

    #[test]
    fn bos_and_eos_connection_costs_are_applied() {
        let words: [Word; 2] = [("あ", "亜", 2, 2, 10), ("あ", "阿", 3, 3, 20)];
        let from_bos: [Link; 1] = [(0, 2, 100)];
        assert_eq!(convert(&dict(&words, 4, &from_bos, 1), "あ"), "阿");
        let to_eos: [Link; 1] = [(3, 0, 100)];
        assert_eq!(convert(&dict(&words, 4, &to_eos, 1), "あ"), "亜");
    }

    #[test]
    fn unknown_chars_pass_through_and_merge() {
        let words: [Word; 1] = [("は", "は", NOUN, NOUN, 100)];
        let d = dict(&words, 2, &[], NOUN);
        let segs = Converter::new(&d).convert("ぬぬは");
        let pairs: Vec<_> = segs
            .iter()
            .map(|s| (s.reading.as_str(), s.surface.as_str()))
            .collect();
        assert_eq!(pairs, [("ぬぬ", "ぬぬ"), ("は", "は")]);
    }

    #[test]
    fn segments_keep_the_reading_of_each_word() {
        let words: [Word; 2] = [
            ("わたし", "私", NOUN, NOUN, 100),
            ("は", "は", NOUN, NOUN, 100),
        ];
        let d = dict(&words, 2, &[], NOUN);
        let segs = Converter::new(&d).convert("わたしは");
        let pairs: Vec<_> = segs
            .iter()
            .map(|s| (s.reading.as_str(), s.surface.as_str()))
            .collect();
        assert_eq!(pairs, [("わたし", "私"), ("は", "は")]);
    }

    #[test]
    fn non_hiragana_input_is_kept() {
        let words: [Word; 1] = [("あ", "亜", NOUN, NOUN, 100)];
        let d = dict(&words, 2, &[], NOUN);
        assert_eq!(convert(&d, "a1あ"), "a1亜");
    }
}
