//! Candidate list for one bunsetsu.

use crate::converter::{Converter, MIN_HEAD_CHARS_TO_LEARN_ALONE, Segment};

use super::english;
use super::kana;
use super::unit;
use super::{CandidateList, Ctx};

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

/// What a candidate may replace: the head of the bunsetsu, when a tail follows it.
fn head_with_tail(analysis: &Segment) -> Option<(String, String)> {
    let tail = analysis.tail_surface();
    (!tail.is_empty()).then(|| (analysis.head_reading(), tail))
}

/// The current text first, then the user's choices, then the head replaced by other
/// words with the tail kept, then the dictionary's words for the whole reading, then
/// the typed letters (`raw`, when the bunsetsu came from romaji) and the reading in
/// hiragana and katakana.
pub(super) fn build(ctx: &Ctx, reading: &str, current: &str, raw: Option<&str>) -> CandidateList {
    let analysis = analyze(ctx, reading);
    let split = head_with_tail(&analysis);
    let mut items = vec![current.to_string()];
    if let Some(learned) = ctx.learning.lookup(&unit::whole_key(&analysis, reading)) {
        push_new(&mut items, learned);
    }
    if let Some((head_reading, tail)) = &split {
        if let Some(head) = learned_head(ctx, head_reading) {
            push_new(&mut items, head + tail);
        }
        for entry in ctx.dict.lookup(head_reading) {
            push_new(&mut items, format!("{}{tail}", entry.surface()));
        }
    }
    for entry in ctx.dict.lookup(reading) {
        push_new(&mut items, entry.surface().to_string());
    }
    for form in raw.map(english::alphabet_forms).unwrap_or_default() {
        push_new(&mut items, form);
    }
    push_new(&mut items, reading.to_string());
    push_new(&mut items, kana::to_katakana(reading));
    CandidateList { items, selected: 0 }
}

/// The user's choice for a head read alone, if it is long enough to be learned alone.
fn learned_head(ctx: &Ctx, head_reading: &str) -> Option<String> {
    (head_reading.chars().count() >= MIN_HEAD_CHARS_TO_LEARN_ALONE)
        .then(|| ctx.learning.lookup(head_reading))
        .flatten()
}
