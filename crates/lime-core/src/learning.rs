//! The user's own choices, which take the place of the dictionary's text for a reading
//! (docs/SPEC.md).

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
const BUNSETSU_KEY_PREFIX: &str = "bunsetsu:";

/// The `reading` under which a choice is stored for exactly these keystrokes
/// (`github` for typing g-i-t-h-u-b), as opposed to a kana reading.
///
/// A kana reading is made of kana and the digits and capitals typed between them,
/// never a colon, so `raw:` cannot begin one and the two never collide. Stores
/// need no support for this: it is an ordinary key.
pub(crate) fn raw_input_key(raw: &str) -> String {
    format!("{RAW_KEY_PREFIX}{raw}")
}

/// The `reading` under which a choice is stored for a whole bunsetsu whose head is too
/// short to be learned on its own (は of はが). It applies only to a bunsetsu of exactly
/// this reading, after the text is grouped, so it never takes part in finding the words;
/// under the plain reading it would match across bunsetsu boundaries (私|はが|くせい).
///
/// Kana readings never contain a colon, so this cannot collide with one.
pub(crate) fn bunsetsu_key(reading: &str) -> String {
    format!("{BUNSETSU_KEY_PREFIX}{reading}")
}
