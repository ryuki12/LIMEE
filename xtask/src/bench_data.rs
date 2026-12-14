//! `cargo xtask bench-data`: fetches the AJIMEE-Bench evaluation items into `data/ajimee/`.
//!
//! Source: <https://github.com/azooKey/AJIMEE-Bench> (`JWTD_v2/v1/evaluation_items.json`),
//! built on the 日本語Wikipedia入力誤りデータセット v2 of Kyoto University. Licence: CC BY-SA 3.0
//! (README of azooKey/AJIMEE-Bench). It is downloaded for local measurement only and must
//! never be committed or bundled; `/data/ajimee` is git-ignored.

use std::path::Path;

use crate::download::{TaskResult, fetch_verified};

const REPO: &str = "azooKey/AJIMEE-Bench";
/// Pinned so everyone scores against the same items; bump deliberately.
const REVISION: &str = "401666cd56d1a570c2021798b64b6da4396bfd45";
const REMOTE_PATH: &str = "JWTD_v2/v1/evaluation_items.json";
const SHA256: &str = "e9eb668fd6aa14b1e26436f429b5550108af0a1dfd443b8cea0bcb3ab3028fca";
/// Relative to the repository root; `crates/lime-server/examples/accuracy.rs` reads it from here.
pub const INSTALL_FILE: &str = "data/ajimee/evaluation_items.json";

pub fn run(root: &Path) -> TaskResult<()> {
    let url = format!("https://raw.githubusercontent.com/{REPO}/{REVISION}/{REMOTE_PATH}");
    let target = root.join(INSTALL_FILE);
    fetch_verified(&url, &target, SHA256)?;
    println!("benchmark data ready: {}", target.display());
    Ok(())
}
