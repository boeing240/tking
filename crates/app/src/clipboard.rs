//! Clipboard access through Win32.

use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;

/// Open the clipboard, retrying while another process holds it open.
///
/// `OpenClipboard` fails outright when any other window has the clipboard
/// open, and clipboard owners hold it briefly while copying, so the first
/// call fails now and then. The delay doubles from 10 ms to 320 ms (630 ms
/// in total): short enough for the UI thread that calls this.
fn open() -> bool {
    let mut delay = 10;
    loop {
        // SAFETY: `None` leaves the clipboard without an owner window, which
        // is what a read or an unowned write wants.
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        if delay > 320 {
            return false;
        }
        sleep(Duration::from_millis(delay));
        delay *= 2;
    }
}

/// Read the clipboard as text, or `None` when it holds none.
pub fn read_text() -> Option<String> {
    if !open() {
        return None;
    }
    // SAFETY: the clipboard stays open until the `CloseClipboard` below and
    // the text is copied out while it is open.
    let text = unsafe { read_unicode_text() };
    // SAFETY: this closes the handle opened above.
    let _ = unsafe { CloseClipboard() };
    text
}

unsafe fn read_unicode_text() -> Option<String> {
    // SAFETY: the clipboard is open; the returned handle is owned by it.
    let handle = unsafe { GetClipboardData(CF_UNICODETEXT.0 as u32) }.ok()?;
    let global = HGLOBAL(handle.0);
    // SAFETY: `global` is a clipboard handle of CF_UNICODETEXT, a NUL
    // terminated UTF-16 string.
    let ptr = unsafe { GlobalLock(global) } as *const u16;
    if ptr.is_null() {
        return None;
    }
    let len = unsafe { GlobalSize(global) } / size_of::<u16>();
    // SAFETY: the locked region holds `len` UTF-16 units.
    let units = unsafe { std::slice::from_raw_parts(ptr, len) };
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(len);
    let text = String::from_utf16_lossy(&units[..end]);
    // SAFETY: the pointer came from GlobalLock above.
    let _ = unsafe { GlobalUnlock(global) };
    Some(text)
}

/// Replace the clipboard with `text`; `false` when the clipboard was busy.
pub fn write_text(text: &str) -> bool {
    if !open() {
        return false;
    }
    // SAFETY: the clipboard is open until `CloseClipboard` below; the global
    // memory is filled before it is handed to the clipboard.
    unsafe {
        let _ = EmptyClipboard();

        let mut units: Vec<u16> = text.encode_utf16().collect();
        units.push(0);
        let bytes = units.len() * size_of::<u16>();
        let mut stored = false;
        if let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let ptr = GlobalLock(global) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
                let _ = GlobalUnlock(global);
                if SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(global.0)).is_err() {
                    let _ = GlobalFree(global);
                } else {
                    stored = true;
                }
            } else {
                let _ = GlobalFree(global);
            }
        }
        let _ = CloseClipboard();
        stored
    }
}
