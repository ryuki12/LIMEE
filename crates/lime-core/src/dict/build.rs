//! Serialises words and a connection matrix into the `lime.dict` byte layout.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::ops::Range;

use yada::builder::DoubleArrayBuilder;

use super::PosKind;
use super::format::{
    ENTRIES, ENTRY_SIZE, HEADER_SIZE, Layout, MATRIX, POS_KINDS, RANGES, STRINGS, TRIE, align_up,
    encode_header,
};

/// One dictionary word as it appears in the source data.
#[derive(Debug, Clone, Copy)]
pub struct WordEntry<'a> {
    pub reading: &'a str,
    pub surface: &'a str,
    pub left_id: u16,
    pub right_id: u16,
    pub cost: i16,
}

/// Square connection-cost matrix, indexed `right_id * size + left_id`.
#[derive(Debug, Clone)]
pub struct ConnectionMatrix {
    pub size: usize,
    pub costs: Vec<i16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    EmptyReading,
    NulInReading,
    SurfaceTooLong,
    IdOutOfRange { id: u16, matrix_size: usize },
    MatrixShape,
    PosKindsShape,
    UnknownPosOutOfRange,
    TooLarge,
    Trie(String),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyReading => write!(f, "entry with empty reading"),
            Self::NulInReading => write!(f, "reading contains a NUL byte"),
            Self::SurfaceTooLong => write!(f, "surface longer than 65535 bytes"),
            Self::IdOutOfRange { id, matrix_size } => {
                write!(f, "POS id {id} outside matrix of size {matrix_size}")
            }
            Self::MatrixShape => write!(f, "matrix cost count does not equal size * size"),
            Self::PosKindsShape => write!(f, "POS kind count does not equal the matrix size"),
            Self::UnknownPosOutOfRange => write!(f, "unknown-word POS id outside matrix"),
            Self::TooLarge => write!(f, "dictionary exceeds the 32-bit offsets of the format"),
            Self::Trie(e) => write!(f, "trie construction failed: {e}"),
        }
    }
}

impl Error for BuildError {}

fn validate(
    entries: &[WordEntry],
    matrix: &ConnectionMatrix,
    unknown_pos: u16,
    pos_kinds: &[PosKind],
) -> Result<(), BuildError> {
    let cells = matrix.size.checked_mul(matrix.size);
    if cells != Some(matrix.costs.len()) || matrix.size == 0 {
        return Err(BuildError::MatrixShape);
    }
    if pos_kinds.len() != matrix.size {
        return Err(BuildError::PosKindsShape);
    }
    if usize::from(unknown_pos) >= matrix.size {
        return Err(BuildError::UnknownPosOutOfRange);
    }
    for e in entries {
        if e.reading.is_empty() {
            return Err(BuildError::EmptyReading);
        }
        if e.reading.as_bytes().contains(&0) {
            return Err(BuildError::NulInReading);
        }
        if e.surface.len() > usize::from(u16::MAX) {
            return Err(BuildError::SurfaceTooLong);
        }
        for id in [e.left_id, e.right_id] {
            if usize::from(id) >= matrix.size {
                return Err(BuildError::IdOutOfRange {
                    id,
                    matrix_size: matrix.size,
                });
            }
        }
    }
    Ok(())
}

fn to_u32(n: usize) -> Result<u32, BuildError> {
    u32::try_from(n).map_err(|_| BuildError::TooLarge)
}

/// Appends `s` to the pool unless an identical string is already there.
fn intern<'a>(
    pool: &mut Vec<u8>,
    seen: &mut HashMap<&'a str, (u32, u16)>,
    s: &'a str,
) -> Result<(u32, u16), BuildError> {
    if let Some(&hit) = seen.get(s) {
        return Ok(hit);
    }
    let slot = (to_u32(pool.len())?, s.len() as u16);
    pool.extend_from_slice(s.as_bytes());
    seen.insert(s, slot);
    Ok(slot)
}

struct Tables {
    trie: Vec<u8>,
    ranges: Vec<u8>,
    entries: Vec<u8>,
    strings: Vec<u8>,
    key_count: usize,
}

fn build_tables(entries: &[WordEntry]) -> Result<Tables, BuildError> {
    let mut order: Vec<&WordEntry> = entries.iter().collect();
    // Byte order of UTF-8 equals code point order, which yada requires for keys.
    order.sort_by(|a, b| {
        (a.reading.as_bytes(), a.cost, a.surface).cmp(&(b.reading.as_bytes(), b.cost, b.surface))
    });
    let mut tables = Tables {
        trie: Vec::new(),
        ranges: Vec::new(),
        entries: Vec::with_capacity(order.len() * ENTRY_SIZE),
        strings: Vec::new(),
        key_count: 0,
    };
    let mut seen = HashMap::new();
    let mut keys: Vec<(&str, u32)> = Vec::new();
    let mut previous: Option<&str> = None;
    for e in order {
        if previous != Some(e.reading) {
            tables
                .ranges
                .extend_from_slice(&to_u32(tables.entries.len() / ENTRY_SIZE)?.to_le_bytes());
            keys.push((e.reading, to_u32(keys.len())?));
            previous = Some(e.reading);
        }
        let (offset, len) = intern(&mut tables.strings, &mut seen, e.surface)?;
        tables.entries.extend_from_slice(&e.left_id.to_le_bytes());
        tables.entries.extend_from_slice(&e.right_id.to_le_bytes());
        tables.entries.extend_from_slice(&e.cost.to_le_bytes());
        tables.entries.extend_from_slice(&offset.to_le_bytes());
        tables.entries.extend_from_slice(&len.to_le_bytes());
    }
    tables
        .ranges
        .extend_from_slice(&to_u32(tables.entries.len() / ENTRY_SIZE)?.to_le_bytes());
    tables.key_count = keys.len();
    if !keys.is_empty() {
        tables.trie =
            DoubleArrayBuilder::build(&keys).map_err(|e| BuildError::Trie(e.to_string()))?;
    }
    Ok(tables)
}

fn place(cursor: &mut usize, len: usize) -> Result<Range<usize>, BuildError> {
    let start = align_up(*cursor);
    *cursor = start.checked_add(len).ok_or(BuildError::TooLarge)?;
    to_u32(*cursor)?;
    Ok(start..*cursor)
}

/// Builds a complete dictionary image. The result can be passed to `Dictionary::from_bytes`.
/// `pos_kinds` holds one kind per POS id, so its length is the matrix size.
pub fn build(
    entries: &[WordEntry],
    matrix: &ConnectionMatrix,
    unknown_pos: u16,
    pos_kinds: &[PosKind],
) -> Result<Vec<u8>, BuildError> {
    validate(entries, matrix, unknown_pos, pos_kinds)?;
    let tables = build_tables(entries)?;
    let matrix_bytes: Vec<u8> = matrix.costs.iter().flat_map(|c| c.to_le_bytes()).collect();
    let kind_bytes: Vec<u8> = pos_kinds.iter().map(|k| k.to_byte()).collect();
    let mut layout = Layout {
        unknown_pos,
        matrix_size: matrix.size,
        entry_count: tables.entries.len() / ENTRY_SIZE,
        key_count: tables.key_count,
        ..Layout::default()
    };
    let payloads = [
        (TRIE, &tables.trie),
        (RANGES, &tables.ranges),
        (ENTRIES, &tables.entries),
        (STRINGS, &tables.strings),
        (MATRIX, &matrix_bytes),
        (POS_KINDS, &kind_bytes),
    ];
    let mut cursor = HEADER_SIZE;
    for (section, bytes) in payloads {
        layout.sections[section] = place(&mut cursor, bytes.len())?;
    }
    let mut out = encode_header(&layout);
    for (section, bytes) in payloads {
        out.resize(layout.sections[section].start, 0);
        out.extend_from_slice(bytes);
    }
    Ok(out)
}
