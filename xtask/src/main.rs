//! Developer tasks: `cargo xtask dict` builds `data/build/lime.dict` from Mozc's OSS data,
//! `cargo xtask libclang` and `cargo xtask model` fetch what the neural converter needs, and
//! `cargo xtask bench-data` fetches the accuracy benchmark's items.

mod bench_data;
mod dict_task;
mod download;
mod libclang;
mod license;
mod model;
mod mozc;
mod pos_kind;

use std::path::PathBuf;
use std::process::ExitCode;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn main() -> ExitCode {
    let task = std::env::args().nth(1);
    let result = match task.as_deref() {
        Some("bench-data") => bench_data::run(&workspace_root()),
        Some("dict") => dict_task::run(&workspace_root()),
        Some("libclang") => libclang::run(&workspace_root()),
        Some("model") => model::run(&workspace_root()),
        _ => Err("usage: cargo xtask dict|libclang|model|bench-data".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}
