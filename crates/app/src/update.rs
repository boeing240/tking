//! Release update check over WinHTTP.
//!
//! The request runs on a background thread at startup (and synchronously for
//! `tking --check-update`); it never blocks the window.

use std::ffi::c_void;

use tking_core::{Version, release_tag};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::core::{PCWSTR, w};

/// A newer release found at the update endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    pub current: Version,
    pub latest: Version,
}

/// Query `url` for the latest release tag.
///
/// `Ok(None)` means the endpoint has no release or reports the running
/// version; transport and protocol failures are `Err`.
pub fn check(url: &str) -> Result<Option<Update>, String> {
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
        let body = read_body(request.0)?;

        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            return Err(format!("the update endpoint answered HTTP {status}"));
        }
        let body = String::from_utf8_lossy(&body);
        let Some(tag) = release_tag(&body) else {
            return Ok(None);
        };
        let Some(latest) = Version::parse(&tag) else {
            return Err(format!("release tag `{tag}` is not a version"));
        };
        let current = Version::current();
        Ok(latest
            .is_newer_than(&current)
            .then_some(Update { current, latest }))
    }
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

unsafe fn read_body(request: *mut c_void) -> Result<Vec<u8>, String> {
    const LIMIT: usize = 1 << 20;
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
        if body.len() > LIMIT {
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
}
