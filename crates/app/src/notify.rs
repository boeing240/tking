//! Desktop notifications: a tray icon shown as a Windows balloon/toast.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::HICON;

/// The tray icon's id inside this window.
const ICON_ID: u32 = 1;

/// Shows notifications through one hidden tray icon.
pub struct Notifier {
    window: HWND,
    icon: Option<HICON>,
    added: bool,
}

impl Notifier {
    pub fn new(hwnd: isize, icon: Option<HICON>) -> Notifier {
        Notifier {
            window: HWND(hwnd as *mut c_void),
            icon,
            added: false,
        }
    }

    /// Show `title` and `body` as a notification balloon.
    ///
    /// Windows 10 and 11 turn the balloon into a toast. A failure (no tray,
    /// notifications disabled by policy) is silent: a notification must never
    /// break the terminal.
    pub fn show(&mut self, title: &str, body: &str) {
        let mut data = self.data();
        data.uFlags = NIF_INFO | NIF_ICON | NIF_TIP;
        data.dwInfoFlags = NIIF_INFO;
        data.Anonymous.uTimeout = 5000;
        copy_wide(&mut data.szInfoTitle, title);
        copy_wide(&mut data.szInfo, body);
        let message = if self.added { NIM_MODIFY } else { NIM_ADD };
        // SAFETY: the window lives for the app's lifetime and `data` is a
        // complete NOTIFYICONDATAW for this call.
        let shown = unsafe { Shell_NotifyIconW(message, &data) }.as_bool();
        self.added |= shown;
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: ICON_ID,
            hIcon: self.icon.unwrap_or_default(),
            ..Default::default()
        };
        copy_wide(&mut data.szTip, "tking");
        data
    }
}

impl Drop for Notifier {
    fn drop(&mut self) {
        if self.added {
            // SAFETY: the icon was added for this window and is removed once.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            }
        }
    }
}

/// Copy `text` into a fixed NUL-terminated UTF-16 buffer, replacing control
/// characters (terminal output is untrusted) and truncating to fit.
fn copy_wide(buffer: &mut [u16], text: &str) {
    if buffer.is_empty() {
        return;
    }
    let limit = buffer.len() - 1;
    let mut len = 0;
    for ch in text.chars() {
        if len >= limit {
            break;
        }
        let ch = if ch.is_control() { ' ' } else { ch };
        let mut units = [0u16; 2];
        let encoded = ch.encode_utf16(&mut units);
        for unit in encoded {
            if len >= limit {
                break;
            }
            buffer[len] = *unit;
            len += 1;
        }
    }
    buffer[len] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(0);
        String::from_utf16_lossy(&buffer[..end])
    }

    #[test]
    fn control_characters_never_reach_the_balloon() {
        let mut buffer = [0u16; 16];
        copy_wide(&mut buffer, "a\x1b[31mb\nc");
        assert_eq!(text(&buffer), "a [31mb c");
    }

    #[test]
    fn long_text_is_truncated_to_fit() {
        let mut buffer = [0u16; 8];
        copy_wide(&mut buffer, "0123456789");
        assert_eq!(text(&buffer), "0123456");
        assert_eq!(buffer[7], 0);
    }
}
