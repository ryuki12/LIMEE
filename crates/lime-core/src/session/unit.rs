//! What a chosen candidate teaches: the head of its bunsetsu, or the whole of it.

use crate::converter::{MIN_HEAD_CHARS_TO_LEARN_ALONE, Segment};
use crate::learning::bunsetsu_key;

use super::Ctx;
use super::candidates::analyze;

/// A reading and the surface the user chose for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pair {
    pub reading: String,
    pub surface: String,
}

/// The learnable pairs behind `surface` chosen for a bunsetsu reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Taught {
    pub whole: Pair,
    /// Set when only the head changed and it is long enough to stand alone: the next
    /// bunsetsu with the same head then follows, whatever is attached to it.
    pub head: Option<Pair>,
}

/// The key a choice for the whole bunsetsu `reading` is stored under. A one-char head such
/// as は of はが must not enter the lattice, where it would be rewritten wherever those
/// kana appear, so it gets a key that only a bunsetsu of exactly this reading looks up.
pub(super) fn whole_key(analysis: &Segment, reading: &str) -> String {
    if analysis.has_short_head_and_tail() {
        bunsetsu_key(reading)
    } else {
        reading.to_string()
    }
}

pub(super) fn taught(ctx: &Ctx, reading: &str, surface: &str) -> Taught {
    let analysis = analyze(ctx, reading);
    let whole = Pair {
        reading: whole_key(&analysis, reading),
        surface: surface.to_string(),
    };
    Taught {
        head: head_pair(&analysis, surface),
        whole,
    }
}

fn head_pair(analysis: &Segment, surface: &str) -> Option<Pair> {
    let head_reading = analysis.head_reading();
    let head_surface = surface.strip_suffix(&analysis.tail_surface())?;
    let head_is_replaceable = analysis.tail_start().is_some() && !head_surface.is_empty();
    let long_enough = head_reading.chars().count() >= MIN_HEAD_CHARS_TO_LEARN_ALONE;
    (head_is_replaceable && long_enough).then(|| Pair {
        reading: head_reading,
        surface: head_surface.to_string(),
    })
}

impl Taught {
    /// What `record` stores: the head alone when it is a learnable unit, else everything.
    pub fn to_record(&self) -> &Pair {
        self.head.as_ref().unwrap_or(&self.whole)
    }
}
