//! LIME core: romaji input, dictionary, lattice conversion and the live engine.

pub mod converter;
pub mod dict;
pub mod engine;
pub mod romaji;
#[cfg(test)]
mod testing;

pub use converter::{Converter, Segment};
pub use dict::{DictError, Dictionary};
pub use engine::LiveEngine;
