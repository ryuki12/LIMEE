//! The process-wide stage-1 dictionary, loaded from next to the DLL.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use lime_core::Dictionary;

use crate::registry::module_path;

pub const DICT_FILE_NAME: &str = "lime.dict";

pub fn dict_path_next_to(dll_path: &Path) -> PathBuf {
    dll_path.with_file_name(DICT_FILE_NAME)
}

/// Input must keep working without a dictionary (hiragana only), so any
/// failure here degrades to an empty dictionary instead of failing activation.
pub fn load_or_empty(path: &Path) -> Arc<Dictionary> {
    Arc::new(Dictionary::open(path).unwrap_or_else(|_| Dictionary::empty()))
}

/// Opened once per process, on first use; opening only maps the file.
pub fn shared_dictionary() -> Arc<Dictionary> {
    static DICTIONARY: OnceLock<Arc<Dictionary>> = OnceLock::new();
    let dictionary = DICTIONARY.get_or_init(|| match module_path() {
        Ok(dll_path) => load_or_empty(&dict_path_next_to(Path::new(&dll_path))),
        Err(_) => Arc::new(Dictionary::empty()),
    });
    Arc::clone(dictionary)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lime_core::dict::{ConnectionMatrix, PosKind, WordEntry, build};

    use super::*;

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lime-tsf-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn dict_is_looked_up_next_to_the_dll() {
        assert_eq!(
            dict_path_next_to(Path::new(r"C:\lime\lime_tsf.dll")),
            PathBuf::from(r"C:\lime\lime.dict")
        );
    }

    #[test]
    fn missing_file_falls_back_to_an_empty_dictionary() {
        let dir = scratch_dir("missing");
        let dict = load_or_empty(&dir.join(DICT_FILE_NAME));
        assert!(dict.is_empty());
    }

    #[test]
    fn invalid_file_falls_back_to_an_empty_dictionary() {
        let dir = scratch_dir("invalid");
        let path = dir.join(DICT_FILE_NAME);
        fs::write(&path, vec![0xAB; 4096]).unwrap();
        assert!(load_or_empty(&path).is_empty());
    }

    #[test]
    fn valid_file_is_opened() {
        let entries = [WordEntry {
            reading: "あ",
            surface: "亜",
            left_id: 0,
            right_id: 0,
            cost: 0,
        }];
        let matrix = ConnectionMatrix {
            size: 1,
            costs: vec![0],
        };
        let dir = scratch_dir("valid");
        let path = dir.join(DICT_FILE_NAME);
        fs::write(
            &path,
            build(&entries, &matrix, 0, &[PosKind::Independent]).unwrap(),
        )
        .unwrap();
        assert_eq!(load_or_empty(&path).entry_count(), 1);
    }
}
