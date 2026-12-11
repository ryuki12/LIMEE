//! Candidate list for one segment.

use crate::converter::Converter;

use super::english;
use super::kana;
use super::{CandidateList, Ctx};

fn push_new(items: &mut Vec<String>, surface: String) {
    if !surface.is_empty() && !items.contains(&surface) {
        items.push(surface);
    }
}

/// Learned surface, dictionary words for exactly this reading by cost, the typed letters
/// (`raw`, when the segment came from romaji), then the reading in hiragana and katakana. `current` is preselected, and added if no source offers it
/// (a segment the user stretched over several words).
pub(super) fn build(
    ctx: &Ctx,
    reading: &str,
    current: &str,
    raw: Option<&str>,
) -> CandidateList {
    let mut items = Vec::new();
    if let Some(learned) = ctx.learning.lookup(reading) {
        push_new(&mut items, learned);
    }
    for entry in ctx.dict.lookup(reading) {
        push_new(&mut items, entry.surface().to_string());
    }
    for form in raw.map(english::alphabet_forms).unwrap_or_default() {
        push_new(&mut items, form);
    }
    push_new(&mut items, reading.to_string());
    push_new(&mut items, kana::to_katakana(reading));
    let selected = items.iter().position(|s| s == current).unwrap_or_else(|| {
        items.insert(0, current.to_string());
        0
    });
    CandidateList { items, selected }
}

/// What a segment of exactly `reading` shows by default: the user's choice, else the
/// cheapest word, else a conversion of the pieces.
pub(super) fn best_surface(ctx: &Ctx, reading: &str, converter: &Converter) -> String {
    if let Some(learned) = ctx.learning.lookup(reading) {
        return learned;
    }
    if let Some(entry) = ctx.dict.lookup(reading).next() {
        return entry.surface().to_string();
    }
    converter
        .convert(reading)
        .into_iter()
        .map(|s| s.surface)
        .collect()
}
