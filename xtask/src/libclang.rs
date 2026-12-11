//! `cargo xtask libclang`: bindgen (via llama.cpp's Rust bindings) needs `libclang.dll`,
//! which Visual Studio does not ship. The PyPI wheel is the smallest pinned source of one.

use std::fs::{self, File};
use std::io;
use std::path::Path;

use crate::download::{TaskResult, fetch_verified};

const WHEEL_NAME: &str = "libclang-18.1.1-py2.py3-none-win_amd64.whl";
const WHEEL_URL: &str = "https://files.pythonhosted.org/packages/0b/2d/3f480b1e1d31eb3d6de5e3ef641954e5c67430d5ac93b7fa7e07589576c7/libclang-18.1.1-py2.py3-none-win_amd64.whl";
const WHEEL_SHA256: &str = "4dd2d3b82fab35e2bf9ca717d7b63ac990a3519c7e312f19fa8e86dcc712f7fb";
const DLL_IN_WHEEL: &str = "libclang-18.1.1.data/platlib/clang/native/libclang.dll";
/// Relative to the repository root; `.cargo/config.toml` points `LIBCLANG_PATH` here.
pub const INSTALL_DIR: &str = ".tools/libclang";
const DLL_NAME: &str = "libclang.dll";

pub fn run(root: &Path) -> TaskResult<()> {
    let dir = root.join(INSTALL_DIR);
    let dll = dir.join(DLL_NAME);
    let wheel = dir.join(WHEEL_NAME);
    fetch_verified(WHEEL_URL, &wheel, WHEEL_SHA256)?;
    if !dll.is_file() {
        extract_dll(&wheel, &dll)?;
    }
    println!("libclang ready: {}", dll.display());
    Ok(())
}

fn extract_dll(wheel: &Path, target: &Path) -> TaskResult<()> {
    let mut archive = zip::ZipArchive::new(File::open(wheel)?)?;
    let mut entry = archive.by_name(DLL_IN_WHEEL)?;
    let partial = target.with_extension("part");
    io::copy(&mut entry, &mut File::create(&partial)?)?;
    fs::rename(&partial, target)?;
    Ok(())
}
