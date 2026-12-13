//! Clipboard access through Win32.

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;

/// Read the clipboard as text, or `None` when it holds none.
pub fn read_text() -> Option<String> {
    // SAFETY: the clipboard is opened and closed within this call, and the
    // memory is only read while it stays open.
    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).ok()?;
        OpenClipboard(None).ok()?;
        let text = read_unicode_text();
        let _ = CloseClipboard();
        text
    }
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
    // SAFETY: the clipboard is opened and closed within this call; the global
    // memory is filled before it is handed to the clipboard.
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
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
