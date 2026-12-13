use super::format::{HEADER_SIZE, MAGIC};
use super::*;
use crate::testing::{bytes, dict, dict_with_kinds};

const WORDS: [crate::testing::Word; 5] = [
    ("き", "木", 1, 1, 300),
    ("きょう", "今日", 1, 1, 100),
    ("きょう", "京", 1, 1, 400),
    ("きょうと", "京都", 2, 2, 200),
    ("と", "と", 3, 3, 50),
];

fn sample() -> Dictionary {
    dict(&WORDS, 4, &[(1, 3, -7), (3, 0, 9)], 1)
}

fn surfaces<'a>(it: impl Iterator<Item = EntryView<'a>>) -> Vec<&'a str> {
    it.map(|e| e.surface()).collect()
}

#[test]
fn common_prefix_returns_every_matching_reading_shortest_first() {
    let d = sample();
    let hits: Vec<_> = d.common_prefix("きょうとへ").collect();
    let seen: Vec<_> = hits.iter().map(|e| (e.surface(), e.reading_len)).collect();
    assert_eq!(seen, [("木", 3), ("今日", 9), ("京", 9), ("京都", 12)]);
}

#[test]
fn common_prefix_of_unrelated_text_is_empty() {
    assert_eq!(sample().common_prefix("ぬぬ").count(), 0);
    assert_eq!(sample().common_prefix("").count(), 0);
}

#[test]
fn lookup_returns_exact_reading_cheapest_first() {
    let d = sample();
    assert_eq!(surfaces(d.lookup("きょう")), ["今日", "京"]);
    assert_eq!(d.lookup("きょ").count(), 0);
    assert_eq!(d.lookup("きょうとと").count(), 0);
}

#[test]
fn entry_carries_ids_and_cost() {
    let d = sample();
    let e = d.lookup("きょうと").next().unwrap();
    assert_eq!((e.left_id, e.right_id, e.cost), (2, 2, 200));
}

#[test]
fn connection_cost_is_indexed_by_right_then_left() {
    let d = sample();
    assert_eq!(d.connection_cost(1, 3), -7);
    assert_eq!(d.connection_cost(3, 1), 0);
    assert_eq!(d.connection_cost(3, 0), 9);
}

#[test]
fn connection_cost_out_of_range_is_expensive_not_a_panic() {
    let d = sample();
    assert!(d.connection_cost(4, 0) > 10_000);
    assert!(d.connection_cost(0, u16::MAX) > 10_000);
}

#[test]
fn header_exposes_unknown_pos_and_sizes() {
    let d = sample();
    assert_eq!(
        (d.unknown_pos(), d.matrix_size(), d.entry_count()),
        (1, 4, 5)
    );
}

#[test]
fn empty_dictionary_has_no_words() {
    let d = Dictionary::empty();
    assert!(d.is_empty());
    assert_eq!(d.common_prefix("きょう").count(), 0);
    assert_eq!(d.lookup("きょう").count(), 0);
}

#[test]
fn built_dictionary_without_words_opens() {
    let d = dict(&[], 1, &[], 0);
    assert!(d.is_empty());
    assert_eq!(d.common_prefix("あ").count(), 0);
}

#[test]
fn rejects_data_shorter_than_header() {
    let e = Dictionary::from_bytes(vec![0; 10]).unwrap_err();
    assert!(matches!(e, DictError::Truncated));
}

#[test]
fn rejects_wrong_magic() {
    let mut b = bytes(&WORDS, 4, &[], 1);
    b[..8].copy_from_slice(b"NOTLIME!");
    assert!(matches!(
        Dictionary::from_bytes(b),
        Err(DictError::BadMagic)
    ));
}

#[test]
fn rejects_unknown_version() {
    let mut b = bytes(&WORDS, 4, &[], 1);
    b[8..12].copy_from_slice(&99u32.to_le_bytes());
    assert!(matches!(
        Dictionary::from_bytes(b),
        Err(DictError::UnsupportedVersion(99))
    ));
}

#[test]
fn rejects_file_cut_inside_a_section() {
    let mut b = bytes(&WORDS, 4, &[], 1);
    b.truncate(b.len() - 1);
    assert!(matches!(
        Dictionary::from_bytes(b),
        Err(DictError::SectionOutOfBounds(_))
    ));
}

#[test]
fn rejects_every_truncation_without_panicking() {
    let b = bytes(&WORDS, 4, &[], 1);
    for len in 0..b.len() {
        assert!(
            Dictionary::from_bytes(b[..len].to_vec()).is_err(),
            "len {len}"
        );
    }
}

#[test]
fn rejects_unknown_pos_outside_matrix() {
    let mut b = bytes(&WORDS, 4, &[], 1);
    b[12..16].copy_from_slice(&4u32.to_le_bytes());
    assert!(matches!(
        Dictionary::from_bytes(b),
        Err(DictError::InvalidHeader("unknown_pos"))
    ));
}

#[test]
fn rejects_section_sizes_that_disagree_with_counts() {
    let mut b = bytes(&WORDS, 4, &[], 1);
    b[16..20].copy_from_slice(&5u32.to_le_bytes()); // matrix_size 4 -> 5
    assert!(matches!(
        Dictionary::from_bytes(b),
        Err(DictError::InconsistentSection(_))
    ));
}

#[test]
fn corrupt_payload_degrades_instead_of_panicking() {
    let mut b = bytes(&WORDS, 4, &[], 1);
    for byte in &mut b[HEADER_SIZE..] {
        *byte = 0xFF;
    }
    let d = Dictionary::from_bytes(b).expect("header is intact");
    assert_eq!(d.common_prefix("きょうと").count(), 0);
    assert_eq!(d.lookup("きょう").count(), 0);
    assert_eq!(d.surface(0), "");
    let _ = d.connection_cost(1, 1);
}

#[test]
fn header_starts_with_the_magic() {
    assert_eq!(&bytes(&[], 1, &[], 0)[..8], &MAGIC);
}

#[test]
fn open_maps_a_file_and_reports_missing_and_short_files() {
    let dir = std::env::temp_dir().join(format!("lime-dict-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let good = dir.join("good.dict");
    std::fs::write(&good, bytes(&WORDS, 4, &[], 1)).unwrap();
    let short = dir.join("short.dict");
    std::fs::write(&short, b"LIME").unwrap();

    let d = Dictionary::open(&good).unwrap();
    assert_eq!(surfaces(d.lookup("きょう")), ["今日", "京"]);
    assert!(matches!(
        Dictionary::open(&short),
        Err(DictError::Truncated)
    ));
    assert!(matches!(
        Dictionary::open(dir.join("missing.dict")),
        Err(DictError::Io(_))
    ));
    drop(d);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn builder_rejects_bad_input() {
    let ok = ConnectionMatrix {
        size: 2,
        costs: vec![0; 4],
    };
    let word = |reading, left_id| WordEntry {
        reading,
        surface: "x",
        left_id,
        right_id: 0,
        cost: 0,
    };
    let kinds = [PosKind::Independent; 2];
    assert_eq!(
        build(&[word("", 0)], &ok, 0, &kinds).unwrap_err(),
        BuildError::EmptyReading
    );
    assert_eq!(
        build(&[word("a\0", 0)], &ok, 0, &kinds).unwrap_err(),
        BuildError::NulInReading
    );
    assert!(matches!(
        build(&[word("a", 2)], &ok, 0, &kinds),
        Err(BuildError::IdOutOfRange { id: 2, .. })
    ));
    assert_eq!(
        build(&[], &ok, 2, &kinds).unwrap_err(),
        BuildError::UnknownPosOutOfRange
    );
    let bad = ConnectionMatrix {
        size: 2,
        costs: vec![0; 3],
    };
    assert_eq!(
        build(&[], &bad, 0, &kinds).unwrap_err(),
        BuildError::MatrixShape
    );
    assert_eq!(
        build(&[], &ok, 0, &kinds[..1]).unwrap_err(),
        BuildError::PosKindsShape
    );
}

#[test]
fn pos_kinds_are_stored_per_id_and_default_to_independent() {
    let d = dict_with_kinds(
        &WORDS,
        4,
        &[],
        1,
        &[(2, PosKind::Attached), (3, PosKind::Prefix)],
    );
    assert_eq!(d.pos_kind(1), PosKind::Independent);
    assert_eq!(d.pos_kind(2), PosKind::Attached);
    assert_eq!(d.pos_kind(3), PosKind::Prefix);
}

#[test]
fn pos_kind_of_an_id_outside_the_table_is_independent_not_a_panic() {
    let d = dict_with_kinds(&WORDS, 4, &[], 1, &[(2, PosKind::Attached)]);
    assert_eq!(d.pos_kind(4), PosKind::Independent);
    assert_eq!(d.pos_kind(u16::MAX), PosKind::Independent);
    assert_eq!(Dictionary::empty().pos_kind(0), PosKind::Independent);
}
