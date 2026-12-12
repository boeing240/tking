//! The application icon, embedded in the binary and applied to the window.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, HICON, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR, SendMessageW,
    WM_SETICON,
};

/// The icon file built by `assets/make-icon.ps1`.
const ICO: &[u8] = include_bytes!("../../../assets/tking.ico");

/// Set the big and small window icons (the taskbar, Alt-Tab and caption
/// entries) from the embedded icon. The caller keeps the handles alive.
pub fn apply(hwnd: isize) -> (Option<HICON>, Option<HICON>) {
    let hwnd = HWND(hwnd as *mut c_void);
    let big = image(ICO, 48).and_then(hicon);
    let small = image(ICO, 16).and_then(hicon);
    // SAFETY: `hwnd` is the live window and the icons outlive the call.
    unsafe {
        if let Some(icon) = big {
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_BIG as usize),
                LPARAM(icon.0 as isize),
            );
        }
        if let Some(icon) = small {
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(icon.0 as isize),
            );
        }
    }
    (big, small)
}

/// One image in the ICO directory.
struct Entry {
    size: u16,
    bytes: u32,
    offset: u32,
}

fn entries(data: &[u8]) -> Option<Vec<Entry>> {
    if data.len() < 6 || u16::from_le_bytes([data[2], data[3]]) != 1 {
        return None;
    }
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let at = 6 + index * 16;
        let raw = data.get(at..at + 16)?;
        let size = match raw[0] {
            0 => 256,
            width => u16::from(width),
        };
        entries.push(Entry {
            size,
            bytes: u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]),
            offset: u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]),
        });
    }
    Some(entries)
}

/// The smallest image at least `size` pixels wide, else the largest.
fn image(data: &'static [u8], size: u16) -> Option<&'static [u8]> {
    let entries = entries(data)?;
    let mut chosen: Option<&Entry> = None;
    for entry in &entries {
        if entry.size >= size && chosen.is_none_or(|current| entry.size < current.size) {
            chosen = Some(entry);
        }
    }
    let entry = chosen.or_else(|| entries.iter().max_by_key(|entry| entry.size))?;
    let start = entry.offset as usize;
    data.get(start..start + entry.bytes as usize)
}

fn hicon(bits: &[u8]) -> Option<HICON> {
    // SAFETY: `bits` is one complete image from the embedded file; the call
    // copies it into a new icon.
    unsafe { CreateIconFromResourceEx(bits, true, 0x0003_0000, 0, 0, LR_DEFAULTCOLOR).ok() }
}
