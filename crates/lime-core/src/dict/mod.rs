//! Memory-mapped system dictionary: word trie, entry table and connection matrix.

mod build;
mod format;
mod pos_kind;
mod trie;

use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io;
use std::ops::Range;
use std::path::Path;

use memmap2::Mmap;

pub use build::{BuildError, ConnectionMatrix, WordEntry, build};
use format::{
    ENTRIES, ENTRY_SIZE, HEADER_SIZE, Layout, MATRIX, MATRIX_CELL_SIZE, POS_KINDS, RANGE_SIZE,
    RANGES, STRINGS, TRIE, decode_header, read_u16, read_u32,
};
pub use pos_kind::PosKind;

/// Returned for out-of-range POS ids so a corrupt entry can never be the cheap choice.
const INVALID_CONNECTION_COST: i32 = 30_000;

#[derive(Debug)]
pub enum DictError {
    Io(io::Error),
    Truncated,
    BadMagic,
    UnsupportedVersion(u32),
    InvalidHeader(&'static str),
    SectionOutOfBounds(&'static str),
    InconsistentSection(&'static str),
}

impl fmt::Display for DictError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "cannot read dictionary: {e}"),
            Self::Truncated => write!(f, "dictionary file is truncated"),
            Self::BadMagic => write!(f, "not a LIME dictionary (bad magic)"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported dictionary version {v}"),
            Self::InvalidHeader(field) => write!(f, "invalid dictionary header field: {field}"),
            Self::SectionOutOfBounds(s) => write!(f, "dictionary section `{s}` is out of bounds"),
            Self::InconsistentSection(s) => {
                write!(f, "dictionary section `{s}` has the wrong size")
            }
        }
    }
}

impl Error for DictError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

enum Storage {
    Mapped(Mmap),
    Owned(Vec<u8>),
}

pub struct Dictionary {
    storage: Storage,
    layout: Layout,
}

/// A dictionary word borrowed from the backing bytes.
#[derive(Clone, Copy)]
pub struct EntryView<'a> {
    dict: &'a Dictionary,
    index: usize,
    /// Length of the matched reading in UTF-8 bytes.
    pub reading_len: usize,
    pub left_id: u16,
    pub right_id: u16,
    pub cost: i16,
}

impl<'a> EntryView<'a> {
    /// Position of this entry in the entry table; stable for the life of the file.
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn surface(&self) -> &'a str {
        self.dict.surface(self.index)
    }
}

impl fmt::Debug for EntryView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EntryView")
            .field("surface", &self.surface())
            .field("reading_len", &self.reading_len)
            .field("left_id", &self.left_id)
            .field("right_id", &self.right_id)
            .field("cost", &self.cost)
            .finish()
    }
}

impl fmt::Debug for Dictionary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dictionary")
            .field("entries", &self.layout.entry_count)
            .field("matrix_size", &self.layout.matrix_size)
            .finish()
    }
}

impl Dictionary {
    /// Maps the file; only the header is read and checked, nothing is copied or parsed.
    pub fn open(path: impl AsRef<Path>) -> Result<Dictionary, DictError> {
        let file = File::open(path).map_err(DictError::Io)?;
        let len = file.metadata().map_err(DictError::Io)?.len();
        if len < HEADER_SIZE as u64 {
            return Err(DictError::Truncated);
        }
        // SAFETY: the map is read-only. The dictionary file is written once by
        // `cargo xtask dict` / the installer and replaced, never edited in place;
        // truncating it while mapped is the one case memmap2 cannot protect against.
        let map = unsafe { Mmap::map(&file) }.map_err(DictError::Io)?;
        Self::from_storage(Storage::Mapped(map))
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<Dictionary, DictError> {
        Self::from_storage(Storage::Owned(bytes))
    }

    /// A valid dictionary without words: every input stays unconverted.
    pub fn empty() -> Dictionary {
        Dictionary {
            storage: Storage::Owned(Vec::new()),
            layout: Layout::default(),
        }
    }

    fn from_storage(storage: Storage) -> Result<Dictionary, DictError> {
        let bytes = match &storage {
            Storage::Mapped(m) => &m[..],
            Storage::Owned(v) => &v[..],
        };
        let layout = decode_header(bytes)?;
        Ok(Dictionary { storage, layout })
    }

    fn bytes(&self) -> &[u8] {
        match &self.storage {
            Storage::Mapped(m) => m,
            Storage::Owned(v) => v,
        }
    }

    fn section(&self, which: usize) -> &[u8] {
        let range: Range<usize> = self.layout.sections[which].clone();
        self.bytes().get(range).unwrap_or(&[])
    }

    pub fn is_empty(&self) -> bool {
        self.layout.entry_count == 0
    }

    pub fn entry_count(&self) -> usize {
        self.layout.entry_count
    }

    pub fn matrix_size(&self) -> usize {
        self.layout.matrix_size
    }

    /// POS id given to characters that no dictionary word covers.
    pub fn unknown_pos(&self) -> u16 {
        self.layout.unknown_pos
    }

    /// Cost of moving from a word ending in `right_id` to one starting with `left_id`.
    pub fn connection_cost(&self, right_id: u16, left_id: u16) -> i32 {
        let size = self.layout.matrix_size;
        let (r, l) = (usize::from(right_id), usize::from(left_id));
        if r >= size || l >= size {
            return INVALID_CONNECTION_COST;
        }
        let at = (r * size + l) * MATRIX_CELL_SIZE;
        read_u16(self.section(MATRIX), at).map_or(INVALID_CONNECTION_COST, |v| i32::from(v as i16))
    }

    /// How words with this POS id group into a bunsetsu. An id outside the table is
    /// `Independent`, the kind that never glues words together.
    pub fn pos_kind(&self, id: u16) -> PosKind {
        self.section(POS_KINDS)
            .get(usize::from(id))
            .map_or(PosKind::Independent, |&b| PosKind::from_byte(b))
    }

    /// Every word whose reading is a prefix of `text`, shorter readings first.
    pub fn common_prefix<'a>(&'a self, text: &'a str) -> impl Iterator<Item = EntryView<'a>> + 'a {
        let hits = trie::common_prefix_search(self.section(TRIE), text.as_bytes());
        hits.flat_map(move |(key, len)| self.entries_of_key(key as usize, len))
    }

    /// Words whose reading is exactly `reading`, cheapest first.
    pub fn lookup<'a>(
        &'a self,
        reading: &str,
    ) -> impl Iterator<Item = EntryView<'a>> + 'a + use<'a> {
        let found = trie::exact_match(self.section(TRIE), reading.as_bytes());
        let len = reading.len();
        found
            .into_iter()
            .flat_map(move |key| self.entries_of_key(key as usize, len))
    }

    fn entries_of_key(
        &self,
        key: usize,
        reading_len: usize,
    ) -> impl Iterator<Item = EntryView<'_>> {
        let ranges = self.section(RANGES);
        let at = key.saturating_mul(RANGE_SIZE);
        let bounds = read_u32(ranges, at).zip(read_u32(ranges, at + RANGE_SIZE));
        let (start, end) = bounds.map_or((0, 0), |(s, e)| (s as usize, e as usize));
        let end = end.min(self.layout.entry_count);
        (start..end).filter_map(move |index| self.entry(index, reading_len))
    }

    fn entry(&self, index: usize, reading_len: usize) -> Option<EntryView<'_>> {
        let at = index.checked_mul(ENTRY_SIZE)?;
        let rec = self.section(ENTRIES).get(at..at + ENTRY_SIZE)?;
        Some(EntryView {
            dict: self,
            index,
            reading_len,
            left_id: u16::from_le_bytes([rec[0], rec[1]]),
            right_id: u16::from_le_bytes([rec[2], rec[3]]),
            cost: i16::from_le_bytes([rec[4], rec[5]]),
        })
    }

    /// Surface of entry `index`; a damaged record yields "" rather than a panic.
    pub fn surface(&self, index: usize) -> &str {
        let Some(at) = index.checked_mul(ENTRY_SIZE).map(|a| a + 6) else {
            return "";
        };
        let entries = self.section(ENTRIES);
        let (Some(offset), Some(len)) = (read_u32(entries, at), read_u16(entries, at + 4)) else {
            return "";
        };
        let start = offset as usize;
        let bytes = self.section(STRINGS).get(start..start + usize::from(len));
        bytes
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("")
    }
}

#[cfg(test)]
mod tests;
