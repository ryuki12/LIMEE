//! On-disk layout of `lime.dict`: a fixed header followed by aligned sections.
//!
//! All integers are little endian. Sections, in file order:
//! trie (yada double array: reading bytes -> key index), ranges (`key_count + 1`
//! u32 entry offsets, so key `k` owns entries `ranges[k]..ranges[k + 1]`),
//! entries (fixed-size records), strings (UTF-8 surface pool), the connection matrix
//! (i16, row-major by right id) and the POS kinds (one byte per POS id).

use std::ops::Range;

use super::DictError;

pub const MAGIC: [u8; 8] = *b"LIMEDIC1";
pub const FORMAT_VERSION: u32 = 2;

pub const SECTION_COUNT: usize = 6;
pub const SECTION_ALIGN: usize = 8;
/// magic + version + unknown_pos + matrix_size + entry_count + key_count + sections
pub const HEADER_SIZE: usize = 8 + 4 * 5 + SECTION_COUNT * 8;

pub const ENTRY_SIZE: usize = 12;
pub const RANGE_SIZE: usize = 4;
pub const MATRIX_CELL_SIZE: usize = 2;
pub const TRIE_UNIT_SIZE: usize = 4;
pub const POS_KIND_SIZE: usize = 1;

pub const SECTION_NAMES: [&str; SECTION_COUNT] = [
    "trie",
    "ranges",
    "entries",
    "strings",
    "matrix",
    "pos_kinds",
];
pub const TRIE: usize = 0;
pub const RANGES: usize = 1;
pub const ENTRIES: usize = 2;
pub const STRINGS: usize = 3;
pub const MATRIX: usize = 4;
pub const POS_KINDS: usize = 5;

/// Header fields after decoding and bound-checking against the file length.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub unknown_pos: u16,
    pub matrix_size: usize,
    pub entry_count: usize,
    pub key_count: usize,
    pub sections: [Range<usize>; SECTION_COUNT],
}

pub fn align_up(n: usize) -> usize {
    n.div_ceil(SECTION_ALIGN) * SECTION_ALIGN
}

pub fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let b = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

pub fn encode_header(layout: &Layout) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_SIZE);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&u32::from(layout.unknown_pos).to_le_bytes());
    for n in [layout.matrix_size, layout.entry_count, layout.key_count] {
        out.extend_from_slice(&(n as u32).to_le_bytes());
    }
    for s in &layout.sections {
        out.extend_from_slice(&(s.start as u32).to_le_bytes());
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    }
    out
}

fn field(bytes: &[u8], index: usize) -> Result<usize, DictError> {
    read_u32(bytes, 8 + index * 4)
        .map(|v| v as usize)
        .ok_or(DictError::Truncated)
}

/// Checks the header and every section bound once; later accessors rely on it.
pub fn decode_header(bytes: &[u8]) -> Result<Layout, DictError> {
    if bytes.len() < HEADER_SIZE {
        return Err(DictError::Truncated);
    }
    if bytes[..8] != MAGIC {
        return Err(DictError::BadMagic);
    }
    let version = field(bytes, 0)? as u32;
    if version != FORMAT_VERSION {
        return Err(DictError::UnsupportedVersion(version));
    }
    let mut layout = Layout {
        unknown_pos: u16::try_from(field(bytes, 1)?)
            .map_err(|_| DictError::InvalidHeader("unknown_pos"))?,
        matrix_size: field(bytes, 2)?,
        entry_count: field(bytes, 3)?,
        key_count: field(bytes, 4)?,
        ..Layout::default()
    };
    for (i, name) in SECTION_NAMES.iter().enumerate() {
        let start = field(bytes, 5 + i * 2)?;
        let len = field(bytes, 6 + i * 2)?;
        let end = start.checked_add(len).filter(|&e| e <= bytes.len());
        let end = end.ok_or(DictError::SectionOutOfBounds(name))?;
        if start < HEADER_SIZE {
            return Err(DictError::SectionOutOfBounds(name));
        }
        layout.sections[i] = start..end;
    }
    check_consistency(&layout)?;
    Ok(layout)
}

fn check_consistency(l: &Layout) -> Result<(), DictError> {
    let expect = |section: usize, count: usize, unit: usize| {
        let ok = count.checked_mul(unit) == Some(l.sections[section].len());
        ok.then_some(())
            .ok_or(DictError::InconsistentSection(SECTION_NAMES[section]))
    };
    expect(RANGES, l.key_count + 1, RANGE_SIZE)?;
    expect(ENTRIES, l.entry_count, ENTRY_SIZE)?;
    let cells = l.matrix_size.checked_mul(l.matrix_size);
    let cells = cells.ok_or(DictError::InconsistentSection(SECTION_NAMES[MATRIX]))?;
    expect(MATRIX, cells, MATRIX_CELL_SIZE)?;
    expect(POS_KINDS, l.matrix_size, POS_KIND_SIZE)?;
    let trie_len = l.sections[TRIE].len();
    if !trie_len.is_multiple_of(TRIE_UNIT_SIZE) || (l.key_count > 0 && trie_len == 0) {
        return Err(DictError::InconsistentSection(SECTION_NAMES[TRIE]));
    }
    if usize::from(l.unknown_pos) >= l.matrix_size {
        return Err(DictError::InvalidHeader("unknown_pos"));
    }
    Ok(())
}
