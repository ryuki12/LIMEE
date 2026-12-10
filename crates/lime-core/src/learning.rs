//! The user's own choices, which always beat the dictionary (docs/SPEC.md).

/// Where learned conversions live. Implementations must be safe to share
/// across threads; the SQLite one is also shared across processes.
pub trait Learning: Send + Sync {
    /// The surface the user last chose for exactly this reading.
    fn lookup(&self, reading: &str) -> Option<String>;
    fn record(&self, reading: &str, surface: &str);
    fn forget(&self, reading: &str, surface: &str);
}

/// Learns nothing; for tests and for when the store cannot be opened.
#[derive(Debug, Default)]
pub struct NoLearning;

impl Learning for NoLearning {
    fn lookup(&self, _reading: &str) -> Option<String> {
        None
    }

    fn record(&self, _reading: &str, _surface: &str) {}

    fn forget(&self, _reading: &str, _surface: &str) {}
}
