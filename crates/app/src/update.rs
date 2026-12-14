//! Release update check and installer download over WinHTTP.
//!
//! The request runs on a background thread at startup (and synchronously for
//! `tking --check-update`); it never blocks the window.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tking_core::{Release, Version, checksum_for, parse_release};

use crate::http;

/// The largest installer the updater will download.
const DOWNLOAD_LIMIT: usize = 128 << 20;
/// The largest release manifest or checksum file read into memory.
const BODY_LIMIT: usize = 1 << 20;

/// A newer release found at the update endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub current: Version,
    pub latest: Version,
    pub release: Release,
}

/// A verified installer downloaded and ready to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyUpdate {
    pub version: Version,
    pub path: PathBuf,
}

/// Query `url` for the latest release.
///
/// `Ok(None)` means the endpoint has no release or reports the running
/// version; transport and protocol failures are `Err`.
pub fn check(url: &str) -> Result<Option<Update>, String> {
    let (status, fetch) = http::get(url)?;
    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        return Err(format!("the update endpoint answered HTTP {status}"));
    }
    let body = unsafe { http::read_body(fetch.request.0, BODY_LIMIT) }?;
    let body = String::from_utf8_lossy(&body);
    let Some(release) = parse_release(&body) else {
        return Ok(None);
    };
    let Some(latest) = Version::parse(&release.tag) else {
        return Err(format!("release tag `{}` is not a version", release.tag));
    };
    let current = Version::current();
    Ok(latest.is_newer_than(&current).then_some(Update {
        current,
        latest,
        release,
    }))
}

/// Check `url`, download the release installer and verify its SHA-256.
///
/// `Ok(None)` means there is nothing to install: no newer release, or the
/// release has no installer or checksum asset.
pub fn prepare(url: &str) -> Result<Option<ReadyUpdate>, String> {
    let Some(update) = check(url)? else {
        return Ok(None);
    };
    let Some(installer) = update.release.installer() else {
        return Ok(None);
    };
    let Some(sums_asset) = update.release.checksums() else {
        return Ok(None);
    };
    let sums = http::fetch(&sums_asset.url, BODY_LIMIT)?;
    let sums = String::from_utf8_lossy(&sums);
    let Some(expected) = checksum_for(&sums, &installer.name) else {
        return Err(format!("{} has no checksum in SHA256SUMS", installer.name));
    };
    let dir = updates_dir().ok_or_else(|| "cannot find LOCALAPPDATA for updates".to_owned())?;
    fs::create_dir_all(&dir).map_err(|err| format!("cannot create {}: {err}", dir.display()))?;
    let path = dir.join(&installer.name);
    if sha256_file(&path).ok().as_deref() != Some(expected.as_str()) {
        let partial = dir.join(format!("{}.part", installer.name));
        http::download(&installer.url, &partial, DOWNLOAD_LIMIT)?;
        let actual = sha256_file(&partial)?;
        if actual != expected {
            let _ = fs::remove_file(&partial);
            return Err(format!("{} failed the SHA-256 check", installer.name));
        }
        let _ = fs::remove_file(&path);
        fs::rename(&partial, &path)
            .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    }
    Ok(Some(ReadyUpdate {
        version: update.latest,
        path,
    }))
}

/// Where downloaded installers are kept between runs.
pub fn updates_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("tking").join("updates"))
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|err| format!("cannot open {}: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|err| err.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_a_file_with_sha256() {
        let path = std::env::temp_dir().join(format!("tking-sha-{}.txt", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        let digest = sha256_file(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
