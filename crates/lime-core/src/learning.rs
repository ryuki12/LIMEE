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

const RAW_KEY_PREFIX: &str = "raw:";

/// The `reading` under which a choice is stored for exactly these keystrokes
/// (`github` for typing g-i-t-h-u-b), as opposed to a kana reading.
///
/// A kana reading is made of kana and the digits and capitals typed between them,
/// never a colon, so `raw:` cannot begin one and the two never collide. Stores
/// need no support for this: it is an ordinary key.
pub(crate) fn raw_input_key(raw: &str) -> String {
    format!("{RAW_KEY_PREFIX}{raw}")
}
