//! WinHTTP helpers: fetch a URL into memory or stream it to a file.

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use tking_core::Version;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{PCWSTR, w};

/// GET `url` and return its body; a non-200 answer is an error.
pub fn fetch(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    let (status, response) = get(url)?;
    if status != 200 {
        return Err(format!("{url} answered HTTP {status}"));
    }
    // SAFETY: `response` owns the live request handle for the whole read.
    unsafe { read_body(response.request.0, limit) }
}

/// GET `url` and stream the body to `path`; a non-200 answer is an error.
pub fn download(url: &str, path: &Path, limit: usize) -> Result<(), String> {
    let (status, response) = get(url)?;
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
                response.request.0,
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
            let _ = std::fs::remove_file(path);
            return Err("the download is too large".to_owned());
        }
        file.write_all(&buffer[..read as usize])
            .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    }
    Ok(())
}

pub(crate) fn get(url: &str) -> Result<(u32, Fetch), String> {
    let (host, port, path, secure) = split_url(url)?;
    let agent = wide(&format!("tking/{}", Version::current()));
    let host = wide(&host);
    let path = wide(&path);

    // SAFETY: every handle is wrapped in `Handle` so it is closed exactly once
    // and the session and connection outlive the request in `Fetch`.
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

pub(crate) struct Fetch {
    pub(crate) request: Handle,
    _connect: Handle,
    _session: Handle,
}

pub(crate) struct Handle(pub(crate) *mut c_void);

impl Handle {
    fn is_null(&self) -> bool {
        self.0.is_null()
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: each handle came from a WinHTTP open/connect/request call
        // and is closed once here.
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

unsafe fn status_code(request: *mut c_void) -> Result<u32, String> {
    let mut status = 0u32;
    let mut length = size_of::<u32>() as u32;
    // SAFETY: `status` and `length` are valid out parameters for the call.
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

pub(crate) unsafe fn read_body(request: *mut c_void, limit: usize) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    loop {
        let mut buffer = [0u8; 8192];
        let mut read = 0u32;
        // SAFETY: `buffer` is valid for the call and `read` is an out pointer.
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
            return Err("the response is too large".to_owned());
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `scheme://host[:port]/path` -> `(host, port, path, secure)`.
pub(crate) fn split_url(url: &str) -> Result<(String, u16, String, bool), String> {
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
        return Err("credentials in the URL are not supported".to_owned());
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
