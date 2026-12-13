//! `cargo xtask dict`: download Mozc data, then build `data/build/lime.dict`.

use std::fs;
use std::path::Path;
use std::time::Instant;

use lime_core::dict::{Dictionary, build};

use crate::download::{TaskResult, ensure_files};
use crate::license;
use crate::mozc::{
    COMMIT_SHA, DICTIONARY_PARTS, ID_DEF, MATRIX, SOURCE_FILES, parse_matrix, parse_pos_ids,
    parse_words,
};
use crate::pos_kind::parse_pos_kinds;

pub fn run(root: &Path) -> TaskResult<()> {
    let source_dir = root.join("data/mozc").join(COMMIT_SHA);
    ensure_files(&source_dir, &SOURCE_FILES)?;
    license::write(&source_dir, &root.join("licenses/mozc-dictionary.txt"))?;

    let started = Instant::now();
    let id_def = fs::read_to_string(source_dir.join(ID_DEF))?;
    let (_, unknown_pos) = parse_pos_ids(&id_def)?;
    let pos_kinds = parse_pos_kinds(&id_def)?;
    let matrix = parse_matrix(&fs::read_to_string(source_dir.join(MATRIX))?)?;
    let texts = DICTIONARY_PARTS
        .iter()
        .map(|name| fs::read_to_string(source_dir.join(name)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut words = Vec::new();
    for text in &texts {
        parse_words(text, &mut words)?;
    }
    let image = build(&words, &matrix, unknown_pos, &pos_kinds)?;

    let target = root.join("data/build/lime.dict");
    fs::create_dir_all(root.join("data/build"))?;
    fs::write(&target, &image)?;
    let dict = Dictionary::open(&target)?;
    println!(
        "wrote {} ({} bytes): {} entries, matrix {}x{}, unknown POS {}, {:.1}s",
        target.display(),
        image.len(),
        dict.entry_count(),
        dict.matrix_size(),
        dict.matrix_size(),
        unknown_pos,
        started.elapsed().as_secs_f32()
    );
    Ok(())
}
