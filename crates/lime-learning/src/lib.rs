//! The user's conversion choices, kept in one SQLite file shared by every process.
//!
//! One IME process runs per application, so many processes open the same file at once.
//! Lookups are served from an in-memory map; the file is only consulted when another
//! process has changed it, so a keystroke never waits on the database.

mod error;
mod store;

pub use error::Error;
pub use store::{SqliteLearning, default_path};

#[cfg(test)]
mod tests;
