//! Candidate list for one bunsetsu.

use crate::converter::{Converter, MIN_HEAD_CHARS_TO_LEARN_ALONE, Segment, Word};
use crate::dict::EntryView;

use super::english;
use super::kana;
use super::unit;
use super::{CandidateList, Ctx};

/// Dictionary readings have up to a few hundred words (the most common name readings);
/// this keeps the list, and the time to build it, bounded however a dictionary grows.
const MAX_CONVERSIONS: usize = 300;

/// The words next to a bunsetsu, whose connection costs decide which alternative reads
/// best in place.
#[derive(Debug, Clone, Copy)]
pub(super) struct Neighbors {
    /// Right id of the last word before the bunsetsu.
    pub before: u16,
    /// Left id of the first word after it.
    pub after: u16,
}

fn push_new(items: &mut Vec<String>, surface: String) {
    if !surface.is_empty() && !items.contains(&surface) {
        items.push(surface);
    }
}

/// The words of `reading` as the dictionary alone reads them. Learned choices are left
/// out on purpose: the split between head and tail must not depend on what was chosen.
pub(super) fn analyze(ctx: &Ctx, reading: &str) -> Segment {
    Converter::new(ctx.dict).convert_one(reading)
}

/// Cost of the path before -> `head` -> `tail` -> after. Costs that are the same for every
/// head are included so that heads with a tail and whole-reading words compare.
fn placed_cost(ctx: &Ctx, neighbors: Neighbors, head: &EntryView, tail: &[Word]) -> i32 {
    let link = |right, left| ctx.dict.connection_cost(right, left);
    let mut cost = link(neighbors.before, head.left_id) + i32::from(head.cost);
    let mut right = head.right_id;
    for word in tail {
        cost += link(right, word.left_id) + word.cost;
        right = word.right_id;
    }
    cost + link(right, neighbors.after)
}

/// Other readings of the bunsetsu, cheapest in place first: the head replaced with the
/// tail kept, and the dictionary's words for the whole reading.
fn conversions(ctx: &Ctx, reading: &str, analysis: &Segment, neighbors: Neighbors) -> Vec<String> {
    let tail = analysis.tail_words();
    let mut priced: Vec<(i32, String)> = Vec::new();
    if !tail.is_empty() {
        let tail_surface = analysis.tail_surface();
        for entry in ctx.dict.lookup(&analysis.head_reading()) {
            let cost = placed_cost(ctx, neighbors, &entry, tail);
            priced.push((cost, format!("{}{tail_surface}", entry.surface())));
        }
    }
    for entry in ctx.dict.lookup(reading) {
        priced.push((
            placed_cost(ctx, neighbors, &entry, &[]),
            entry.surface().to_string(),
        ));
    }
    priced.sort_by_key(|(cost, _)| *cost);
    priced.into_iter().map(|(_, surface)| surface).collect()
}

/// The user's choices that apply to the bunsetsu: for all of it, and for its head alone.
fn learned(ctx: &Ctx, reading: &str, analysis: &Segment) -> Vec<String> {
    let whole = ctx.learning.lookup(&unit::whole_key(analysis, reading));
    let head_reading = analysis.head_reading();
    let long_enough = head_reading.chars().count() >= MIN_HEAD_CHARS_TO_LEARN_ALONE;
    let head = (analysis.tail_start().is_some() && long_enough)
        .then(|| ctx.learning.lookup(&head_reading))
        .flatten()
        .map(|surface| surface + &analysis.tail_surface());
    whole.into_iter().chain(head).collect()
}

/// The current text first, then the user's choices, then other readings by how well they
/// fit in place (see `conversions`), then the typed letters (`raw`, when the bunsetsu came
/// from romaji) and the reading in hiragana and katakana.
pub(super) fn build(
    ctx: &Ctx,
    reading: &str,
    current: &str,
    raw: Option<&str>,
    neighbors: Neighbors,
) -> CandidateList {
    let analysis = analyze(ctx, reading);
    let mut items = vec![current.to_string()];
    for surface in learned(ctx, reading, &analysis) {
        push_new(&mut items, surface);
    }
    let before_conversions = items.len();
    for surface in conversions(ctx, reading, &analysis, neighbors) {
        if items.len() - before_conversions >= MAX_CONVERSIONS {
            break;
        }
        push_new(&mut items, surface);
    }
    for form in raw.map(english::alphabet_forms).unwrap_or_default() {
        push_new(&mut items, form);
    }
    push_new(&mut items, reading.to_string());
    push_new(&mut items, kana::to_katakana(reading));
    CandidateList { items, selected: 0 }
}
