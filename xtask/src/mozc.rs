//! Where Mozc's OSS dictionary data lives, and how to read its text formats.

use std::error::Error;

use lime_core::dict::{ConnectionMatrix, WordEntry};

use crate::download::TaskResult;

/// Pinned so the built dictionary is reproducible; bump deliberately.
pub const COMMIT_SHA: &str = "2b9916deb8204f121a91e6ddad7bf88f0567d706";
pub const BASE_URL: &str = "https://raw.githubusercontent.com/google/mozc";

pub struct SourceFile {
    pub remote_path: &'static str,
    pub local_name: &'static str,
}

pub const ID_DEF: &str = "id.def";
pub const MATRIX: &str = "connection_single_column.txt";
pub const README: &str = "README.txt";
pub const LICENSE: &str = "LICENSE";
pub const DICTIONARY_PARTS: [&str; 10] = [
    "dictionary00.txt",
    "dictionary01.txt",
    "dictionary02.txt",
    "dictionary03.txt",
    "dictionary04.txt",
    "dictionary05.txt",
    "dictionary06.txt",
    "dictionary07.txt",
    "dictionary08.txt",
    "dictionary09.txt",
];

macro_rules! oss {
    ($name:expr_2021) => {
        SourceFile {
            remote_path: concat!("src/data/dictionary_oss/", $name),
            local_name: $name,
        }
    };
}

pub const SOURCE_FILES: [SourceFile; 14] = [
    oss!("dictionary00.txt"),
    oss!("dictionary01.txt"),
    oss!("dictionary02.txt"),
    oss!("dictionary03.txt"),
    oss!("dictionary04.txt"),
    oss!("dictionary05.txt"),
    oss!("dictionary06.txt"),
    oss!("dictionary07.txt"),
    oss!("dictionary08.txt"),
    oss!("dictionary09.txt"),
    oss!("id.def"),
    oss!("connection_single_column.txt"),
    oss!("README.txt"),
    SourceFile {
        remote_path: "LICENSE",
        local_name: LICENSE,
    },
];

/// BOS/EOS is id 0 in `id.def`; the unknown-word POS is the general noun.
pub const BOUNDARY_POS_NAME: &str = "BOS/EOS,*,*,*,*,*,*";
pub const UNKNOWN_POS_NAME: &str = "名詞,一般,*,*,*,*,*";

fn bad(line: usize, what: &str) -> Box<dyn Error> {
    format!("line {line}: {what}").into()
}

/// `id.def` lines are `<id> <pos name>`; returns the id of the BOS/EOS and unknown-word POS.
pub fn parse_pos_ids(id_def: &str) -> TaskResult<(u16, u16)> {
    let (mut boundary, mut unknown) = (None, None);
    for (i, line) in id_def.lines().enumerate() {
        let (id, name) = line.split_once(' ').ok_or_else(|| bad(i + 1, "no space"))?;
        let id: u16 = id.parse().map_err(|_| bad(i + 1, "bad id"))?;
        match name {
            BOUNDARY_POS_NAME => boundary = Some(id),
            UNKNOWN_POS_NAME => unknown = Some(id),
            _ => {}
        }
    }
    match (boundary, unknown) {
        (Some(0), Some(unknown)) => Ok((0, unknown)),
        (Some(other), _) => Err(format!("BOS/EOS must be id 0, found {other}").into()),
        _ => Err("id.def lacks the BOS/EOS or general-noun POS".into()),
    }
}

/// First line is the matrix size; line `n` after it is cell `n`, with
/// `right_id = n / size` and `left_id = n % size` (see Mozc's gen_connection_data.py).
pub fn parse_matrix(text: &str) -> TaskResult<ConnectionMatrix> {
    let mut lines = text.lines();
    let size: usize = lines.next().ok_or("empty matrix file")?.trim().parse()?;
    let mut costs = Vec::with_capacity(size * size);
    for (i, line) in lines.enumerate() {
        let cost: i16 = line
            .trim()
            .parse()
            .map_err(|_| bad(i + 2, "cost is not an i16"))?;
        costs.push(cost);
    }
    if costs.len() != size * size {
        return Err(format!("matrix has {} cells, expected {}", costs.len(), size * size).into());
    }
    Ok(ConnectionMatrix { size, costs })
}

/// Mozc flags deliberate misspellings with a sixth field; they exist to suggest
/// a correction in Mozc's own pipeline, and as ordinary words they would put
/// typo readings into the lattice.
const SPELLING_CORRECTION: &str = "SPELLING_CORRECTION";

/// Appends the words of one `dictionary0N.txt` (`reading\tleft\tright\tcost\tsurface[\tflag]`).
pub fn parse_words<'a>(text: &'a str, out: &mut Vec<WordEntry<'a>>) -> TaskResult<()> {
    for (i, line) in text.lines().enumerate() {
        let mut f = line.split('\t');
        let (Some(reading), Some(left), Some(right), Some(cost), Some(surface)) =
            (f.next(), f.next(), f.next(), f.next(), f.next())
        else {
            return Err(bad(i + 1, "expected at least 5 tab-separated fields"));
        };
        match (f.next(), f.next()) {
            (None, _) => {}
            (Some(SPELLING_CORRECTION), None) => continue,
            _ => return Err(bad(i + 1, "unexpected trailing field")),
        }
        out.push(WordEntry {
            reading,
            surface,
            left_id: left.parse().map_err(|_| bad(i + 1, "bad left id"))?,
            right_id: right.parse().map_err(|_| bad(i + 1, "bad right id"))?,
            cost: cost.parse().map_err(|_| bad(i + 1, "cost is not an i16"))?,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pos_ids_come_from_the_names() {
        let id_def = "0 BOS/EOS,*,*,*,*,*,*\n1 その他,間投,*,*,*,*,*\n2 名詞,一般,*,*,*,*,*\n";
        assert_eq!(parse_pos_ids(id_def).unwrap(), (0, 2));
    }

    #[test]
    fn missing_general_noun_is_an_error() {
        assert!(parse_pos_ids("0 BOS/EOS,*,*,*,*,*,*\n").is_err());
    }

    #[test]
    fn matrix_is_row_major_by_right_id() {
        let m = parse_matrix("2\n10\n11\n12\n13\n").unwrap();
        assert_eq!((m.size, m.costs), (2, vec![10, 11, 12, 13]));
    }

    #[test]
    fn matrix_with_wrong_cell_count_is_an_error() {
        assert!(parse_matrix("2\n1\n2\n3\n").is_err());
        assert!(parse_matrix("1\n40000\n").is_err());
    }

    #[test]
    fn words_are_parsed_into_entries() {
        let mut out = Vec::new();
        parse_words("あい\t10\t20\t300\t愛\n", &mut out).unwrap();
        let e = out[0];
        assert_eq!(
            (e.reading, e.surface, e.left_id, e.right_id, e.cost),
            ("あい", "愛", 10, 20, 300)
        );
    }

    #[test]
    fn spelling_corrections_are_skipped() {
        let mut out = Vec::new();
        parse_words(
            "あば\t1\t1\t9\tアヴァ\tSPELLING_CORRECTION\nあい\t1\t1\t9\t愛\n",
            &mut out,
        )
        .unwrap();
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn malformed_word_lines_are_rejected() {
        let mut out = Vec::new();
        assert!(parse_words("あい\t10\t20\t300\n", &mut out).is_err());
        assert!(parse_words("あい\t10\t20\t300\t愛\textra\n", &mut out).is_err());
        assert!(parse_words("あい\t10\t20\t300\t愛\tSPELLING_CORRECTION\tx\n", &mut out).is_err());
        assert!(parse_words("あい\tx\t20\t300\t愛\n", &mut out).is_err());
    }
}
