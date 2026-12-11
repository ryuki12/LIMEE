//! `cargo xtask model`: fetches the neural converter's model into `data/models/`.

use std::path::Path;

use crate::download::{TaskResult, fetch_verified};

const REPO: &str = "togatogah/jinen-v2-xsmall.gguf";
/// Pinned so everyone converts with the same weights; bump deliberately.
const REVISION: &str = "3910fd01bf4ba86eca89617f18db9b0c1c5b2283";
/// Relative to the repository root; the server's default model directory is the same path.
pub const INSTALL_DIR: &str = "data/models/jinen-v2-xsmall";

struct ModelFile {
    name: &'static str,
    sha256: &'static str,
}

const FILES: [ModelFile; 2] = [
    ModelFile {
        name: "jinen-v2-xsmall-Q8_0.gguf",
        sha256: "bc75a02512bdbb2a4786fec281a57d4d58ac3c2f118c3a29c2a9b41f2a4898b7",
    },
    // karukan reads the tokenizer from next to the GGUF, under exactly this name.
    ModelFile {
        name: "tokenizer.json",
        sha256: "477c91a788bf97e7ed993a4441cfb2c4d60033e505ade17d6c367bc09ed6e6ba",
    },
];

pub fn run(root: &Path) -> TaskResult<()> {
    let dir = root.join(INSTALL_DIR);
    for file in &FILES {
        let url = format!(
            "https://huggingface.co/{REPO}/resolve/{REVISION}/{}",
            file.name
        );
        fetch_verified(&url, &dir.join(file.name), file.sha256)?;
    }
    println!("model ready: {}", dir.display());
    Ok(())
}
