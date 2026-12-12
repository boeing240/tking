//! Modal confirmation dialogs.

use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
};
use windows::core::PCWSTR;

/// Ask whether a surface whose child is still running may be closed.
pub fn confirm_close() -> bool {
    let text = wide("The process is still running. Close this terminal?");
    let caption = wide("tking");
    // SAFETY: both strings are null-terminated and alive for the call.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND,
        ) == IDYES
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
