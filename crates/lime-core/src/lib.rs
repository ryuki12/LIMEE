//! LIME core: romaji input, dictionary, lattice conversion and the live engine.

pub mod converter;
pub mod dict;
mod learned;
pub mod learning;
pub mod romaji;
mod romaji_table;
pub mod session;
#[cfg(test)]
mod testing;

pub use converter::{Converter, Segment};
pub use dict::{DictError, Dictionary};
pub use learning::{Learning, NoLearning};
pub use session::{
    CandidateList, FunctionKey, InputMode, Key, PreeditSegment, Reaction, SegmentStyle, Session,
    View,
};
