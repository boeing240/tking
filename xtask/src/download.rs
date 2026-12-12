//! Downloading, checksum verification and unpacking of release tarballs.
//!
//! `curl` does the transfer (present on Windows 10+, macOS and Linux); the
//! hash is always recomputed here and compared with the pin.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// Fetch `url` into `dest` unless the file is already there with the right hash.
///
/// `sha256` is the pinned hash; `None` only for auxiliary files such as
/// `SHA256SUMS`, which is printed but not trusted for anything by itself.
pub fn fetch_verified(url: &str, sha256: Option<&str>, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        let actual = sha256_file(dest)?;
        match sha256 {
            Some(expected) if actual == expected => {
                println!("  cached  {}", dest.display());
                return Ok(());
            }
            None => {
                println!("  cached  {} (sha256 {actual})", dest.display());
                return Ok(());
            }
            Some(_) => {
                println!(
                    "  stale   {} (sha256 {actual}), re-downloading",
                    dest.display()
                );
            }
        }
        fs::remove_file(dest).map_err(|e| format!("cannot remove {}: {e}", dest.display()))?;
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }

    println!("  get     {url}");
    let status = Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--retry",
            "3",
            "--connect-timeout",
            "30",
            "--user-agent",
            "tking-xtask",
            "--output",
        ])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("cannot run `curl`: {e} (is curl on PATH?)"))?;
    if !status.success() {
        let _ = fs::remove_file(dest);
        return Err(format!("download failed for {url} ({status})"));
    }

    let actual = sha256_file(dest)?;
    if let Some(expected) = sha256 {
        if actual != expected {
            let _ = fs::remove_file(dest);
            return Err(format!(
                "checksum mismatch for {url}\n  expected {expected}\n  actual   {actual}\n\
                 (the download was removed; update vendor/versions.toml only if the \
                 release was re-published, and check SHA256SUMS upstream)"
            ));
        }
    }
    let size = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    println!("  ok      {} ({size} bytes)", dest.display());
    Ok(())
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("read {} failed: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Extract an archive into `into`, replacing anything already there.
///
/// Uses `tar` (bsdtar): it handles `.tar.gz` and `.zip`, ships with Windows
/// 10+, and is present on macOS and Linux.
pub fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    if into.exists() {
        fs::remove_dir_all(into).map_err(|e| format!("cannot clear {}: {e}", into.display()))?;
    }
    fs::create_dir_all(into).map_err(|e| format!("cannot create {}: {e}", into.display()))?;

    let status = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .status()
        .map_err(|e| format!("cannot run `tar`: {e} (is bsdtar on PATH?)"))?;
    if !status.success() {
        return Err(format!(
            "`tar -xf {} -C {}` failed with {status}",
            archive.display(),
            into.display()
        ));
    }
    Ok(())
}

/// The single directory inside `dir` (tarballs unpack to one top-level dir).
pub fn single_child_dir(dir: &Path) -> Result<PathBuf, String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        if entry.path().is_dir() {
            found.push(entry.path());
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(format!("no directory inside {}", dir.display())),
        _ => Err(format!(
            "expected one directory inside {}, found {}",
            dir.display(),
            found.len()
        )),
    }
}
