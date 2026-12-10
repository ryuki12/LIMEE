//! Assembles the committed license notice for the Mozc dictionary data.

use std::fs;
use std::path::Path;

use crate::download::TaskResult;
use crate::mozc::{COMMIT_SHA, LICENSE, README};

const SEPARATOR: &str =
    "\n===============================================================================\n";

pub fn write(source_dir: &Path, target: &Path) -> TaskResult<()> {
    let mozc_license = fs::read_to_string(source_dir.join(LICENSE))?;
    let readme = fs::read_to_string(source_dir.join(README))?;
    let notice = format!(
        "Dictionary data in lime.dict is derived from the Mozc open source dictionary\n\
         (src/data/dictionary_oss) of https://github.com/google/mozc at commit\n\
         {COMMIT_SHA}.\n\
         \n\
         It combines Mozc's own license, and the licenses of the IPAdic and Okinawa\n\
         dictionaries that the Mozc OSS dictionary is built from. All three follow,\n\
         taken verbatim from that commit.\n\
         {SEPARATOR}\
         Mozc: LICENSE\n\
         {SEPARATOR}\n\
         {mozc_license}\n\
         {SEPARATOR}\
         Mozc: src/data/dictionary_oss/README.txt\n\
         {SEPARATOR}\n\
         {readme}"
    );
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(target, notice)?;
    Ok(())
}
