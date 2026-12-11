//! Fetches pinned files, skipping any already on disk.

use std::error::Error;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::mozc::{BASE_URL, COMMIT_SHA, SourceFile};

pub type TaskResult<T> = Result<T, Box<dyn Error>>;

pub fn ensure_files(dir: &Path, files: &[SourceFile]) -> TaskResult<()> {
    fs::create_dir_all(dir)?;
    for file in files {
        let target = dir.join(file.local_name);
        if target.exists() {
            continue;
        }
        let url = format!("{BASE_URL}/{COMMIT_SHA}/{}", file.remote_path);
        println!("downloading {url}");
        fetch(&url, &target)?;
    }
    Ok(())
}

/// Writes to a `.part` file first so an interrupted download is never mistaken for a complete one.
fn fetch(url: &str, target: &Path) -> TaskResult<()> {
    let partial = target.with_extension("part");
    download_to(url, &partial)?;
    fs::rename(&partial, target)?;
    Ok(())
}

/// Downloads `url` to `target` unless `target` already has the expected SHA-256.
/// A mismatch is an error and leaves nothing at `target`: the pin is the contract.
pub fn fetch_verified(url: &str, target: &Path, sha256: &str) -> TaskResult<()> {
    if target.is_file() && sha256_of_file(target)? == sha256 {
        return Ok(());
    }
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)?;
    }
    println!("downloading {url}");
    let partial = target.with_extension("part");
    download_to(url, &partial)?;
    install_if_matches(&partial, target, sha256)
}

fn download_to(url: &str, partial: &Path) -> TaskResult<()> {
    let mut response = ureq::get(url).call()?;
    let mut out = File::create(partial)?;
    io::copy(&mut response.body_mut().as_reader(), &mut out)?;
    Ok(())
}

/// Moves `partial` to `target` only if its SHA-256 is `expected`; otherwise deletes it.
fn install_if_matches(partial: &Path, target: &Path, expected: &str) -> TaskResult<()> {
    let actual = sha256_of_file(partial)?;
    if actual != expected {
        fs::remove_file(partial)?;
        return Err(format!(
            "sha256 mismatch for {}: expected {expected}, got {actual}",
            target.display()
        )
        .into());
    }
    fs::rename(partial, target)?;
    Ok(())
}

pub fn sha256_of_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lime-xtask-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn matching_hash_installs_the_file() {
        let dir = scratch("match");
        let (partial, target) = (dir.join("a.part"), dir.join("a"));
        fs::write(&partial, b"abc").unwrap();

        install_if_matches(&partial, &target, ABC_SHA256).unwrap();

        assert_eq!(fs::read(&target).unwrap(), b"abc");
        assert!(!partial.exists());
    }

    #[test]
    fn mismatching_hash_leaves_nothing_behind() {
        let dir = scratch("mismatch");
        let (partial, target) = (dir.join("b.part"), dir.join("b"));
        fs::write(&partial, b"abd").unwrap();

        let err = install_if_matches(&partial, &target, ABC_SHA256).unwrap_err();

        assert!(err.to_string().contains("sha256 mismatch"));
        assert!(!partial.exists() && !target.exists());
    }

    #[test]
    fn file_hash_is_lowercase_hex() {
        let dir = scratch("hex");
        fs::write(dir.join("c"), b"abc").unwrap();
        assert_eq!(sha256_of_file(&dir.join("c")).unwrap(), ABC_SHA256);
    }
}
