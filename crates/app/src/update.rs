//! Release update check and installer download over WinHTTP.
//!
//! The request runs on a background thread at startup (and synchronously for
//! `tking --check-update`); it never blocks the window.

use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tking_core::{Release, Version, checksum_for, parse_release};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{PCWSTR, w};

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
    let (status, fetch) = get(url)?;
    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        return Err(format!("the update endpoint answered HTTP {status}"));
    }
    let body = unsafe { read_body(fetch.request.0, BODY_LIMIT) }?;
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
    let sums = fetch(&sums_asset.url, BODY_LIMIT)?;
    let sums = String::from_utf8_lossy(&sums);
    let Some(expected) = checksum_for(&sums, &installer.name) else {
        return Err(format!("{} has no checksum in SHA256SUMS", installer.name));
    };
    let dir = updates_dir().ok_or_else(|| "cannot find LOCALAPPDATA for updates".to_owned())?;
    fs::create_dir_all(&dir).map_err(|err| format!("cannot create {}: {err}", dir.display()))?;
    let path = dir.join(&installer.name);
    if sha256_file(&path).ok().as_deref() != Some(expected.as_str()) {
        let partial = dir.join(format!("{}.part", installer.name));
        download_to(&installer.url, &partial, DOWNLOAD_LIMIT)?;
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

fn fetch(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    let (status, fetch) = get(url)?;
    if status != 200 {
        return Err(format!("{url} answered HTTP {status}"));
    }
    unsafe { read_body(fetch.request.0, limit) }
}

fn download_to(url: &str, path: &Path, limit: usize) -> Result<(), String> {
    let (status, fetch) = get(url)?;
    if status != 200 {
        return Err(format!("{url} answered HTTP {status}"));
    }
    let mut file =
        File::create(path).map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    let mut total = 0usize;
    loop {
        let mut buffer = [0u8; 64 * 1024];
        let mut read = 0u32;
        // SAFETY: `buffer` is valid for the call and `read` is a valid out pointer.
        unsafe {
            WinHttpReadData(
                fetch.request.0,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
                &mut read,
            )
            .map_err(|err| err.to_string())?;
        }
        if read == 0 {
            break;
        }
        total += read as usize;
        if total > limit {
            return Err("the update download is too large".to_owned());
        }
        file.write_all(&buffer[..read as usize])
            .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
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

fn get(url: &str) -> Result<(u32, Fetch), String> {
    let (host, port, path, secure) = split_url(url)?;
    let agent = wide(&format!("tking/{}", Version::current()));
    let host = wide(&host);
    let path = wide(&path);

    unsafe {
        let session = Handle(WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.is_null() {
            return Err("WinHttpOpen failed".to_owned());
        }
        let _ = WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 5000);
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS.to_le_bytes();
        let _ = WinHttpSetOption(
            Some(session.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy),
        );

        let connect = Handle(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), port, 0));
        if connect.is_null() {
            return Err(format!("cannot connect to {url}"));
        }

        let flags = if secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        ));
        if request.is_null() {
            return Err("WinHttpOpenRequest failed".to_owned());
        }

        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|err| err.to_string())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|err| err.to_string())?;
        let status = status_code(request.0)?;
        Ok((
            status,
            Fetch {
                request,
                _connect: connect,
                _session: session,
            },
        ))
    }
}

struct Fetch {
    request: Handle,
    _connect: Handle,
    _session: Handle,
}

struct Handle(*mut c_void);

impl Handle {
    fn is_null(&self) -> bool {
        self.0.is_null()
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

unsafe fn status_code(request: *mut c_void) -> Result<u32, String> {
    let mut status = 0u32;
    let mut length = size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut length,
            std::ptr::null_mut(),
        )
        .map_err(|err| err.to_string())?;
    }
    Ok(status)
}

unsafe fn read_body(request: *mut c_void, limit: usize) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    loop {
        let mut buffer = [0u8; 8192];
        let mut read = 0u32;
        unsafe {
            WinHttpReadData(
                request,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
                &mut read,
            )
            .map_err(|err| err.to_string())?;
        }
        if read == 0 {
            return Ok(body);
        }
        body.extend_from_slice(&buffer[..read as usize]);
        if body.len() > limit {
            return Err("the update response is too large".to_owned());
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `scheme://host[:port]/path` -> `(host, port, path, secure)`.
fn split_url(url: &str) -> Result<(String, u16, String, bool), String> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(format!("`{url}` is not an http or https URL"));
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => {
            if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(format!("`{authority}` has an invalid port"));
            }
            let port = port
                .parse()
                .map_err(|_| format!("`{port}` is not a port number"))?;
            (host, port)
        }
        None => (authority, if secure { 443 } else { 80 }),
    };
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    if host.is_empty() {
        return Err(format!("`{url}` has no host"));
    }
    if host.contains('@') {
        return Err("credentials in the update URL are not supported".to_owned());
    }
    Ok((host.to_owned(), port, path.to_owned(), secure))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_https_and_http_urls() {
        assert_eq!(
            split_url("https://api.github.com/repos/a/b/releases/latest").unwrap(),
            (
                "api.github.com".to_owned(),
                443,
                "/repos/a/b/releases/latest".to_owned(),
                true
            )
        );
        assert_eq!(
            split_url("http://127.0.0.1:8080/x").unwrap(),
            ("127.0.0.1".to_owned(), 8080, "/x".to_owned(), false)
        );
        assert_eq!(
            split_url("https://example.com").unwrap(),
            ("example.com".to_owned(), 443, "/".to_owned(), true)
        );
    }

    #[test]
    fn rejects_urls_it_cannot_fetch() {
        assert!(split_url("ftp://example.com/x").is_err());
        assert!(split_url("https://").is_err());
        assert!(split_url("https://user:pw@example.com/").is_err());
        assert!(split_url("http://example.com:notaport/").is_err());
    }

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
